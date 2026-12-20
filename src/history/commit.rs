//! Create a commit from the working tree, optionally restricted to paths.

use rayon::prelude::*;
use std::collections::BTreeSet;

use crate::filter::Filter;
use crate::history::head_tree;
use crate::history::tree_map::{TreeEntryInfo, TreeMap, build_trees};
use crate::odb::{Commit, ObjectId, ObjectKind};
use crate::repo::{MAIN_REF, Repository, refs};
use crate::util::path;
use crate::worktree::scan::{self, EntryKind, FilteredEntry, WorktreeEntry};
use crate::worktree::stat_cache::StatCache;
use crate::{FodeltaError, Result};

#[derive(Debug, Clone)]
pub struct CommitOptions {
    pub message: String,
    pub allow_empty: bool,
    pub allow_large_files: bool,
    /// Treat ignore rules as a snapshot filter, even for tracked paths, and
    /// skip common build/cache output. Used by automated checkpoint stores.
    pub filter_ignored: bool,
    /// Repository-relative path prefixes. Empty means the whole tree.
    pub paths: Vec<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct CommitOutcome {
    pub oid: ObjectId,
    pub changed: usize,
    pub remaining: usize,
    pub filtered: Vec<FilteredEntry>,
    pub skipped_large: Vec<SkippedLarge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedLarge {
    pub path: Vec<u8>,
    pub size: u64,
}

pub fn create_commit(repo: &Repository, options: &CommitOptions) -> Result<CommitOutcome> {
    if options.message.trim().is_empty() {
        return Err(FodeltaError::EmptyCommitMessage);
    }
    let _lock = repo.lock()?;

    let head_oid = repo.head_oid()?;
    let head_map = head_tree(repo)?;
    let tracked: BTreeSet<Vec<u8>> = head_map.keys().cloned().collect();
    let filter = options.filter_ignored.then(|| Filter::new(&repo.root));
    let (mut worktree, filtered) = scan::scan_with_report(&repo.root, &tracked, filter.as_ref())?;
    scan::reinterpret_symlink_fallback(&mut worktree, &head_map, repo.config.core.symlinks);
    let store = repo.store();
    let cache = StatCache::load(&repo.fodelta.join("stat-cache"));
    let max_file_size = repo
        .config
        .core
        .max_file_size_mb
        .saturating_mul(1024 * 1024);

    let mut new_map = if options.paths.is_empty() {
        TreeMap::new()
    } else {
        head_map.clone()
    };
    let mut selected_worktree: Vec<(&WorktreeEntry, ObjectId)> = Vec::new();
    let mut skipped_large: Vec<SkippedLarge> = Vec::new();

    if options.paths.is_empty() {
        let resolved: Vec<Result<Option<ObjectId>>> = worktree
            .par_iter()
            .map(|entry| {
                resolve_entry(
                    repo,
                    &store,
                    &cache,
                    &head_map,
                    entry,
                    max_file_size,
                    options.allow_large_files,
                )
            })
            .collect();
        for (entry, result) in worktree.iter().zip(resolved) {
            match result? {
                Some(oid) => {
                    new_map.insert(
                        entry.path.clone(),
                        TreeEntryInfo {
                            mode: entry.tree_mode(),
                            oid,
                        },
                    );
                    selected_worktree.push((entry, oid));
                }
                None => {
                    skipped_large.push(SkippedLarge {
                        path: entry.path.clone(),
                        size: entry.stat.size,
                    });
                    // A skipped modification to an already tracked file keeps
                    // its previous snapshot entry instead of deleting it.
                    if let Some(old) = head_map.get(&entry.path) {
                        new_map.insert(entry.path.clone(), *old);
                    }
                }
            }
        }
    } else {
        let mut skipped_seen = BTreeSet::new();
        for spec in &options.paths {
            let head_matches: Vec<Vec<u8>> = head_map
                .keys()
                .filter(|candidate| path::is_within(spec, candidate))
                .cloned()
                .collect();
            let worktree_matches: Vec<&WorktreeEntry> = worktree
                .iter()
                .filter(|entry| path::is_within(spec, &entry.path))
                .collect();

            if head_matches.is_empty() && worktree_matches.is_empty() {
                let absolute = if spec.is_empty() {
                    repo.root.clone()
                } else {
                    path::join(&repo.root, spec)
                };
                if let Ok(metadata) = std::fs::symlink_metadata(&absolute) {
                    let is_file = metadata.is_file() || metadata.file_type().is_symlink();
                    if is_file && !head_map.contains_key(spec) {
                        let verdict = crate::ignore::check(&repo.root, spec)?;
                        if verdict.ignored {
                            return Err(FodeltaError::PathIgnored {
                                path: path::bytes_to_path(spec),
                            });
                        }
                    }
                }
                return Err(FodeltaError::PathNotMatched {
                    path: path::bytes_to_path(spec),
                });
            }

            new_map.retain(|candidate, _| !path::is_within(spec, candidate));
            for entry in worktree_matches {
                let explicit_file = options
                    .paths
                    .iter()
                    .any(|candidate| candidate.as_slice() == entry.path.as_slice());
                let allow_large = options.allow_large_files || explicit_file;
                match resolve_entry(
                    repo,
                    &store,
                    &cache,
                    &head_map,
                    entry,
                    max_file_size,
                    allow_large,
                )? {
                    Some(oid) => {
                        new_map.insert(
                            entry.path.clone(),
                            TreeEntryInfo {
                                mode: entry.tree_mode(),
                                oid,
                            },
                        );
                        selected_worktree.push((entry, oid));
                    }
                    None => {
                        if skipped_seen.insert(entry.path.clone()) {
                            skipped_large.push(SkippedLarge {
                                path: entry.path.clone(),
                                size: entry.stat.size,
                            });
                        }
                        if let Some(old) = head_map.get(&entry.path) {
                            new_map.insert(entry.path.clone(), *old);
                        }
                    }
                }
            }
        }
    }
    skipped_large.sort_by(|a, b| a.path.cmp(&b.path));

    if new_map == head_map && !options.allow_empty {
        if !skipped_large.is_empty() {
            let sample: Vec<String> = skipped_large
                .iter()
                .take(5)
                .map(|entry| path::display(&entry.path))
                .collect();
            let more = if skipped_large.len() > sample.len() {
                format!(" ... ({} more)", skipped_large.len() - sample.len())
            } else {
                String::new()
            };
            return Err(FodeltaError::NothingToCommitSkipped {
                paths: format!("{}{more}", sample.join(", ")),
            });
        }
        return Err(FodeltaError::NothingToCommit);
    }

    let changed = count_changes(&head_map, &new_map);
    let tree = build_trees(&store, &new_map)?;
    let author = repo.author()?;
    let commit = Commit::new(tree, head_oid, author, options.message.clone());
    let payload = commit.encode()?;
    let oid = store.write(ObjectKind::Commit, &payload)?;

    refs::update_ref(
        &repo.fodelta,
        MAIN_REF,
        head_oid,
        oid,
        repo.config.core.fsync.fsync_refs(),
    )?;

    update_stat_cache(repo, &selected_worktree, &options.paths)?;

    let remaining = crate::worktree::status::compute_status_with(repo, false, filter.as_ref())
        .map(|report| report.total_changes())
        .unwrap_or(0);

    Ok(CommitOutcome {
        oid,
        changed,
        remaining,
        filtered,
        skipped_large,
    })
}

fn resolve_entry(
    repo: &Repository,
    store: &crate::odb::ObjectStore,
    cache: &StatCache,
    head: &TreeMap,
    entry: &WorktreeEntry,
    limit: u64,
    allow_large: bool,
) -> Result<Option<ObjectId>> {
    if entry.symlink_fallback {
        if let Some(oid) = cache.lookup(&entry.path, entry.stat)
            && store.exists(oid)
        {
            return Ok(Some(oid));
        }
        return store
            .write_file_limited(&entry.absolute(&repo.root), (!allow_large).then_some(limit));
    }
    match entry.kind {
        EntryKind::Symlink => {
            let target = scan::symlink_target_bytes(&entry.absolute(&repo.root))?;
            let oid = crate::odb::blob_hash(&target);
            if store.exists(oid) {
                return Ok(Some(oid));
            }
            store.write_blob(&target).map(Some)
        }
        EntryKind::File => {
            if let Some(oid) = cache.lookup(&entry.path, entry.stat)
                && store.exists(oid)
            {
                return Ok(Some(oid));
            }
            if head.contains_key(&entry.path) {
                // Reuse a stored blob when the tracked content is unchanged,
                // so an admitted large file does not need the flag again and
                // is not reported as newly skipped.
                let oid = store.hash_file(&entry.absolute(&repo.root))?;
                if store.exists(oid) {
                    return Ok(Some(oid));
                }
            }
            store.write_file_limited(&entry.absolute(&repo.root), (!allow_large).then_some(limit))
        }
    }
}

fn count_changes(before: &TreeMap, after: &TreeMap) -> usize {
    let mut changed = 0;
    for (path, info) in after {
        match before.get(path) {
            Some(old) if old == info => {}
            _ => changed += 1,
        }
    }
    for path in before.keys() {
        if !after.contains_key(path) {
            changed += 1;
        }
    }
    changed
}

fn update_stat_cache(
    repo: &Repository,
    selected: &[(&WorktreeEntry, ObjectId)],
    specs: &[Vec<u8>],
) -> Result<()> {
    let cache_path = repo.fodelta.join("stat-cache");
    let mut cache = StatCache::load(&cache_path);
    if specs.is_empty() {
        cache.clear();
    } else {
        cache.retain(|path| !specs.iter().any(|spec| path::is_within(spec, path)));
    }
    for (entry, oid) in selected {
        cache.insert(entry.path.clone(), entry.stat, *oid);
    }
    // The cache is only an optimization; a failure here must not fail a commit
    // that already moved HEAD.
    let _ = cache.save(&cache_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repo::Repository;

    fn repo() -> (tempfile::TempDir, Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = Repository::init(dir.path()).unwrap();
        (dir, repo)
    }

    fn write(repo: &Repository, name: &str, data: &[u8]) {
        let path = repo.root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, data).unwrap();
    }

    fn commit(repo: &Repository, paths: Vec<Vec<u8>>) -> Result<CommitOutcome> {
        create_commit(
            repo,
            &CommitOptions {
                message: "commit".to_string(),
                allow_empty: false,
                allow_large_files: false,
                filter_ignored: false,
                paths,
            },
        )
    }

    #[test]
    fn unchanged_subtrees_keep_their_oid() {
        let (_dir, repo) = repo();
        write(&repo, "docs/x.md", b"x");
        write(&repo, "src/y.rs", b"y");
        commit(&repo, Vec::new()).unwrap();
        let first =
            crate::history::revparse::read_commit(&repo, repo.require_head().unwrap()).unwrap();
        let first_tree = tree_of(&repo, first.tree);

        write(&repo, "src/y.rs", b"y2");
        commit(&repo, Vec::new()).unwrap();
        let second =
            crate::history::revparse::read_commit(&repo, repo.require_head().unwrap()).unwrap();
        let second_tree = tree_of(&repo, second.tree);

        let docs_before = first_tree
            .entries()
            .iter()
            .find(|e| e.name == b"docs")
            .unwrap();
        let docs_after = second_tree
            .entries()
            .iter()
            .find(|e| e.name == b"docs")
            .unwrap();
        assert_eq!(docs_before.oid, docs_after.oid);
        let src_before = first_tree
            .entries()
            .iter()
            .find(|e| e.name == b"src")
            .unwrap();
        let src_after = second_tree
            .entries()
            .iter()
            .find(|e| e.name == b"src")
            .unwrap();
        assert_ne!(src_before.oid, src_after.oid);
    }

    fn tree_of(repo: &Repository, oid: ObjectId) -> crate::odb::Tree {
        let (kind, payload) = repo.store().read(oid).unwrap();
        assert_eq!(kind, ObjectKind::Tree);
        crate::odb::Tree::decode(&payload).unwrap()
    }

    #[test]
    fn full_commit_records_everything() {
        let (_dir, repo) = repo();
        write(&repo, "a.txt", b"a");
        write(&repo, "src/b.txt", b"b");
        let outcome = commit(&repo, Vec::new()).unwrap();
        assert_eq!(outcome.changed, 2);
        assert!(repo.head_oid().unwrap().is_some());
        assert_eq!(outcome.remaining, 0);
    }

    #[test]
    fn selective_commit_leaves_other_changes_pending() {
        let (_dir, repo) = repo();
        write(&repo, "a.txt", b"a");
        write(&repo, "b.txt", b"b");
        commit(&repo, Vec::new()).unwrap();

        write(&repo, "a.txt", b"a2");
        write(&repo, "b.txt", b"b2");
        let outcome = commit(&repo, vec![b"a.txt".to_vec()]).unwrap();
        assert_eq!(outcome.changed, 1);
        assert_eq!(outcome.remaining, 1);

        let head = head_tree(&repo).unwrap();
        assert_eq!(head.len(), 2);
    }

    #[test]
    fn ignored_files_are_not_committed() {
        let (_dir, repo) = repo();
        write(&repo, ".gitignore", b"*.log\n");
        write(&repo, "build.log", b"x");
        commit(&repo, Vec::new()).unwrap();
        let head = head_tree(&repo).unwrap();
        assert!(!head.contains_key(b"build.log".as_slice()));
        assert!(head.contains_key(b".gitignore".as_slice()));
    }

    #[test]
    fn explicit_ignored_path_is_rejected() {
        let (_dir, repo) = repo();
        write(&repo, ".gitignore", b"*.log\n");
        write(&repo, "build.log", b"x");
        let error = commit(&repo, vec![b"build.log".to_vec()]).unwrap_err();
        assert!(matches!(error, FodeltaError::PathIgnored { .. }));
    }

    #[test]
    fn unmatched_path_is_rejected() {
        let (_dir, repo) = repo();
        let error = commit(&repo, vec![b"missing.txt".to_vec()]).unwrap_err();
        assert!(matches!(error, FodeltaError::PathNotMatched { .. }));
    }

    #[test]
    fn empty_commit_requires_flag() {
        let (_dir, repo) = repo();
        commit(&repo, Vec::new()).unwrap_err();
        let outcome = create_commit(
            &repo,
            &CommitOptions {
                message: "empty".to_string(),
                allow_empty: true,
                allow_large_files: false,
                filter_ignored: false,
                paths: Vec::new(),
            },
        )
        .unwrap();
        assert_eq!(outcome.changed, 0);
    }

    #[test]
    fn oversized_files_are_skipped_in_auto_commit() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);
        write(&repo, "small.txt", b"ok");

        let outcome = commit(&repo, Vec::new()).unwrap();
        assert_eq!(outcome.changed, 1);
        assert_eq!(outcome.skipped_large.len(), 1);
        assert_eq!(outcome.skipped_large[0].path, b"big.bin".to_vec());
        let head = head_tree(&repo).unwrap();
        assert!(head.contains_key(b"small.txt".as_slice()));
        assert!(!head.contains_key(b"big.bin".as_slice()));

        write(&repo, "huge.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);
        let outcome = create_commit(
            &repo,
            &CommitOptions {
                message: "big".to_string(),
                allow_empty: false,
                allow_large_files: true,
                filter_ignored: false,
                paths: Vec::new(),
            },
        )
        .unwrap();
        assert!(outcome.skipped_large.is_empty());
        assert!(
            head_tree(&repo)
                .unwrap()
                .contains_key(b"huge.bin".as_slice())
        );
    }

    #[test]
    fn explicit_path_bypasses_the_file_size_limit() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);

        let outcome = commit(&repo, vec![b"big.bin".to_vec()]).unwrap();
        assert!(outcome.skipped_large.is_empty());
        assert!(
            head_tree(&repo)
                .unwrap()
                .contains_key(b"big.bin".as_slice())
        );
    }

    #[test]
    fn skipped_modification_keeps_previous_tree_entry() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![1u8; 1024 * 1024 + 512 * 1024]);
        commit(&repo, vec![b"big.bin".to_vec()]).unwrap();
        let old_oid = head_tree(&repo)
            .unwrap()
            .get(b"big.bin".as_slice())
            .unwrap()
            .oid;

        write(&repo, "big.bin", &vec![2u8; 1024 * 1024 + 512 * 1024]);
        write(&repo, "small.txt", b"ok");
        let outcome = commit(&repo, Vec::new()).unwrap();
        assert_eq!(outcome.skipped_large.len(), 1);
        let head = head_tree(&repo).unwrap();
        assert_eq!(head.get(b"big.bin".as_slice()).unwrap().oid, old_oid);
        assert!(head.contains_key(b"small.txt".as_slice()));
    }

    #[test]
    fn fresh_file_size_is_rechecked_before_writing() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);

        let head = head_tree(&repo).unwrap();
        let tracked: BTreeSet<Vec<u8>> = head.keys().cloned().collect();
        let mut entries = scan::scan_with(&repo.root, &tracked, None).unwrap();
        let entry = entries
            .iter_mut()
            .find(|entry| entry.path == b"big.bin")
            .unwrap();
        entry.stat.size = 10; // stale scan metadata pretending the file is small
        let store = repo.store();
        let cache = StatCache::load(&repo.fodelta.join("stat-cache"));
        let resolved =
            resolve_entry(&repo, &store, &cache, &head, entry, 1024 * 1024, false).unwrap();
        assert!(resolved.is_none());
    }

    #[test]
    fn only_skipped_files_reports_which_were_left_out() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);

        let error = commit(&repo, Vec::new()).unwrap_err();
        match error {
            FodeltaError::NothingToCommitSkipped { paths } => {
                assert!(paths.contains("big.bin"), "{paths}");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn unchanged_large_file_does_not_need_the_flag_again() {
        let (_dir, repo) = repo();
        let mut config = repo.config.clone();
        config.core.max_file_size_mb = 1;
        config.save(&repo.config_path()).unwrap();
        let repo = Repository::open(&repo.root).unwrap();
        write(&repo, "big.bin", &vec![0u8; 1024 * 1024 + 512 * 1024]);
        create_commit(
            &repo,
            &CommitOptions {
                message: "big".to_string(),
                allow_empty: false,
                allow_large_files: true,
                filter_ignored: false,
                paths: Vec::new(),
            },
        )
        .unwrap();

        write(&repo, "small.txt", b"later");
        let outcome = commit(&repo, Vec::new());
        assert!(outcome.is_ok(), "{outcome:?}");
    }
}

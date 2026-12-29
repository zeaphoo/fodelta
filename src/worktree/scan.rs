//! Walk the working tree with `.gitignore` semantics.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use ignore::WalkBuilder;

use crate::filter::{Filter, FilterReason};
use crate::history::tree_map::TreeMap;
use crate::ignore::{RuleMatch, RuleSet, is_vcs_metadata_os_str};
use crate::odb::{MODE_SYMLINK, ObjectId, ObjectStore};
use crate::repo::discover::DOT_DIR;
use crate::util::path;
use crate::worktree::stat_cache::FileStat;
use crate::{FodeltaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Symlink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilteredEntry {
    pub path: Vec<u8>,
    pub is_dir: bool,
    pub reason: FilterReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeEntry {
    pub path: Vec<u8>,
    pub kind: EntryKind,
    /// HEAD tracks this path as a symlink, `core.symlinks` is false, and the
    /// worktree holds a plain file whose bytes are the link target. The entry
    /// keeps the real file metadata for the stat cache but contributes mode
    /// `120000` to a tree.
    pub symlink_fallback: bool,
    pub stat: FileStat,
}

impl WorktreeEntry {
    pub fn absolute(&self, root: &Path) -> PathBuf {
        path::join(root, &self.path)
    }

    pub fn is_symlink(&self) -> bool {
        self.kind == EntryKind::Symlink || self.symlink_fallback
    }

    /// The mode this entry contributes to a tree.
    pub fn tree_mode(&self) -> u32 {
        if self.is_symlink() {
            MODE_SYMLINK
        } else {
            self.stat.mode
        }
    }
}

/// Reinterpret plain files as symlinks when Git compatibility requires it.
///
/// With `core.symlinks = false`, Git checks a link out as a regular file that
/// contains the target text, while the tree keeps mode `120000`. The same file
/// must therefore compare equal to the tracked link and must be committed back
/// as a link, not as a regular file.
///
/// Only paths that HEAD already tracks as a symlink are reinterpreted. A plain
/// file with no tracked link behind it stays a regular file, which matches
/// `git add` on a checkout that cannot create links.
pub fn reinterpret_symlink_fallback(entries: &mut [WorktreeEntry], head: &TreeMap, symlinks: bool) {
    if symlinks {
        return;
    }
    for entry in entries {
        if entry.kind == EntryKind::File
            && head
                .get(&entry.path)
                .is_some_and(|info| info.mode == MODE_SYMLINK)
        {
            entry.symlink_fallback = true;
        }
    }
}

/// Scan the working tree, applying `.gitignore` rules, and add tracked paths
/// that would otherwise be hidden by an ignore rule.
pub fn scan(root: &Path, tracked: &BTreeSet<Vec<u8>>) -> Result<Vec<WorktreeEntry>> {
    scan_with(root, tracked, None)
}

/// Scan under an optional strict filter. A filtered scan does not re-add
/// tracked paths hidden by ignore rules, so an accidental build output leaves
/// the next snapshot instead of sticking to `HEAD` forever.
pub fn scan_with(
    root: &Path,
    tracked: &BTreeSet<Vec<u8>>,
    filter: Option<&Filter>,
) -> Result<Vec<WorktreeEntry>> {
    Ok(scan_with_report(root, tracked, filter)?.0)
}

/// Scan the working tree and collect the top-most paths hidden by `filter`.
pub fn scan_with_report(
    root: &Path,
    tracked: &BTreeSet<Vec<u8>>,
    filter: Option<&Filter>,
) -> Result<(Vec<WorktreeEntry>, Vec<FilteredEntry>)> {
    let report = filter.map(|_| Arc::new(Mutex::new(Vec::new())));
    let mut entries: BTreeMap<Vec<u8>, WorktreeEntry> = BTreeMap::new();
    for entry in walk(root, true, filter, report.clone())? {
        entries.insert(entry.path.clone(), entry);
    }
    if filter.is_none() {
        for relative in tracked {
            if entries.contains_key(relative) {
                continue;
            }
            let absolute = path::join(root, relative);
            match fs::symlink_metadata(&absolute) {
                Ok(metadata) if metadata.is_dir() => {
                    // The tracked file was replaced by a directory; the directory's
                    // children are already part of the walk.
                }
                Ok(_) => {
                    let entry = entry_from_path(&absolute, relative.clone())?;
                    entries.insert(entry.path.clone(), entry);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
    let filtered = match report {
        Some(report) => {
            let mut filtered = report
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            filtered.sort_by(|a, b| a.path.cmp(&b.path));
            filtered
        }
        None => Vec::new(),
    };
    Ok((entries.into_values().collect(), filtered))
}

/// Scan every supported file, including ignored ones. Used by `status
/// --ignored`.
pub fn scan_all(root: &Path) -> Result<Vec<WorktreeEntry>> {
    walk(root, false, None, None)
}

fn walk(
    root: &Path,
    respect_gitignore: bool,
    filter: Option<&Filter>,
    report: Option<Arc<Mutex<Vec<FilteredEntry>>>>,
) -> Result<Vec<WorktreeEntry>> {
    let owned_root = root.to_path_buf();
    let owned_filter = filter.cloned();
    let owned_rules = (respect_gitignore && owned_filter.is_none()).then(|| RuleSet::new(root));
    let owned_report = report;
    let filter_error: Arc<Mutex<Option<FodeltaError>>> = Arc::new(Mutex::new(None));
    let filter_error_for_walk = Arc::clone(&filter_error);
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false)
        .ignore(false)
        // Ignore decisions are evaluated by RuleSet or Filter so scanning and
        // diagnostics explain the same source and precedence.
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(move |entry| {
            if entry.depth() == 0 {
                return true;
            }
            let name = entry.file_name();
            if name == OsStr::new(DOT_DIR) || is_vcs_metadata_os_str(name) {
                return false;
            }
            if entry.file_type().is_some_and(|kind| kind.is_dir())
                && entry.path().join(DOT_DIR).is_dir()
            {
                return false;
            }
            let Ok(relative) = entry.path().strip_prefix(&owned_root) else {
                return true;
            };
            let relative = path::path_to_bytes(relative);
            let is_dir = entry.file_type().is_some_and(|kind| kind.is_dir());
            if let Some(filter) = owned_filter.as_ref() {
                match filter.classify(&relative, is_dir) {
                    Ok(Some(reason)) => {
                        if reason != FilterReason::RepositoryInternal
                            && let Some(report) = owned_report.as_ref()
                        {
                            report
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .push(FilteredEntry {
                                    path: relative,
                                    is_dir,
                                    reason,
                                });
                        }
                        return false;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        *filter_error_for_walk
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(error);
                        return false;
                    }
                }
            } else if let Some(rules) = owned_rules.as_ref() {
                match rules.decide(&relative, is_dir) {
                    Ok(RuleMatch::Ignore { .. }) => return false,
                    Ok(_) => {}
                    Err(error) => {
                        *filter_error_for_walk
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(error);
                        return false;
                    }
                }
            }
            true
        });

    let mut entries = Vec::new();
    for result in builder.build() {
        let entry =
            result.map_err(|error| FodeltaError::Io(std::io::Error::other(error.to_string())))?;
        if entry.depth() == 0 {
            continue;
        }
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            continue;
        }
        if !file_type.is_file() && !file_type.is_symlink() {
            eprintln!(
                "warning: skipping unsupported file: {}",
                entry.path().display()
            );
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|_| FodeltaError::PathEscapes {
                path: entry.path().to_path_buf(),
            })?;
        let relative = path::path_to_bytes(relative);
        entries.push(entry_from_path(entry.path(), relative)?);
    }
    if let Some(error) = filter_error
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        return Err(error);
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(entries)
}

pub fn entry_from_path(absolute: &Path, relative: Vec<u8>) -> Result<WorktreeEntry> {
    let metadata = fs::symlink_metadata(absolute)?;
    let kind = if metadata.file_type().is_symlink() {
        EntryKind::Symlink
    } else {
        EntryKind::File
    };
    let mode = match kind {
        EntryKind::Symlink => crate::odb::MODE_SYMLINK,
        EntryKind::File if is_executable(&metadata) => crate::odb::MODE_EXEC,
        EntryKind::File => crate::odb::MODE_FILE,
    };
    let size = match kind {
        EntryKind::Symlink => symlink_target_bytes(absolute)?.len() as u64,
        EntryKind::File => metadata.len(),
    };
    let (mtime_sec, mtime_nsec) = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| (duration.as_secs() as i64, duration.subsec_nanos()))
        .unwrap_or((0, 0));
    let inode = inode(&metadata);
    Ok(WorktreeEntry {
        path: relative,
        kind,
        symlink_fallback: false,
        stat: FileStat {
            size,
            mtime_sec,
            mtime_nsec,
            inode,
            mode,
        },
    })
}

/// Hash the content of a scanned entry without writing an object.
pub fn entry_oid(store: &ObjectStore, root: &Path, entry: &WorktreeEntry) -> Result<ObjectId> {
    if entry.symlink_fallback {
        return store.hash_file(&entry.absolute(root));
    }
    match entry.kind {
        EntryKind::Symlink => {
            let target = symlink_target_bytes(&entry.absolute(root))?;
            Ok(crate::odb::blob_hash(&target))
        }
        EntryKind::File => store.hash_file(&entry.absolute(root)),
    }
}

pub fn symlink_target_bytes(absolute: &Path) -> Result<Vec<u8>> {
    let target = fs::read_link(absolute)?;
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(target.as_os_str().as_bytes().to_vec())
    }
    #[cfg(not(unix))]
    {
        Ok(target.to_string_lossy().as_bytes().to_vec())
    }
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_metadata: &fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn inode(metadata: &fs::Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    metadata.ino()
}

#[cfg(not(unix))]
fn inode(_metadata: &fs::Metadata) -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, name: &str, contents: &[u8]) {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, contents).unwrap();
    }

    #[test]
    fn respects_nested_gitignore_and_negation() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".gitignore", b"*.log\n");
        write(dir.path(), "src/.gitignore", b"!keep.log\n");
        write(dir.path(), "other.log", b"x");
        write(dir.path(), "src/keep.log", b"x");
        write(dir.path(), "src/drop.log", b"x");

        let entries = scan(dir.path(), &BTreeSet::new()).unwrap();
        let paths: Vec<_> = entries.iter().map(|e| path::display(&e.path)).collect();
        assert!(paths.contains(&"src/keep.log".to_string()));
        assert!(!paths.contains(&"other.log".to_string()));
        assert!(!paths.contains(&"src/drop.log".to_string()));
    }

    #[test]
    fn fallback_plain_file_keeps_symlink_mode_and_reads_file_bytes() {
        use crate::history::tree_map::TreeEntryInfo;
        use crate::odb::{ObjectId, blob_hash};

        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "link", b"target.txt");
        let mut entries = scan(dir.path(), &BTreeSet::new()).unwrap();
        let mut head = TreeMap::new();
        head.insert(
            b"link".to_vec(),
            TreeEntryInfo {
                mode: MODE_SYMLINK,
                oid: ObjectId::ZERO,
            },
        );
        reinterpret_symlink_fallback(&mut entries, &head, false);
        let entry = entries.iter().find(|entry| entry.path == b"link").unwrap();
        assert!(entry.is_symlink());
        assert!(entry.symlink_fallback);
        assert_eq!(entry.tree_mode(), MODE_SYMLINK);

        let store = ObjectStore::new(dir.path().join("objects"), 3, 1024, false);
        assert_eq!(
            entry_oid(&store, dir.path(), entry).unwrap(),
            blob_hash(b"target.txt")
        );
    }

    #[test]
    fn does_not_read_ignore_files() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".ignore", b"secret.txt\n");
        write(dir.path(), "secret.txt", b"x");
        let entries = scan(dir.path(), &BTreeSet::new()).unwrap();
        assert!(entries.iter().any(|entry| entry.path == b"secret.txt"));
    }

    #[test]
    fn includes_tracked_files_even_when_ignored() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".gitignore", b"*.log\n");
        write(dir.path(), "tracked.log", b"x");
        let tracked = BTreeSet::from([b"tracked.log".to_vec()]);
        let entries = scan(dir.path(), &tracked).unwrap();
        assert!(entries.iter().any(|e| e.path == b"tracked.log"));
    }

    #[test]
    fn skips_metadata_and_nested_repositories() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".fodelta/HEAD", b"ref: refs/heads/main\n");
        write(dir.path(), ".git/config", b"x");
        write(dir.path(), "vendor/other/.fodelta/HEAD", b"x");
        write(dir.path(), "vendor/other/file.txt", b"x");
        write(dir.path(), "keep.txt", b"x");
        let entries = scan(dir.path(), &BTreeSet::new()).unwrap();
        let paths: Vec<_> = entries.iter().map(|e| path::display(&e.path)).collect();
        assert_eq!(paths, ["keep.txt"]);
    }

    #[cfg(unix)]
    #[test]
    fn records_symlink_mode_and_target_size() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("target", dir.path().join("link")).unwrap();
        let entries = scan(dir.path(), &BTreeSet::new()).unwrap();
        let link = entries.iter().find(|e| e.path == b"link").unwrap();
        assert!(link.is_symlink());
        assert_eq!(link.stat.mode, crate::odb::MODE_SYMLINK);
        assert_eq!(link.stat.size, 6);
    }
}

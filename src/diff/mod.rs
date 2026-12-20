//! Diffing trees and working trees.

pub mod render;
pub mod text;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;

use crate::filter::Filter;
use crate::history::revparse::read_commit;
use crate::history::tree_map::{TreeEntryInfo, TreeMap, flatten_tree, head_tree};
use crate::odb::{Commit, MODE_SYMLINK, ObjectId, ObjectKind};
use crate::repo::Repository;
use crate::util::path;
use crate::worktree::{StatCache, scan};
use crate::{FodeltaError, Result};

pub use text::{DiffAlgorithm, LineStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeKind {
    Added,
    Deleted,
    Modified,
    TypeChanged,
    Renamed,
}

impl FileChangeKind {
    pub const fn letter(self) -> char {
        match self {
            Self::Added => 'A',
            Self::Deleted => 'D',
            Self::Modified => 'M',
            Self::TypeChanged => 'T',
            Self::Renamed => 'R',
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileChange {
    /// New path, or the only path for non-rename changes.
    pub path: Vec<u8>,
    /// Old path for renames.
    pub old_path: Option<Vec<u8>>,
    pub kind: FileChangeKind,
    /// 100 for exact renames; `None` for non-renames.
    pub similarity: Option<u8>,
    pub old: Option<TreeEntryInfo>,
    pub new: Option<TreeEntryInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideKind {
    Store,
    Worktree,
}

pub struct DiffSide<'a> {
    pub repo: &'a Repository,
    pub map: TreeMap,
    pub kind: SideKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileProbe {
    pub size: u64,
    pub binary: bool,
}

impl FileProbe {
    pub fn exceeds(&self, limit: usize) -> bool {
        self.size > limit as u64
    }
}

impl DiffSide<'_> {
    /// Inspect size and the binary prefix without loading the whole content.
    pub fn probe(
        &self,
        path: &[u8],
        info: &TreeEntryInfo,
        prefix_limit: usize,
    ) -> Result<FileProbe> {
        match self.kind {
            SideKind::Store => {
                let preview = self.repo.store().preview(info.oid, prefix_limit)?;
                if preview.kind != ObjectKind::Blob {
                    return Err(FodeltaError::CorruptObject {
                        oid: info.oid.to_hex(),
                        reason: format!("expected blob, found {}", preview.kind.as_str()),
                    });
                }
                Ok(FileProbe {
                    size: preview.payload_len,
                    binary: crate::diff::text::is_binary(&preview.prefix),
                })
            }
            SideKind::Worktree => {
                let absolute = path::join(&self.repo.root, path);
                if info.mode == MODE_SYMLINK {
                    let metadata = std::fs::symlink_metadata(&absolute)?;
                    if metadata.file_type().is_symlink() {
                        let target = scan::symlink_target_bytes(&absolute)?;
                        let prefix = &target[..target.len().min(prefix_limit)];
                        return Ok(FileProbe {
                            size: target.len() as u64,
                            binary: crate::diff::text::is_binary(prefix),
                        });
                    }
                }
                let metadata = std::fs::symlink_metadata(&absolute)?;
                let size = metadata.len();
                let mut file = File::open(&absolute)?;
                let want = size.min(prefix_limit as u64) as usize;
                let mut prefix = vec![0u8; want];
                let mut filled = 0usize;
                while filled < want {
                    let read = file.read(&mut prefix[filled..])?;
                    if read == 0 {
                        break;
                    }
                    filled += read;
                }
                prefix.truncate(filled);
                Ok(FileProbe {
                    size,
                    binary: crate::diff::text::is_binary(&prefix),
                })
            }
        }
    }

    /// Read a blob or worktree file only if it fits in `limit` bytes.
    pub fn read_capped(
        &self,
        path: &[u8],
        info: &TreeEntryInfo,
        limit: usize,
    ) -> Result<Option<Vec<u8>>> {
        match self.kind {
            SideKind::Store => self.repo.store().read_blob_capped(info.oid, limit as u64),
            SideKind::Worktree => {
                let absolute = path::join(&self.repo.root, path);
                if info.mode == MODE_SYMLINK {
                    // `core.symlinks=false` stores the target as a plain file.
                    // Read it as the link text, the way Git's `strbuf_readlink`
                    // falls back to a regular file that holds the target.
                    let metadata = std::fs::symlink_metadata(&absolute)?;
                    if metadata.file_type().is_symlink() {
                        let target = scan::symlink_target_bytes(&absolute)?;
                        return Ok((target.len() <= limit).then_some(target));
                    }
                }
                let file = File::open(&absolute)?;
                let mut bytes = Vec::new();
                file.take((limit as u64).saturating_add(1))
                    .read_to_end(&mut bytes)?;
                if bytes.len() > limit {
                    Ok(None)
                } else {
                    Ok(Some(bytes))
                }
            }
        }
    }
}

pub fn head_side(repo: &Repository) -> Result<DiffSide<'_>> {
    Ok(DiffSide {
        repo,
        map: head_tree(repo)?,
        kind: SideKind::Store,
    })
}

pub fn rev_side(repo: &Repository, oid: ObjectId) -> Result<DiffSide<'_>> {
    let commit = read_commit(repo, oid)?;
    let store = repo.store();
    Ok(DiffSide {
        repo,
        map: flatten_tree(&store, commit.tree)?,
        kind: SideKind::Store,
    })
}

pub fn worktree_side(repo: &Repository) -> Result<DiffSide<'_>> {
    worktree_side_with(repo, None)
}

pub fn worktree_side_with<'a>(
    repo: &'a Repository,
    filter: Option<&Filter>,
) -> Result<DiffSide<'a>> {
    Ok(DiffSide {
        repo,
        map: worktree_map_with(repo, filter)?,
        kind: SideKind::Worktree,
    })
}

/// Build a `path -> (mode, oid)` map for the working tree without writing any
/// objects.
pub fn worktree_map(repo: &Repository) -> Result<TreeMap> {
    worktree_map_with(repo, None)
}

pub fn worktree_map_with(repo: &Repository, filter: Option<&Filter>) -> Result<TreeMap> {
    let head = head_tree(repo)?;
    let tracked: BTreeSet<Vec<u8>> = head.keys().cloned().collect();
    let mut entries = scan::scan_with(&repo.root, &tracked, filter)?;
    scan::reinterpret_symlink_fallback(&mut entries, &head, repo.config.core.symlinks);
    let cache = StatCache::load(&repo.fodelta.join("stat-cache"));
    let store = repo.store();
    let mut map = TreeMap::new();
    for entry in entries {
        let oid = match cache.lookup(&entry.path, entry.stat) {
            Some(oid) => oid,
            None => scan::entry_oid(&store, &repo.root, &entry)?,
        };
        let mode = entry.tree_mode();
        map.insert(entry.path, TreeEntryInfo { mode, oid });
    }
    Ok(map)
}

/// Sides for a commit against its parent, both backed by the object store.
pub fn commit_sides<'a>(
    repo: &'a Repository,
    commit: &Commit,
) -> Result<(DiffSide<'a>, DiffSide<'a>)> {
    let store = repo.store();
    let right_map = flatten_tree(&store, commit.tree)?;
    let left_map = match commit.parent {
        Some(parent) => {
            let parent = read_commit(repo, parent)?;
            flatten_tree(&store, parent.tree)?
        }
        None => TreeMap::new(),
    };
    Ok((
        DiffSide {
            repo,
            map: left_map,
            kind: SideKind::Store,
        },
        DiffSide {
            repo,
            map: right_map,
            kind: SideKind::Store,
        },
    ))
}

#[derive(Debug, Clone, Copy)]
pub struct RenameOptions {
    pub enabled: bool,
    pub threshold: u8,
    /// Content larger than this is not loaded for similarity detection.
    pub max_content_bytes: usize,
}

impl Default for RenameOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            threshold: 50,
            max_content_bytes: 8 * 1024 * 1024,
        }
    }
}

const RENAME_BUDGET_BYTES: usize = 64 * 1024 * 1024;

pub fn diff_trees(before: &TreeMap, after: &TreeMap) -> Vec<FileChange> {
    diff_trees_with(before, after, true)
}

pub fn diff_trees_with(before: &TreeMap, after: &TreeMap, detect_exact: bool) -> Vec<FileChange> {
    let mut paths: BTreeSet<&Vec<u8>> = BTreeSet::new();
    paths.extend(before.keys());
    paths.extend(after.keys());
    let mut changes = Vec::new();
    for path in paths {
        match (before.get(path), after.get(path)) {
            (None, Some(new)) => changes.push(FileChange {
                path: path.clone(),
                old_path: None,
                kind: FileChangeKind::Added,
                similarity: None,
                old: None,
                new: Some(*new),
            }),
            (Some(old), None) => changes.push(FileChange {
                path: path.clone(),
                old_path: None,
                kind: FileChangeKind::Deleted,
                similarity: None,
                old: Some(*old),
                new: None,
            }),
            (Some(old), Some(new)) if old != new => {
                let kind = if mode_kind(old.mode) != mode_kind(new.mode) {
                    FileChangeKind::TypeChanged
                } else {
                    FileChangeKind::Modified
                };
                changes.push(FileChange {
                    path: path.clone(),
                    old_path: None,
                    kind,
                    similarity: None,
                    old: Some(*old),
                    new: Some(*new),
                });
            }
            _ => {}
        }
    }
    if detect_exact {
        detect_exact_renames(&mut changes);
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}

/// Pair remaining deleted/added files by content similarity.
pub fn detect_renames(
    left: &DiffSide<'_>,
    right: &DiffSide<'_>,
    changes: &mut Vec<FileChange>,
    options: RenameOptions,
) -> Result<()> {
    if !options.enabled {
        return Ok(());
    }
    let deleted: Vec<usize> = changes
        .iter()
        .enumerate()
        .filter(|(_, change)| change.kind == FileChangeKind::Deleted)
        .map(|(index, _)| index)
        .collect();
    let added: Vec<usize> = changes
        .iter()
        .enumerate()
        .filter(|(_, change)| change.kind == FileChangeKind::Added)
        .map(|(index, _)| index)
        .collect();
    if deleted.is_empty() || added.is_empty() {
        return Ok(());
    }
    // Avoid quadratic work on pathological mass-add/mass-delete diffs.
    if deleted.len().saturating_mul(added.len()) > 100_000 {
        return Ok(());
    }

    let max_content = options.max_content_bytes;
    let mut budget = RENAME_BUDGET_BYTES;
    let probe_limit = crate::diff::text::BINARY_PROBE_BYTES;
    let mut deleted_bytes: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for &index in &deleted {
        let change = &changes[index];
        let info = change.old.expect("deleted change has an old side");
        let probe = left.probe(&change.path, &info, probe_limit)?;
        if probe.binary || probe.exceeds(max_content) || probe.size > budget as u64 {
            continue;
        }
        let Some(bytes) = left.read_capped(&change.path, &info, max_content)? else {
            continue;
        };
        budget = budget.saturating_sub(bytes.len());
        deleted_bytes.insert(index, bytes);
    }
    let mut added_bytes: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for &index in &added {
        let change = &changes[index];
        let info = change.new.expect("added change has a new side");
        let probe = right.probe(&change.path, &info, probe_limit)?;
        if probe.binary || probe.exceeds(max_content) || probe.size > budget as u64 {
            continue;
        }
        let Some(bytes) = right.read_capped(&change.path, &info, max_content)? else {
            continue;
        };
        budget = budget.saturating_sub(bytes.len());
        added_bytes.insert(index, bytes);
    }

    let mut used_added = BTreeSet::new();
    let mut used_deleted = BTreeSet::new();
    let mut renames = Vec::new();
    for &add_index in &added {
        let Some(added_content) = added_bytes.get(&add_index) else {
            continue;
        };
        let mut best: Option<(u8, usize)> = None;
        for &del_index in &deleted {
            if used_deleted.contains(&del_index) {
                continue;
            }
            let Some(deleted_content) = deleted_bytes.get(&del_index) else {
                continue;
            };
            let Some(score) = crate::diff::text::similarity(deleted_content, added_content) else {
                continue;
            };
            if score < options.threshold {
                continue;
            }
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, del_index));
            }
        }
        let Some((score, del_index)) = best else {
            continue;
        };
        used_added.insert(add_index);
        used_deleted.insert(del_index);
        renames.push(FileChange {
            path: changes[add_index].path.clone(),
            old_path: Some(changes[del_index].path.clone()),
            kind: FileChangeKind::Renamed,
            similarity: Some(score),
            old: changes[del_index].old,
            new: changes[add_index].new,
        });
    }

    if renames.is_empty() {
        return Ok(());
    }
    let mut remaining = Vec::new();
    for (index, change) in changes.drain(..).enumerate() {
        if !used_added.contains(&index) && !used_deleted.contains(&index) {
            remaining.push(change);
        }
    }
    remaining.extend(renames);
    remaining.sort_by(|a, b| a.path.cmp(&b.path));
    *changes = remaining;
    Ok(())
}

fn detect_exact_renames(changes: &mut Vec<FileChange>) {
    let added: Vec<usize> = changes
        .iter()
        .enumerate()
        .filter(|(_, change)| change.kind == FileChangeKind::Added)
        .map(|(index, _)| index)
        .collect();
    let deleted: Vec<usize> = changes
        .iter()
        .enumerate()
        .filter(|(_, change)| change.kind == FileChangeKind::Deleted)
        .map(|(index, _)| index)
        .collect();
    if added.is_empty() || deleted.is_empty() {
        return;
    }

    let mut used_added = std::collections::BTreeSet::new();
    let mut used_deleted = std::collections::BTreeSet::new();
    let mut renames = Vec::new();
    for add_index in added {
        let new = changes[add_index].new.expect("added entry has a new side");
        let Some(&del_index) = deleted.iter().find(|&&index| {
            !used_deleted.contains(&index)
                && changes[index].old.expect("deleted entry has old side").oid == new.oid
        }) else {
            continue;
        };
        used_added.insert(add_index);
        used_deleted.insert(del_index);
        renames.push(FileChange {
            path: changes[add_index].path.clone(),
            old_path: Some(changes[del_index].path.clone()),
            kind: FileChangeKind::Renamed,
            similarity: Some(100),
            old: changes[del_index].old,
            new: Some(new),
        });
    }
    if renames.is_empty() {
        return;
    }

    let mut remaining = Vec::new();
    for (index, change) in changes.drain(..).enumerate() {
        if !used_added.contains(&index) && !used_deleted.contains(&index) {
            remaining.push(change);
        }
    }
    remaining.extend(renames);
    *changes = remaining;
}

const fn mode_kind(mode: u32) -> u8 {
    if mode == MODE_SYMLINK { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::odb::ObjectId;

    fn info(mode: u32, byte: u8) -> TreeEntryInfo {
        TreeEntryInfo {
            mode,
            oid: ObjectId::from_bytes([byte; 32]),
        }
    }

    #[test]
    fn classifies_add_modify_delete_and_type_change() {
        let mut before = TreeMap::new();
        before.insert(b"keep".to_vec(), info(0o100644, 1));
        before.insert(b"gone".to_vec(), info(0o100644, 2));
        before.insert(b"changed".to_vec(), info(0o100644, 3));
        before.insert(b"type".to_vec(), info(0o100644, 4));

        let mut after = TreeMap::new();
        after.insert(b"keep".to_vec(), info(0o100644, 1));
        after.insert(b"new".to_vec(), info(0o100644, 5));
        after.insert(b"changed".to_vec(), info(0o100644, 6));
        after.insert(b"type".to_vec(), info(0o120000, 7));

        let changes = diff_trees(&before, &after);
        let kinds: Vec<_> = changes
            .iter()
            .map(|change| (path::display(&change.path), change.kind))
            .collect();
        assert_eq!(kinds.len(), 4);
        assert!(kinds.contains(&("new".to_string(), FileChangeKind::Added)));
        assert!(kinds.contains(&("gone".to_string(), FileChangeKind::Deleted)));
        assert!(kinds.contains(&("changed".to_string(), FileChangeKind::Modified)));
        assert!(kinds.contains(&("type".to_string(), FileChangeKind::TypeChanged)));
    }
}

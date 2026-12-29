//! Git's local exclude file.
//!
//! A project that is also a Git work tree must not show `.fodelta/` as an
//! untracked directory. `init` therefore appends the pattern to the
//! repository's local exclude file (`.git/info/exclude`), which Git honours
//! without touching a tracked file. The same file is read by fodelta so its
//! view matches Git's ignores.
//!
//! `--gitignore` writes the same pattern to the project's `.gitignore`
//! instead, for callers that want the exclusion to travel with the checkout.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The pattern fodelta adds to Git's ignore configuration.
pub const PATTERN: &str = ".fodelta/";

/// How `init` should keep `.fodelta/` out of Git.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcludeTarget {
    /// Append to the work tree's `.git/info/exclude`.
    GitExclude,
    /// Append to `<root>/.gitignore`.
    GitIgnore,
    /// Leave Git configuration untouched.
    None,
}

/// The result of applying the exclusion: the file that received the pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exclusion {
    pub path: PathBuf,
    /// False when the pattern was already present.
    pub added: bool,
}

/// The Git work tree that contains a directory and its local exclude file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalExclude {
    /// Directory containing the `.git` directory or file.
    pub worktree_root: PathBuf,
    /// Shared `info/exclude` path for that work tree.
    pub exclude_path: PathBuf,
}

/// Apply the requested exclusion for a freshly created repository.
///
/// Returns `Ok(None)` when there is nothing to do: `ExcludeTarget::None`, no
/// Git work tree for `GitExclude`, or a `.git/info/exclude` that already lists
/// the pattern. A failure to write is reported to the caller, which should
/// warn rather than fail `init`: losing the exclusion must not lose the
/// repository that was just created.
pub fn apply(root: &Path, target: ExcludeTarget) -> std::io::Result<Option<Exclusion>> {
    match target {
        ExcludeTarget::None => Ok(None),
        ExcludeTarget::GitIgnore => {
            let path = root.join(".gitignore");
            let added = ensure_excluded(&path)?;
            Ok(Some(Exclusion { path, added }))
        }
        ExcludeTarget::GitExclude => {
            let Some(path) = local_exclude_path(root) else {
                return Ok(None);
            };
            let added = ensure_excluded(&path)?;
            Ok(Some(Exclusion { path, added }))
        }
    }
}

/// Find the Git work tree and exclude file that contain `root`.
///
/// A normal checkout stores the exclude file at `.git/info/exclude`. A linked
/// worktree or a submodule has a `.git` *file* pointing at its git directory;
/// its `commondir` file then names the main git directory, which owns the
/// shared `info/exclude`.
pub fn local_exclude(root: &Path) -> Option<LocalExclude> {
    let mut current = root.to_path_buf();
    loop {
        let candidate = current.join(".git");
        match fs::symlink_metadata(&candidate) {
            Ok(metadata) if metadata.is_dir() => {
                return Some(LocalExclude {
                    worktree_root: current,
                    exclude_path: candidate.join("info").join("exclude"),
                });
            }
            Ok(metadata) if metadata.is_file() => {
                let exclude_path = git_file_exclude(&candidate)?;
                return Some(LocalExclude {
                    worktree_root: current,
                    exclude_path,
                });
            }
            Ok(metadata) if metadata.file_type().is_symlink() && candidate.is_dir() => {
                // A `.git` symlink to a real git directory.
                return Some(LocalExclude {
                    worktree_root: current,
                    exclude_path: candidate.join("info").join("exclude"),
                });
            }
            _ => {}
        }
        if !current.pop() {
            return None;
        }
    }
}

/// Find the exclude file Git reads for the work tree that contains `root`.
pub fn local_exclude_path(root: &Path) -> Option<PathBuf> {
    local_exclude(root).map(|local| local.exclude_path)
}

/// Resolve the git directory named by a `.git` file, then its common dir.
fn git_file_exclude(dot_git: &Path) -> Option<PathBuf> {
    let contents = fs::read_to_string(dot_git).ok()?;
    let target = contents
        .lines()
        .find_map(|line| line.trim().strip_prefix("gitdir:"))?
        .trim();
    if target.is_empty() {
        return None;
    }
    let base = dot_git.parent()?;
    let git_dir = resolve_from(base, Path::new(target));
    let common = fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .map(|value| resolve_from(&git_dir, Path::new(&value)))
        .unwrap_or(git_dir);
    Some(common.join("info").join("exclude"))
}

/// Resolve a possibly relative path without requiring the target to exist yet.
fn resolve_from(base: &Path, path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    };
    fs::canonicalize(&joined).unwrap_or(joined)
}

/// Append [`PATTERN`] to `file` unless an equivalent line is already there.
///
/// Returns whether a line was appended. The write is a single append so it
/// coexists with Git's own edits; a missing parent directory is created, and a
/// final line without a newline is terminated first.
pub fn ensure_excluded(file: &Path) -> std::io::Result<bool> {
    let existing = fs::read(file).unwrap_or_default();
    let text = String::from_utf8_lossy(&existing);
    if text.lines().any(|line| {
        let line = line.trim();
        line == PATTERN || line == PATTERN.trim_end_matches('/')
    }) {
        return Ok(false);
    }
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut suffix = String::new();
    if !existing.is_empty() && !existing.ends_with(b"\n") {
        suffix.push('\n');
    }
    suffix.push_str(PATTERN);
    suffix.push('\n');
    let mut handle = OpenOptions::new().create(true).append(true).open(file)?;
    handle.write_all(suffix.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_the_pattern_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("info/exclude");
        assert!(ensure_excluded(&file).unwrap());
        assert!(!ensure_excluded(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), ".fodelta/\n");
    }

    #[test]
    fn preserves_existing_lines_and_terminates_them() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("exclude");
        fs::write(&file, "*.log").unwrap();
        assert!(ensure_excluded(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "*.log\n.fodelta/\n");
    }

    #[test]
    fn recognises_the_bare_name_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("exclude");
        fs::write(&file, "# local\n.fodelta\n").unwrap();
        assert!(!ensure_excluded(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "# local\n.fodelta\n");
    }

    #[test]
    fn a_comment_does_not_count_as_the_pattern() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("exclude");
        fs::write(&file, "# .fodelta/\n").unwrap();
        assert!(ensure_excluded(&file).unwrap());
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "# .fodelta/\n.fodelta/\n"
        );
    }

    #[test]
    fn finds_the_git_exclude_of_a_normal_checkout() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".git/info")).unwrap();
        let path = local_exclude_path(dir.path()).expect("git exclude");
        assert_eq!(path, dir.path().join(".git/info/exclude"));
    }

    #[test]
    fn follows_a_git_file_to_the_common_dir() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main/.git");
        fs::create_dir_all(main.join("info")).unwrap();
        let worktree_git = dir.path().join("main/.git/worktrees/wt");
        fs::create_dir_all(&worktree_git).unwrap();
        fs::write(worktree_git.join("commondir"), "../..\n").unwrap();
        let checkout = dir.path().join("checkout");
        fs::create_dir_all(&checkout).unwrap();
        fs::write(
            checkout.join(".git"),
            format!("gitdir: {}\n", worktree_git.display()),
        )
        .unwrap();

        let path = local_exclude_path(&checkout).expect("exclude path");
        let expected = fs::canonicalize(&main).unwrap().join("info/exclude");
        assert_eq!(path, expected);
    }

    #[test]
    fn no_git_directory_means_no_exclude() {
        let dir = tempfile::tempdir().unwrap();
        assert!(local_exclude_path(dir.path()).is_none());
    }

    #[test]
    fn apply_writes_the_requested_target() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".git/info")).unwrap();
        let exclusion = apply(dir.path(), ExcludeTarget::GitExclude)
            .unwrap()
            .expect("git exclude");
        assert!(exclusion.added);
        assert_eq!(exclusion.path, dir.path().join(".git/info/exclude"));

        let exclusion = apply(dir.path(), ExcludeTarget::GitIgnore)
            .unwrap()
            .expect("gitignore");
        assert!(exclusion.added);
        assert_eq!(exclusion.path, dir.path().join(".gitignore"));

        assert!(apply(dir.path(), ExcludeTarget::None).unwrap().is_none());
    }
}

//! VCS ignore rules and diagnostics.
//!
//! Rules come from `.gitignore` files in the repository. When the repository
//! lives inside a Git work tree, fodelta also reads the Git sources that apply
//! there: parent `.gitignore` files up to the work tree root,
//! `.git/info/exclude`, and the global Git ignore file. Common file-based
//! ignore files from other VCSs (`.hgignore`, `.bzrignore`, `.boring`,
//! `.p4ignore`, `.tfignore`, `.cvsignore`) are supported as well. Scanning uses
//! the same resolver as [`check`] so diagnostics always match what a commit
//! skips.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::repo::git_exclude;
use crate::util::path;
use crate::worktree::scan;
use crate::{FodeltaError, Result};

mod vcs;

const VCS_IGNORE_FILES: &[(&str, vcs::VcsKind)] = &[
    (".hgignore", vcs::VcsKind::Mercurial),
    (".bzrignore", vcs::VcsKind::Bazaar),
    (".boring", vcs::VcsKind::Darcs),
    ("_darcs/prefs/boring", vcs::VcsKind::Darcs),
    (".p4ignore", vcs::VcsKind::Perforce),
    (".tfignore", vcs::VcsKind::Tfvc),
    (".cvsignore", vcs::VcsKind::Cvs),
];

const VCS_METADATA_NAMES: &[&[u8]] = &[
    b".fodelta",
    b".git",
    b".hg",
    b".svn",
    b".bzr",
    b"_darcs",
    b"CVS",
    b".jj",
    b".sl",
    b".pijul",
    b"$tf",
    b".mtn",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreVerdict {
    pub ignored: bool,
    pub builtin: bool,
    pub source: Option<PathBuf>,
    pub pattern: Option<String>,
}

/// The result of applying the ignore rules to one path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuleMatch {
    Ignore { source: PathBuf, pattern: String },
    Whitelist { source: PathBuf, pattern: String },
    None,
}

#[derive(Debug, Clone)]
struct VcsSource {
    path: PathBuf,
    display: PathBuf,
    kind: vcs::VcsKind,
}

#[derive(Debug, Clone)]
struct GitSources {
    worktree_root: PathBuf,
    /// Repository root relative to the Git work tree root, as `/` bytes.
    prefix: Vec<u8>,
    exclude_path: PathBuf,
    global_path: Option<PathBuf>,
}

/// Cached resolver for all ignore sources that apply to a repository root.
#[derive(Debug, Clone)]
pub(crate) struct RuleSet {
    root: PathBuf,
    git: Option<GitSources>,
    vcs: Vec<VcsSource>,
    matchers: Arc<Mutex<BTreeMap<PathBuf, Option<Gitignore>>>>,
    vcs_matchers: Arc<Mutex<BTreeMap<PathBuf, Option<vcs::Matcher>>>>,
}

impl RuleSet {
    pub(crate) fn new(root: &Path) -> Self {
        let git = git_exclude::local_exclude(root).and_then(|local| {
            let prefix = root
                .strip_prefix(&local.worktree_root)
                .ok()
                .map(path::path_to_bytes)?;
            let global_path = global_git_exclude_path().filter(|file| file.is_file());
            Some(GitSources {
                worktree_root: local.worktree_root,
                prefix,
                exclude_path: local.exclude_path,
                global_path,
            })
        });
        let vcs = VCS_IGNORE_FILES
            .iter()
            .filter_map(|(relative, kind)| {
                let path = root.join(relative);
                path.is_file().then(|| VcsSource {
                    path,
                    display: PathBuf::from(relative),
                    kind: *kind,
                })
            })
            .collect();
        Self {
            root: root.to_path_buf(),
            git,
            vcs,
            matchers: Arc::new(Mutex::new(BTreeMap::new())),
            vcs_matchers: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    pub(crate) fn decide(&self, relative: &[u8], is_dir: bool) -> Result<RuleMatch> {
        if relative.is_empty() {
            return Ok(RuleMatch::None);
        }
        // Git never descends into an ignored directory, so a nested
        // .gitignore cannot re-include anything below it.
        let components: Vec<&[u8]> = relative.split(|byte| *byte == b'/').collect();
        let mut ancestor = Vec::new();
        for component in components.iter().take(components.len().saturating_sub(1)) {
            if !ancestor.is_empty() {
                ancestor.push(b'/');
            }
            ancestor.extend_from_slice(component);
            let decision = self.decide_exact(&ancestor, true)?;
            if matches!(decision, RuleMatch::Ignore { .. }) {
                return Ok(decision);
            }
        }
        let absolute = path::join(&self.root, relative);
        let is_dir = is_dir || absolute.is_dir();
        self.decide_exact(relative, is_dir)
    }

    fn decide_exact(&self, relative: &[u8], is_dir: bool) -> Result<RuleMatch> {
        // The closest .gitignore wins, so walk from the path's directory upward.
        if let Some(decision) = self.gitignore_chain(&self.root, relative, is_dir)? {
            return Ok(decision);
        }

        if let Some(git) = self.git.as_ref() {
            // A fodelta repository can live below the Git work tree root. Parent
            // .gitignore files above it still apply in Git.
            let full_relative = join_relative(&git.prefix, relative);
            if !git.prefix.is_empty() {
                let mut ancestor = git.prefix.as_slice();
                while let Some(index) = ancestor.iter().rposition(|byte| *byte == b'/') {
                    ancestor = &ancestor[..index];
                    if let Some(decision) =
                        self.check_parent_gitignore(git, ancestor, &full_relative, is_dir)?
                    {
                        return Ok(decision);
                    }
                }
                if let Some(decision) =
                    self.check_parent_gitignore(git, b"", &full_relative, is_dir)?
                {
                    return Ok(decision);
                }
            }

            if let Some(decision) = self.match_file(
                &git.exclude_path,
                &git.worktree_root,
                &full_relative,
                is_dir,
            )? {
                return Ok(decision);
            }

            if let Some(global) = git.global_path.as_ref()
                && let Some(decision) =
                    self.match_file(global, &git.worktree_root, &full_relative, is_dir)?
            {
                return Ok(decision);
            }
        }

        for source in &self.vcs {
            if let Some(decision) = self.match_vcs(source, relative, is_dir)? {
                return Ok(decision);
            }
        }

        Ok(RuleMatch::None)
    }

    fn match_vcs(
        &self,
        source: &VcsSource,
        relative: &[u8],
        is_dir: bool,
    ) -> Result<Option<RuleMatch>> {
        let Some(matcher) = self.vcs_matcher(source)? else {
            return Ok(None);
        };
        let decision = match matcher.matches(relative, is_dir) {
            Some(vcs::Hit::Ignore { pattern }) => RuleMatch::Ignore {
                source: source.display.clone(),
                pattern,
            },
            Some(vcs::Hit::Whitelist { pattern }) => RuleMatch::Whitelist {
                source: source.display.clone(),
                pattern,
            },
            None => return Ok(None),
        };
        Ok(Some(decision))
    }

    fn vcs_matcher(&self, source: &VcsSource) -> Result<Option<vcs::Matcher>> {
        let mut cache = self
            .vcs_matchers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = cache.get(&source.path) {
            return Ok(cached.clone());
        }
        if !source.path.is_file() {
            cache.insert(source.path.clone(), None);
            return Ok(None);
        }
        let matcher = vcs::Matcher::build(source.kind, &source.path, &self.root)?;
        cache.insert(source.path.clone(), Some(matcher.clone()));
        Ok(Some(matcher))
    }

    fn gitignore_chain(
        &self,
        base_root: &Path,
        candidate: &[u8],
        is_dir: bool,
    ) -> Result<Option<RuleMatch>> {
        let parent = path::parent(candidate).unwrap_or_default();
        let mut directories = vec![PathBuf::new()];
        if !parent.is_empty() {
            let mut current = PathBuf::new();
            for component in path::bytes_to_path(parent).components() {
                current.push(component);
                directories.push(current.clone());
            }
        }
        for directory in directories.iter().rev() {
            let base = path::path_to_bytes(directory);
            if !path::is_within(&base, candidate) {
                continue;
            }
            let relative_to_base = if base.is_empty() {
                candidate
            } else if candidate.len() == base.len() {
                b""
            } else {
                &candidate[base.len() + 1..]
            };
            if relative_to_base.is_empty() {
                continue;
            }
            let matcher_root = base_root.join(directory);
            let ignore_file = matcher_root.join(".gitignore");
            if let Some(decision) =
                self.match_file(&ignore_file, &matcher_root, relative_to_base, is_dir)?
            {
                return Ok(Some(decision));
            }
        }
        Ok(None)
    }

    fn check_parent_gitignore(
        &self,
        git: &GitSources,
        ancestor: &[u8],
        full_relative: &[u8],
        is_dir: bool,
    ) -> Result<Option<RuleMatch>> {
        let matcher_root = path::join(&git.worktree_root, ancestor);
        let ignore_file = matcher_root.join(".gitignore");
        if !ignore_file.is_file() {
            return Ok(None);
        }
        let candidate = if ancestor.is_empty() {
            full_relative
        } else {
            if !path::is_within(ancestor, full_relative) {
                return Ok(None);
            }
            if full_relative.len() == ancestor.len() {
                b""
            } else {
                &full_relative[ancestor.len() + 1..]
            }
        };
        if candidate.is_empty() {
            return Ok(None);
        }
        self.match_file(&ignore_file, &matcher_root, candidate, is_dir)
    }

    fn match_file(
        &self,
        ignore_file: &Path,
        matcher_root: &Path,
        candidate: &[u8],
        is_dir: bool,
    ) -> Result<Option<RuleMatch>> {
        let matcher = self.matcher(ignore_file, matcher_root)?;
        let Some(matcher) = matcher else {
            return Ok(None);
        };
        let source = self.source_path(ignore_file);
        let decision =
            match matcher.matched_path_or_any_parents(path::bytes_to_path(candidate), is_dir) {
                Match::Ignore(glob) => RuleMatch::Ignore {
                    source,
                    pattern: glob.original().to_string(),
                },
                Match::Whitelist(glob) => RuleMatch::Whitelist {
                    source,
                    pattern: glob.original().to_string(),
                },
                Match::None => return Ok(None),
            };
        Ok(Some(decision))
    }

    fn matcher(&self, ignore_file: &Path, matcher_root: &Path) -> Result<Option<Gitignore>> {
        let mut cache = self
            .matchers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = cache.get(ignore_file) {
            return Ok(cached.clone());
        }
        if !ignore_file.is_file() {
            cache.insert(ignore_file.to_path_buf(), None);
            return Ok(None);
        }
        let mut builder = GitignoreBuilder::new(matcher_root);
        if let Some(error) = builder.add(ignore_file) {
            return Err(FodeltaError::Config(format!(
                "cannot parse {}: {error}",
                ignore_file.display()
            )));
        }
        let matcher = builder.build().map_err(|error| {
            FodeltaError::Config(format!("cannot parse {}: {error}", ignore_file.display()))
        })?;
        cache.insert(ignore_file.to_path_buf(), Some(matcher.clone()));
        Ok(Some(matcher))
    }

    fn source_path(&self, file: &Path) -> PathBuf {
        file.strip_prefix(&self.root)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| file.to_path_buf())
    }

    fn extra_files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        if let Some(git) = self.git.as_ref() {
            if !git.prefix.is_empty() {
                let mut ancestor = git.prefix.as_slice();
                let mut ancestors = Vec::new();
                while let Some(index) = ancestor.iter().rposition(|byte| *byte == b'/') {
                    ancestor = &ancestor[..index];
                    ancestors.push(ancestor.to_vec());
                }
                ancestors.push(Vec::new());
                for ancestor in ancestors {
                    let file = path::join(&git.worktree_root, &ancestor).join(".gitignore");
                    if file.is_file() {
                        files.push(self.source_path(&file));
                    }
                }
            }
            if git.exclude_path.is_file() {
                files.push(self.source_path(&git.exclude_path));
            }
            if let Some(global) = git.global_path.as_ref() {
                files.push(self.source_path(global));
            }
        }
        files.extend(self.vcs.iter().map(|source| source.display.clone()));
        files
    }
}

fn join_relative(prefix: &[u8], relative: &[u8]) -> Vec<u8> {
    if prefix.is_empty() {
        return relative.to_vec();
    }
    if relative.is_empty() {
        return prefix.to_vec();
    }
    let mut joined = Vec::with_capacity(prefix.len() + 1 + relative.len());
    joined.extend_from_slice(prefix);
    joined.push(b'/');
    joined.extend_from_slice(relative);
    joined
}

/// Path of Git's global ignore file, following the same environment and
/// config precedence as Git itself.
fn global_git_exclude_path() -> Option<PathBuf> {
    config_contents_from_env("GIT_CONFIG_GLOBAL")
        .and_then(|text| parse_git_excludes_file(&text))
        .or_else(|| {
            home_dir()
                .and_then(|home| config_contents(&home.join(".gitconfig")))
                .and_then(|text| parse_git_excludes_file(&text))
        })
        .or_else(|| {
            xdg_config_dir()
                .and_then(|dir| config_contents(&dir.join("git/config")))
                .and_then(|text| parse_git_excludes_file(&text))
        })
        .or_else(|| {
            config_contents_from_env("GIT_CONFIG_SYSTEM")
                .or_else(|| config_contents(Path::new("/etc/gitconfig")))
                .and_then(|text| parse_git_excludes_file(&text))
        })
        .or_else(|| {
            let dir = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| !path.as_os_str().is_empty())
                .or_else(|| home_dir().map(|home| home.join(".config")))?;
            Some(dir.join("git/ignore"))
        })
}

fn config_contents_from_env(name: &str) -> Option<String> {
    let path = std::env::var_os(name).map(PathBuf::from)?;
    if path.as_os_str().is_empty() {
        return None;
    }
    config_contents(&path)
}

fn config_contents(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn xdg_config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| home_dir().map(|home| home.join(".config")))
}

fn parse_git_excludes_file(text: &str) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("excludesfile") {
            continue;
        }
        let value = value.trim();
        let value = value.strip_prefix('"').unwrap_or(value);
        let value = value.strip_suffix('"').unwrap_or(value).trim();
        if value.is_empty() {
            continue;
        }
        return Some(expand_tilde(value));
    }
    None
}

fn expand_tilde(value: &str) -> PathBuf {
    if value == "~" {
        return home_dir().unwrap_or_else(|| PathBuf::from(value));
    }
    if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
        && let Some(home) = home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(value)
}

#[cfg(not(windows))]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(windows)]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let drive = std::env::var_os("HOMEDRIVE")?;
            let path = std::env::var_os("HOMEPATH")?;
            Some(PathBuf::from(drive).join(path))
        })
}

pub(crate) fn display_source(source: &Path) -> String {
    if source.is_absolute() {
        source.display().to_string()
    } else {
        path::display(&path::path_to_bytes(source))
    }
}

pub fn check(root: &Path, relative: &[u8]) -> Result<IgnoreVerdict> {
    if relative.is_empty() {
        return Ok(not_ignored());
    }

    if let Some(reason) = builtin_reason(root, relative) {
        return Ok(IgnoreVerdict {
            ignored: true,
            builtin: true,
            source: None,
            pattern: Some(reason),
        });
    }

    match RuleSet::new(root).decide(relative, false)? {
        RuleMatch::Ignore { source, pattern } => Ok(IgnoreVerdict {
            ignored: true,
            builtin: false,
            source: Some(source),
            pattern: Some(pattern),
        }),
        RuleMatch::Whitelist { source, pattern } => Ok(IgnoreVerdict {
            ignored: false,
            builtin: false,
            source: Some(source),
            pattern: Some(pattern),
        }),
        RuleMatch::None => Ok(not_ignored()),
    }
}

fn not_ignored() -> IgnoreVerdict {
    IgnoreVerdict {
        ignored: false,
        builtin: false,
        source: None,
        pattern: None,
    }
}

pub(crate) fn is_vcs_metadata_name(name: &[u8]) -> bool {
    VCS_METADATA_NAMES.contains(&name)
}

pub(crate) fn is_vcs_metadata_os_str(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|name| is_vcs_metadata_name(name.as_bytes()))
}

pub(crate) fn builtin_reason(root: &Path, relative: &[u8]) -> Option<String> {
    let components: Vec<&[u8]> = relative.split(|byte| *byte == b'/').collect();
    if components
        .iter()
        .any(|component| is_vcs_metadata_name(component))
    {
        return Some("built-in repository directory".to_string());
    }
    // A nested repository is skipped entirely.
    let mut current = root.to_path_buf();
    for component in components.iter().take(components.len().saturating_sub(1)) {
        current = current.join(path::bytes_to_path(component));
        if current.join(".fodelta").is_dir() {
            return Some("nested fodelta repository".to_string());
        }
    }
    None
}

/// All ignore files that participate in scanning, sorted.
pub fn files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = scan::scan_all(root)?
        .into_iter()
        .filter(|entry| {
            entry
                .path
                .rsplit(|byte| *byte == b'/')
                .next()
                .is_some_and(|name| name == b".gitignore")
        })
        .map(|entry| path::bytes_to_path(&entry.path))
        .collect();
    files.extend(RuleSet::new(root).extra_files());
    files.sort();
    files.dedup();
    Ok(files)
}

pub fn read_rules(file: &Path) -> Result<Vec<String>> {
    let text = fs::read_to_string(file)?;
    Ok(text
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#')
        })
        .map(str::to_string)
        .collect())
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
    fn finds_nested_rule_sources() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".gitignore", b"*.log\n");
        write(dir.path(), "src/.gitignore", b"!keep.log\n");
        write(dir.path(), "src/keep.log", b"x");
        write(dir.path(), "other.log", b"x");

        let verdict = check(dir.path(), b"src/keep.log").unwrap();
        assert!(!verdict.ignored);
        assert!(verdict.source.unwrap().ends_with("src/.gitignore"));

        let verdict = check(dir.path(), b"other.log").unwrap();
        assert!(verdict.ignored);
        assert_eq!(verdict.pattern.as_deref(), Some("*.log"));
    }

    #[test]
    fn reads_git_local_exclude() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".git/info/exclude", b"references/\n");
        write(dir.path(), "references/a.txt", b"x");

        let verdict = check(dir.path(), b"references/a.txt").unwrap();
        assert!(verdict.ignored);
        assert_eq!(verdict.pattern.as_deref(), Some("references/"));
        assert_eq!(verdict.source, Some(PathBuf::from(".git/info/exclude")));
    }

    #[test]
    fn ignored_parent_wins_over_nested_gitignore() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".git/info/exclude", b"references/\n");
        write(dir.path(), "references/.gitignore", b"!keep.txt\n");
        write(dir.path(), "references/keep.txt", b"x");

        let verdict = check(dir.path(), b"references/keep.txt").unwrap();
        assert!(verdict.ignored);
        assert_eq!(verdict.pattern.as_deref(), Some("references/"));
        assert_eq!(verdict.source, Some(PathBuf::from(".git/info/exclude")));
    }

    #[test]
    fn gitignore_wins_over_git_local_exclude() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".git/info/exclude", b"references/\n");
        write(dir.path(), ".gitignore", b"!references/\n");
        write(dir.path(), "references/a.txt", b"x");

        let verdict = check(dir.path(), b"references/a.txt").unwrap();
        assert!(!verdict.ignored);
        assert_eq!(verdict.pattern.as_deref(), Some("!references/"));
    }

    #[test]
    fn builtin_directories_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".fodelta")).unwrap();
        let verdict = check(dir.path(), b".fodelta/HEAD").unwrap();
        assert!(verdict.ignored);
        assert!(verdict.builtin);
    }

    #[test]
    fn reads_mercurial_glob_and_regexp_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            ".hgignore",
            b"syntax: glob\n*.pyc\nbuild/\nrootglob:*.c\nsyntax: regexp\n^out/\n\\.log$\n",
        );

        assert_eq!(
            check(dir.path(), b"src/mod.pyc")
                .unwrap()
                .pattern
                .as_deref(),
            Some("*.pyc")
        );
        assert_eq!(
            check(dir.path(), b"build/debug/x")
                .unwrap()
                .pattern
                .as_deref(),
            Some("build/")
        );
        assert!(check(dir.path(), b"top.c").unwrap().ignored);
        assert!(!check(dir.path(), b"src/other.c").unwrap().ignored);
        assert!(check(dir.path(), b"out/file").unwrap().ignored);
        assert!(check(dir.path(), b"logs/app.log").unwrap().ignored);
    }

    #[test]
    fn reads_bazaar_glob_negation_and_regexp_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            ".bzrignore",
            b"*.o\n!keep.o\nbuild/\nRE:^gen/.*\\.tmp$\n",
        );

        let verdict = check(dir.path(), b"src/x.o").unwrap();
        assert!(verdict.ignored);
        assert_eq!(verdict.source, Some(PathBuf::from(".bzrignore")));
        assert!(!check(dir.path(), b"keep.o").unwrap().ignored);
        assert!(check(dir.path(), b"build/x").unwrap().ignored);
        assert!(check(dir.path(), b"gen/a.tmp").unwrap().ignored);
    }

    #[test]
    fn reads_darcs_boring_regexp_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".boring", b"\\.hi$\n^dist/\n");

        assert!(check(dir.path(), b"src/Foo.hi").unwrap().ignored);
        assert!(check(dir.path(), b"dist/x").unwrap().ignored);
        assert!(!check(dir.path(), b"src/Foo.rs").unwrap().ignored);
    }

    #[test]
    fn reads_perforce_p4ignore_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".p4ignore", b"*.log\ngen/...\n");

        assert!(check(dir.path(), b"logs/a.log").unwrap().ignored);
        assert!(check(dir.path(), b"gen/a/b.txt").unwrap().ignored);
        assert!(!check(dir.path(), b"src/main.rs").unwrap().ignored);
    }

    #[test]
    fn reads_tfvc_tfignore_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            ".tfignore",
            b"\\*.dll\nbin\\Debug\\\n!keep.dll\n",
        );

        assert!(check(dir.path(), b"top.dll").unwrap().ignored);
        assert!(!check(dir.path(), b"sub/top.dll").unwrap().ignored);
        assert!(check(dir.path(), b"bin/Debug/app.dll").unwrap().ignored);
        assert!(!check(dir.path(), b"keep.dll").unwrap().ignored);
    }

    #[test]
    fn reads_cvs_cvsignore_rules() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".cvsignore", b"*.o core build\n");

        assert!(check(dir.path(), b"src/x.o").unwrap().ignored);
        assert!(check(dir.path(), b"core").unwrap().ignored);
        assert!(check(dir.path(), b"build/x").unwrap().ignored);
        assert!(!check(dir.path(), b"src/main.rs").unwrap().ignored);
    }

    #[test]
    fn builtin_vcs_metadata_directories_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        for path in [
            b".hg/store/data".as_slice(),
            b".svn/entries".as_slice(),
            b".bzr/checkout".as_slice(),
            b"_darcs/prefs/boring".as_slice(),
            b"CVS/Root".as_slice(),
            b".jj/repo".as_slice(),
            b".sl/store".as_slice(),
            b".pijul/config".as_slice(),
        ] {
            let verdict = check(dir.path(), path).unwrap();
            assert!(verdict.ignored && verdict.builtin, "{path:?}");
        }
    }

    #[test]
    fn lists_gitignore_files() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), ".gitignore", b"*.log\n");
        write(dir.path(), "src/.gitignore", b"*.tmp\n");
        write(dir.path(), "src/main.rs", b"x");
        let files = files(dir.path()).unwrap();
        assert_eq!(
            files,
            vec![PathBuf::from(".gitignore"), PathBuf::from("src/.gitignore")]
        );
    }
}

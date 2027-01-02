//! Strict ignore filtering for automated checkpoint snapshots.
//!
//! By default fodelta matches Git: ignore rules only decide which untracked
//! files are added, while paths already in `HEAD` stay tracked. Tools that
//! snapshot an agent's working tree need the opposite policy: `.gitignore`
//! describes what is not part of a meaningful change, even when an earlier
//! snapshot accidentally tracked it.
//!
//! [`Filter`] is the opt-in `--filter-ignored` view. It also skips common
//! build/cache output and operating-system metadata when a project has no
//! ignore rule for it, unless `.gitignore` explicitly re-includes the path or
//! Git tracks it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use crate::Result;
use crate::ignore::{RuleMatch, RuleSet, display_source};

const DEFAULT_HIDDEN_NAMES: &[&str] = &[
    // JavaScript / TypeScript
    "node_modules",
    ".next",
    "dist",
    ".turbo",
    ".cache",
    "coverage",
    // Python
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    // Rust / Cargo
    "target",
    // Java / Kotlin / Gradle / Maven
    ".gradle",
    ".kotlin",
    "out",
    // C / C++
    "build",
    ".cmake",
    ".deps",
    ".libs",
    // C# / .NET / Visual Studio
    "bin",
    "obj",
    ".vs",
    "TestResults",
    "artifacts",
    // Shared dependencies and editor metadata
    "vendor",
    ".idea",
];
/// Operating-system metadata names, matched case-insensitively.
const DEFAULT_HIDDEN_OS_NAMES: &[&str] = &[
    // macOS
    ".DS_Store",
    ".AppleDouble",
    ".Spotlight-V100",
    ".Trashes",
    ".fseventsd",
    ".TemporaryItems",
    ".DocumentRevisions-V100",
    ".VolumeIcon.icns",
    ".com.apple.timemachine.donotpresent",
    "__MACOSX",
    "Network Trash Folder",
    "Temporary Items",
    // Windows
    "Thumbs.db",
    "ehthumbs.db",
    "desktop.ini",
    "$RECYCLE.BIN",
    "System Volume Information",
    // freedesktop / KDE
    ".directory",
];
const DEFAULT_HIDDEN_PREFIXES: &[&str] = &["cmake-build-"];
/// File prefixes such as macOS AppleDouble resource-fork companions (`._*`).
const DEFAULT_HIDDEN_FILE_PREFIXES: &[&str] = &["._"];
const DEFAULT_HIDDEN_SUFFIXES: &[&str] = &[
    ".pyc", ".class", ".jar", ".war", ".o", ".obj", ".a", ".so", ".dylib", ".dll", ".exe", ".pdb",
    ".dSYM", ".gcda", ".gcno", ".gcov", ".lo", ".la", ".nupkg", ".test",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterReason {
    /// Always excluded internal repository directories (`.fodelta/`, `.git/`,
    /// nested repositories).
    RepositoryInternal,
    /// Matched a `.gitignore` rule.
    IgnoreRule { source: PathBuf, pattern: String },
    /// Matched one of the built-in build/cache defaults.
    BuiltinDefault,
}

impl FilterReason {
    pub fn describe(&self) -> String {
        match self {
            Self::RepositoryInternal => "repository directory".to_string(),
            Self::IgnoreRule { source, pattern } => {
                format!("{}: {pattern}", display_source(source))
            }
            Self::BuiltinDefault => "built-in default".to_string(),
        }
    }
}

/// Evaluate the `--filter-ignored` view for one repository root.
#[derive(Debug, Clone)]
pub struct Filter {
    root: PathBuf,
    rules: RuleSet,
    git_tracked: Arc<BTreeSet<Vec<u8>>>,
}

impl Filter {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            rules: RuleSet::new(root),
            git_tracked: Arc::new(git_tracked_paths(root)),
        }
    }

    /// Whether a path is hidden from the filtered view, applying `.gitignore`
    /// to tracked paths too and then the built-in build/cache defaults.
    pub fn is_filtered(&self, relative: &[u8], is_dir: bool) -> Result<bool> {
        Ok(self.classify(relative, is_dir)?.is_some())
    }

    /// Return why a path is hidden from the filtered view, if it is hidden.
    pub fn classify(&self, relative: &[u8], is_dir: bool) -> Result<Option<FilterReason>> {
        if relative.is_empty() {
            return Ok(None);
        }
        if crate::ignore::builtin_reason(&self.root, relative).is_some() {
            return Ok(Some(FilterReason::RepositoryInternal));
        }
        if let RuleMatch::Ignore { source, pattern } = self.rules.decide(relative, is_dir)? {
            return Ok(Some(FilterReason::IgnoreRule { source, pattern }));
        }
        self.default_filtered(relative, is_dir)
    }

    fn default_filtered(&self, relative: &[u8], is_dir: bool) -> Result<Option<FilterReason>> {
        let components: Vec<&[u8]> = relative.split(|byte| *byte == b'/').collect();
        let last = components.len().saturating_sub(1);
        let mut prefix = Vec::new();
        for (index, component) in components.iter().enumerate() {
            if !prefix.is_empty() {
                prefix.push(b'/');
            }
            prefix.extend_from_slice(component);
            let name = std::str::from_utf8(component).unwrap_or("");
            let is_last = index == last;
            let candidate_is_dir = !is_last || is_dir;
            let matches_name = DEFAULT_HIDDEN_NAMES.contains(&name)
                || DEFAULT_HIDDEN_OS_NAMES
                    .iter()
                    .any(|candidate| name.eq_ignore_ascii_case(candidate))
                || (candidate_is_dir
                    && DEFAULT_HIDDEN_PREFIXES
                        .iter()
                        .any(|prefix| name.starts_with(prefix)));
            let matches_suffix = is_last
                && DEFAULT_HIDDEN_SUFFIXES
                    .iter()
                    .any(|suffix| component.ends_with(suffix.as_bytes()));
            let matches_file_prefix = is_last
                && DEFAULT_HIDDEN_FILE_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix));
            if !matches_name && !matches_suffix && !matches_file_prefix {
                continue;
            }
            match self.rules.decide(&prefix, candidate_is_dir)? {
                RuleMatch::Ignore { source, pattern } => {
                    return Ok(Some(FilterReason::IgnoreRule { source, pattern }));
                }
                RuleMatch::Whitelist { .. } => continue,
                RuleMatch::None => {}
            }
            let exempt = if candidate_is_dir {
                self.git_tracks_under(&prefix)
            } else {
                self.git_tracked.contains(&prefix)
            };
            if !exempt {
                return Ok(Some(FilterReason::BuiltinDefault));
            }
        }
        Ok(None)
    }

    fn git_tracks_under(&self, prefix: &[u8]) -> bool {
        let mut start = prefix.to_vec();
        start.push(b'/');
        self.git_tracked
            .range(start.clone()..)
            .next()
            .is_some_and(|candidate| candidate.starts_with(&start))
    }
}

/// Read the files Git tracks in this root, if Git is available and this is a
/// work tree. This is the opt-in for a deliberately tracked `build/` or
/// `vendor/` directory; `.gitignore` rules still win over it. Any Git failure
/// simply means no exemptions, so fodelta still runs without Git installed.
fn git_tracked_paths(root: &Path) -> BTreeSet<Vec<u8>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false", "ls-files", "-z"])
        .env("LC_ALL", "C")
        .output();
    let Ok(output) = output else {
        return BTreeSet::new();
    };
    if !output.status.success() {
        return BTreeSet::new();
    }
    let mut tracked = BTreeSet::new();
    for record in output.stdout.split(|byte| *byte == 0) {
        if record.is_empty() {
            continue;
        }
        #[cfg(windows)]
        let record: Vec<u8> = record
            .iter()
            .map(|byte| if *byte == b'\\' { b'/' } else { *byte })
            .collect();
        #[cfg(not(windows))]
        let record = record.to_vec();
        tracked.insert(record);
    }
    tracked
}

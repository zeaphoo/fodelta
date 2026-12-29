//! Ignore-file parsers for common file-based VCS formats.
//!
//! These formats are simple text files in the working tree. Sources that
//! require reading repository metadata or a database (SVN properties, Fossil
//! settings) are intentionally out of scope.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;

use crate::util::path;
use crate::{FodeltaError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VcsKind {
    Mercurial,
    Bazaar,
    Darcs,
    Perforce,
    Tfvc,
    Cvs,
}

#[derive(Debug, Clone)]
pub(crate) enum Hit {
    Ignore { pattern: String },
    Whitelist { pattern: String },
}

#[derive(Debug, Clone)]
pub(crate) struct Matcher {
    globs: Gitignore,
    originals: BTreeMap<String, String>,
    regexes: Vec<RegexRule>,
}

#[derive(Debug, Clone)]
struct RegexRule {
    regex: Regex,
    pattern: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HgSyntax {
    Regexp,
    Glob,
    RootGlob,
}

impl Matcher {
    pub(crate) fn build(kind: VcsKind, file: &Path, root: &Path) -> Result<Self> {
        let text = fs::read_to_string(file)?;
        let mut builder = GitignoreBuilder::new(root);
        let mut originals = BTreeMap::new();
        let mut regexes = Vec::new();
        match kind {
            VcsKind::Mercurial => {
                parse_mercurial(file, &text, &mut builder, &mut originals, &mut regexes)?
            }
            VcsKind::Bazaar => {
                parse_bazaar(file, &text, &mut builder, &mut originals, &mut regexes)?
            }
            VcsKind::Darcs => parse_darcs(file, &text, &mut regexes)?,
            VcsKind::Perforce => parse_perforce(file, &text, &mut builder, &mut originals)?,
            VcsKind::Tfvc => parse_tfvc(file, &text, &mut builder, &mut originals)?,
            VcsKind::Cvs => parse_cvs(file, &text, &mut builder, &mut originals)?,
        }
        let globs = builder.build().map_err(|error| {
            FodeltaError::Config(format!("cannot parse {}: {error}", file.display()))
        })?;
        Ok(Self {
            globs,
            originals,
            regexes,
        })
    }

    pub(crate) fn matches(&self, relative: &[u8], is_dir: bool) -> Option<Hit> {
        match self
            .globs
            .matched_path_or_any_parents(path::bytes_to_path(relative), is_dir)
        {
            Match::Ignore(glob) => {
                return Some(Hit::Ignore {
                    pattern: self.original(glob.original()),
                });
            }
            Match::Whitelist(glob) => {
                return Some(Hit::Whitelist {
                    pattern: self.original(glob.original()),
                });
            }
            Match::None => {}
        }
        let text = String::from_utf8_lossy(relative);
        let mut matched = self.regexes.iter().find(|rule| rule.regex.is_match(&text));
        if matched.is_none() && is_dir {
            let with_slash = format!("{text}/");
            matched = self
                .regexes
                .iter()
                .find(|rule| rule.regex.is_match(&with_slash));
        }
        matched.map(|rule| Hit::Ignore {
            pattern: rule.pattern.clone(),
        })
    }

    fn original(&self, pattern: &str) -> String {
        self.originals
            .get(pattern)
            .cloned()
            .unwrap_or_else(|| pattern.to_string())
    }
}

fn parse_mercurial(
    file: &Path,
    text: &str,
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
    regexes: &mut Vec<RegexRule>,
) -> Result<()> {
    let mut syntax = HgSyntax::Regexp;
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("syntax:") {
            syntax = match rest.trim() {
                "glob" => HgSyntax::Glob,
                "rootglob" => HgSyntax::RootGlob,
                "regexp" => HgSyntax::Regexp,
                _ => syntax,
            };
            continue;
        }
        if line.starts_with("include:") || line.starts_with("subinclude:") {
            continue;
        }
        let (line_syntax, pattern) = if let Some(rest) = line.strip_prefix("re:") {
            (HgSyntax::Regexp, rest)
        } else if let Some(rest) = line.strip_prefix("rootglob:") {
            (HgSyntax::RootGlob, rest)
        } else if let Some(rest) = line.strip_prefix("glob:") {
            (HgSyntax::Glob, rest)
        } else {
            (syntax, line)
        };
        match line_syntax {
            HgSyntax::Regexp => add_regex(regexes, file, line_no, pattern)?,
            HgSyntax::Glob | HgSyntax::RootGlob => {
                let transformed = hg_glob(pattern, line_syntax == HgSyntax::RootGlob);
                add_glob(builder, originals, file, line_no, pattern, &transformed)?;
            }
        }
    }
    Ok(())
}

fn hg_glob(pattern: &str, rooted: bool) -> String {
    if rooted {
        if pattern.starts_with('/') {
            pattern.to_string()
        } else {
            format!("/{pattern}")
        }
    } else {
        let without_trailing = pattern.strip_suffix('/').unwrap_or(pattern);
        if without_trailing.contains('/')
            && !pattern.starts_with("**/")
            && !pattern.starts_with('/')
        {
            format!("**/{pattern}")
        } else {
            pattern.to_string()
        }
    }
}

fn parse_bazaar(
    file: &Path,
    text: &str,
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
    regexes: &mut Vec<RegexRule>,
) -> Result<()> {
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (negate, rest) = match line.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        if let Some(regex) = rest.strip_prefix("RE:") {
            if negate {
                // Regex exceptions are rare; keep them out of the ordered
                // glob matcher rather than silently turning them into ignores.
                continue;
            }
            add_regex(regexes, file, line_no, regex)?;
        } else {
            let transformed = if negate {
                format!("!{rest}")
            } else {
                rest.to_string()
            };
            add_glob(builder, originals, file, line_no, line, &transformed)?;
        }
    }
    Ok(())
}

fn parse_darcs(file: &Path, text: &str, regexes: &mut Vec<RegexRule>) -> Result<()> {
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        add_regex(regexes, file, line_no, line)?;
    }
    Ok(())
}

fn parse_perforce(
    file: &Path,
    text: &str,
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
) -> Result<()> {
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let transformed = line.replace("...", "**");
        add_glob(builder, originals, file, line_no, line, &transformed)?;
    }
    Ok(())
}

fn parse_tfvc(
    file: &Path,
    text: &str,
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
) -> Result<()> {
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let transformed = line.replace('\\', "/");
        add_glob(builder, originals, file, line_no, line, &transformed)?;
    }
    Ok(())
}

fn parse_cvs(
    file: &Path,
    text: &str,
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
) -> Result<()> {
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        for token in line.split_whitespace() {
            if token.starts_with('#') {
                break;
            }
            add_glob(builder, originals, file, line_no, token, token)?;
        }
    }
    Ok(())
}

fn add_glob(
    builder: &mut GitignoreBuilder,
    originals: &mut BTreeMap<String, String>,
    file: &Path,
    line_no: usize,
    original: &str,
    transformed: &str,
) -> Result<()> {
    builder
        .add_line(Some(file.to_path_buf()), transformed)
        .map_err(|error| {
            FodeltaError::Config(format!(
                "cannot parse {}:{line_no}: {error}",
                file.display()
            ))
        })?;
    originals.insert(transformed.to_string(), original.to_string());
    Ok(())
}

fn add_regex(
    regexes: &mut Vec<RegexRule>,
    file: &Path,
    line_no: usize,
    pattern: &str,
) -> Result<()> {
    let regex = Regex::new(pattern).map_err(|error| {
        FodeltaError::Config(format!(
            "cannot parse {}:{line_no}: {error}",
            file.display()
        ))
    })?;
    regexes.push(RegexRule {
        regex,
        pattern: pattern.to_string(),
    });
    Ok(())
}

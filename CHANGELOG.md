# Changelog

## [Unreleased]

### Added

- A tag-driven release workflow now builds static Linux binaries, signed and notarized macOS
  `.pkg` installers, and Windows zip archives, with checksums and automatic GitHub Release
  publication.
- `core.symlinks` follows Git: `true` restores real links, `false` restores a plain file that holds
  the link target. Status, diff and commit treat that file as the `120000` link itself, so a
  checkpoint cycle never degrades a link into a regular file. `init` probes for support and records
  the result; existing repositories default to `true`.

## [0.3.0] - 2026-12-11

### Added

- `fodelta diff --max-files <N>` keeps only the first N changed files for patches, `--stat` and
  name output, so a caller can bound a large repository before rendering.
- `fodelta diff --max-bytes <N>` bounds standard output: patches stop at the last complete line
  (or a UTF-8 boundary for a single very long line), while name and stat records are kept whole.
- A truncated run prints one `fodelta: output truncated...` line on stderr. Exit codes are
  unchanged, and nothing extra is printed when no limit is hit.

## [0.2.0] - 2026-12-11

### Added

- `fodelta init` keeps `.fodelta/` out of Git: by default it appends the pattern to the work
  tree's local exclude (`.git/info/exclude`), following a `.git` file and `commondir` for linked
  worktrees and submodules. It never touches a tracked file, and appending is idempotent.
- `fodelta init --gitignore` writes `<root>/.gitignore` instead, and `--no-git-exclude` disables
  the change for callers that filter `.fodelta/` themselves. The two options are exclusive.
- `fodelta diff -z/--null` with `--name-only` or `--name-status` separates records with NUL and
  writes paths as raw bytes, so newlines and non-UTF-8 file names survive for scripts.

### Changed

- Binary detection now matches Git: a NUL byte in the first 8000 bytes. Text that is not valid
  UTF-8 but contains no NUL is diffed line by line with U+FFFD for invalid sequences instead of
  being reported as `Binary files ... differ`.

### Fixed

- Writing to a closed pipe no longer panics. `fodelta log | head` and similar pipelines now end
  quietly with the usual SIGPIPE status, without a panic message on stderr.

## [0.1.0] - 2026-11-01

- First release: local single-branch snapshots, selective commits, Git-style diffs, append-only
  rollback, safety snapshots, `fsck`/`gc`, ignore diagnostics, and atomic repository updates.

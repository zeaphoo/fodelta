# Spec coverage

**English** · [简体中文](spec-coverage.zh-CN.md)

The project currently has 223 tests (`cargo test --all-targets`). Distribution:

| Capability | Requirements | Scenarios | Main tests |
|---|---|---|---|
| `repository` | 6 | 14 | `tests/init.rs`, `src/repo/*` unit tests |
| `working-tree` | 7 | 15 | `tests/status.rs`, `src/worktree/scan.rs`, `src/worktree/stat_cache.rs` |
| `history` | 7 | 28 | `tests/commit.rs`, `tests/log_show.rs`, `src/history/commit.rs` |
| `diff` | 10 | 31 | `tests/diff.rs`, `src/diff/text.rs`, `src/diff/render.rs` |
| `rollback` | 6 | 17 | `tests/restore_rollback.rs`, `tests/crash.rs`, `src/safety.rs` |
| `ignore` | 5 | 14 | `tests/status.rs`, `src/ignore.rs`, `src/worktree/scan.rs` |
| `maintenance` | 6 | 13 | `tests/maintenance.rs`, `tests/crash.rs`, `src/maintenance/*` |

Most scenarios are automated. The following depend on an external platform or large resources and
are accepted manually.

## Manual acceptance

1. **Identity from environment variables**
   ```bash
   FODELTA_AUTHOR_NAME=Grace FODELTA_AUTHOR_EMAIL=grace@example.com fodelta commit -m x
   fodelta log --oneline
   ```
   The author should be Grace.

2. **Short-hash ambiguity** — constructing two commits with the same prefix is very unlikely in a
   real repository. Unit tests cover the ambiguity branch of `ObjectId::resolve_prefix`; the CLI
   surfaces `AmbiguousRevision`.

3. **600 MiB file** — needs an external large file. `tests/commit.rs` uses a 1.5 MiB file for the
   same branch (reject over the limit, accept with `--allow-large-files`) so CI does not create a
   huge file.

4. **Windows semantics** — symlink creation and executable-bit cases are skipped on Windows; CI
   covers the remaining commands.

5. **Cross-process lock contention** — unit tests cover locking and releasing in one process.
   Cross-process behavior is provided by `std::fs::File::try_lock`; CI does not inject two
   processes.

6. **Extremely deep object graphs** — `flatten_tree` and `fsck` reject trees deeper than 256.
   Building such a malicious repository is manual security acceptance, kept out of the normal test
   suite.

## Additional verification

- Color: `tests/color.rs` covers `--color always/never/auto` and diff coloring.
- Parallelism: `tests/commit.rs` covers `--jobs`, rejection of `--jobs 0`, and the chmod-000 case
  that proves unchanged files are not read.
- Line-level `log --stat`: `tests/log_show.rs` asserts `+N/-M` and the summary line.
- Safety retention: `tests/maintenance.rs` verifies GC removes expired records.
- FIFO warning: `tests/status.rs` creates a FIFO on Unix and asserts the stderr warning.
- Ignored overwrite: `tests/restore_rollback.rs` verifies ignored untracked files enter the safety
  snapshot before rollback/restore overwrites them and can be recovered.
- File/directory type changes: `tests/commit.rs` covers file→dir and dir→file; rollback refuses a
  directory conflict.
- Commits after rollback: `tests/restore_rollback.rs` verifies the linear history, `HEAD~N`
  positions and `diff c1 HEAD`.
- Git-style diff: `tests/diff.rs` covers `/dev/null`, `index`, no-newline, one-line hunks, exact and
  similarity renames, thresholds and `--no-renames`, `--diff-filter`, whitespace ignoring and
  histogram; `tests/log_show.rs` covers patches and stats for modified renames.

Together, the manual checks and automated tests cover 48 requirements and 148 scenarios.

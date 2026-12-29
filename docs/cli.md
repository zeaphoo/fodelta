# fodelta CLI

**English** · [简体中文](cli.zh-CN.md)

## Global options

```text
fodelta [-C <DIR>] [--color auto|always|never] [--jobs N] [-q] [--filter-ignored] <command>
```

- `-C <DIR>` — start repository discovery from this directory.
- `--color auto|always|never` — color policy. `auto` colors only a terminal and respects
  `NO_COLOR`; an explicit `always` wins.
- `--jobs N` — worker threads for hashing/compression during commit; defaults to the CPU count.
- `-q` — reduce progress output.
- `--filter-ignored` — strict snapshot view for automated checkpoint tools. Ignore rules apply to
  tracked paths too, and common build/cache output (`target/`, `node_modules/`, `dist/`, `build/`,
  `__pycache__/`, `.cache/` and similar) is skipped unless an ignore rule explicitly re-includes it
  with `!pattern` or Git tracks it. It affects `status`, `commit`, `diff`, `log --stat` and
  `show <rev>` commit diffs; `restore` and `rollback` reject it. Filtered commits report the
  skipped paths on stderr, and `status --filter-ignored --ignored` lists them with reasons. The
  worktree is never modified.

## init

```bash
fodelta init                  # initialize the current directory
fodelta init notes/           # initialize notes/
fodelta init --gitignore      # write .fodelta/ to the project .gitignore
fodelta init --no-git-exclude # leave all Git ignore files untouched
```

Creates `.fodelta/` (`HEAD`, `config.toml`, `objects/`, `refs/heads/`, `logs/`) and no first
commit. Initializing inside an existing repository is refused.

When the target is inside a Git work tree (a `.git` directory, or a `.git` file for a linked
worktree or submodule), `.fodelta/` is appended to the repository's local exclude file
`.git/info/exclude` by default. `git status` stays clean and no tracked file is modified. A `.git`
symlink and the shared directory named by `commondir` are resolved too.

- `--gitignore` — write `<root>/.gitignore` instead. Useful when the exclusion should travel with
  the checkout; if `.gitignore` is tracked, that change appears in Git and fodelta diffs.
- `--no-git-exclude` — do not touch Git configuration; the caller must filter `.fodelta/` itself.
- The two options are mutually exclusive. A write failure only warns and never fails the new
  repository. Re-initializing does not append the pattern twice.

## status

```bash
fodelta status
fodelta status --ignored
```

Prints additions, modifications and deletions relative to `HEAD`. `--ignored` also lists ignored
untracked files. A clean worktree prints `working tree clean`.

## commit

```bash
fodelta commit -m "checkpoint"                  # all non-ignored changes, including new files
fodelta commit -m "only docs" -- docs/ README.md
fodelta commit -m "empty" --allow-empty
```

- Without paths: a full snapshot; every untracked, non-ignored new file is included. With
  `--filter-ignored`, paths hidden by the strict filter are omitted from the new tree even when
  they were tracked in `HEAD`, so the next real commit drops them from the snapshot without
  touching the worktree. Files above `core.max_file_size_mb` are skipped and reported on stderr
  instead of failing the whole snapshot; a skipped modification to a tracked file keeps its
  previous snapshot entry.
- With paths: commit only those files or directory prefixes. Other changes stay in the worktree and
  no persistent exclusion state is recorded. Naming an exact file (`commit -- big.bin`) always
  commits it regardless of size; a directory prefix follows the automatic size-skip rule.
- An ignored untracked file is refused even when named explicitly; add a `!path` rule to
  `.gitignore` to track it.
- The message must not be empty.
- `--allow-large-files` or `core.allow_large_files = true` includes files over the limit in
  automatic commits too. Unchanged tracked large files reuse their stored blob without needing the
  flag again. `core.max_object_size_mb` is a separate safety ceiling for reading and writing any
  single object.

A selective commit reports how many files it touched and how many changes remain.

## log

```bash
fodelta log
fodelta log --oneline
fodelta log -n 10 --stat      # per-file +N/-M line stats
fodelta log --reverse
fodelta log -- src/
```

Single linear history, newest first. `-- <path>` shows only commits touching that path. `log` on an
empty repository reports that the branch has no commits.

## show

```bash
fodelta show HEAD
fodelta show HEAD~2
fodelta show HEAD:src/main.rs
```

`show <rev>` prints commit metadata and the change list against its parent; `show <rev>:<path>`
writes that blob verbatim to stdout. With `--filter-ignored`, the change list hides filtered paths;
reading a pinned blob still returns its verbatim bytes.

## diff

```bash
fodelta diff                       # HEAD ↔ worktree (whole repository)
fodelta diff HEAD~2                # HEAD~2 ↔ worktree
fodelta diff HEAD~3 HEAD           # revision ↔ revision
fodelta diff --stat
fodelta diff --name-status
fodelta diff --name-only
fodelta diff --name-status -z      # NUL-separated, raw-byte paths
fodelta diff --max-files 50        # at most 50 changed files
fodelta diff --max-bytes 2097152   # at most about 2 MiB of stdout
fodelta diff -U0 -- src/
fodelta diff --exit-code
```

- The default compares the whole repository's `HEAD` with the worktree.
- One revision: revision ↔ worktree. Two revisions: revision ↔ revision.
- `--stat`, `--name-status` and `--name-only` are mutually exclusive.
- Text is a unified diff; binary files print `Binary files ... differ`. Binary detection matches
  Git: a NUL byte in the first 8000 bytes. Text that is not valid UTF-8 is still compared as text,
  with invalid bytes rendered as U+FFFD instead of the whole file becoming `Binary files`. Diff
  probes the object header/size and a bounded prefix before deciding, so large binary files are
  never loaded in full just to print the binary notice; rename similarity detection also skips
  binary or oversized content.
- `-z`/`--null` only works with `--name-only` or `--name-status`: records are NUL-separated and
  paths are written as raw bytes, with no quoting or escaping, so newlines, tabs and non-UTF-8 names
  survive for scripts. `--name-status -z` emits `status\0path\0`; a rename is
  `R<score>\0old\0new\0`.
- `--max-files <N>` keeps the first N changed files for patches, `--stat`, `--name-status` and
  `--name-only`. Truncation happens after rename detection and path filtering, before line diffs.
- `--max-bytes <N>` keeps stdout around N bytes. Patches stop at the last newline within the limit,
  or at a UTF-8 boundary when a single line is longer. Name and `--stat` output keep whole records
  only, never half a path or half a stat line.
- Any limit that truncates prints one `fodelta: output truncated...` line on stderr; `-q` does not
  suppress it. Exit codes do not change, and `--exit-code` still returns 1 when differences exist.
  Nothing extra is printed when no limit is hit.
- N must be greater than 0; `--max-files 0` and `--max-bytes 0` are usage errors. `--max-files` is
  the main way to bound memory and time on a large repository; `--max-bytes` only bounds the bytes
  written.
- `--exit-code` returns 1 for differences, 0 for none, and 2 for errors.
- Path filtering uses `-- <path>` and matches path-component prefixes; globs are not supported.

Git-style output and options:

- File headers include `diff --git a/... b/...` and `index <old>..<new> <mode>`.
- Added and deleted files use `--- /dev/null` / `+++ /dev/null`.
- A final line without a newline prints `\ No newline at end of file`.
- A one-line hunk omits `,1`, for example `@@ -1 +1 @@`.
- Delete+add pairs get rename detection (default similarity 50):
  - identical content: `R100`, `similarity index 100%`, `rename from` / `rename to`;
  - modified content: for example `R90`, with `similarity index`, `index` and the content patch;
  - `--stat` prints `old => new | ...`.
- Rename controls: `-M/--find-renames`, `--rename-threshold <1-100>`, `--no-renames`.
- A type change (file ↔ symlink) is split into deleted + new blocks; `--name-status` still prints
  `T`.
- `-w/--ignore-all-space`, `-b/--ignore-space-change` and `--ignore-space-at-eol` are supported.
  A whitespace-only change leaves patch/stat empty and `--exit-code` returns 0, while
  `--name-status` still lists the file, as Git does.
- `--diff-algorithm myers|patience|histogram`; also configurable as `diff.algorithm`.
- `--diff-filter=ADMRT` limits statuses. A/D/M/R/T are supported; C/U/X/B are not.
- `--filter-ignored` hides changes whose new path is filtered, including changes read from older
  revisions, so artifact noise does not reappear when browsing history.

## restore

```bash
fodelta restore -- a.txt              # restore a.txt from HEAD
fodelta restore HEAD~2 -- src/        # restore a directory from a revision
fodelta restore HEAD~1 --delete       # restore the tree and remove files absent from the target
fodelta restore --no-safety -- a.txt
```

- `restore <rev>` defaults to `HEAD`.
- Only the worktree changes; history does not.
- Put paths after `--` so they are not confused with `<rev>`.
- Overwriting uncommitted content creates a safety snapshot automatically; `--no-safety` disables
  it with a warning.
- Paths must stay inside the repository; absolute paths and `..` are rejected.

## rollback

```bash
fodelta rollback HEAD~2
fodelta rollback HEAD~2 -m "back to last week"
fodelta rollback HEAD                # no-op when clean; otherwise synchronize the worktree
```

Appends a new commit whose tree equals the target revision; history is not lost. The worktree is
synchronized to the exact target tree (ignored untracked files are kept). Uncommitted changes are
saved in a safety snapshot first.

## Uncommitted changes and destructive operations

`rollback` and `restore` overwrite the worktree under these rules:

- Uncommitted changes (including untracked new files) are saved in a safety snapshot before the
  operation.
- `rollback` synchronizes the worktree to the exact target tree: extra non-ignored files are
  removed, ignored untracked files are kept.
- If the target has a path that is currently an ignored untracked file, that file is included in the
  safety snapshot so it can still be recovered after being overwritten.
- If the target is a file and the worktree has a directory at that path, the operation is refused
  (`cannot replace directory with file`); the directory is not deleted.
- `--no-safety` skips the snapshot and warns; overwritten changes may then be unrecoverable.
- Recover with `fodelta safety` to find the short id, then `fodelta restore <safety-id> --delete`.
- Safety snapshots are kept for `core.safety_retention_days` (30 days); `gc` prunes expired records.

### Committing after rollback

Rollback does not create a branch or delete history. It appends a commit whose tree equals the
target:

```text
c1 <- c2 <- c3 <- R(rollback c1) <- C(new commit)
```

- `R`'s parent is the tip before the rollback (`c3` in the example), so `HEAD~1 = R`,
  `HEAD~2 = c3`, `HEAD~3 = c2`, `HEAD~4 = c1`.
- A later commit `C` has the tree of `c1` plus the new changes.
- To compare “what changed after returning to c1”, use `fodelta diff <c1> HEAD`, not `HEAD~2`.
- `c2` and `c3` remain ancestors of `R`, are visible in `log`, and are not collected by `gc`.

## safety

```bash
fodelta safety
```

Lists safety snapshots newest first: short hash, time and reason. They are not under `refs/` and do
not appear in `log`, but `fodelta show <id>` can inspect one and
`fodelta restore <id> --delete` restores the whole tree.

## ignore

```bash
fodelta ignore list
fodelta ignore check target/debug/app
```

Ignore rules come from the project's VCS ignore files (Git, Mercurial, Bazaar, Darcs, Perforce, TFVC, CVS). See [ignore.md](ignore.md).

## config

```bash
fodelta config                     # print the full configuration
fodelta config user.name           # read a key
fodelta config user.name "Ada"     # set and save a key
```

Common keys: `user.name`, `user.email`, `core.compression`, `core.max_file_size_mb`,
`core.max_object_size_mb`, `core.fsync`, `core.symlinks`, `diff.context`, `diff.algorithm`.

### Symlinks and core.symlinks

`core.symlinks` matches Git's option and controls how symlinks are checked out and compared:

- `true` (default): `restore` creates a real symlink. Windows needs Developer Mode or
  `SeCreateSymbolicLinkPrivilege`; a failed creation reports an error suggesting `false`. A plain
  file at the same path is a type change (`T`).
- `false`: `restore` writes a plain file whose content is the link target (no trailing newline).
  `status`, `diff` and `commit` treat that file as the `120000` link itself: identical content is
  unchanged, different content is a content modification (`M`) rather than `T`, and a later commit
  keeps `120000`. New paths still use the worktree's actual type.

`init` probes whether the directory can create a symlink and records the result. Existing
repositories without the key default to `true`. On an old repository on a filesystem without links:

```bash
fodelta config core.symlinks false
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success; no differences |
| 1 | `diff --exit-code` found differences |
| 2 | Runtime, path, repository-corruption or usage error |

Errors go to stderr; normal results go to stdout.

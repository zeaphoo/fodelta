# Architecture

**English** · [简体中文](architecture.zh-CN.md)

## Overview

```text
worktree ──scan/ignore──▶ in-memory path→(mode, oid) ──build_trees──▶ tree/commit objects
   │                                                        │
   └── stat-cache (cache only)                               └── refs/heads/main
```

## Object model

- **blob** — file bytes; a symlink stores its target text as the blob content.
- **tree** — one directory level, entries sorted by name bytes; each entry has mode, kind, oid
  and name.
- **commit** — tree + exactly one parent + author + format header + UTF-8 message.

Objects are encoded as `<type> <len>\n<payload>`, hashed with BLAKE3, then zstd-compressed and
stored at `.fodelta/objects/<oid[0..2]>/<oid[2..]>`. Hashing and file-object writes verify the
opened file and path metadata before and after the streaming read, retry transient changes a few
 times, and fail with `file changed while reading` when the file never stabilizes.

## Disk layout

```text
.fodelta/
├── HEAD                 # ref: refs/heads/main
├── config.toml          # format_version = 1
├── objects/             # loose objects
├── refs/heads/main      # commit oid
├── stat-cache           # path → (oid, stat), pure cache
├── logs/safety          # safety snapshot records
└── lock                 # process lock
```

## Commits

There is no persistent index. `commit` takes the working tree as its input:

- Without paths: scan every non-ignored file, including untracked new files. Files over
  `core.max_file_size_mb` are skipped and reported instead of aborting the commit; skipped tracked
  modifications keep the parent tree entry.
- With paths: start from the parent tree and replace only the selected paths; everything else keeps
  the parent's content. An exact file path bypasses the size limit, while a directory prefix still
  skips oversized files.
- Ignore rules come from `.gitignore` files, plus Git's local exclude, global ignore, and parent
  `.gitignore` files when the repository lives inside a Git work tree. Common file-based VCS
  ignore files at the repository root (Mercurial, Bazaar, Darcs, Perforce, TFVC, CVS) are also
  read, and their metadata directories are always skipped. Tracked files win over later ignore
  rules by default; `--filter-ignored` opts into a strict snapshot view where they stay hidden and
  common build/cache output is skipped unless re-included or Git-tracked. `init` appends `.fodelta/`
  to Git's local exclude (or `.gitignore`) so Git stays clean, and fodelta reads the same local
  exclude.
- A tree identical to the parent is rejected unless `--allow-empty` is given.

## Status and diff

`status` compares the HEAD tree with the worktree: added, modified, deleted. The stat cache only
skips hashing unchanged files; `status` itself does not write the cache.

`diff` has three views:

- `diff` — HEAD ↔ worktree
- `diff <rev>` — revision ↔ worktree
- `diff <rev1> <rev2>` — revision ↔ revision

Tree comparison merges by path. Deletions and additions first get exact rename detection (R100),
then line-similarity detection (default threshold 50). Text is rendered with `similar`
(Myers/Patience/Histogram) as a Git-style unified diff: `diff --git`, `index`, `/dev/null`,
`\ No newline at end of file`, and a one-line hunk omits `,1`. Binary detection follows Git: a NUL
byte in the first 8000 bytes. Text that is not valid UTF-8 is still compared as lossy text. A
bounded probe of the object header/size and leading bytes runs before content is loaded, so binary
or oversized files are classified without reading the whole blob; `show <rev>:<path>` and restore
stream content instead of buffering it.
`-w`/`-b`/`--ignore-space-at-eol` normalize the comparison keys.

## Symlinks

A symlink is an ordinary blob whose content is the target text, with mode `120000` in the tree.
Checking it out and comparing it is controlled by `core.symlinks`, matching Git:

- `true` — restore a real link; on Windows, a failed creation returns an error with a hint.
- `false` — restore a plain file containing the target text. Scan, status, diff and commit
  reinterpret that file as a `120000` link (content comparison, not type comparison), so it never
  degrades into a regular file across checkpoints.

`init` probes the capability by actually creating a link and records the result. Existing
repositories without the key default to `true`.

## Restore and rollback

- `restore` — write a revision back into the worktree; history is unchanged.
- `rollback` — append a new commit whose tree equals the target revision, then synchronize the
  worktree. History only grows.
- There is no `reset`, detached HEAD, branch or merge commit.
- Before overwriting uncommitted content, a safety commit is written to `logs/safety`; GC treats
  safety snapshots inside their retention window as roots.

## Invariants

- Commits are immutable; `refs/heads/main` only moves to a new commit whose parent is the current
  HEAD.
- Every non-root commit has exactly one parent.
- Tree entries are strictly sorted by name bytes; names cannot be empty, `.`, `..`, contain `/` or
  NUL.
- Paths are `/`-separated byte strings relative to the repository root; restore rejects absolute
  paths, `..`, and symlink traversal.

## Reliability

- Mutating commands hold an exclusive `.fodelta/lock`; a crashed process releases it automatically.
- Objects are written before refs; a ref update uses a temporary file, fsync and rename.
- `core.fsync = refs|all|none` controls durability.
- `fsck` verifies refs, parent chains, trees and blob hashes; `gc` collects unreachable objects
  based on HEAD ancestors and safety snapshots inside the retention window.

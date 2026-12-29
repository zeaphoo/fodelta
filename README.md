# fodelta

**English** · [简体中文](README.zh-CN.md)

Fast, local file-change tracking for a directory — a Git-shaped tool simple enough to checkpoint
between every step an agent takes.

## Why fodelta

Coding agents and editors change files between steps. Git is built for collaboration: an index,
branches, remotes and merges get in the way when you only want to answer “what changed since this
session started, and how do I put it back?”.

fodelta keeps a linear local history you can start and discard at any time: `init`, checkpoint,
diff, restore. It does not replace Git. It gives a session its own checkpoint timeline and a
Git-compatible diff view, so the same UI can review both.

- **Checkpoint fast** — commit the whole directory, or only the paths you just touched.
- **See what changed** — worktree↔HEAD, worktree↔rev, rev↔rev; Git-style patches, rename
  detection, whitespace filters, NUL-separated raw paths (`-z`) and bounded output.
- **Nothing gets lost** — automatic safety snapshots before overwriting, append-only rollback,
  `fsck` and `gc`.
- **Git-inspired, minus the ceremony** — reuses `.gitignore`, Git's local/global excludes, and
  common VCS ignore files (Mercurial, Bazaar, Darcs, Perforce, TFVC, CVS), drops the index,
  branches and merges. `init` also keeps `.fodelta/` out of a Git checkout.
- **Symlinks the way Git does them** — `core.symlinks` chooses real links or plain target files,
  and checkpoints never silently degrade one into the other.
- **One Rust binary** — content addressing, compression and diffing with no external commands.

## Core architecture

- **Content-addressed store** — BLAKE3 object ids, zstd-compressed blobs, tree and commit objects;
  identical content is stored once.
- **One branch, append-only** — `HEAD` points at `refs/heads/main`; every commit has exactly one
  parent; `rollback` appends a new commit instead of rewriting history.
- **No index** — `commit` scans the working tree. `commit -- <path>` is a one-shot selection, not a
  persistent staging area.
- **Worktree scan** — Git ignore semantics, including `.git/info/exclude` and global excludes
  inside a Git work tree, plus file-based ignore files from other common VCSs; tracked files win
  over later ignore rules (or use `--filter-ignored` for an automated snapshot view where ignored
  paths always stay out), symlinks and executable bits, and a stat cache with a racy-timestamp
  guard.
- **Diff engine** — tree comparison with rename detection, Git-style unified patches,
  Myers/Patience/Histogram algorithms, whitespace filters and a Git-compatible binary heuristic.
- **Safety and reliability** — atomic reference updates, a process lock, safety snapshots before
  destructive operations, and `fsck`/`gc` for integrity and reachability.

See [Architecture](docs/architecture.md) for the object model, disk layout and invariants.

## Install

### Prebuilt binaries

Every `v*` release publishes Linux (static musl), macOS (signed and notarized) and Windows
(x64/arm64) binaries plus `SHA256SUMS`.

Linux:

```bash
tar -xzf fodelta-<version>-x86_64-unknown-linux-musl.tar.gz
install -m 755 fodelta-<version>-x86_64-unknown-linux-musl/fodelta ~/.local/bin/
```

macOS:

```bash
tar -xzf fodelta-<version>-aarch64-apple-darwin.tar.gz
sudo install -m 755 fodelta-<version>-aarch64-apple-darwin/fodelta /usr/local/bin/
```

The macOS binaries are signed and notarized. A bare binary cannot carry a stapled ticket, so the
first launch may need an online Gatekeeper check. If it is blocked, remove the quarantine flag:

```bash
xattr -d com.apple.quarantine ./fodelta
```

Windows: unzip `fodelta-<version>-x86_64-pc-windows-msvc.zip` on x64 or
`fodelta-<version>-aarch64-pc-windows-msvc.zip` on arm64, then put `fodelta.exe` on `PATH`. The
build is not Authenticode-signed, so SmartScreen may warn on first launch.

Verify downloads:

```bash
sha256sum -c SHA256SUMS        # Linux
shasum -a 256 -c SHA256SUMS    # macOS
```

### From source

```bash
cargo install --path .
fodelta --version
```

Requires Rust 1.89 or newer.

## Quick start

```bash
mkdir notes && cd notes
fodelta init

printf 'hello\n' > a.txt
fodelta status
fodelta commit -m "first"

printf 'hello world\n' > a.txt
printf 'b\n' > b.txt
fodelta status
fodelta commit -m "only a" -- a.txt      # commit just a.txt
fodelta status                            # b.txt is still uncommitted

fodelta log --oneline
fodelta diff
fodelta diff HEAD~1 HEAD
fodelta rollback HEAD~1                   # append a rollback commit
fodelta safety
```

## Commands

| Command | What it does |
|---|---|
| `init` | Create a repository |
| `status` | Working tree changes relative to HEAD |
| `commit` | Record the whole tree or selected paths |
| `log` | Linear history, newest first |
| `show` | Commit details, or a file at a revision |
| `diff` | Worktree↔HEAD, worktree↔rev, rev↔rev |
| `restore` | Write a revision back into the worktree |
| `rollback` | Append a commit whose tree equals a revision |
| `safety` | List safety snapshots |
| `ignore` | Inspect ignore rules |
| `gc` | Remove unreachable objects |
| `fsck` | Verify repository integrity |
| `config` | Read and write repository configuration |

## Documentation

- [CLI reference](docs/cli.md)
- [Architecture](docs/architecture.md)
- [Ignore rules](docs/ignore.md)
- [Development](docs/development.md)
- [Release and signing](docs/release.md)
- [Benchmarks](docs/benchmarks.md)
- [Spec coverage](docs/spec-coverage.md)
- [Changelog](CHANGELOG.md)

## License

Apache-2.0. See [LICENSE](LICENSE).

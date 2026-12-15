# Development

**English** · [简体中文](development.zh-CN.md)

## Requirements

- Rust 1.89 or newer.
- No Node.js, Git or other external tools are needed to build fodelta itself.
- Linux, macOS and Windows are supported by CI.

## Build and test

```bash
cargo build --release
cargo test --all-targets
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo bench --bench diff -- --quick
cargo bench --bench status -- --quick
```

`cargo test --all-targets` also builds the benchmark targets. The release profile uses thin LTO,
one codegen unit and stripped symbols.

## Project structure

```text
src/
├── cli.rs        argument parsing and command dispatch
├── repo/         discovery, init, config, refs, lock, Git exclude
├── odb/          object encoding, object store, trees, commits
├── worktree/     scan, status, stat cache, restore
├── history/      commit, log, show, revparse, rollback, tree map
├── diff/         tree diff, text diff, rendering
├── safety.rs     safety snapshots
├── maintenance/  gc, fsck, reachability
├── filter.rs     strict snapshot view for automated checkpoints
├── ignore.rs     .gitignore diagnostics
└── util/         atomic writes, paths, time, hex
tests/            integration tests (init, status, commit, diff, ...)
benches/          criterion benchmarks
scripts/          e2e, performance, musl and release helpers
docs/             user and contributor documentation
openspec/         proposals, designs, tasks and specifications
```

The library is split from the CLI so the repository, object store, scan and diff logic can be
tested without a terminal. `src/lib.rs` is the public entry point; `src/main.rs` only parses
arguments and maps errors to exit codes.

## Release

User-visible changes go into `CHANGELOG.md` and follow the rules in [AGENTS.md](../AGENTS.md):
English first, Chinese second, concise and user-facing. A release moves `Unreleased` to a version,
updates `Cargo.toml`/`Cargo.lock`, commits `chore(release): x.y.z`, and tags `vx.y.z`.

Pushing the tag triggers `.github/workflows/release.yml`. Signing, notarization and the required
secrets are documented in [release.md](release.md). The tag must point at a commit whose
`Cargo.toml` version matches it; the workflow refuses anything else and runs the test suite before
building.

## Documentation

- `README.md` is the English landing page; `README.zh-CN.md` is its Chinese mirror.
- Every user-facing document under `docs/` has an English `X.md` and a Chinese `X.zh-CN.md`, with
  links at the top. English is the default.
- Update both languages in the same change.
- Keep the README focused on the motivation, core architecture, install and usage; put project
  layout and contributor details here, in this document.

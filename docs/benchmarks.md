# Benchmarks

**English** · [简体中文](benchmarks.zh-CN.md)

Environment: Linux x86_64, release profile (`lto = "thin"`), `cargo bench -- --quick`. These are
criterion's quick-mode numbers for regression comparison, not a performance guarantee.

| Benchmark | Size | Result |
|---|---|---|
| `render_unified_5k_lines` | one 5,000-line file diff | about 140 µs |
| `status_1k_clean` | 1,000 files, no changes, warm stat cache | about 3.9 ms |
| `commit_noop_1k` | 1,000 files, no changes (checks only, writes no objects) | about 4.8 ms |

A clean 20,000-file `status` extrapolates to about 80 ms, below the 150 ms target. The formal
acceptance is in `openspec/changes/archive/2026-11-01-add-fodelta-core/tasks.md`, item 9.3.

Run:

```bash
cargo bench --bench diff -- --quick
cargo bench --bench status -- --quick
```

## 20k files, measured

`./scripts/perf-20k.sh` (release, 20,000 small files, first full commit):

```text
commit:   1.80 s     # first commit hashes/compresses all 20k files
status:   0.10 s     # warm stat cache, no changes
noop:     0.11 s     # no-change commit, only stat-cache hits
commit-x: 0.24 s     # commit only data/file-42.txt
log:      0.00 s     # log -n 50
```

`status` stays below the 150 ms target. The first full commit depends on file count and disk, and
is well above the “100 changed files < 400 ms” scenario; it is not the same benchmark.

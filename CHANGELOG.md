# Changelog

## [0.4.0] - 2026-12-15

### Added

- `--filter-ignored` provides a strict snapshot view for automated checkpoint tools: ignore rules
  also hide paths that were already tracked, and common build/cache output such as `target/` and
  `node_modules/` is skipped unless `.gitignore` re-includes it or Git tracks it. The worktree is
  never modified, and old commits read through the filtered view no longer show those artifacts as
  changes.

### 中文

**新增**

- 新增 `--filter-ignored`，为自动打点工具提供严格的快照视图：忽略规则对已跟踪路径同样生效，
  `target/`、`node_modules/` 等常见构建/缓存产物默认跳过，除非 `.gitignore` 显式取反或 Git 正在
  跟踪。该模式不会修改工作区，按过滤视图读取旧提交时也不会再把这类产物显示为变更。

## [0.3.2] - 2026-12-11

### Added

- Release archives now include both language READMEs and the full bilingual documentation set.

### Changed

- fodelta is now licensed under Apache-2.0 only.
- Documentation is available in English and Chinese, with English as the default. The README now
  focuses on the motivation, core architecture, installation and usage; development details moved
  to a dedicated guide.

### 中文

**新增**

- 发布归档现在包含中英文 README 和完整双语文档。

**变更**

- fodelta 改为仅使用 Apache-2.0 许可。
- 文档提供英文和中文版本，默认英文；README 聚焦出发点、核心架构、安装与使用，开发细节移到
  独立文档。

## [0.3.1] - 2026-12-11

### Added

- Symbolic links now follow Git's behaviour on systems that cannot create them: checkpoints keep
  the link instead of turning it into a regular file.
- Official prebuilt binaries are published on GitHub Releases for Linux, macOS, and Windows, with
  SHA-256 checksums. macOS builds are signed and notarized.

### 中文

**新增**

- 符号链接行为与 Git 对齐：无法创建链接的系统上，打点仍保持为链接，不会退化成普通文件。
- GitHub Releases 提供官方预编译二进制（Linux、macOS、Windows），并附带 SHA-256 校验和；
  macOS 版本已签名并公证。

## [0.3.0] - 2026-12-11

### Added

- `fodelta diff --max-files` and `--max-bytes` let scripts bound the output of a large repository;
  truncation is reported on stderr without changing exit codes.

### 中文

**新增**

- `fodelta diff --max-files` 与 `--max-bytes` 可以限制大仓库的输出规模；截断时只在 stderr
  提示，不改变退出码。

## [0.2.0] - 2026-12-11

### Added

- `fodelta init` keeps its data out of Git without touching tracked files, so a Git checkout stays
  clean; `--gitignore` and `--no-git-exclude` cover other policies.
- `fodelta diff -z` gives scripts NUL-separated, byte-exact paths, including names with newlines or
  non-UTF-8 bytes.

### Changed

- Binary detection matches Git, and non-UTF-8 text is shown as a normal diff instead of being
  hidden as binary.

### Fixed

- Piping output into a command that exits early no longer prints a panic.

### 中文

**新增**

- `fodelta init` 不再让自身数据污染 Git 工作区，也不会修改受跟踪文件；`--gitignore` 与
  `--no-git-exclude` 提供其他选择。
- `fodelta diff -z` 为脚本提供 NUL 分隔、逐字节精确的路径，包括含换行或非 UTF-8 字节的文件名。

**变更**

- 二进制判定与 Git 一致；非 UTF-8 文本会正常显示为文本 diff，而不是被当作二进制隐藏。

**修复**

- 管道下游提前退出时不再输出 panic。

## [0.1.0] - 2026-11-01

### Added

- First release: local single-branch snapshots, selective commits, Git-style diffs, append-only
  rollback, safety snapshots, `fsck`/`gc`, and ignore diagnostics.

### 中文

**新增**

- 首个版本：本地单分支快照、选择性提交、Git 风格 diff、只追加回退、安全快照、`fsck`/`gc`
  与忽略诊断。

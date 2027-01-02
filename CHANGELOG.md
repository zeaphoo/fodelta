# Changelog

## [Unreleased]

### Added

- Windows ARM64 is now built and tested in CI, and releases publish an
  `aarch64-pc-windows-msvc` zip alongside the Windows x64 build.
- `--filter-ignored` now skips operating-system metadata by default, including macOS `._*`
  resource-fork files and Finder folders, Windows `Thumbs.db` and `desktop.ini`, and KDE
  `.directory`, unless a negation rule re-includes them.

### 中文

**新增**

- CI 现在会构建并测试 Windows ARM64，发布时也会在 Windows x64 之外提供
  `aarch64-pc-windows-msvc` 压缩包。
- `--filter-ignored` 现在默认跳过操作系统元数据，包括 macOS 的 `._*` 资源分叉文件与访达
  元数据目录、Windows 的 `Thumbs.db` 和 `desktop.ini`，以及 KDE 的 `.directory`，除非有取反
  规则将其重新纳入。

## [0.6.0] - 2026-12-29

### Added

- Inside a Git work tree, ignore rules now also come from `.git/info/exclude`, the global Git ignore
  file, and parent `.gitignore` files, so files Git already excludes no longer pile up in fodelta
  snapshots. Paths tracked before such a rule existed can be removed from future snapshots with
  `--filter-ignored`.
- Common file-based VCS ignore files are honored by default: Mercurial `.hgignore`, Bazaar
  `.bzrignore`, Darcs `.boring`, Perforce `.p4ignore`, TFVC `.tfignore`, and CVS `.cvsignore`.
  VCS metadata directories (`.hg/`, `.svn/`, `.bzr/`, `_darcs/`, `CVS/`, `.jj/`, `.sl/`, `.pijul/`,
  `$tf/`) are always skipped. Ignores that require repository metadata or a database, such as SVN
  properties, global Mercurial config, or Fossil settings, remain unsupported.

### Fixed

- `init` output and filtered-path reasons now use slash-separated paths on Windows, matching the
  rest of the CLI output.

### 中文

**新增**

- 位于 Git 工作区内的仓库现在也会读取 `.git/info/exclude`、全局 Git 忽略文件以及上层
  `.gitignore`，Git 已排除的大量文件不再被 fodelta 扫描和追踪；之前已提交的忽略路径可用
  `--filter-ignored` 从新快照中移除。
- 默认支持常见的文件式 VCS 忽略文件：Mercurial `.hgignore`、Bazaar `.bzrignore`、Darcs
  `.boring`、Perforce `.p4ignore`、TFVC `.tfignore` 和 CVS `.cvsignore`；同时始终跳过
  `.hg/`、`.svn/`、`.bzr/`、`_darcs/`、`CVS/`、`.jj/`、`.sl/`、`.pijul/`、`$tf/` 等元数据
  目录。需要解析仓库元数据或读取数据库的忽略方式（如 SVN 属性、全局 Mercurial 配置、Fossil
  设置）仍不支持。

**修复**

- Windows 下 `init` 输出与过滤路径原因现在统一使用斜杠分隔，与其余 CLI 输出一致。

## [0.5.0] - 2026-12-20

### Added

- Filtered commits now print a summary of skipped paths, and `status --filter-ignored --ignored`
  lists each hidden path with its reason, so aggressive default filters never hide files silently.
- `core.max_object_size_mb` sets an independent safety ceiling for reading and writing a single
  object, separate from the commit admission limit.

### Changed

- `--filter-ignored` now recognizes common build and cache output from more ecosystems, including
  Java/Kotlin/Gradle, C/C++/CMake (such as `cmake-build-*` directories), C#/.NET, and Go, in
  addition to `.pyc` files. Default suffix rules now honour `.gitignore` negations just like default
  directories do.
- Diffing, rename detection, `show <rev>:<path>` and restore now probe object size and prefixes and
  stream content with bounded buffers, so large binary files are classified without being loaded
  into memory. Unchanged tracked files above `core.max_file_size_mb` no longer need
  `--allow-large-files` again on later commits.
- Automatic commits now skip files above `core.max_file_size_mb` and report them on stderr instead
  of failing the whole snapshot; explicitly named file paths always commit regardless of size, and
  `--allow-large-files` / `core.allow_large_files = true` also includes oversized files in
  automatic commits.

### Fixed

- `core.allow_large_files = true` now actually permits large files during commit, combined with
  `--allow-large-files` instead of being ignored.
- File hashing and object writing now verify metadata before and after streaming and retry
  transient changes, so concurrent edits cannot create malformed objects or bypass the admission
  size limit; persistently changing files fail with a clear error.

### 中文

**新增**

- 使用过滤功能提交时会输出被跳过路径的摘要；`status --filter-ignored --ignored` 会逐项列出
  被隐藏路径及原因，默认过滤不再静默隐藏文件。
- 新增 `core.max_object_size_mb`，为单个对象的读写提供独立于提交准入限制的安全上限。

**变更**

- `--filter-ignored` 现在识别更多生态的常见构建与缓存产物，包括 Java/Kotlin/Gradle、
  C/C++/CMake（如 `cmake-build-*` 目录）、C#/.NET 和 Go，以及 `.pyc` 等文件后缀；默认后缀规则
  现在与默认目录一样遵守 `.gitignore` 的取反规则。
- diff、重命名检测、`show <rev>:<path>` 与恢复改为先探测对象大小和前缀、再按上限流式读取，
  大型二进制文件无需完整载入内存即可判定；已跟踪且未变化的大文件后续提交不再需要再次指定
  `--allow-large-files`。
- 自动提交现在会跳过超过 `core.max_file_size_mb` 的文件并在 stderr 报告，而不是让整次快照失败；
  显式指定具体文件路径时无论大小都会提交，`--allow-large-files` / `core.allow_large_files = true`
  也会在自动提交中包含超限文件。

**修复**

- `core.allow_large_files = true` 现在会与 `--allow-large-files` 一起生效，不再被忽略。
- 文件哈希与对象写入现在会在流式读取前后校验元数据并对瞬时变化重试，避免并发修改产生
  畸形对象或绕过提交大小限制；持续变化的文件会以明确错误失败。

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

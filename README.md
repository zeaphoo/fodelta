# fodelta

## What is fodelta

**Fast, local file-change tracking for a directory — a Git-shaped tool simple enough to checkpoint
with between every step an agent takes.**

`fodelta init` in any folder, `fodelta commit -m "before"`, do the work, `fodelta commit -m "after"`,
then `fodelta diff` / `fodelta log` to see exactly what changed. No remote, no index, no branches, no
`reset`: history only moves forward and a rollback appends a new commit. Small enough to run inside
an agent loop, simple enough that a human never has to think about staging.

- **Checkpoint fast** — commit the whole directory, or only the paths you just touched.
- **See what changed** — worktree↔HEAD, worktree↔rev, rev↔rev; Git-style diff headers, rename
  detection, histogram, whitespace filters, NUL-separated raw paths (`-z`), and bounded output
  (`--max-files` / `--max-bytes`) for scripts.
- **Nothing gets lost** — automatic safety snapshots before overwriting, append-only rollback,
  `fsck` and `gc`.
- **Git-inspired, minus the ceremony** — reuses `.gitignore`, drops the index, branches and merges.
  `init` also adds `.fodelta/` to the work tree's local Git exclude, so a Git checkout stays clean.
- **Symlinks the way Git does them** — `core.symlinks` chooses real links or plain target files; the
  status, diff and commit paths keep the tree entry at `120000` either way.
- **One Rust binary** — BLAKE3 content addressing, zstd compression, atomic refs.

## 简介

**本地目录的文件变更追踪工具：够快、够轻，适合智能体在每次操作之间打点记录。**

`fodelta init` 建仓，操作前 `fodelta commit -m "before"`，操作后再提交一次，用 `fodelta diff` /
`fodelta log` 看清到底改了什么。没有远端、没有暂存区、没有分支、没有 `reset`：历史只前进，
回退是追加一条新提交。小到可以塞进智能体的循环里，简单到人不需要想「暂存」这回事。

- **打点很快**：整目录提交，或只提交刚动过的那些路径。
- **看清变更**：工作区↔HEAD、工作区↔版本、版本↔版本；Git 风格 diff 头、重命名检测、
  histogram、空白过滤。
- **不会丢东西**：覆盖前自动安全快照，回退只追加，提供 `fsck` 与 `gc`。
- **参考 Git，去掉仪式感**：复用 `.gitignore`，不要 index、分支与合并；`core.symlinks`
  与 Git 对齐，`init` 会把 `.fodelta/` 写进本地 exclude。
- **单个 Rust 二进制**：BLAKE3 内容寻址、zstd 压缩、原子引用。

---

本地优先、单分支、无远端的目录版本管理工具。用 Rust 写成，提供类 Git 的对象模型、
选择性提交、历史比较、可恢复回退与安全快照；不需要远端，也不引入暂存区、分支、
`reset` 或合并提交。

## 特性

- **选择性提交**：`fodelta commit -m "..." -- docs/ README.md` 只提交指定路径，其余修改留在工作区。
- **全量快照**：不带路径的 `commit` 记录全部非忽略变更，包括未跟踪的新文件。
- **只看 `.gitignore`**：不读取 `.ignore` 或全局 gitignore；`init` 会把 `.fodelta/` 写进 Git 的
  本地 exclude，避免 `git status` 与 `git add -A` 把对象库带上。
- **历史只前进**：没有 `reset`；回退用 `rollback` 追加新提交，旧历史始终可追溯。
- **可恢复**：覆盖未提交内容前自动创建 safety 快照，`fodelta safety` 可列出并恢复。
- **可靠存储**：BLAKE3 内容寻址、zstd 压缩、tree 去重、原子引用更新、进程锁、`fsck`/`gc`。
- **三种 diff**：工作区 ↔ HEAD、工作区 ↔ 版本、版本 ↔ 版本；Git 风格文件头、重命名检测、
  histogram、空白忽略、no-newline 标记、供脚本消费的 NUL 分隔原始路径（`-z`），以及
  `--max-files` / `--max-bytes` 输出上限。

## 预编译二进制

`v*` 标签会触发 `.github/workflows/release.yml`，构建 Linux（musl 静态）、macOS 与 Windows
产物，并上传 `SHA256SUMS`。完整流程与签名所需 secrets 见 [docs/release.md](docs/release.md)。

Linux（x86_64 / arm64）：

```bash
tar -xzf fodelta-<version>-x86_64-unknown-linux-musl.tar.gz
install -m 755 fodelta-<version>-x86_64-unknown-linux-musl/fodelta ~/.local/bin/
```

macOS（已签名并公证；如首次运行被 Gatekeeper 拦截，执行 `xattr -d com.apple.quarantine ./fodelta`）：

```bash
tar -xzf fodelta-<version>-aarch64-apple-darwin.tar.gz
sudo install -m 755 fodelta-<version>-aarch64-apple-darwin/fodelta /usr/local/bin/
fodelta --version
```

Windows：解压 `fodelta-<version>-x86_64-pc-windows-msvc.zip`，把 `fodelta.exe` 放到 `PATH`。
未做 Authenticode 签名，首次运行可能有 SmartScreen 提示。

校验下载：

```bash
sha256sum -c SHA256SUMS        # Linux
shasum -a 256 -c SHA256SUMS    # macOS
```

## 安装

```bash
cargo install --path .
fodelta --version
```

需要 Rust 1.89+。

## 快速开始

```bash
mkdir notes && cd notes
fodelta init

printf 'hello\n' > a.txt
fodelta status
fodelta commit -m "first"

printf 'hello world\n' > a.txt
printf 'b\n' > b.txt
fodelta status
fodelta commit -m "only a" -- a.txt      # 只提交 a.txt
fodelta status                            # b.txt 仍未提交

fodelta log --oneline
fodelta diff
fodelta diff HEAD~1 HEAD
fodelta rollback HEAD~1                   # 追加回退提交
fodelta safety
```

## 命令

| 命令 | 作用 |
|------|------|
| `init` | 初始化仓库 |
| `status` | 工作区相对 HEAD 的状态 |
| `commit` | 全量或选择性提交 |
| `log` | 单链历史 |
| `show` | 提交详情 / 文件内容 |
| `diff` | 工作区、版本之间的差异 |
| `restore` | 把版本写回工作区 |
| `rollback` | 追加回退提交 |
| `safety` | 列出安全快照 |
| `ignore` | `.gitignore` 诊断 |
| `gc` | 可达性垃圾回收 |
| `fsck` | 完整性校验 |
| `config` | 仓库配置 |

完整参数见 [docs/cli.md](docs/cli.md)。

## 设计取舍

- **不做 index**：用户要的是“这次只提交这几个文件”，而不是维护独立的暂存树；路径参数
  一次性生效，不产生持久化排除状态。
- **不做 reset**：历史只前进，回退通过追加提交实现，避免不可达提交与 reflog 复杂度。
- **不做 merge**：单分支下没有分叉拓扑；需要组合旧版本时用 `restore` 手工处理，三方合并
  留作后续独立能力。
- **不引入 git 依赖**：对象格式、索引与引用都由本项目实现，保持小而可控。

## 项目结构

```text
src/
├── cli.rs        # 参数解析与命令分发
├── repo/         # 发现、初始化、配置、引用、锁
├── odb/          # blob/tree/commit 编解码与对象库
├── worktree/     # 扫描、stat-cache、status、restore
├── history/      # commit、log、show、revparse、rollback、tree map
├── diff/         # 树 diff、文本 diff、渲染
├── safety.rs     # 安全快照
├── maintenance/  # gc、fsck、可达性
├── ignore.rs     # .gitignore 诊断
└── util/         # 原子写、路径、十六进制、时间
```

设计与规格在 `openspec/`：
[proposal](openspec/changes/archive/2026-11-01-add-fodelta-core/proposal.md)、
[design](openspec/changes/archive/2026-11-01-add-fodelta-core/design.md)、
[tasks](openspec/changes/archive/2026-11-01-add-fodelta-core/tasks.md)、
[specs](openspec/specs)。

## 开发

```bash
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo bench --bench diff -- --quick
```

## License

MIT OR Apache-2.0 — see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).

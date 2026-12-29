# fodelta

[English](README.md) · **简体中文**

本地目录的文件变更追踪工具：够快、够轻，适合智能体在每一步操作之间打点记录。

## 为什么需要 fodelta

智能体和编辑器会在步骤之间不断改文件。Git 是为协作设计的：暂存区、分支、远端和合并，在
“这次会话改了什么、怎么退回去”这个问题面前反而成了负担。

fodelta 维护一条可以随时开始、随时丢弃的本地线性历史：`init`、打点、diff、恢复。它不是
Git 的替代品，而是给每个会话一条独立的检查点时间线，并提供与 Git 兼容的 diff 视图，让同一
套界面既能看 Git，也能看会话。

- **打点很快**：整目录提交，或只提交刚动过的那些路径。
- **看清变更**：工作区↔HEAD、工作区↔版本、版本↔版本；Git 风格补丁、重命名检测、空白过滤、
  NUL 分隔原始路径（`-z`）和输出上限。
- **不会丢东西**：覆盖前自动安全快照，回退只追加，提供 `fsck` 与 `gc`。
- **参考 Git，去掉仪式感**：复用 `.gitignore`、Git 的本地/全局忽略规则，以及 Mercurial、Bazaar、
  Darcs、Perforce、TFVC、CVS 等常见 VCS 的忽略文件；不要 index、分支与合并；`init` 还会避免
  `.fodelta/` 污染 Git 工作区。
- **符号链接与 Git 对齐**：`core.symlinks` 决定落盘为真实链接还是目标文本文件，打点不会悄悄
  把一种退化成另一种。
- **单个 Rust 二进制**：内容寻址、压缩与 diff 都不依赖外部命令。

## 核心架构

- **内容寻址对象库**：BLAKE3 对象 ID、zstd 压缩的 blob、tree 与 commit；相同内容只存一份。
- **单分支、只追加**：`HEAD` 指向 `refs/heads/main`；每个提交恰好一个父提交；`rollback`
  追加新提交，不改写历史。
- **没有暂存区**：`commit` 扫描工作区；`commit -- <path>` 是一次性的路径选择，不是持久化
  暂存状态。
- **工作区扫描**：Git 忽略语义，在 Git 工作区内也会读取 `.git/info/exclude` 与全局忽略，并支持
  其他常见 VCS 的文件式忽略规则；已提交文件优先于后续忽略规则（自动打点可用 `--filter-ignored`
  让被忽略路径始终不进入快照）、符号链接与可执行位、带 racy 时间保护的 stat-cache。
- **Diff 引擎**：树比较 + 重命名检测、Git 风格 unified patch、Myers/Patience/Histogram、
  空白过滤，以及与 Git 一致的二进制判定。
- **安全与可靠性**：原子引用更新、进程锁、破坏性操作前的 safety 快照、`fsck`/`gc`。

对象模型、磁盘布局与不变量见 [架构](docs/architecture.zh-CN.md)。

## 安装

### 预编译二进制

每个 `v*` 版本都会发布 Linux（静态 musl）、macOS（签名并公证）和 Windows（x64/arm64）二进制，
以及 `SHA256SUMS`。

Linux：

```bash
tar -xzf fodelta-<version>-x86_64-unknown-linux-musl.tar.gz
install -m 755 fodelta-<version>-x86_64-unknown-linux-musl/fodelta ~/.local/bin/
```

macOS：

```bash
tar -xzf fodelta-<version>-aarch64-apple-darwin.tar.gz
sudo install -m 755 fodelta-<version>-aarch64-apple-darwin/fodelta /usr/local/bin/
```

macOS 二进制已签名并公证。裸二进制无法携带 staple 票据，首次运行可能需要联网让 Gatekeeper
校验；如果被拦截，去掉 quarantine 标记：

```bash
xattr -d com.apple.quarantine ./fodelta
```

Windows：x64 解压 `fodelta-<version>-x86_64-pc-windows-msvc.zip`，arm64 解压
`fodelta-<version>-aarch64-pc-windows-msvc.zip`，把 `fodelta.exe` 放到 `PATH`。构建未做
Authenticode 签名，首次运行可能有 SmartScreen 提示。

校验下载：

```bash
sha256sum -c SHA256SUMS        # Linux
shasum -a 256 -c SHA256SUMS    # macOS
```

### 从源码安装

```bash
cargo install --path .
fodelta --version
```

需要 Rust 1.89 或更高版本。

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
|---|---|
| `init` | 初始化仓库 |
| `status` | 工作区相对 HEAD 的状态 |
| `commit` | 记录整棵树或选中路径 |
| `log` | 线性历史，新到旧 |
| `show` | 提交详情，或某个版本中的文件 |
| `diff` | 工作区↔HEAD、工作区↔版本、版本↔版本 |
| `restore` | 把版本写回工作区 |
| `rollback` | 追加一个树等于目标版本的提交 |
| `safety` | 列出安全快照 |
| `ignore` | 查看忽略规则 |
| `gc` | 回收不可达对象 |
| `fsck` | 校验仓库完整性 |
| `config` | 读写仓库配置 |

## 文档

- [CLI 参考](docs/cli.zh-CN.md)
- [架构](docs/architecture.zh-CN.md)
- [忽略规则](docs/ignore.zh-CN.md)
- [开发](docs/development.zh-CN.md)
- [发布与签名](docs/release.zh-CN.md)
- [基准测试](docs/benchmarks.zh-CN.md)
- [规格覆盖](docs/spec-coverage.zh-CN.md)
- [更新日志](CHANGELOG.md)

## License

Apache-2.0，见 [LICENSE](LICENSE)。

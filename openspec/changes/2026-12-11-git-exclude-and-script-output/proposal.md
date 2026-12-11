# Proposal

## Why

fodelta 的典型用法正在从“手动存档”扩展到“应用在每次会话/每一步之后自动打点”，调用方是程序而不是人。这个用法暴露了四个问题：

1. `fodelta init` 会在项目里创建 `.fodelta/`，如果项目同时是 Git 工作区，`git status` 立刻多出一个未跟踪目录；一次 `git add -A` 就会把整个对象库提交进仓库。这不是“随时开始、随时丢弃”的临时层应有的行为。
2. `diff --name-status` / `--name-only` 只有人类可读的行式输出：文件名含换行会断行，非 UTF-8 文件名在展示前就被替换，脚本无法无损还原路径。
3. 二进制判定把“不是合法 UTF-8”也当成二进制；Latin-1 等旧编码文本会整份退化成 `Binary files ... differ`，而 git 仍按文本比较。
4. 输出到已关闭的管道（`fodelta log | head`）会触发 Rust 的 broken pipe panic：打印 panic、退出码 101，污染调用方日志。

## What Changes

- `init` 默认把 `.fodelta/` 追加到 Git 工作区的本地 exclude（`.git/info/exclude`），支持 worktree / submodule 的 `.git` 文件与 `commondir`；新增 `--gitignore`（改写入 `<root>/.gitignore`）与 `--no-git-exclude`（完全不写）。追加幂等，失败只告警。
- `diff` 新增 `-z/--null`，只与 `--name-only` / `--name-status` 搭配：记录以 NUL 分隔，路径按原始字节输出，支持任意文件名。
- 二进制判定改为 git 的启发式：前 8000 字节含 NUL；非 UTF-8 文本按 lossy 文本 diff。
- 恢复平台默认 `SIGPIPE` 行为：管道提前关闭时安静退出（141），不再 panic。

## Capabilities

### Modified Capabilities

- `repository`: 仓库初始化增加 Git 排除语义与两个显式选项。
- `diff`: 名称输出增加 NUL 模式；二进制判定与 git 对齐。

## Impact

- 只改 CLI 行为与 `init` 的副作用，不改对象格式、仓库布局或历史语义；已有仓库无需迁移。
- `init` 默认会写 `.git/info/exclude`（仅本地、不受版本控制），对非 Git 目录不产生新文件。
- 依赖新增 Unix 下的 `libc`（`SIGPIPE`），`Cargo.lock` 已有该包。
- 主要使用方是自动化 checkpoint 工具：它们可以只依赖 `diff <baseline> --name-status -z` 与 `diff <baseline> -- <path>`，不再需要解析人类可读输出或反解转义路径。

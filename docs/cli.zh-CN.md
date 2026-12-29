# fodelta CLI

[English](cli.md) · **简体中文**

## 全局选项

```text
fodelta [-C <DIR>] [--color auto|always|never] [--jobs N] [-q] [--filter-ignored] <command>
```

- `-C <DIR>`：以指定目录为起点查找仓库。
- `--color auto|always|never`：彩色输出策略；`auto` 仅在终端着色并尊重 `NO_COLOR`，显式 `always` 优先。
- `--jobs N`：提交时并行哈希/压缩的工作线程数，默认等于 CPU 数。
- `-q`：减少提示输出。
- `--filter-ignored`：面向自动打点工具的严格快照视图。忽略规则对已跟踪路径同样生效，
  `target/`、`node_modules/`、`dist/`、`build/`、`__pycache__/`、`.cache/` 等常见构建/缓存产物
  默认跳过，除非忽略规则用 `!pattern` 显式取反或 Git 正在跟踪。影响 `status`、`commit`、
  `diff`、`log --stat` 与 `show <rev>` 的提交 diff；`restore`、`rollback` 会拒绝该参数。过滤提交
  会在 stderr 报告被跳过的路径，`status --filter-ignored --ignored` 会列出路径及原因。不会修改
  工作区。

## init

```bash
fodelta init                 # 在当前目录初始化
fodelta init notes/          # 在 notes/ 初始化
fodelta init --gitignore     # 把 .fodelta/ 写进项目 .gitignore
fodelta init --no-git-exclude # 不修改任何 Git 忽略文件
```

创建 `.fodelta/`（`HEAD`、`config.toml`、`objects/`、`refs/heads/`、`logs/`），不创建首个提交。
不允许在已有仓库内部初始化。

目标位于 Git 工作区时（`.git` 目录，或 worktree / submodule 的 `.git` 文件），默认把
`.fodelta/` 追加到该仓库的本地忽略文件 `.git/info/exclude`：`git status` 立刻保持干净，
且不会修改任何受版本控制的文件。符号链接形式的 `.git` 与 `commondir` 指向的共享 Git 目录
同样会解析。

- `--gitignore`：改写 `<root>/.gitignore`，适合希望排除规则随检出一同分发的场景；如果
  `.gitignore` 已受跟踪，这个改动本身会出现在 Git 与 fodelta 的 diff 里。
- `--no-git-exclude`：完全不动 Git 配置；此时需要调用方自行过滤 `.fodelta/`。
- 两个选项互斥。写入失败只输出警告，不会让刚创建的仓库失败；重复初始化不会重复追加。

## status

```bash
fodelta status
fodelta status --ignored
```

输出相对 `HEAD` 的新增、修改、删除；`--ignored` 额外列出被忽略的未跟踪文件。
工作区与 `HEAD` 一致时输出 `working tree clean`。

## commit

```bash
fodelta commit -m "checkpoint"                  # 提交全部非忽略变更（含新文件）
fodelta commit -m "only docs" -- docs/ README.md
fodelta commit -m "empty" --allow-empty
```

- 不带路径：全量快照，所有未跟踪且未忽略的新文件都会进入提交。使用 `--filter-ignored` 时，
  被严格过滤规则隐藏的路径即使已在 `HEAD` 中也不会进入新 tree，因此下一次真实提交会自动把它们
  从快照中移除，而不触碰工作区文件。超过 `core.max_file_size_mb` 的文件会被跳过并在 stderr
  提示，而不是导致整次提交失败；已跟踪文件被跳过修改时保留上一版本快照条目。
- 带路径：只提交指定文件或目录前缀下的变更；其他修改保留在工作区，不会被记录成任何排除状态。
  显式指定具体文件（`commit -- big.bin`）时无论大小都会提交；指定目录前缀则遵循自动跳过规则。
- 未跟踪且被忽略的文件即使显式指定也会被拒绝，需在 `.gitignore` 中加入 `!path`。
- 提交信息不能为空。
- `--allow-large-files` 或 `core.allow_large_files = true` 也会让自动提交包含超过限制的文件；
  已跟踪且未变化的大文件会复用已有对象，无需再次传该参数。`core.max_object_size_mb` 是读写
  单个对象的独立安全上限。

选择性提交会输出本次涉及的文件数和剩余未提交变更数。

## log

```bash
fodelta log
fodelta log --oneline
fodelta log -n 10 --stat      # 每文件 +N/-M 行级统计
fodelta log --reverse
fodelta log -- src/
```

单链历史、新到旧；`-- <path>` 仅显示触及该路径的提交。
空仓库执行 `log` 会提示当前分支尚无提交。

## show

```bash
fodelta show HEAD
fodelta show HEAD~2
fodelta show HEAD:src/main.rs
```

`show <rev>` 输出提交元数据与相对父提交的变更列表；`show <rev>:<path>` 把该 blob 原样写入标准输出。

## diff

```bash
fodelta diff                       # HEAD ↔ 工作区（整仓）
fodelta diff HEAD~2                # HEAD~2 ↔ 工作区
fodelta diff HEAD~3 HEAD           # 版本 ↔ 版本
fodelta diff --stat
fodelta diff --name-status
fodelta diff --name-only
fodelta diff --name-status -z    # NUL 分隔、路径按原始字节输出
fodelta diff --max-files 50      # 最多输出 50 个变更文件
fodelta diff --max-bytes 2097152 # 标准输出最多约 2 MiB
fodelta diff -U0 -- src/
fodelta diff --exit-code
```

- 默认比较整个仓库的 `HEAD` 与工作区。
- 一个版本：该版本 ↔ 工作区；两个版本：版本 ↔ 版本。
- `--stat`、`--name-status`、`--name-only` 互斥。
- 文本输出 unified diff；二进制文件输出 `Binary files ... differ`。二进制判定与 git 一致：
  前 8000 字节含 NUL 即视为二进制。不是合法 UTF-8 的文本仍按文本比较，非法字节在输出中
  替换为 U+FFFD，而不是整份文件退化成 `Binary files`。diff 会先探测对象头/大小和有限前缀，
  大型二进制文件不会为了输出这一行而完整载入内存；重命名相似度检测也会跳过二进制或超限内容。
- `-z`/`--null` 只与 `--name-only` 或 `--name-status` 搭配：记录之间用 NUL 分隔，路径按
  原始字节写出，不做引用或转义，因此换行、制表符、非 UTF-8 文件名也能被脚本无损解析。
  `--name-status -z` 的记录顺序为 `状态\0路径\0`，重命名是 `R<相似度>\0旧路径\0新路径\0`。
- `--max-files <N>`：只保留前 N 个变更文件，对补丁、`--stat`、`--name-status`、`--name-only`
  一致生效；截断发生在重命名检测与路径过滤之后、行级 diff 之前。
- `--max-bytes <N>`：标准输出最多约 N 字节。补丁在不超过 N 的最后一个换行处截断；如果只有
  一条超长行，则退到 UTF-8 字符边界。名称与 `--stat` 输出只保留完整记录，不输出半条路径或
  半行统计。
- 任一上限触发时向 stderr 输出一行 `fodelta: output truncated...`，`-q` 不会抑制它；退出码
  保持不变，`--exit-code` 在有差异时仍返回 1。未触发上限时不写任何额外内容。
- N 必须大于 0；`--max-files 0` 与 `--max-bytes 0` 都会以用法错误退出。`--max-files` 是限制
  大仓库内存与耗时的首选，`--max-bytes` 只限制写出的字节数。
- `--exit-code`：有差异返回 1，无差异返回 0；其他错误返回 2。
- 路径过滤使用 `-- <path>`，按路径组件前缀匹配，不支持 glob。

Git 风格输出与选项：

- 文件头包含 `diff --git a/... b/...`、`index <old>..<new> <mode>`。
- 新增/删除文件使用 `--- /dev/null` / `+++ /dev/null`。
- 最后一行没有换行时输出 `\ No newline at end of file`。
- 单行 hunk 省略 `,1`，例如 `@@ -1 +1 @@`。
- 删除+新增默认进行重命名检测（相似度阈值 50）：
  - 内容相同：`R100`、`similarity index 100%`、`rename from` / `rename to`；
  - 内容有修改：例如 `R90`，同时输出 `similarity index`、`index` 与内容补丁；
  - `--stat` 显示 `old => new | ...`。
- 重命名控制：`-M/--find-renames`、`--rename-threshold <1-100>`、`--no-renames`。
- 类型变化（文件 ↔ 符号链接）的补丁拆成 deleted + new 两块，`--name-status` 仍显示 `T`。
- 支持 `-w/--ignore-all-space`、`-b/--ignore-space-change`、
  `--ignore-space-at-eol`；仅空白差异时 patch/stat 为空、`--exit-code` 返回 0，
  但 `--name-status` 仍会列出该文件（与 git 一致）。
- `--diff-algorithm myers|patience|histogram`；也可配置 `diff.algorithm`。
- `--diff-filter=ADMRT` 只显示指定状态；当前支持 A/D/M/R/T，不支持 C/U/X/B。

## restore

```bash
fodelta restore -- a.txt              # 工作区从 HEAD 恢复 a.txt
fodelta restore HEAD~2 -- src/        # 从历史版本恢复目录
fodelta restore HEAD~1 --delete       # 整棵树恢复，并删除目标版本中不存在的文件
fodelta restore --no-safety -- a.txt
```

- `restore <rev>` 缺省使用 `HEAD`。
- 只改工作区，不改历史。
- 路径放在 `--` 之后，避免与 `<rev>` 位置参数混淆。
- 会覆盖未提交内容时自动创建安全快照；`--no-safety` 关闭并警告。
- 路径必须位于仓库内，拒绝 `..` 与绝对路径。

## rollback

```bash
fodelta rollback HEAD~2
fodelta rollback HEAD~2 -m "回到上周版本"
fodelta rollback HEAD                # 干净时 no-op；脏时仅同步工作区
```

追加一个新提交，其树等于目标版本，历史不丢失。工作区会被同步为目标树的精确状态
（保留未跟踪的忽略文件）；有未提交修改时先创建安全快照。

## 未提交修改与破坏性操作

`rollback` 与 `restore` 会覆盖工作区，规则如下：

- 工作区有未提交修改（含未跟踪的新文件）时，先创建 safety 快照，再执行操作。
- `rollback` 把工作区同步为目标树的精确状态：删除多余的非忽略文件，保留被忽略的未跟踪文件。
- 如果目标版本中的某个路径，在当前工作区是一个被忽略的未跟踪文件，fodelta 会把该文件也写入
  safety 快照，避免被覆盖后无法找回。
- 如果目标路径是文件、而当前工作区同名路径是目录，操作会被拒绝（`cannot replace directory with file`），
  不会删除目录内容。
- `--no-safety` 跳过快照并输出警告；此时被覆盖的修改可能无法恢复。
- 恢复方式：`fodelta safety` 找到短哈希，然后 `fodelta restore <safety-id> --delete`。
- safety 快照默认保留 `core.safety_retention_days`（30 天），`gc` 会裁剪过期记录。

### rollback 之后继续提交

回滚不是从旧提交拉分支，也不会删除旧历史，而是追加一个“树等于目标版本”的提交：

```text
c1 <- c2 <- c3 <- R(rollback c1) <- C(修改后提交)
```

- `R` 的父提交是 rollback 前的 tip（示例中是 `c3`），所以 `HEAD~1 = R`、`HEAD~2 = c3`、
  `HEAD~3 = c2`、`HEAD~4 = c1`。
- 之后提交的 `C` 的树 = `c1` 的树 + 新修改。
- 想比较“回到 c1 后改了什么”，用 `fodelta diff <c1> HEAD`，不要用 `HEAD~2`。
- `c2`、`c3` 仍然是 `R` 的祖先，`log` 能看到，`gc` 不会回收。

## safety

```bash
fodelta safety
```

按时间倒序列出安全快照：短哈希、时间、原因。安全快照不在 `refs/` 下，不会出现在
`log` 中，但可以用 `fodelta show <id>` 查看、用 `fodelta restore <id> --delete` 整体恢复。

## ignore

```bash
fodelta ignore list
fodelta ignore check target/debug/app
```

忽略规则来自项目内的各类 VCS 忽略文件（Git、Mercurial、Bazaar、Darcs、Perforce、TFVC、CVS）。详见 [ignore.zh-CN.md](ignore.zh-CN.md)。

## config

```bash
fodelta config                     # 打印完整配置
fodelta config user.name           # 读取
fodelta config user.name "Ada"     # 修改并保存
```

常用键：`user.name`、`user.email`、`core.compression`、`core.max_file_size_mb`、
`core.max_object_size_mb`、`core.fsync`、`core.symlinks`、`diff.context`、`diff.algorithm`。

### 符号链接与 core.symlinks

`core.symlinks` 与 Git 的同名配置一致，决定符号链接如何落盘和比较：

- `true`（默认）：`restore` 创建真实符号链接。Windows 需要 Developer Mode 或
  `SeCreateSymbolicLinkPrivilege`；创建失败时命令会报错并提示改为 `false`。工作区中同路径的
  普通文件会被视为类型变化（`T`）。
- `false`：`restore` 写入一个内容为链接目标文本的普通文件（无尾随换行）。`status`、`diff`
  与 `commit` 会把该普通文件当作 `120000` 链接本身：内容相同即未修改，内容不同是内容修改
  （`M`）而不是 `T`，再次提交仍保持 `120000`。新增路径仍按工作区的实际类型记录。

`init` 会在 `.fodelta/` 中探测一次能否创建符号链接，并把结果写入配置；已有仓库缺少该键时
按 `true` 处理。旧仓库在不支持链接的文件系统上可手动执行：

```bash
fodelta config core.symlinks false
```

## 退出码

| 退出码 | 含义 |
|--------|------|
| 0 | 成功；无差异 |
| 1 | `diff --exit-code` 发现差异 |
| 2 | 运行期错误、路径错误、仓库损坏、用法错误 |

错误写 stderr，正常结果写 stdout。

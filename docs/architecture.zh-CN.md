# 架构

[English](architecture.md) · **简体中文**

## 总览

```text
工作区 ──扫描/忽略──▶ 内存 path→(mode, oid) ──build_trees──▶ tree/commit 对象
   │                                                        │
   └── stat-cache（仅缓存）                                  └── refs/heads/main
```

## 对象模型

- **blob**：文件字节；符号链接以目标文本作为内容。
- **tree**：单层目录，条目按名称字节序排序；条目含 mode、kind、oid、name。
- **commit**：tree + 唯一 parent + author + 版本头 + UTF-8 消息。

对象先编码为 `<type> <len>\n<payload>`，再用 BLAKE3 计算 oid，最后 zstd 压缩存储：
`.fodelta/objects/<oid[0..2]>/<oid[2..]>`。哈希与文件对象写入会在流式读取前后校验已打开文件
与路径的元数据，对瞬时变化重试若干次；文件持续变化时以 `file changed while reading` 明确失败。

## 磁盘布局

```text
.fodelta/
├── HEAD                 # ref: refs/heads/main
├── config.toml          # format_version = 1
├── objects/             # loose objects
├── refs/heads/main      # 提交 oid
├── stat-cache           # path → (oid, stat)，纯缓存
├── logs/safety          # 安全快照记录
└── lock                 # 进程锁
```

## 提交

没有持久化 index。`commit` 以工作区为输入：

- 不带路径：扫描全部非忽略文件（含未跟踪新文件）。超过 `core.max_file_size_mb` 的文件会被
  跳过并报告，而不是让整次提交失败；已跟踪文件被跳过修改时保留父提交中的条目。
- 带路径：以父树为基底，只替换选中路径的工作区状态；未选中路径保持父提交内容。显式指定具体
  文件路径会忽略大小限制，目录前缀仍会跳过超限文件。
- 忽略规则来自各级 `.gitignore`，当仓库位于 Git 工作区内时还会读取 Git 本地 exclude、全局
  忽略文件和上层 `.gitignore`；同时默认读取仓库根目录常见的文件式 VCS 忽略文件（Mercurial、
  Bazaar、Darcs、Perforce、TFVC、CVS），并始终跳过这些 VCS 的元数据目录。默认已提交文件优先
  于后续忽略规则，`--filter-ignored` 则启用严格快照视图，让它们继续隐藏，并默认跳过常见构建/
  缓存产物（显式取反或 Git 跟踪除外）。`init` 会把 `.fodelta/` 追加到 Git 的本地 exclude
  （或 `.gitignore`）避免污染 Git 工作区，fodelta 自己也读取该本地 exclude。
- 结果树与父树相同则拒绝，`--allow-empty` 除外。

## 状态与 diff

`status` 比较 HEAD 树与工作区：新增 / 修改 / 删除。stat-cache 仅用于跳过未变化文件的
哈希；`status` 本身不写缓存。

`diff` 有三种视角：

- `diff`：HEAD ↔ 工作区
- `diff <rev>`：版本 ↔ 工作区
- `diff <rev1> <rev2>`：版本 ↔ 版本

树级比较按路径归并；删除+新增先做精确重命名（R100），再按行相似度（默认阈值 50）做近似重命名。文本使用
`similar`（Myers/Patience/Histogram）生成 Git 风格 unified diff：`diff --git`、`index`、
`/dev/null`、`\ No newline at end of file`、单行 hunk 省略 `,1`。二进制按 git 的启发式判定：
前 8000 字节含 NUL；不是合法 UTF-8 的文本仍按 lossy 文本比较，只输出提示；`-w`/`-b`/`--ignore-space-at-eol` 通过规范化比较键实现空白忽略。加载内容前会先探测对象头/大小与有限前缀，因此二进制或超限文件无需完整读取即可判定；`show <rev>:<path>` 与恢复也改为流式处理而不是整块缓存。

## 符号链接

符号链接在对象库中是一个普通 blob：内容是链接目标文本，tree 中的模式为 `120000`。落盘与比较
由 `core.symlinks` 控制，语义与 Git 一致：

- `true`：恢复为真实链接；Windows 上创建失败会返回带提示的错误。
- `false`：恢复为内容等于目标文本的普通文件。工作区扫描、状态、差异与提交都把该普通文件
  重新解释为 `120000` 链接（内容比较而非类型比较），因此不会在每次提交时退化成普通文件。

`init` 通过一次实际创建探测该能力并记录结果；已有仓库缺少配置时默认 `true`。

## 回退与安全

- `restore`：把版本写回工作区，不改历史。
- `rollback`：追加一个树等于目标版本的新提交，再同步工作区；历史只增不减。
- 没有 `reset`、detached HEAD、分支或合并提交。
- 覆盖未提交内容前生成 safety commit，记录在 `logs/safety`；GC 在保留期内将其视为根。

## 不变量

- 提交不可变；`refs/heads/main` 只移动到以当前 HEAD 为父的新提交。
- 每个非根提交恰好一个 parent。
- tree 条目严格按名称字节序排列，名称不能为空、`.`、`..`、含 `/` 或 NUL。
- 路径为相对仓库根的 `/` 分隔字节串；恢复拒绝绝对路径、`..` 与符号链接穿透。

## 可靠性

- 写命令持有 `.fodelta/lock` 排他锁；进程崩溃自动释放。
- 对象先写、引用后更新；引用更新使用临时文件 + fsync + rename。
- `core.fsync = refs|all|none` 控制对象持久化强度。
- `fsck` 校验引用、父链、树、blob 哈希；`gc` 按 HEAD 祖先链与保留期内 safety 做可达性回收。

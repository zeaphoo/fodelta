# Design

## Git 排除

- 单独放在 `repo::git_exclude`，不进入对象模型：它回答的是“Git 怎么看这个目录”，不是“fodelta 跟踪什么”。
- `local_exclude_path` 从目标目录向上找 `.git`：
  - 目录 → `<git>/info/exclude`；
  - 文件 → 读取 `gitdir:`，若存在 `commondir` 则解析到共享 Git 目录，再取 `info/exclude`；
  - 符号链接到目录 → 跟随。
- `ensure_excluded` 先读文件、按整行比较，再以单次 append 写入；不重写整个文件，避免与 Git 的并发写入互相覆盖；缺失的父目录会创建；已有内容末尾无换行时先补换行。
- 默认写本地 exclude 而不是 `.gitignore`：`.fodelta/` 是临时数据，不应修改受跟踪文件，也不应进入用户提交。
- `init` 在仓库创建完成后才执行排除；任何写入错误只输出警告。仓库本身已经可用，不因 Git 配置失败而回滚。

## NUL 名称输出

- `-z` 只改变 `--name-only` / `--name-status` 的记录边界与路径编码；补丁、`--stat`、`--exit-code` 行为不变。
- 直接写 `Vec<u8>` 到 stdout：路径在内部本来就是 `Vec<u8>`，不再经过 `display()` 的 lossy 转换。
- 非 `-z` 输出保持原样，向后兼容。
- `--name-status -z` 的记录格式与 git 一致：`状态\0路径\0`，重命名为 `R<score>\0旧\0新\0`。

## 二进制判定

- 只保留 NUL 启发式（前 8000 字节），与 git 的 `buffer_is_binary` 对齐。
- 非 UTF-8 文本继续走 `from_utf8_lossy`：行结构与增删仍可见，非法序列显示为 U+FFFD。这比整份文件退化成 binary 更有用，也避免“文本文件却看不到 diff”。
- 大文件仍由 `diff.max_inline_bytes` 保护，判定为不可内联。

## SIGPIPE

- `main` 启动时在 Unix 上把 `SIGPIPE` 恢复为 `SIG_DFL`。Rust 默认忽略该信号，导致写已关闭管道变成 `EPIPE` 错误并由 `println!` panic。
- 选择“安静终止”而不是“捕获 EPIPE 后继续”：与 git、ripgrep 等 CLI 行为一致，且不需要改写所有打印点。
- 非 Unix 平台无此信号，函数为空操作。

# Design

## 配置与探测

- `core.symlinks: bool`，默认 `true`；`init` 在 `.fodelta/` 里实际创建一个探针链接，成功写
  `true`，失败写 `false`，随后删除探针。旧配置缺少该字段时按 `true` 反序列化。
- `fodelta config core.symlinks false` 可切换；切换只影响后续落盘与比较，不改写已有树。

## 三处一致

fodelta 没有 index，因此不能只改 `write_symlink`。三处必须使用同一规则：

1. **落盘**（`restore` / `rollback`）：`true` → 真链接；`false` → 普通文件，内容为目标文本，
   Unix 上 mode 0644。
2. **比较**（`status`、`diff`、`safety`）：扫描后，对 `HEAD` 中模式为 `120000` 而工作区是
   普通文件的条目设置 `symlink_fallback`。该条目对树贡献 `120000`，读取时读普通文件字节。
3. **提交**：同样的重新解释；对象写入读取普通文件字节，树模式仍为 `120000`。stat-cache 继续
   使用真实文件元数据（mode 100644），避免每次扫描都重新哈希。

差异渲染读取工作区侧时：模式为 `120000` 但路径不是真链接，就按普通文件读取目标文本。这与
Git 的 `strbuf_readlink` 对普通文件的回退一致。

## Windows

- `write_symlink` 使用 `symlink_file` / `symlink_dir`，根据目标当前是否为目录选择变体；悬空
  目标按文件链接处理。
- 权限不足时返回错误，消息提示开启 Developer Mode 或设置 `core.symlinks=false`，与 Git
  `core.symlinks=true` 下的失败行为一致。
- 探测使用 `symlink_file`，Developer Mode 开启时成功，否则写入 `false`。

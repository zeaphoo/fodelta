# Proposal

## Why

fodelta 在非 Unix 平台上恢复符号链接会直接失败：`write_symlink` 返回 `Unsupported`，整个
`restore` / `rollback` 中止。Windows 需要 Developer Mode 或 `SeCreateSymbolicLinkPrivilege`
才能创建链接，跨平台会话（Linux 打点、Windows 恢复）会因此不可用。

Git 的 `core.symlinks` 已经解决了同一个问题：`true` 建真链接，`false` 把链接写成内容为目标
文本的普通文件，并通过内容比较让状态保持干净。fodelta 需要同一套语义。

一个额外约束是 fodelta 没有 index：每次提交都重新扫描工作区。如果只改落盘，下一次提交会把
普通文件记成 `100644`，链接就永久退化了。因此落盘、比较、提交三处必须一起改。

## What Changes

- 新增 `core.symlinks` 配置，默认 `true`；`init` 通过实际创建探测，失败时写入 `false`。
- `true`：`restore` 建真链接；Windows 创建失败返回带 Developer Mode 提示的错误。
- `false`：`restore` 写普通文件，内容是链接目标文本（无尾随换行）。
- 工作区扫描、`status`、`diff` 与 `commit`：当 `HEAD` 中该路径是 `120000` 且工作区是普通文件时，
  把该文件重新解释为链接（内容比较，模式仍为 `120000`）。内容不同是 `M`，不是 `T`。
- 新增路径仍按工作区实际类型记录，与 Git 的 `core.symlinks=false` 一致。

## Capabilities

### Modified Capabilities

- `working-tree`: 文件类型与模式增加 `core.symlinks` 落盘/比较语义。
- `repository`: 配置管理增加 `core.symlinks` 与 init 探测。
- `rollback`: 恢复符号链接在 `core.symlinks=false` 时写普通文件。

## Impact

- 对象格式不变；已有仓库缺少 `core.symlinks` 时按 `true` 处理，保持旧行为。
- Windows 上无需额外依赖；`core.symlinks=false` 的普通文件不是真链接，构建工具仍可能无法
  按路径解析，这是与 Git 相同的限制。
- 测试新增 Unix 上的模拟用例；Windows 原生链接路径通过目标类型检查验证。

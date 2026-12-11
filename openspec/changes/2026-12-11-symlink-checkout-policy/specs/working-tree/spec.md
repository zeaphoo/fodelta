# Spec Delta

## MODIFIED Requirements

### Requirement: 文件类型与模式

系统 SHALL 支持普通文件、符号链接与 Unix 可执行位。符号链接 MUST 以其链接目标文本作为 blob 内容存储；权限变化（`100644` ↔ `100755`）MUST 出现在状态与差异中。FIFO、socket、设备文件 MUST 被跳过并输出警告。

符号链接的落盘与比较 MUST 遵循 `core.symlinks`，与 Git 对齐：

- `true`：恢复时创建真实链接；无法创建时（如 Windows 未开启 Developer Mode）命令 MUST 失败并提示 `core.symlinks=false`。工作区中同路径的普通文件 MUST 被视为类型变化（`T`）。
- `false`：恢复时写入内容为链接目标文本的普通文件（无尾随换行）；状态、差异与提交 MUST 把该普通文件视为 `120000` 链接本身——内容相同即未修改，内容不同是内容修改（`M`）而不是类型变化；提交 MUST 保持树中模式为 `120000`。该模式下新增路径仍按实际文件类型记录。
- `init` MUST 探测当前目录能否创建符号链接，并把结果写入 `core.symlinks`；已有仓库缺少该键时默认 `true`。

#### Scenario: 可执行位变化

- **WHEN** 用户对已提交脚本执行 `chmod +x`
- **THEN** `fodelta status` 将其显示为模式变化，`fodelta diff` 输出 `old mode 100644 / new mode 100755`

#### Scenario: 符号链接

- **WHEN** 工作区存在指向 `../target` 的符号链接 `link`
- **THEN** 提交后 `HEAD` 中 `link` 的模式为 `120000`，内容为字符串 `../target`

#### Scenario: core.symlinks=false 的普通文件链接

- **WHEN** `core.symlinks=false`，工作区中 `link` 是内容为 `../target` 的普通文件，且 `HEAD` 中 `link` 是符号链接
- **THEN** `fodelta status` 认为工作区干净；把内容改为 `../other` 后，`fodelta diff --name-status` 输出 `M link`，提交后树中模式仍为 `120000`

#### Scenario: core.symlinks=true 的严格类型

- **WHEN** `core.symlinks=true`，工作区中 `link` 是普通文件而 `HEAD` 中 `link` 是符号链接
- **THEN** `fodelta diff --name-status` 输出 `T link`


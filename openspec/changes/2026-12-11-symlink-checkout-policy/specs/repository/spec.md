# Spec Delta

## MODIFIED Requirements

### Requirement: 配置管理

`fodelta config` SHALL 支持读取、设置与列出仓库配置，键名使用 `section.key` 形式（如 `core.compression`、`diff.context`、`core.symlinks`）。未知键 MUST 被拒绝；未设置的键返回文档中声明的默认值。配置文件 SHALL 为可读的 TOML。`core.symlinks` 的默认值 MUST 为 `true`，`init` 探测失败时写入 `false`。

#### Scenario: 设置并读取配置

- **WHEN** 用户执行 `fodelta config core.compression 9`，随后执行 `fodelta config core.compression`
- **THEN** 第二条命令输出 `9`，且 `.fodelta/config.toml` 可被文本编辑器正常解析

#### Scenario: 拒绝未知键

- **WHEN** 用户执行 `fodelta config core.unknown_key 1`
- **THEN** 命令以非 0 退出，输出可用键列表或提示，且配置文件保持不变

#### Scenario: 切换符号链接策略

- **WHEN** 用户执行 `fodelta config core.symlinks false`，随后读取该键
- **THEN** 读取输出 `false`，之后的恢复与状态比较使用普通文件链接策略


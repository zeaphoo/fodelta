# Spec Delta

## ADDED Requirements

### Requirement: 输出上限

`fodelta diff` SHALL 支持 `--max-files <N>` 与 `--max-bytes <N>`（N MUST ≥ 1，非法值 MUST 以非 0 退出）。`--max-files` MUST 只保留前 N 个变更文件，并对补丁、`--stat`、`--name-status`、`--name-only` 一致生效。`--max-bytes` MUST 把标准输出限制在约 N 字节内：补丁 MUST 在不超过 N 的最后一个换行处截断，单行超过 N 时 MUST 退到 UTF-8 字符边界；名称/统计输出 MUST 只保留不超过 N 的完整记录。任一上限触发时 MUST 向 stderr 写一行 `fodelta: output truncated...` 警告，且 MUST NOT 改变退出码；`--exit-code` 在有差异时仍 MUST 返回 1。未触发时 MUST 不写警告。

#### Scenario: 限制文件数

- **WHEN** 工作区有 3 个变更且用户执行 `fodelta diff --max-files 1`
- **THEN** 补丁只包含 1 个文件，stderr 提示 `showing 1 of 3 changes`

#### Scenario: 限制补丁字节

- **WHEN** 用户执行 `fodelta diff --max-bytes 300`
- **THEN** 标准输出不超过 300 字节且以换行结束，stderr 提示在 300 字节处截断

#### Scenario: 限制名称与统计记录

- **WHEN** 用户执行 `fodelta diff --name-status --max-bytes 120`
- **THEN** 只输出能完整放入 120 字节的记录，不输出半条记录

#### Scenario: 截断不改变退出码

- **WHEN** 用户执行 `fodelta diff --max-bytes 100 --exit-code` 且存在差异
- **THEN** 退出码为 1，stderr 有截断警告

#### Scenario: 未触发上限

- **WHEN** 用户执行 `fodelta diff --max-files 10 --max-bytes 100000` 且输出小于上限
- **THEN** stderr 为空，输出与不带上限时一致

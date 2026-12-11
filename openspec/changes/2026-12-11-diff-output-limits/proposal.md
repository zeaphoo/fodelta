# Proposal

## Why

`fodelta diff` 一次输出整个仓库的补丁、`--stat` 或名称列表。作为会话 checkpoint 引擎被程序调用时，大仓库或单个巨型文件会产生不受控的标准输出；调用方只能读到一定字节后杀掉进程，既拿不到完整文件边界，也拿不到“输出被截断”的信号。

给 `diff` 增加显式的输出上限，让调用方可以要求“最多 N 个文件 / 最多 N 字节”，并由 fodelta 自己完成截断和告警。

## What Changes

- 新增 `--max-files <N>`：只保留前 N 个变更文件，对补丁、`--stat`、`--name-status`、`--name-only` 一致生效。
- 新增 `--max-bytes <N>`：把标准输出限制在约 N 字节内。补丁在不超过 N 的最后一个换行处截断（单行过长时退到 UTF-8 字符边界）；名称/统计只保留完整记录。
- 上限触发时向 stderr 写一行 `fodelta: output truncated...`，不改变退出码；`--exit-code` 仍按是否存在差异返回 1/0。
- 未触发上限时输出与不带参数时完全一致，不写警告。

## Capabilities

### Modified Capabilities

- `diff`: 增加输出上限与截断告警契约。

## Impact

- 纯增量 CLI 参数，不改对象格式、diff 内容与退出码语义。
- 截断可能发生在补丁的 hunk 中间（按行截断），调用方应结合 stderr 告警判断结果是否完整。
- `--max-files` 在渲染前生效，是限制大仓库内存/时间的主要手段；`--max-bytes` 只限制写出的字节数。

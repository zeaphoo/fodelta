# Spec Delta

## MODIFIED Requirements

### Requirement: 从版本恢复工作区

`fodelta restore [<rev>] [-- <path>...]` SHALL 用 `<rev>` 的内容覆盖工作区对应路径；`<rev>` 缺省为 `HEAD`。该命令 MUST NOT 修改 `HEAD` 或历史。传入 `--delete` 时 MUST 删除目标范围内“存在于工作区但不存在于 `<rev>`”的文件，并清理因此产生的空目录。

#### Scenario: 恢复被修改的文件

- **WHEN** 用户修改 `a.txt` 后执行 `fodelta restore a.txt`
- **THEN** `a.txt` 恢复为 `HEAD` 中的内容，`fodelta status` 不再显示该修改

#### Scenario: 恢复旧版本文件

- **WHEN** 用户执行 `fodelta restore HEAD~2 -- src/a.rs`
- **THEN** `src/a.rs` 的内容变为 `HEAD~2` 中的版本，其余文件不变，`HEAD` 不变

#### Scenario: 恢复整棵树并删除多余文件

- **WHEN** 用户执行 `fodelta restore HEAD~1 --delete`
- **THEN** 工作区中未被忽略的文件集合与 `HEAD~1` 的树完全一致（被忽略文件保留），`HEAD` 指向不变

#### Scenario: 恢复符号链接到不支持链接的检出

- **WHEN** `core.symlinks=false`，用户恢复一个树中模式为 `120000` 的路径
- **THEN** 工作区写入内容为链接目标文本的普通文件，随后 `fodelta status` 仍为干净

#### Scenario: 恢复路径不存在

- **WHEN** 用户对 `<rev>` 中不存在的路径执行 `fodelta restore <rev> -- no.txt`
- **THEN** 命令以非 0 退出，输出该路径在版本中不存在，且不修改工作区


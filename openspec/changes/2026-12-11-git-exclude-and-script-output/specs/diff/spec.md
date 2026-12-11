# Spec Delta

## MODIFIED Requirements

### Requirement: 二进制与元数据变化

无法按文本处理的文件 SHALL 以“Binary files a/<path> and b/<path> differ”形式提示，MUST NOT 输出文件字节。二进制判定 MUST 与 git 一致：前 8000 字节包含 NUL 即视为二进制；不是合法 UTF-8 但也不含 NUL 的文本 MUST 仍按行比较，非法字节在输出中替换为 U+FFFD。模式变化 SHALL 输出 `old mode` / `new mode`；文件与符号链接之间的类型变化 MUST 拆成 `deleted file mode` 与 `new file mode` 两块补丁，且 `--name-status` MUST 仍显示 `T`。

#### Scenario: 二进制文件差异

- **WHEN** 两个版本的 `logo.png` 内容不同
- **THEN** 输出 Binary files differ 提示，不打印文件字节

#### Scenario: 非 UTF-8 文本

- **WHEN** 两个版本的 `latin1.txt` 含非 UTF-8 字节但没有 NUL
- **THEN** 输出逐行补丁而不是 `Binary files` 提示，非法字节以 U+FFFD 呈现

#### Scenario: 类型变化

- **WHEN** 路径 `cfg` 从普通文件变为符号链接
- **THEN** 补丁包含 `deleted file mode 100644` 与 `new file mode 120000` 两块，`--name-status` 显示 `T`

### Requirement: 汇总与机器可读输出

`fodelta diff` SHALL 支持 `--stat`（每文件增删行数与总计）、`--name-status`（`A`/`M`/`D`/`T`/`R<score>` 前缀）与 `--name-only`，三者互斥且不与完整补丁同时输出。重命名的 `--name-status` MUST 输出旧路径与新路径，`--name-only` MUST 输出新路径；`--stat` MUST 以 `old => new` 展示重命名。汇总 MUST 使用单复数正确的 `file(s) changed` / `insertion(s)(+)` / `deletion(s)(-)`。

`-z/--null` SHALL 只与 `--name-status` 或 `--name-only` 搭配，其他组合 MUST 以非 0 退出。启用时记录之间 MUST 用 NUL 分隔，路径 MUST 按原始字节写出、不得引用或转义；`--name-status -z` 的非重命名记录为 `状态\0路径\0`，重命名为 `R<score>\0旧路径\0新路径\0`。

#### Scenario: 统计输出

- **WHEN** 用户执行 `fodelta diff --stat HEAD~1 HEAD`
- **THEN** 每个变更文件一行，末尾输出形如 `3 files changed, 10 insertions(+), 2 deletions(-)` 的汇总

#### Scenario: 名称与状态

- **WHEN** 用户执行 `fodelta diff --name-status HEAD~1 HEAD`
- **THEN** 每行形如 `M\tsrc/lib.rs`，新增文件前缀为 `A`，删除为 `D`

#### Scenario: 重命名的汇总

- **WHEN** `old.txt` 被移动为 `new.txt`
- **THEN** `--name-status` 输出 `R100\told.txt\tnew.txt`，`--name-only` 输出 `new.txt`，`--stat` 输出 `old.txt => new.txt | 0`

#### Scenario: NUL 分隔的名称输出

- **WHEN** 用户执行 `fodelta diff --name-only -z`，工作区存在文件名含换行或以非 UTF-8 字节结尾的未跟踪文件
- **THEN** 标准输出用 NUL 分隔每条记录，每条记录逐字节等于真实路径，可被脚本无损还原

#### Scenario: NUL 分隔的重命名状态

- **WHEN** 用户执行 `fodelta diff --name-status -z` 且存在重命名
- **THEN** 记录依次为 `R<score>`、旧路径、新路径，三者均以 NUL 结尾

#### Scenario: -z 缺少名称格式

- **WHEN** 用户执行 `fodelta diff -z` 而没有 `--name-only` 或 `--name-status`
- **THEN** 命令以非 0 退出并提示 `-z` 需要名称格式

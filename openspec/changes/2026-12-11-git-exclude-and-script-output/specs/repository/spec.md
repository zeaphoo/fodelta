# Spec Delta

## MODIFIED Requirements

### Requirement: 仓库初始化

`fodelta init [path]` SHALL 在目标目录创建 `.fodelta/` 仓库结构（`HEAD`、`refs/heads/`、`objects/`、`config.toml`），且 SHALL NOT 自动创建首个提交。目标目录已存在 `.fodelta/` 时命令 MUST 失败并提示仓库已存在。

目标位于 Git 工作区时，`init` SHALL 把 `.fodelta/` 从 Git 的视角中排除：默认追加到该工作区的本地忽略文件 `.git/info/exclude`；若 `.git` 是文件，MUST 解析其中的 `gitdir:`，并在存在 `commondir` 时使用共享 Git 目录的 `info/exclude`。`--gitignore` SHALL 改为追加到 `<root>/.gitignore`，`--no-git-exclude` SHALL 不修改任何 Git 忽略文件，二者 MUST 互斥。追加 MUST 幂等、保留已有行，写入失败 MUST 只告警而不使 `init` 失败；目标不在 Git 工作区时 MUST 不创建任何忽略文件。

#### Scenario: 在空目录初始化

- **WHEN** 用户在空目录执行 `fodelta init`
- **THEN** 命令退出码为 0，目录下出现 `.fodelta/HEAD` 与 `.fodelta/config.toml`，`refs/heads/` 目录存在但 `main` 引用在首次提交前不存在，并提示后续使用 `fodelta commit`

#### Scenario: 重复初始化

- **WHEN** 用户在已有 `.fodelta/` 的目录再次执行 `fodelta init`
- **THEN** 命令以非 0 退出，输出包含“already a fodelta repository”，且不修改任何现有文件

#### Scenario: 在子目录初始化

- **WHEN** 用户在父仓库的子目录执行 `fodelta init`
- **THEN** 命令失败，提示该目录已位于仓库 `<root>` 内，避免创建嵌套仓库

#### Scenario: 在 Git 工作区初始化

- **WHEN** 用户在 Git 工作区执行 `fodelta init`，且 `.git/info/exclude` 已有 `*.log`
- **THEN** `.git/info/exclude` 追加一行 `.fodelta/` 且保留 `*.log`，`git status` 不显示 `.fodelta/`，重复初始化不重复追加

#### Scenario: worktree 的 .git 文件

- **WHEN** 目标目录的 `.git` 是指向 `worktrees/<name>` 的文件，且该 git 目录的 `commondir` 指向主仓库
- **THEN** `.fodelta/` 写入主仓库共享的 `info/exclude`

#### Scenario: 显式选择忽略方式

- **WHEN** 用户执行 `fodelta init --gitignore` 或 `fodelta init --no-git-exclude`
- **THEN** 前者只写 `<root>/.gitignore`，后者不写任何忽略文件；同时传入两个选项时命令以非 0 退出

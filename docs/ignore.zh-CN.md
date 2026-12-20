# 忽略规则

[English](ignore.md) · **简体中文**

fodelta 只读取项目内的 `.gitignore`，不维护 `.fodelta/info/exclude`，也不读取
`.ignore`、`.git/info/exclude` 或用户全局 git 忽略文件。

## 规则来源与优先级

- 仓库内各级 `.gitignore`，规则相对该文件所在目录。
- 距离文件更近的 `.gitignore` 优先；同一文件中后出现的规则覆盖先出现的规则。
- `.gitignore` 本身是普通文件，默认会被提交；如果不想提交它，需要另行忽略。
- fodelta 不会自动修改 `.gitignore`。

## 基本语法

```gitignore
# 注释
*.log
!important.log
build/
**/tmp/
\#literal
```

- `!` 取反，可用于重新纳入被忽略的文件。
- 结尾 `/` 只匹配目录。
- `**` 跨目录匹配。
- `\` 转义特殊字符。

## 已提交文件优先

已存在于 `HEAD` 的文件不受后续忽略规则影响：

```bash
fodelta commit -m "track build.log"
echo '*.log' >> .gitignore
fodelta status          # build.log 仍然被跟踪
```

只有从未被提交过的忽略文件才会被隐藏和跳过。

## 自动打点的严格过滤

`--filter-ignored` 为自动记录 Agent 工作区的调用方改变这一点：忽略规则对已跟踪路径同样生效，
并默认跳过常见构建/缓存产物，包括：

- **JavaScript/TypeScript**：`node_modules/`、`.next/`、`dist/`、`.turbo/`、`.cache/`、`coverage/`
- **Python**：`__pycache__/`、`.pytest_cache/`、`.mypy_cache/`、`*.pyc`
- **Rust**：`target/`
- **Java/Kotlin/Gradle/Maven**：`.gradle/`、`.kotlin/`、`out/`、`*.class`、`*.jar`、`*.war`
- **C/C++**：`build/`、`.cmake/`、`.deps/`、`.libs/`、`cmake-build-*/`、`*.o`、`*.obj`、`*.a`、
  `*.so`、`*.dylib`、`*.dSYM`、`*.gcda`、`*.gcno`、`*.gcov`、`*.lo`、`*.la`
- **C#/.NET/Visual Studio**：`bin/`、`obj/`、`.vs/`、`TestResults/`、`artifacts/`、`*.dll`、
  `*.exe`、`*.pdb`、`*.nupkg`
- **Go**：`bin/`、`*.test`
- **通用**：`vendor/`、`.idea/`、`.DS_Store`

这些只是默认值而非无条件忽略：`.gitignore` 中的取反规则（如 `!*.class`）会重新纳入对应路径，
被 Git 跟踪的默认目录下的文件也会保留可见。

- `.gitignore` 规则优先于内置默认值；`!target/` 可重新纳入默认排除的目录，`!*.class` 可重新
  纳入默认排除的后缀。
- 如果 Git 工作区在这些默认目录下跟踪了文件，该目录会保留可见；显式写在 `.gitignore` 中的忽略
  规则仍然优先将其隐藏。
- 被过滤的路径不会进入新快照，也会从 status/diff/log/show 的变更列表中隐藏，包括读取旧版本时。
  不会删除工作区中的任何文件。
- 使用过滤功能提交时会在 stderr 输出被跳过路径的摘要；
  `status --filter-ignored --ignored` 会逐项列出所有被隐藏路径及原因（`.gitignore` 规则或内置默认）。

## 提交被忽略的文件

默认提交和 `commit -- <path>` 都不会提交未跟踪的忽略文件。显式指定时会报错：

```text
fodelta: path is ignored: secret.env (add '!secret.env' to .gitignore to track it)
```

需要跟踪时，在 `.gitignore` 中加一条取反规则：

```gitignore
!secret.env
```

## 诊断

```bash
fodelta ignore list                 # 列出生效的 .gitignore 与规则
fodelta ignore check target/app     # 解释某个路径是否被忽略
fodelta ignore check src/main.rs    # 输出 not ignored
```

`ignore check` 会输出命中的模式与来源文件。`ignore add` 不存在：忽略规则只能由用户编辑 `.gitignore`。

## 与 git 的差异

- 不读取 `.git/info/exclude`、全局 gitignore、`.ignore` 作为忽略来源。
- 但 `init` 会把 `.fodelta/` 写进 Git 的本地 exclude（默认 `.git/info/exclude`，
  `--gitignore` 改为 `<root>/.gitignore`，`--no-git-exclude` 完全不写），避免 `.fodelta/`
  出现在 `git status` 或 `git add -A` 中；这只是写给 Git 的，不影响 fodelta 的扫描。
- 不支持 `git add -f`；用 `.gitignore` 中的 `!path` 表达显式纳入。
- 内置排除 `.fodelta/`、`.git/` 与嵌套 fodelta 仓库，不能被取反。

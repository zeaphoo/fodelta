# 忽略规则

[English](ignore.md) · **简体中文**

fodelta 读取项目内的 `.gitignore`。当项目位于 Git 工作区内时，还会读取 Git 在该工作区生效的
其余忽略来源：Git 工作区根目录到项目之间的上层 `.gitignore`、`.git/info/exclude` 以及全局 Git
忽略文件（`core.excludesFile` 或 XDG 默认位置）。默认还会读取其他常见 VCS 的文件式忽略规则。
它不读取 `.ignore`，也不维护 `.fodelta/info/exclude`。

## 规则来源与优先级

- 仓库内各级 `.gitignore`，规则相对该文件所在目录。
- 位于 Git 工作区内时：上层 `.gitignore`、`.git/info/exclude`、全局 Git 忽略文件也会生效，
  优先级与 Git 一致（更近的 `.gitignore` 高于本地 exclude，后者高于全局忽略）；项目外的上层
  `.gitignore` 同样适用。
- 仓库根目录存在以下常见 VCS 的文件式忽略规则时默认生效：
  - Mercurial `.hgignore`：支持 `glob`、`rootglob`、`regexp`，以及 `syntax:`、`glob:`、
    `rootglob:`、`re:` 写法；不加载 `include:` / `subinclude:`。
  - Bazaar `.bzrignore`：glob 模式、`!` 取反和 `RE:` 正则表达式。
  - Darcs `.boring` 与 `_darcs/prefs/boring`：正则表达式。
  - Perforce `.p4ignore`：支持把 `...` 当作递归通配符。
  - TFVC `.tfignore`：接受 `\` 作为路径分隔符，支持 `!` 取反。
  - CVS `.cvsignore`：以空白分隔的文件名模式。
- 以下 VCS 元数据目录始终跳过：`.hg/`、`.svn/`、`.bzr/`、`_darcs/`、`CVS/`、`.jj/`、
  `.sl/`、`.pijul/`、`$tf/`、`.mtn/`。
- 距离文件更近的 `.gitignore` 优先；同一文件中后出现的规则覆盖先出现的规则。
- 被忽略的父目录不会被继续遍历，因此其子目录中的 `.gitignore` 无法重新纳入该目录下的文件。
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

只有从未被提交过的忽略文件才会被隐藏和跳过。如果某个路径在忽略规则生效前已经被提交，可用
`fodelta --filter-ignored commit` 将其从下一次快照中移除。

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
- **通用**：`vendor/`、`.idea/`
- **操作系统元数据**：macOS 的 `.DS_Store`、`._*`、`.AppleDouble/`、`.Spotlight-V100/`、
  `.Trashes/`、`.fseventsd/`、`.TemporaryItems/`、`.DocumentRevisions-V100/`、
  `.VolumeIcon.icns`、`.com.apple.timemachine.donotpresent`、`__MACOSX/`、
  `Network Trash Folder/`、`Temporary Items/`；Windows 的 `Thumbs.db`、`ehthumbs.db`、
  `desktop.ini`、`$RECYCLE.BIN/`、`System Volume Information/`；KDE 的 `.directory`

这些只是默认值而非无条件忽略：`.gitignore` 中的取反规则（如 `!*.class`）会重新纳入对应路径，
被 Git 跟踪的默认目录下的文件也会保留可见。

- `.gitignore` 规则优先于内置默认值；`!target/` 可重新纳入默认排除的目录，`!*.class` 可重新
  纳入默认排除的后缀。
- 如果 Git 工作区在这些默认目录下跟踪了文件，该目录会保留可见；显式写在 `.gitignore` 中的忽略
  规则仍然优先将其隐藏。
- 被过滤的路径不会进入新快照，也会从 status/diff/log/show 的变更列表中隐藏，包括读取旧版本时。
  不会删除工作区中的任何文件。
- 使用过滤功能提交时会在 stderr 输出被跳过路径的摘要；
  `status --filter-ignored --ignored` 会逐项列出所有被隐藏路径及原因（忽略规则或内置默认）。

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
fodelta ignore list                 # 列出生效的忽略文件与规则
fodelta ignore check target/app     # 解释某个路径是否被忽略
fodelta ignore check src/main.rs    # 输出 not ignored
```

`ignore check` 会输出命中的模式与来源文件。`ignore add` 不存在：忽略规则由用户编辑 `.gitignore`
或对应的 VCS 忽略文件。

## 差异与限制

- 不读取 `.ignore` 作为忽略来源。
- 需要解析仓库元数据或读取数据库的忽略方式不支持：SVN 属性（`svn:ignore`）、全局 Mercurial
  配置、Fossil `ignore-glob` 设置，以及 Mercurial 的 `include:` / `subinclude:` 指令；但这些
  VCS 的元数据目录仍会跳过。
- Mercurial 正则以 Rust 正则语法解析，不保证支持 Python 正则的全部特性。
- `init` 会把 `.fodelta/` 写进 Git 的本地 exclude（默认 `.git/info/exclude`，
  `--gitignore` 改为 `<root>/.gitignore`，`--no-git-exclude` 完全不写），避免 `.fodelta/`
  出现在 `git status` 或 `git add -A` 中；fodelta 自己也会读取该本地 exclude。
- 不支持 `git add -f`；用 `.gitignore` 中的 `!path` 表达显式纳入。
- 内置排除 `.fodelta/`、各类 VCS 元数据目录与嵌套 fodelta 仓库，不能被取反。

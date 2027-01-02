# Ignore rules

**English** · [简体中文](ignore.zh-CN.md)

fodelta reads `.gitignore` files inside the project. When the project sits inside a Git work tree,
it also reads the other ignore sources Git applies there: parent `.gitignore` files up to the work
tree root, `.git/info/exclude`, and the global Git ignore (`core.excludesFile` or the XDG default).
It also honors common file-based ignore files from other VCSs by default. It does not read `.ignore`
files and does not maintain `.fodelta/info/exclude`.

## Sources and precedence

- Every `.gitignore` in the repository; rules are relative to the file's directory.
- Inside a Git work tree: parent `.gitignore` files, `.git/info/exclude`, and the global Git ignore,
  in that order of precedence (a closer `.gitignore` wins over local exclude, which wins over
  global). Parent `.gitignore` files outside the project still apply.
- Common file-based VCS ignore files at the repository root when present:
  - Mercurial `.hgignore` — `glob`, `rootglob`, and `regexp` patterns, including `syntax:` and
    `glob:` / `rootglob:` / `re:` forms; `include:` / `subinclude:` are not loaded.
  - Bazaar `.bzrignore` — glob patterns, `!` negations, and `RE:` regular expressions.
  - Darcs `.boring` and `_darcs/prefs/boring` — regular expressions.
  - Perforce `.p4ignore` — with `...` treated as a recursive wildcard.
  - TFVC `.tfignore` — with `\` accepted as a path separator and `!` negations.
  - CVS `.cvsignore` — whitespace-separated filename patterns.
- VCS metadata directories are always skipped: `.hg/`, `.svn/`, `.bzr/`, `_darcs/`, `CVS/`,
  `.jj/`, `.sl/`, `.pijul/`, `$tf/`, and `.mtn/`.
- The closest `.gitignore` wins; within one file, later rules override earlier ones.
- An ignored parent directory is never descended into, so a nested `.gitignore` cannot re-include
  files below an excluded directory.
- `.gitignore` itself is a normal file and is committed by default. Ignore it separately if you do
  not want that.
- fodelta never modifies `.gitignore`.

## Syntax

```gitignore
# comment
*.log
!important.log
build/
**/tmp/
\#literal
```

- `!` negates a rule and can re-include an ignored file.
- A trailing `/` matches directories only.
- `**` matches across directories.
- `\` escapes special characters.

## Tracked files win

Files already present in `HEAD` are not affected by later ignore rules:

```bash
fodelta commit -m "track build.log"
echo '*.log' >> .gitignore
fodelta status          # build.log is still tracked
```

Only ignored files that were never committed are hidden and skipped. If a path was committed
before an ignore rule was added, use `fodelta --filter-ignored commit` to drop it from the next
snapshot.

## Strict filter for automated checkpoints

`--filter-ignored` changes this one rule for callers that snapshot an agent's working tree: ignore
rules also hide tracked paths, and common build/cache output is skipped by default, including:

- **JavaScript/TypeScript**: `node_modules/`, `.next/`, `dist/`, `.turbo/`, `.cache/`, `coverage/`
- **Python**: `__pycache__/`, `.pytest_cache/`, `.mypy_cache/`, `*.pyc`
- **Rust**: `target/`
- **Java/Kotlin/Gradle/Maven**: `.gradle/`, `.kotlin/`, `out/`, `*.class`, `*.jar`, `*.war`
- **C/C++**: `build/`, `.cmake/`, `.deps/`, `.libs/`, `cmake-build-*/`, `*.o`,
  `*.obj`, `*.a`, `*.so`, `*.dylib`, `*.dSYM`, `*.gcda`, `*.gcno`, `*.gcov`, `*.lo`, `*.la`
- **C#/.NET/Visual Studio**: `bin/`, `obj/`, `.vs/`, `TestResults/`, `artifacts/`, `*.dll`,
  `*.exe`, `*.pdb`, `*.nupkg`
- **Go**: `bin/`, `*.test`
- **Shared**: `vendor/`, `.idea/`
- **OS metadata**: macOS `.DS_Store`, `._*`, `.AppleDouble/`, `.Spotlight-V100/`, `.Trashes/`,
  `.fseventsd/`, `.TemporaryItems/`, `.DocumentRevisions-V100/`, `.VolumeIcon.icns`,
  `.com.apple.timemachine.donotpresent`, `__MACOSX/`, `Network Trash Folder/`,
  `Temporary Items/`; Windows `Thumbs.db`, `ehthumbs.db`, `desktop.ini`, `$RECYCLE.BIN/`,
  `System Volume Information/`; KDE `.directory`

These are defaults only, not unconditional ignores: a `.gitignore` negation such as `!*.class`
re-includes a matching path, and paths under a default directory stay visible when Git tracks them.

- A `.gitignore` rule wins over the defaults; `!target/` re-includes a default directory and
  `!*.class` re-includes a default suffix.
- If a Git worktree tracks a path under one of those defaults, the directory stays visible. An
  explicit `.gitignore` ignore rule still hides it.
- Filtered paths are omitted from new snapshots and hidden from status/diff/log/show change lists,
  including when reading old revisions. Nothing is deleted from the worktree.
- A filtered commit prints a summary of the skipped paths on stderr, and
  `status --filter-ignored --ignored` lists every hidden path with its reason
  (an ignore rule or built-in default).

## Committing an ignored file

A normal commit and `commit -- <path>` both refuse an untracked ignored file. Naming it explicitly
fails:

```text
fodelta: path is ignored: secret.env (add '!secret.env' to .gitignore to track it)
```

To track it, add a negation rule:

```gitignore
!secret.env
```

## Diagnostics

```bash
fodelta ignore list                 # list the ignore files and rules in effect
fodelta ignore check target/app     # explain whether a path is ignored
fodelta ignore check src/main.rs    # prints "not ignored"
```

`ignore check` prints the matching pattern and its source file. There is no `ignore add`: rules are
edited in `.gitignore` or the VCS ignore file that owns them.

## Differences and limitations

- fodelta does not read `.ignore` files.
- Ignore sources that require repository metadata or a database are not supported: SVN properties
  (`svn:ignore`), global Mercurial configuration, Fossil `ignore-glob` settings, and Mercurial
  `include:` / `subinclude:` directives. Their repository metadata directories are still skipped.
- Mercurial regex patterns use Rust's regular-expression syntax rather than Python's full syntax.
- `init` writes `.fodelta/` to Git's local exclude by default (`.git/info/exclude`; `--gitignore`
  uses `<root>/.gitignore`, and `--no-git-exclude` writes nothing) so `.fodelta/` does not appear in
  `git status` or `git add -A`; fodelta also reads that local exclude.
- There is no `git add -f`; use a `!path` rule in `.gitignore`.
- `.fodelta/`, VCS metadata directories, and nested fodelta repositories are always excluded and
  cannot be re-included.

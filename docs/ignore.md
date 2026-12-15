# Ignore rules

**English** · [简体中文](ignore.zh-CN.md)

fodelta reads only `.gitignore` files inside the project. It does not maintain
`.fodelta/info/exclude`, and does not read `.ignore`, `.git/info/exclude` or a global Git ignore
file.

## Sources and precedence

- Every `.gitignore` in the repository; rules are relative to the file's directory.
- The closest `.gitignore` wins; within one file, later rules override earlier ones.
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

Only ignored files that were never committed are hidden and skipped.

## Strict filter for automated checkpoints

`--filter-ignored` changes this one rule for callers that snapshot an agent's working tree: ignore
rules also hide tracked paths, and common build/cache directories (`target/`, `node_modules/`,
`dist/`, `build/`, `__pycache__/`, `.cache/`, `.pytest_cache/`, `.mypy_cache/`, `.next/`, `.turbo/`,
`coverage/`, `vendor/`) and `.pyc`/`.DS_Store` files are skipped by default.

- A `.gitignore` rule wins over the defaults; `!target/` re-includes a default directory.
- If a Git worktree tracks a path under one of those defaults, the directory stays visible. An
  explicit `.gitignore` ignore rule still hides it.
- Filtered paths are omitted from new snapshots and hidden from status/diff/log/show change lists,
  including when reading old revisions. Nothing is deleted from the worktree.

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
fodelta ignore list                 # list the .gitignore files and rules in effect
fodelta ignore check target/app     # explain whether a path is ignored
fodelta ignore check src/main.rs    # prints "not ignored"
```

`ignore check` prints the matching pattern and its source file. There is no `ignore add`: rules are
edited in `.gitignore`.

## Differences from Git

- fodelta does not use `.git/info/exclude`, a global Git ignore, or `.ignore` as ignore sources.
- `init` writes `.fodelta/` to Git's local exclude by default (`.git/info/exclude`; `--gitignore`
  uses `<root>/.gitignore`, and `--no-git-exclude` writes nothing) so `.fodelta/` does not appear in
  `git status` or `git add -A`. That file is for Git only and does not affect fodelta's scan.
- There is no `git add -f`; use a `!path` rule in `.gitignore`.
- `.fodelta/`, `.git/` and nested fodelta repositories are always excluded and cannot be
  re-included.

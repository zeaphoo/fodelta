# Tasks

## 1. Git 排除

- [x] 1.1 新增 `repo::git_exclude`：解析普通 `.git` 目录、worktree/submodule 的 `.git` 文件与 `commondir`；验证：单元测试覆盖两种布局与符号链接。
- [x] 1.2 实现幂等追加：保留已有行、补末尾换行、创建 `info/`；验证：重复调用不重复写入，注释中的 `.fodelta/` 不算命中。
- [x] 1.3 `init` 默认写入 `.git/info/exclude`，新增 `--gitignore` 与 `--no-git-exclude`（互斥）；写失败只告警；验证：集成测试覆盖默认、worktree、两个选项、非 Git 目录与冲突。
- [x] 1.4 在 `docs/cli.md`、`docs/ignore.md`、`docs/architecture.md`、README 说明行为与取舍。

## 2. 脚本安全的名称输出

- [x] 2.1 `diff` 新增 `-z/--null`，仅允许与 `--name-only` / `--name-status` 同用；验证：缺少名称格式时退出码 2。
- [x] 2.2 名称记录改为按原始字节写出、NUL 分隔；重命名输出 `R<score>\0old\0new\0`；验证：换行文件名与非 UTF-8 文件名可逐字节还原。
- [x] 2.3 非 `-z` 输出保持原样；更新 `docs/cli.md` 与规格。

## 3. 二进制判定与管道

- [x] 3.1 二进制判定改为仅看前 8000 字节的 NUL；非 UTF-8 文本按 lossy 文本 diff；验证：Latin-1 文本产生逐行补丁，NUL 文件仍提示 binary。
- [x] 3.2 Unix 启动时恢复 `SIGPIPE` 默认行为；验证：`show` 大文件接 `head` 时退出码 141、stderr 为空，集成测试断言无 panic。
- [x] 3.3 在 `docs/architecture.md` 与规格中记录判定语义。

## 4. 验证与发布

- [x] 4.1 `cargo fmt --all --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` 全绿（210 个测试）。
- [x] 4.2 版本升级到 0.2.0，补 `CHANGELOG.md`，更新 `docs/spec-coverage.md` 的测试数字。
- [ ] 4.3 打标签 `v0.2.0` 并推送（推送由发布者执行）。

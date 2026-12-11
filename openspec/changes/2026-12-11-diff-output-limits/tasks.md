# Tasks

## 1. 实现

- [x] 1.1 `diff` 增加 `--max-files` 与 `--max-bytes`（≥ 1，0 由 clap 拒绝）；验证：`--max-files 0`、`--max-bytes 0` 退出码 2。
- [x] 1.2 在重命名检测与路径过滤之后、渲染之前应用文件上限；验证：3 个变更加 `--max-files 1` 只输出 1 个文件。
- [x] 1.3 补丁按行截断，名称/统计按完整记录截断；验证：输出长度不超过上限且以换行/记录边界结束。
- [x] 1.4 截断告警写到 stderr，不改变退出码；验证：未触发时 stderr 为空，`--exit-code` 在截断时仍为 1。
- [x] 1.5 文档：`docs/cli.md`、README、规格与 CHANGELOG。

## 2. 验证与发布

- [x] 2.1 `cargo fmt --all --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` 全绿（215 个测试）。
- [x] 2.2 版本升级到 0.3.0，更新 `docs/spec-coverage.md` 的测试/场景数字。
- [ ] 2.3 打标签 `v0.3.0` 并推送。

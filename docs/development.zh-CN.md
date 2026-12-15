# 开发

[English](development.md) · **简体中文**

## 环境要求

- Rust 1.89 或更高版本。
- 构建 fodelta 本身不需要 Node.js、Git 或其他外部工具。
- CI 覆盖 Linux、macOS 与 Windows。

## 构建与测试

```bash
cargo build --release
cargo test --all-targets
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo bench --bench diff -- --quick
cargo bench --bench status -- --quick
```

`cargo test --all-targets` 也会编译 benchmark target。release profile 使用 thin LTO、单个
codegen unit，并去掉符号。

## 项目结构

```text
src/
├── cli.rs        参数解析与命令分发
├── repo/         仓库发现、初始化、配置、引用、锁、Git 排除
├── odb/          对象编码、对象库、tree、commit
├── worktree/     扫描、状态、stat-cache、恢复
├── history/      提交、log、show、revparse、rollback、tree map
├── diff/         树 diff、文本 diff、渲染
├── safety.rs     安全快照
├── maintenance/  gc、fsck、可达性
├── filter.rs     自动打点的严格快照视图
├── ignore.rs     .gitignore 诊断
└── util/         原子写、路径、时间、十六进制
tests/            集成测试（init、status、commit、diff 等）
benches/          criterion 基准
scripts/          e2e、性能、musl 与发布辅助脚本
docs/             用户与贡献者文档
openspec/         提案、设计、任务与规格
```

核心逻辑在库中，CLI 只做参数解析与退出码映射；`src/lib.rs` 是公开入口，`src/main.rs` 保持
很薄，因此仓库、对象库、扫描与 diff 都可以在没有终端的情况下测试。

## 发布

用户可见的变更写入 `CHANGELOG.md`，并遵循 [AGENTS.md](../AGENTS.md)：英文在前、中文在后、
简洁且面向用户。发版时把 `Unreleased` 改成版本段，更新 `Cargo.toml`/`Cargo.lock`，提交
`chore(release): x.y.z`，并打 `vx.y.z` tag。

推送 tag 会触发 `.github/workflows/release.yml`。签名、公证与所需 secrets 见
[release.zh-CN.md](release.zh-CN.md)。tag 必须指向 `Cargo.toml` 版本与之一致的 commit；
workflow 会拒绝不一致的 tag，并在构建前先跑测试。

## 文档

- `README.zh-CN.md` 是中文首页，英文默认版本是 `README.md`。
- `docs/` 下每个用户文档都有英文 `X.md` 与中文 `X.zh-CN.md`，顶部互相链接；默认英文。
- 同一次改动要同时更新两种语言。
- README 只保留出发点、核心架构、安装和使用；项目结构与贡献者细节放在本文档。

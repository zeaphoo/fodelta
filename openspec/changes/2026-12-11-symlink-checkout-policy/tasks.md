# Tasks

## 1. 配置与探测

- [x] 1.1 新增 `core.symlinks`（默认 `true`，旧配置缺键时按 `true` 读取），加入 `config` 的键表、读取与设置。
- [x] 1.2 `init` 在 `.fodelta/` 中探测创建链接的能力并写入配置；验证：Unix 上探测为 true，集成测试覆盖配置读写。

## 2. 落盘

- [x] 2.1 `core.symlinks=true`：恢复真实链接；Windows 使用 `symlink_file`/`symlink_dir`，失败时提示 Developer Mode 或改为 `false`。
- [x] 2.2 `core.symlinks=false`：恢复为内容为目标文本的普通文件；验证：Unix 模拟测试断言不是 symlink 且内容一致。

## 3. 比较与提交

- [x] 3.1 扫描后把"HEAD 为 120000、工作区为普通文件"的条目标记为 fallback；`status`/`diff`/`safety` 使用其树模式。
- [x] 3.2 差异渲染在工作区侧遇到 fallback 时读取普通文件字节；验证：内容变化输出 `M link` 与 120000 补丁。
- [x] 3.3 提交保持 `120000`，stat-cache 使用真实元数据；验证：提交后 `show HEAD` 仍含 120000，`status` 干净。

## 4. 验证

- [x] 4.1 `cargo fmt --all --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --all-targets` 全绿（223 个测试）。
- [x] 4.2 在 Linux 上模拟 `core.symlinks=false` 覆盖落盘、状态、diff、提交；Windows 分支通过 `x86_64-pc-windows-msvc` 目标片段类型检查。
- [ ] 4.3 在真实 Windows 上开启 Developer Mode 验证原生链接创建（本环境不可执行）。
- [ ] 4.4 提交与打版本（按当前要求暂缓）。

# 发布与签名

`.github/workflows/release.yml` 在推送 `vX.Y.Z` 标签时构建并发布：

| 平台 | 产物 |
|---|---|
| Linux x86_64（musl 静态） | `fodelta-<version>-x86_64-unknown-linux-musl.tar.gz` |
| Linux arm64（musl 静态） | `fodelta-<version>-aarch64-unknown-linux-musl.tar.gz` |
| macOS arm64 | `fodelta-<version>-aarch64-apple-darwin.pkg` |
| macOS x86_64 | `fodelta-<version>-x86_64-apple-darwin.pkg` |
| Windows x64 | `fodelta-<version>-x86_64-pc-windows-msvc.zip` |
| 校验和 | `SHA256SUMS` |

推送标签会自动构建并发布。也可以在 GitHub 的 **Actions → Release → Run workflow** 里填写
已有标签，把 `publish` 留空（false）只构建 artifacts、不创建 Release，用来先验证签名和公证。

workflow 在构建前检查 `Cargo.toml` 的版本与标签一致；不一致直接失败。它还会先跑一次
`cargo test --locked --all-targets`，所以标签即使打早了也不会发布未通过测试的代码。
Linux arm64 使用 `cross`（Docker 中的 musl 工具链）；如果 runner 的 `cross` 镜像落后于
`rust-version`，可以改用 GitHub 的 `ubuntu-24.04-arm` 原生 runner。

## 本地验证

```bash
cargo build --release --locked --target aarch64-apple-darwin
VERSION=0.4.0 ./scripts/release-macos.sh aarch64-apple-darwin
```

脚本需要当前 keychain 里有 `Developer ID Application` 与 `Developer ID Installer` 身份，
以及下面的公证凭据。适合在真实 Mac 上排查签名问题。

## 必需的 GitHub Secrets

| Secret | 用途 |
|---|---|
| `MAC_APP_CERT_P12_BASE64` | `Developer ID Application` 证书 + 私钥导出的 `.p12`，base64。也接受 pi-star 使用的 `MAC_CERT_P12_BASE64` |
| `MAC_APP_CERT_PASSWORD` | 上面的 `.p12` 密码。也接受 `MAC_CERT_PASSWORD` |
| `MAC_INSTALLER_CERT_P12_BASE64` | `Developer ID Installer` 证书 + 私钥的 `.p12`，base64。如果 Application 的 p12 里同时包含 Installer 身份，也可省略（workflow 会回退到 `MAC_CERT_P12_BASE64`） |
| `MAC_INSTALLER_CERT_PASSWORD` | 上面的 `.p12` 密码；可回退到 `MAC_CERT_PASSWORD` |
| `MAC_NOTARY_API_KEY_ID` | App Store Connect API Key 的 Key ID |
| `MAC_NOTARY_API_ISSUER_ID` | App Store Connect API Key 的 Issuer ID |
| `MAC_NOTARY_API_KEY_P8_BASE64` | API Key 的 `.p8` 文件内容，base64 |

可选：

| Secret | 用途 |
|---|---|
| `MAC_SIGN_IDENTITY` | 有多个 Application 证书时显式指定，例如 `Developer ID Application: Name (TEAMID)` |
| `MAC_INSTALLER_IDENTITY` | 有多个 Installer 证书时显式指定 |
| `APPLE_ID` / `APPLE_TEAM_ID` / `APPLE_APP_SPECIFIC_PASSWORD` | 不使用 API Key 时的备用公证凭据 |

## 准备证书

1. 加入 Apple Developer Program（付费）。
2. 在 Apple Developer 后台创建：
   - `Developer ID Application`（签名命令行二进制）；
   - `Developer ID Installer`（签名 `.pkg`）。
3. 下载并安装到本机 Keychain。
4. 在“钥匙串访问 → 我的证书”里选中证书及其私钥，导出为 `.p12` 并设置密码：
   ```bash
   base64 -i DeveloperIDApplication.p12 | pbcopy
   ```
   粘到 `MAC_APP_CERT_P12_BASE64`；Installer 证书同理。

## 准备公证 API Key

1. App Store Connect → Users and Access → Integrations → App Store Connect API → Team Keys。
2. 生成一个 Key，角色至少为 Developer；下载 `.p8`（只可下载一次）。
3. 记录 Key ID 与 Issuer ID。
4. 把 `.p8` 内容转成 base64：
   ```bash
   base64 -i AuthKey_XXXXXX.p8 | pbcopy
   ```
   粘到 `MAC_NOTARY_API_KEY_P8_BASE64`。

`scripts/release-macos.sh` 也支持 `MAC_NOTARY_API_KEY_P8` 直接指向本地 `.p8` 文件，便于在
Mac 上手工发布。

## macOS 产物

`.pkg` 安装到 `/usr/local/bin/fodelta`：

```bash
sudo installer -pkg fodelta-<version>-aarch64-apple-darwin.pkg -target /
fodelta --version
```

卸载：

```bash
sudo rm /usr/local/bin/fodelta
```

发布前脚本会：

1. 用 `Developer ID Application` 给二进制签名（hardened runtime + timestamp）；
2. 用 `Developer ID Installer` 签 `.pkg`；
3. `notarytool submit --wait`；
4. `stapler staple` + `stapler validate`；
5. `spctl -a -vv -t install` 验收。

因为裸二进制放进 `.tar.gz`/`.zip` 无法 staple，macOS 统一发 `.pkg`。

## Windows

当前只构建 zip，不签 Authenticode；用户首次运行可能出现 SmartScreen 提示。需要消除时再配置
OV/EV 证书或 Azure Trusted Signing。

## 与 pi-star 集成

pi-star 的 macOS 打包脚本会先给 `Contents` 下所有 Mach-O 内层二进制签名，再签外层 `.app`，
最后对整个 `.app`/`.dmg` 公证并钉票。因此：

- **不需要**单独为 fodelta 再走一次公证；
- 需要把 fodelta 放进 `pi-runtime/bin`，并确保它和 pi-star 的架构一致；
- pi-star 每次发布时，外层 `.app` 会重新签名和公证，fodelta 作为嵌套代码被一起覆盖；
- 只有“独立下载 fodelta 发布包”的用户才需要这里的 `.pkg` 公证。

# Release and signing

**English** · [简体中文](release.zh-CN.md)

`.github/workflows/release.yml` builds and publishes when a `vX.Y.Z` tag is pushed:

| Platform | Artifact |
|---|---|
| Linux x86_64 (static musl) | `fodelta-<version>-x86_64-unknown-linux-musl.tar.gz` |
| Linux arm64 (static musl) | `fodelta-<version>-aarch64-unknown-linux-musl.tar.gz` |
| macOS arm64 | `fodelta-<version>-aarch64-apple-darwin.tar.gz` |
| macOS x86_64 | `fodelta-<version>-x86_64-apple-darwin.tar.gz` |
| Windows x64 | `fodelta-<version>-x86_64-pc-windows-msvc.zip` |
| Windows arm64 | `fodelta-<version>-aarch64-pc-windows-msvc.zip` |
| Checksums | `SHA256SUMS` |

Pushing a tag builds and publishes automatically. You can also open **Actions → Release → Run
workflow**, enter an existing tag and leave `publish` unchecked to build the artifacts without
creating a Release, which is useful for testing signing and notarization first.

The workflow checks that `Cargo.toml` and the tag agree; a mismatch fails. It also runs
`cargo test --locked --all-targets` before building, so an early tag cannot publish untested code.
Release notes come from the matching `CHANGELOG.md` section; an empty section fails the release.
Linux arm64 uses `cross` (a musl toolchain in Docker). If the `cross` image lags behind
`rust-version`, switch that job to GitHub's native `ubuntu-24.04-arm` runner.

## Local check

```bash
cargo build --release --locked --target aarch64-apple-darwin
VERSION=0.3.2 ./scripts/release-macos.sh aarch64-apple-darwin
```

The script needs a `Developer ID Application` identity in the current keychain and the notarization
credentials below. It is intended for debugging signing on a real Mac.

## Required GitHub secrets

| Secret | Purpose |
|---|---|
| `MAC_APP_CERT_P12_BASE64` | `Developer ID Application` certificate and private key as a `.p12`, base64. `MAC_CERT_P12_BASE64` (used by pi-star) is also accepted |
| `MAC_APP_CERT_PASSWORD` | Password for that `.p12`. `MAC_CERT_PASSWORD` is also accepted |
| `MAC_NOTARY_API_KEY_ID` | App Store Connect API Key ID |
| `MAC_NOTARY_API_ISSUER_ID` | App Store Connect API Key Issuer ID |
| `MAC_NOTARY_API_KEY_P8_BASE64` | The API Key `.p8` file contents, base64 |

Optional:

| Secret | Purpose |
|---|---|
| `MAC_SIGN_IDENTITY` | Pick a specific Application identity when several exist, e.g. `Developer ID Application: Name (TEAMID)` |
| `APPLE_ID` / `APPLE_TEAM_ID` / `APPLE_APP_SPECIFIC_PASSWORD` | Alternative notarization credentials when not using an API key |

## Prepare the certificate

1. Join the Apple Developer Program (paid).
2. In the Apple Developer portal, create a **Developer ID Application** certificate for signing
   command-line binaries.
3. Download and install it in the local keychain.
4. In Keychain Access → My Certificates, select the certificate and its private key, export a
   `.p12` with a password, then:
   ```bash
   base64 -i DeveloperIDApplication.p12 | pbcopy
   ```
   Paste it into `MAC_APP_CERT_P12_BASE64`.

## Prepare the notarization API key

1. App Store Connect → Users and Access → Integrations → App Store Connect API → Team Keys.
2. Create a key with at least the Developer role and download the `.p8` (only downloadable once).
3. Note the Key ID and Issuer ID.
4. Base64-encode the `.p8`:
   ```bash
   base64 -i AuthKey_XXXXXX.p8 | pbcopy
   ```
   Paste it into `MAC_NOTARY_API_KEY_P8_BASE64`.

`scripts/release-macos.sh` also accepts `MAC_NOTARY_API_KEY_P8` pointing at a local `.p8` file for
manual releases on a Mac.

## macOS artifact

The artifact is `fodelta-<version>-<target>.tar.gz`, containing the signed `fodelta` plus both READMEs, `docs/`, CHANGELOG and LICENSE:

```bash
tar -xzf fodelta-<version>-aarch64-apple-darwin.tar.gz
sudo install -m 755 fodelta-<version>-aarch64-apple-darwin/fodelta /usr/local/bin/
fodelta --version
```

The release script:

1. signs the binary with `Developer ID Application` (hardened runtime + timestamp);
2. packs the same content into a temporary zip and submits it with `notarytool submit --wait`;
3. writes the final `.tar.gz` from the same content.

A bare Mach-O cannot carry a stapled notarization ticket, so neither the zip nor the tar.gz embeds
one; Gatekeeper checks online on first launch. With normal network access it allows the binary. If
it is blocked, or Apple's service is unavailable, users can run:

```bash
xattr -d com.apple.quarantine ./fodelta
```

For a fully offline, warning-free install, switch to a signed and notarized `.pkg` (which needs an
additional Developer ID Installer certificate), or recommend Homebrew / `cargo install`.

## Windows

The workflow builds x64 and arm64 zips only and does not sign with Authenticode, so SmartScreen may
warn on first launch. Configure an OV/EV certificate or Azure Trusted Signing later if needed.

## Integration with pi-star

pi-star's macOS packaging script signs every nested Mach-O under `Contents` first, then signs the
outer `.app`, and finally notarizes and staples the `.app`/`.dmg`. Therefore:

- fodelta does **not** need a separate notarization when bundled;
- put fodelta in `pi-runtime/bin` and make sure its architecture matches pi-star's;
- every pi-star release re-signs and re-notarizes the outer app, covering the nested fodelta binary;
- the macOS signing and notarization here matter only for users who download fodelta directly.

#!/usr/bin/env bash
# Build, sign, package, notarize and staple one macOS fodelta binary.
#
# Usage:
#   VERSION=0.4.0 ./scripts/release-macos.sh aarch64-apple-darwin
#   VERSION=0.4.0 MAC_SIGN_IDENTITY="Developer ID Application: ..." \
#     MAC_INSTALLER_IDENTITY="Developer ID Installer: ..." \
#     ./scripts/release-macos.sh x86_64-apple-darwin
#
# Signing identities must be in the current keychain. Notarization credentials:
#   MAC_NOTARY_API_KEY_ID + MAC_NOTARY_API_ISSUER_ID +
#   MAC_NOTARY_API_KEY_P8_BASE64 (or MAC_NOTARY_API_KEY_P8 pointing at a file)
# or
#   APPLE_ID + APPLE_TEAM_ID + APPLE_APP_SPECIFIC_PASSWORD
#
# The pkg installs /usr/local/bin/fodelta, is signed with Developer ID Installer,
# notarized, stapled, and checked with spctl. A signed bare binary inside a tar
# or zip cannot be stapled, which is why the macOS artifact is a pkg.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${1:-}"
VERSION="${VERSION:-}"
DIST_DIR="${DIST_DIR:-$ROOT/dist}"
APP_IDENTITY="${MAC_SIGN_IDENTITY:-}"
INSTALLER_IDENTITY="${MAC_INSTALLER_IDENTITY:-}"

fail() {
    printf 'release-macos: %s\n' "$*" >&2
    exit 1
}

[[ "$(uname -s)" == "Darwin" ]] || fail "only runs on macOS"
[[ -n "$TARGET" ]] || fail "usage: $0 <target-triple>"
[[ -n "$VERSION" ]] || fail "VERSION is required"
for command in base64 codesign pkgbuild pkgutil productsign security spctl xcrun; do
    command -v "$command" >/dev/null 2>&1 || fail "missing command: $command"
done

BIN="$ROOT/target/$TARGET/release/fodelta"
[[ -f "$BIN" ]] || fail "missing $BIN (build the target first)"

resolve_app_identity() {
    if [[ -n "$APP_IDENTITY" ]]; then
        security find-identity -v -p codesigning 2>/dev/null |
            grep -F "\"$APP_IDENTITY\"" >/dev/null ||
            fail "MAC_SIGN_IDENTITY not found in the keychain: $APP_IDENTITY"
        return
    fi
    APP_IDENTITY="$(security find-identity -v -p codesigning 2>/dev/null |
        sed -n 's/.*"\(Developer ID Application[^"]*\)".*/\1/p' | head -n1)"
    [[ -n "$APP_IDENTITY" ]] || fail "no Developer ID Application identity in the keychain"
}

resolve_installer_identity() {
    if [[ -n "$INSTALLER_IDENTITY" ]]; then
        security find-identity -v 2>/dev/null |
            grep -F "\"$INSTALLER_IDENTITY\"" >/dev/null ||
            fail "MAC_INSTALLER_IDENTITY not found in the keychain: $INSTALLER_IDENTITY"
        return
    fi
    INSTALLER_IDENTITY="$(security find-identity -v 2>/dev/null |
        sed -n 's/.*"\(Developer ID Installer[^"]*\)".*/\1/p' | head -n1)"
    [[ -n "$INSTALLER_IDENTITY" ]] || fail "no Developer ID Installer identity in the keychain"
}

resolve_app_identity
resolve_installer_identity

echo "target:    $TARGET"
echo "app:       $APP_IDENTITY"
echo "installer: $INSTALLER_IDENTITY"

# A hardened, timestamped signature is required for notarization. Re-sign after
# copying so the payload carries a signature for its final path.
codesign --force --options runtime --timestamp --sign "$APP_IDENTITY" "$BIN"
codesign --verify --strict --verbose=2 "$BIN"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/fodelta-macos.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

PAYLOAD="$WORK/payload"
mkdir -p "$PAYLOAD/usr/local/bin"
cp "$BIN" "$PAYLOAD/usr/local/bin/fodelta"
chmod 755 "$PAYLOAD/usr/local/bin/fodelta"
codesign --force --options runtime --timestamp --sign "$APP_IDENTITY" \
    "$PAYLOAD/usr/local/bin/fodelta"
codesign --verify --strict --verbose=2 "$PAYLOAD/usr/local/bin/fodelta"

mkdir -p "$DIST_DIR"
PKG="$DIST_DIR/fodelta-${VERSION}-${TARGET}.pkg"
UNSIGNED="$WORK/fodelta-unsigned.pkg"
COPYFILE_DISABLE=1 pkgbuild \
    --root "$PAYLOAD" \
    --identifier "com.zeaphoo.fodelta" \
    --version "$VERSION" \
    --install-location "/" \
    --ownership recommended \
    "$UNSIGNED"
productsign --timestamp --sign "$INSTALLER_IDENTITY" "$UNSIGNED" "$PKG"
pkgutil --check-signature "$PKG"

notary_args=()
if [[ -n "${MAC_NOTARY_API_KEY_ID:-}" || -n "${MAC_NOTARY_API_ISSUER_ID:-}" ||
    -n "${MAC_NOTARY_API_KEY_P8:-}" || -n "${MAC_NOTARY_API_KEY_P8_BASE64:-}" ]]; then
    [[ -n "${MAC_NOTARY_API_KEY_ID:-}" ]] || fail "missing MAC_NOTARY_API_KEY_ID"
    [[ -n "${MAC_NOTARY_API_ISSUER_ID:-}" ]] || fail "missing MAC_NOTARY_API_ISSUER_ID"
    KEY_FILE="${MAC_NOTARY_API_KEY_P8:-}"
    if [[ -z "$KEY_FILE" ]]; then
        [[ -n "${MAC_NOTARY_API_KEY_P8_BASE64:-}" ]] ||
            fail "missing MAC_NOTARY_API_KEY_P8_BASE64"
        KEY_FILE="$WORK/notary-key.p8"
        (umask 077; printf '%s' "$MAC_NOTARY_API_KEY_P8_BASE64" | base64 -D >"$KEY_FILE")
    fi
    [[ -s "$KEY_FILE" ]] || fail "notary key is missing or empty: $KEY_FILE"
    grep -q 'BEGIN PRIVATE KEY' "$KEY_FILE" || fail "notary key is not a .p8 PEM"
    notary_args=(--key "$KEY_FILE" --key-id "$MAC_NOTARY_API_KEY_ID" --issuer "$MAC_NOTARY_API_ISSUER_ID")
elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" ]]; then
    notary_args=(--apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_SPECIFIC_PASSWORD")
else
    fail "no notarization credentials (set MAC_NOTARY_* or APPLE_ID/APPLE_TEAM_ID/APPLE_APP_SPECIFIC_PASSWORD)"
fi

echo "submitting for notarization: $PKG"
xcrun notarytool submit "$PKG" "${notary_args[@]}" \
    --wait --timeout "${NOTARY_TIMEOUT:-30m}"

# stapler talks to CloudKit; a successful notarization can still fail here with
# transient network errors. Retry the same way the pi-star release does.
staple_and_validate() {
    local attempt=1
    while [[ "$attempt" -le 5 ]]; do
        if xcrun stapler staple "$PKG" && xcrun stapler validate "$PKG"; then
            return 0
        fi
        echo "stapler failed (attempt $attempt/5); retrying in ${STAPLER_RETRY_DELAY:-15}s" >&2
        sleep "${STAPLER_RETRY_DELAY:-15}"
        attempt=$((attempt + 1))
    done
    return 1
}
staple_and_validate || fail "could not staple the notarization ticket to $PKG"

# An installable package is assessed with `-t install`; stapling makes this work
# without network access.
spctl -a -vv -t install "$PKG" || fail "Gatekeeper rejected $PKG"

echo "created $PKG"

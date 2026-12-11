#!/usr/bin/env bash
# Build, sign, notarize and package one macOS fodelta binary as a tar.gz.
#
# Usage:
#   VERSION=0.3.1 ./scripts/release-macos.sh aarch64-apple-darwin
#   VERSION=0.3.1 MAC_SIGN_IDENTITY="Developer ID Application: ..." \
#     ./scripts/release-macos.sh x86_64-apple-darwin
#
# Signing identity must be in the current keychain. Notarization credentials:
#   MAC_NOTARY_API_KEY_ID + MAC_NOTARY_API_ISSUER_ID +
#   MAC_NOTARY_API_KEY_P8_BASE64 (or MAC_NOTARY_API_KEY_P8 pointing at a file)
# or
#   APPLE_ID + APPLE_TEAM_ID + APPLE_APP_SPECIFIC_PASSWORD
#
# The distribution artifact is a tar.gz. A bare Mach-O cannot carry a stapled
# notarization ticket, so the binary is submitted inside a temporary zip and
# Gatekeeper checks the ticket online on first launch.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${1:-}"
VERSION="${VERSION:-}"
DIST_DIR="${DIST_DIR:-$ROOT/dist}"
APP_IDENTITY="${MAC_SIGN_IDENTITY:-}"

fail() {
    printf 'release-macos: %s\n' "$*" >&2
    exit 1
}

[[ "$(uname -s)" == "Darwin" ]] || fail "only runs on macOS"
[[ -n "$TARGET" ]] || fail "usage: $0 <target-triple>"
[[ -n "$VERSION" ]] || fail "VERSION is required"
for command in base64 codesign ditto security spctl tar xcrun; do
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

resolve_app_identity
echo "target: $TARGET"
echo "app:    $APP_IDENTITY"

# A hardened, timestamped signature is required for notarization. Sign the
# final payload path as well, so the archive carries the signature it runs with.
codesign --force --options runtime --timestamp --sign "$APP_IDENTITY" "$BIN"
codesign --verify --strict --verbose=2 "$BIN"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/fodelta-macos.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/fodelta-${VERSION}-${TARGET}"
mkdir -p "$STAGE"
cp "$BIN" "$STAGE/fodelta"
cp "$ROOT/README.md" "$ROOT/README.zh-CN.md" "$ROOT/CHANGELOG.md" "$ROOT/LICENSE" "$STAGE/"
cp -R "$ROOT/docs" "$STAGE/"
chmod 755 "$STAGE/fodelta"
codesign --force --options runtime --timestamp --sign "$APP_IDENTITY" "$STAGE/fodelta"
codesign --verify --strict --verbose=2 "$STAGE/fodelta"

# notarytool accepts zip archives; a tar.gz is the artifact users download.
ZIP="$WORK/fodelta.zip"
ditto -c -k --keepParent "$STAGE" "$ZIP"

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

echo "submitting for notarization: $ZIP"
xcrun notarytool submit "$ZIP" "${notary_args[@]}" \
    --wait --timeout "${NOTARY_TIMEOUT:-30m}"

mkdir -p "$DIST_DIR"
TARBALL="$DIST_DIR/fodelta-${VERSION}-${TARGET}.tar.gz"
tar -czf "$TARBALL" -C "$WORK" "$(basename "$STAGE")"

# A bare executable cannot be stapled, so a local assessment can need the
# online ticket. Report it as a warning; notarization already succeeded.
if ! spctl -a -vv -t execute "$STAGE/fodelta" >"$WORK/spctl.out" 2>&1; then
    echo "warning: Gatekeeper did not accept the standalone binary offline." >&2
    echo "         The first launch may need an online notarization check." >&2
    sed 's/^/         /' "$WORK/spctl.out" >&2
fi

echo "created $TARBALL"

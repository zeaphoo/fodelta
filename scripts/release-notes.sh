#!/usr/bin/env bash
# Print the CHANGELOG section for one released version.
#
# Usage: ./scripts/release-notes.sh 0.3.1 > release-notes.md
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${1:-}"

if [[ -z "$VERSION" ]]; then
    echo "usage: $0 <version>" >&2
    exit 2
fi

heading="## [$VERSION]"
notes="$(awk -v heading="$heading" '
    index($0, heading " ") == 1 || $0 == heading { found = 1; next }
    found && /^## \[/ { exit }
    found {
        if (!started) {
            if ($0 == "") next
            started = 1
        }
        print
    }
' "$ROOT/CHANGELOG.md")"

if [[ -z "$notes" ]]; then
    echo "release-notes: no CHANGELOG section for $VERSION" >&2
    exit 1
fi

printf '%s\n' "$notes"

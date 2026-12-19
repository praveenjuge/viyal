#!/usr/bin/env bash
# Makes the Ed25519 key that signs Viyal's update manifest (latest.json).
#
#   scripts/setup-update-key.sh
#
# The secret half goes to the UPDATE_SIGNING_KEY secret on GitHub and to your login keychain
# (service "viyal-update-key") as a backup. The public half is written to
# crates/viyal-app/src/update-key.txt, which the app checks every manifest against.
# The secret is never printed. Run it once; running it again replaces the key, and apps built
# with the old public key will then refuse new updates.
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="praveenjuge/viyal"
PUB_FILE="crates/viyal-app/src/update-key.txt"
command -v rune-update-sign >/dev/null || { echo "Install rune-update-sign first (see .github/workflows/release.yml)" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
chmod 700 "$WORK"

rune-update-sign keygen --out "$WORK/seed" >"$WORK/out"
PUB_HEX="$(sed -n 's/^public_key_hex: //p' "$WORK/out")"
[ ${#PUB_HEX} -eq 64 ] || { echo "Couldn't read the public key" >&2; exit 1; }

echo "Saving a backup in your keychain..."
security add-generic-password -U -s viyal-update-key -a "$REPO" -w "$(tr -d '\n' <"$WORK/seed")"

echo "Setting UPDATE_SIGNING_KEY on ${REPO}..."
tr -d '\n' <"$WORK/seed" | gh secret set UPDATE_SIGNING_KEY -R "$REPO"

printf '%s\n' "$PUB_HEX" >"$PUB_FILE"
echo "Done. Public key written to $PUB_FILE"

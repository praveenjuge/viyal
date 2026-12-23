#!/usr/bin/env bash
# Makes the Ed25519 key that signs Viyal's update manifest (latest.json).
#
#   scripts/setup-update-key.sh
#
# The secret half goes to the UPDATE_SIGNING_KEY secret on GitHub and to your login keychain
# (service "viyal-update-key") as a backup. The public half is written to
# src/update/key.blood, which the app checks every manifest against.
# The secret is never printed. Run it once; running it again replaces the key, and apps built
# with the old public key will then refuse new updates.
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="praveenjuge/viyal"
PUB_FILE="src/update/key.blood"
command -v blood >/dev/null || { echo "Install Blood first (see README.md)" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
chmod 700 "$WORK"

blood build viyal.sign.main -o "$WORK/viyal-sign"
PUB_HEX="$("$WORK/viyal-sign" keygen "$WORK/seed")"
[ ${#PUB_HEX} -eq 64 ] || { echo "Couldn't read the public key" >&2; exit 1; }

echo "Saving a backup in your keychain..."
security add-generic-password -U -s viyal-update-key -a "$REPO" -w "$(tr -d '\n' <"$WORK/seed")"

echo "Setting UPDATE_SIGNING_KEY on ${REPO}..."
tr -d '\n' <"$WORK/seed" | gh secret set UPDATE_SIGNING_KEY -R "$REPO"

cat >"$PUB_FILE" <<KEY
/// The public half of the release signing key. \`scripts/setup-update-key.sh\` writes this file.
namespace viyal.update

pub const PUBLIC_KEY: str = "$PUB_HEX"
KEY
echo "Done. Public key written to $PUB_FILE"

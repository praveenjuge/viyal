#!/usr/bin/env bash
# Puts the Apple signing and notarizing secrets the release workflow needs into GitHub.
#
#   scripts/setup-signing.sh ~/Downloads/AuthKey_XXXXXXXXXX.p8 <issuer-id>
#
# It exports the "Developer ID Application" identity from your login keychain (macOS asks
# for your keychain password), keeps only that certificate and its key, wraps them in a
# .p12 with a fresh random password, and sets the secrets with `gh`. Nothing is printed.
set -euo pipefail

KEY_FILE="${1:?Usage: setup-signing.sh <AuthKey_ID.p8> <issuer-id>}"
ISSUER_ID="${2:?Usage: setup-signing.sh <AuthKey_ID.p8> <issuer-id>}"
REPO="praveenjuge/viyal"
SSL=/usr/bin/openssl

[ -f "$KEY_FILE" ] || { echo "No such key file: $KEY_FILE" >&2; exit 1; }
KEY_ID="$(basename "$KEY_FILE" .p8)"
KEY_ID="${KEY_ID#AuthKey_}"

IDENTITY="$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)"
[ -n "$IDENTITY" ] || { echo "No Developer ID Application identity in your keychain" >&2; exit 1; }

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
chmod 700 "$WORK"
ALL_PASS="$(uuidgen)"
P12_PASS="$(uuidgen)"

echo "Exporting signing identities (macOS may ask for your keychain password)..."
security export -k "$HOME/Library/Keychains/login.keychain-db" -t identities -f pkcs12 \
  -P "$ALL_PASS" -o "$WORK/all.p12" >/dev/null 2>&1
"$SSL" pkcs12 -in "$WORK/all.p12" -passin "pass:$ALL_PASS" -nodes -out "$WORK/all.pem" 2>/dev/null

# Keep just the Developer ID certificate and the key that shares its localKeyID.
python3 - "$WORK/all.pem" "$WORK" "$IDENTITY" <<'PY'
import re, sys
pem, work, identity = sys.argv[1], sys.argv[2], sys.argv[3]
blocks = re.findall(r"(Bag Attributes.*?-----END [A-Z ]+-----)", open(pem).read(), re.S)
def kid(b):
    m = re.search(r"localKeyID:\s*([0-9A-F ]+)", b)
    return m and m.group(1).strip()
cert = next(b for b in blocks if "CERTIFICATE" in b and identity in b)
key = next(b for b in blocks if "PRIVATE KEY" in b and kid(b) == kid(cert))
body = lambda b: b[b.index("-----BEGIN"):] + "\n"
open(f"{work}/cert.pem", "w").write(body(cert))
open(f"{work}/key.pem", "w").write(body(key))
PY

"$SSL" pkcs12 -export -in "$WORK/cert.pem" -inkey "$WORK/key.pem" -name "$IDENTITY" \
  -passout "pass:$P12_PASS" -out "$WORK/devid.p12" 2>/dev/null

echo "Setting secrets on ${REPO}..."
base64 -i "$WORK/devid.p12" | gh secret set APPLE_CERT_P12_BASE64 -R "$REPO"
printf '%s' "$P12_PASS" | gh secret set APPLE_CERT_PASSWORD -R "$REPO"
printf '%s' "$IDENTITY" | gh secret set APPLE_SIGN_IDENTITY -R "$REPO"
base64 -i "$KEY_FILE" | gh secret set APPLE_NOTARY_KEY_BASE64 -R "$REPO"
printf '%s' "$KEY_ID" | gh secret set APPLE_NOTARY_KEY_ID -R "$REPO"
printf '%s' "$ISSUER_ID" | gh secret set APPLE_NOTARY_ISSUER_ID -R "$REPO"
echo "Done. Releases will now be signed as \"$IDENTITY\" and notarized."

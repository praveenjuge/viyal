#!/usr/bin/env bash
# Installs the Blood version workspace.blood pins and the packages package.lock names, for CI.
# The installer checks its download against the release's SHA-256 sums.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="$(sed -n 's/.*toolchain: "\(.*\)".*/\1/p' workspace.blood)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
curl -fsSL -o "$WORK/install.sh" "https://raw.githubusercontent.com/anomalyco/blood/v$VERSION/tools/install/install.sh"
sh "$WORK/install.sh" --version "$VERSION"
if [ -n "${GITHUB_PATH:-}" ]; then echo "$HOME/.blood/bin" >>"$GITHUB_PATH"; fi
"$HOME/.blood/bin/blood" pkg fetch

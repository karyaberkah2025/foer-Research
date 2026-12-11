#!/usr/bin/env bash
set -euo pipefail
set +x
umask 077

repo="karyaberkah2025/foer-Research"
command -v gh >/dev/null 2>&1 || { echo "GitHub CLI (gh) is required." >&2; exit 2; }
gh auth status >/dev/null 2>&1 || { echo "Run gh auth login before provisioning the repository secret." >&2; exit 2; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
openssl rand -hex 32 > "$tmp/mizan-prod-seed"
chmod 600 "$tmp/mizan-prod-seed"
gh secret set MIZAN_PROD_KEY --repo "$repo" < "$tmp/mizan-prod-seed"
echo "MIZAN_PROD_KEY uploaded to GitHub Actions repository secrets."
echo "The seed was generated locally with OpenSSL and removed from the temporary directory."
echo "Do not print, commit, paste into chat, or add the seed to workflow logs."
echo "Review the public key fingerprint emitted by the A1.0 workflow before pinning it in a release."

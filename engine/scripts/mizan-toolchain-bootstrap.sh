#!/usr/bin/env bash
set -euo pipefail
set +x
umask 077

script_dir="$(cd "$(dirname "$0")" && pwd)"
engine_root="$(cd "$script_dir/.." && pwd)"
cd "$engine_root"
manifest="trust/trusted-toolchain.toml"
mkdir -p trust

if [[ -n "\${MIZAN_PROD_KEY-}" ]]; then
  export MIZAN_TOOLCHAIN_DEPLOYMENT_STATUS=PRODUCTION
else
  export MIZAN_TOOLCHAIN_DEPLOYMENT_STATUS=BOOTSTRAP_ONLY
fi

cargo run --locked --bin mizan-toolchain -- measure "$manifest"

if [[ -z "\${MIZAN_PROD_KEY-}" ]]; then
  message="MIZAN_PROD_KEY is not configured. A1.0 measured a BOOTSTRAP_ONLY inventory; no production signature was created."
  echo "::warning::$message"
  if [[ -n "\${GITHUB_STEP_SUMMARY-}" ]]; then
    printf '\n### A1.0 toolchain baseline\n\n- Status: BOOTSTRAP_ONLY\n- Production secret MIZAN_PROD_KEY: not configured\n- No private key was generated, written, or committed.\n- The measured inventory is retained as a CI artifact for initial baseline review.\n' >> "$GITHUB_STEP_SUMMARY"
  fi
  exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# MIZAN_PROD_KEY is a 32-byte Ed25519 seed encoded as 64 hex characters.
# The seed stays in GitHub Actions Secrets; the derived private key exists only in this job.
python3 - "$tmp/private.der" <<'PY'
import os, pathlib, sys
seed_hex = os.environ["MIZAN_PROD_KEY"]
if len(seed_hex) != 64:
    raise SystemExit("MIZAN_PROD_KEY must contain exactly 64 hexadecimal characters (32 bytes)")
try:
    seed = bytes.fromhex(seed_hex)
except ValueError as exc:
    raise SystemExit(f"MIZAN_PROD_KEY is not valid hex: {exc}")
if len(seed) != 32:
    raise SystemExit("MIZAN_PROD_KEY must decode to exactly 32 bytes")
der = bytes.fromhex("302e020100300506032b657004220420") + seed
pathlib.Path(sys.argv[1]).write_bytes(der)
PY
chmod 600 "$tmp/private.der"
openssl pkey -inform DER -in "$tmp/private.der" -out "$tmp/private.pem"
chmod 600 "$tmp/private.pem"
openssl pkey -in "$tmp/private.pem" -pubout -out trust/trusted-toolchain.pub.pem
openssl pkeyutl -sign -rawin -inkey "$tmp/private.pem" -in "$manifest" -out "$tmp/signature.bin"
openssl pkeyutl -verify -rawin -pubin -inkey trust/trusted-toolchain.pub.pem -in "$manifest" -sigfile "$tmp/signature.bin"
python3 - "$tmp/signature.bin" "$manifest.sig" <<'PY'
import pathlib, sys
signature = pathlib.Path(sys.argv[1]).read_bytes()
if len(signature) != 64:
    raise SystemExit(f"Ed25519 signature length is {len(signature)}, expected 64")
pathlib.Path(sys.argv[2]).write_text(signature.hex() + "\n", encoding="ascii")
PY
fingerprint="$(openssl pkey -pubin -in trust/trusted-toolchain.pub.pem -outform DER | sha256sum | awk '{print $1}')"
echo "Created Ed25519-signed production baseline candidate; public-key SHA-256 fingerprint: $fingerprint"
if [[ -n "\${GITHUB_STEP_SUMMARY-}" ]]; then
  printf '\n### A1.0 toolchain baseline\n\n- Status: PRODUCTION_CANDIDATE_SIGNED_PENDING_RELEASE_PIN\n- Ed25519 public-key SHA-256 fingerprint: %s\n- Detached signature: trust/trusted-toolchain.toml.sig\n- Private seed and derived private key were confined to the CI temporary directory and removed at job exit.\n- The public key must be independently reviewed and pinned in a release before runtime verification can return PASS.\n' "$fingerprint" >> "$GITHUB_STEP_SUMMARY"
fi

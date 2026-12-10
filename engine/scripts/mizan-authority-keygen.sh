#!/usr/bin/env bash
set -euo pipefail
umask 077

OPENSSL=/usr/bin/openssl
if [[ ! -x "$OPENSSL" ]]; then
  echo "OpenSSL is required at $OPENSSL" >&2
  exit 1
fi

DEST="${MIZAN_KEY_DIR:-$HOME/.config/mizan/authority}"
PRIVATE="$DEST/human-authority-ed25519-private.pem"
PUBLIC="$DEST/human-authority-ed25519-public.pem"

if [[ -e "$PRIVATE" || -e "$PUBLIC" ]]; then
  echo "Refusing to overwrite an existing MIZAN authority keypair in $DEST" >&2
  exit 1
fi

mkdir -p "$DEST"
chmod 700 "$DEST"
"$OPENSSL" genpkey -algorithm ED25519 -aes-256-cbc -out "$PRIVATE"
chmod 600 "$PRIVATE"
"$OPENSSL" pkey -in "$PRIVATE" -pubout -out "$PUBLIC"
chmod 644 "$PUBLIC"

echo "MIZAN Ed25519 authority keypair created."
echo "PRIVATE KEY (keep offline; never upload/share): $PRIVATE"
echo "PUBLIC KEY (safe to provide to MIZAN owner for pinning): $PUBLIC"
"$OPENSSL" pkey -pubin -in "$PUBLIC" -outform DER | sha256sum

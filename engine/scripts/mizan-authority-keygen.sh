#!/usr/bin/env bash
set -euo pipefail
umask 077

OPENSSL="${MIZAN_OPENSSL_BIN:-$(command -v openssl || true)}"
if [[ -z "$OPENSSL" || ! -x "$OPENSSL" ]]; then
  echo "OpenSSL is required; install it or set MIZAN_OPENSSL_BIN." >&2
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

if [[ -n "${MIZAN_KEY_PASSPHRASE:-}" ]]; then
  PASSPHRASE="$MIZAN_KEY_PASSPHRASE"
  unset MIZAN_KEY_PASSPHRASE
else
  read -r -s -p "Enter a strong passphrase for the MIZAN private key: " PASSPHRASE
  printf '\n'
fi
if [[ "${#PASSPHRASE}" -lt 16 ]]; then
  echo "Passphrase must contain at least 16 characters." >&2
  exit 1
fi

PASS_FILE="$(mktemp "$DEST/.mizan-passphrase.XXXXXX")"
chmod 600 "$PASS_FILE"
trap 'rm -f "$PASS_FILE"; unset PASSPHRASE' EXIT
printf '%s' "$PASSPHRASE" > "$PASS_FILE"

"$OPENSSL" genpkey -algorithm ED25519 -aes-256-cbc -pass file:"$PASS_FILE" -out "$PRIVATE"
chmod 600 "$PRIVATE"
"$OPENSSL" pkey -in "$PRIVATE" -passin file:"$PASS_FILE" -pubout -out "$PUBLIC"
chmod 644 "$PUBLIC"

rm -f "$PASS_FILE"
trap - EXIT
unset PASSPHRASE

echo "MIZAN Ed25519 authority keypair created."
echo "PRIVATE KEY (encrypted; keep offline; never upload/share): $PRIVATE"
echo "PUBLIC KEY (safe to share and pin in MIZAN): $PUBLIC"
printf '\n--- PUBLIC KEY PEM BEGIN ---\n'
cat "$PUBLIC"
printf '\n--- PUBLIC KEY PEM END ---\n'
"$OPENSSL" pkey -pubin -in "$PUBLIC" -outform DER | "$OPENSSL" dgst -sha256

#!/usr/bin/env bash
# Publish and verify MIZAN checkpoints in an S3 Object Lock COMPLIANCE bucket.
# The remote object log is the monotonic anchor; SQLite and GitHub are not.
set -euo pipefail
umask 077

usage() {
  echo "Usage: MIZAN_WORM_BUCKET=<bucket> MIZAN_WORM_PUBLIC_KEY=<public.pem> MIZAN_WORM_PRIVATE_KEY=<private.pem> MIZAN_WORM_RETENTION_DAYS=<days> $0 publish|verify" >&2
  exit 2
}
[[ $# -eq 1 ]] || usage
ACTION="$1"
[[ "$ACTION" == "publish" || "$ACTION" == "verify" ]] || usage

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUCKET="${MIZAN_WORM_BUCKET:-}"
PREFIX="${MIZAN_WORM_PREFIX:-mizan/ledger-checkpoints}"
PUBLIC_KEY="${MIZAN_WORM_PUBLIC_KEY:-}"
PRIVATE_KEY="${MIZAN_WORM_PRIVATE_KEY:-}"
RETENTION_DAYS="${MIZAN_WORM_RETENTION_DAYS:-}"
AWS_BIN="${MIZAN_AWS_BIN:-aws}"
OPENSSL_BIN="${MIZAN_OPENSSL_BIN:-openssl}"

[[ -n "$BUCKET" && -n "$PUBLIC_KEY" && -r "$PUBLIC_KEY" ]] || usage
if [[ "$ACTION" == "publish" ]]; then
  [[ -n "$PRIVATE_KEY" && -r "$PRIVATE_KEY" ]] || usage
  [[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]] && (( RETENTION_DAYS >= 365 )) || {
    echo "Set MIZAN_WORM_RETENTION_DAYS explicitly (integer, minimum 365); COMPLIANCE retention cannot be shortened." >&2; exit 2;
  }
fi
command -v "$AWS_BIN" >/dev/null 2>&1 || { echo "AWS CLI not found: $AWS_BIN" >&2; exit 2; }
command -v "$OPENSSL_BIN" >/dev/null 2>&1 || { echo "OpenSSL not found: $OPENSSL_BIN" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "python3 is required" >&2; exit 2; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
LOCAL="$TMP/local-checkpoint.json"
ENVELOPE="$TMP/envelope.json"
SIGBIN="$TMP/signature.bin"
REMOTE="$TMP/latest.json"

die() { echo "MIZAN WORM anchor: $*" >&2; exit 1; }

assert_bucket_lock() {
  local lock version
  lock="$("$AWS_BIN" s3api get-object-lock-configuration --bucket "$BUCKET" --output json)" || die "cannot read S3 Object Lock configuration"
  python3 - "$ACTION" "$RETENTION_DAYS" <<<"$lock" <<'PY'
import json,sys
d=json.load(sys.stdin)["ObjectLockConfiguration"]
assert d.get("ObjectLockEnabled")=="Enabled"
default=d.get("Rule",{}).get("DefaultRetention",{})
assert default.get("Mode")=="COMPLIANCE"
days=int(default.get("Days",0))
assert days>=365
if sys.argv[1]=="publish":
    assert days==int(sys.argv[2]), "publish retention must match the bucket's immutable default retention"
PY
  [[ $? -eq 0 ]] || die "bucket must have COMPLIANCE default retention of at least 365 days, matching the requested publish retention"
  version="$("$AWS_BIN" s3api get-bucket-versioning --bucket "$BUCKET" --output json)" || die "cannot read bucket versioning"
  python3 -c 'import json,sys; assert json.load(sys.stdin).get("Status")=="Enabled"' <<<"$version"     || die "bucket versioning must be Enabled"
}

latest_key() {
  local listing
  listing="$("$AWS_BIN" s3api list-objects-v2 --bucket "$BUCKET" --prefix "$PREFIX/" --output json)"     || die "cannot list remote checkpoint anchors"
  python3 -c 'import json,sys; d=json.load(sys.stdin); keys=sorted(x["Key"] for x in d.get("Contents",[]) if x["Key"].endswith(".json")); print(keys[-1] if keys else "")' <<<"$listing"
}

decode_and_verify_envelope() {
  local envelope="$1" output="$2"
  python3 - "$envelope" "$output" <<'PY'
import json, pathlib, sys
env=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
assert env.get("format") == "MIZAN-S3-WORM-CHECKPOINT-v1"
checkpoint=env["checkpoint"]
signature=env["signature_hex"]
assert isinstance(signature,str) and len(signature)==128
assert all(c in "0123456789abcdefABCDEF" for c in signature)
pathlib.Path(sys.argv[2]).write_text(
    json.dumps(checkpoint,separators=(",",":"),ensure_ascii=False),encoding="utf-8")
PY
  local hex
  hex="$(python3 - "$envelope" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["signature_hex"])
PY
)"
  python3 - "$hex" "$SIGBIN" <<'PY'
import pathlib,sys
pathlib.Path(sys.argv[2]).write_bytes(bytes.fromhex(sys.argv[1]))
PY
  "$OPENSSL_BIN" pkeyutl -verify -pubin -inkey "$PUBLIC_KEY" -rawin -in "$output" -sigfile "$SIGBIN" >/dev/null 2>&1     || die "remote checkpoint signature is invalid"
}

load_latest() {
  local key="$1"
  [[ -n "$key" ]] || return 1
  "$AWS_BIN" s3api get-object --bucket "$BUCKET" --key "$key" "$REMOTE" >/dev/null     || die "cannot download latest WORM checkpoint object"
  decode_and_verify_envelope "$REMOTE" "$TMP/remote-payload.json"
  python3 - "$REMOTE" <<'PY'
import json,pathlib,sys
e=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
c=e["checkpoint"]
print(c["created_at_unix_ms"],c["database_sha256"],c["schema_objects"],
      c["verification_runs"],c["conjectures"],c["proof_reports"],c["human_decisions"])
PY
}

compare_state() {
  python3 - "$LOCAL" "$TMP/remote-payload.json" <<'PY'
import json,pathlib,sys
a=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
b=json.loads(pathlib.Path(sys.argv[2]).read_text(encoding="utf-8"))
fields=("database_sha256","schema_objects","verification_runs","conjectures","proof_reports","human_decisions")
if any(a.get(k)!=b.get(k) for k in fields):
    raise SystemExit("local ledger differs from the latest external WORM checkpoint (rollback or mutation detected)")
PY
}

assert_bucket_lock
cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- checkpoint-payload > "$LOCAL"

if [[ "$ACTION" == "verify" ]]; then
  key="$(latest_key)"
  [[ -n "$key" ]] || die "no external WORM checkpoint exists yet"
  load_latest "$key" >/dev/null
  compare_state
  echo "MIZAN_WORM_ANCHOR_VALID key=$key"
  exit 0
fi

# Refuse to append a timestamp that is not strictly newer than the last anchor.
current_ms="$(python3 - "$LOCAL" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["created_at_unix_ms"])
PY
)"
previous_key="$(latest_key)"
if [[ -n "$previous_key" ]]; then
  previous_ms="${previous_key##*/}"
  previous_ms="${previous_ms%%-*}"
  [[ "$previous_ms" =~ ^[0-9]{20}$ ]] || die "latest remote key has an invalid monotonic timestamp"
  (( current_ms > 10#$previous_ms )) || die "local checkpoint timestamp is not newer than the latest remote anchor"
  load_latest "$previous_key" >/dev/null
  # Do not permit a new checkpoint to be signed from a rolled-back local ledger.
  cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- checkpoint-prefix-verify "$TMP/remote-payload.json" >/dev/null \
    || die "local ledger is not an append-only extension of the latest WORM anchor"
  remote_digest="$(python3 - "$TMP/remote-payload.json" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["database_sha256"])
PY
)"
  local_digest="$(python3 - "$LOCAL" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["database_sha256"])
PY
)"
  [[ "$remote_digest" != "$local_digest" ]] || die "ledger is unchanged since the latest WORM anchor; duplicate publish refused"
fi

signature="$(cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- checkpoint-sign "$LOCAL" "$PRIVATE_KEY")"   || die "checkpoint signing failed"
python3 - "$LOCAL" "$signature" "$ENVELOPE" <<'PY'
import json,pathlib,sys
checkpoint=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
json.dumps(checkpoint,separators=(",",":"),ensure_ascii=False).encode()
pathlib.Path(sys.argv[3]).write_text(json.dumps({
  "format":"MIZAN-S3-WORM-CHECKPOINT-v1",
  "checkpoint":checkpoint,
  "signature_hex":sys.argv[2]
},separators=(",",":"),ensure_ascii=False),encoding="utf-8")
PY
decode_and_verify_envelope "$ENVELOPE" "$TMP/verify-payload.json"

# Re-read the live ledger after signing to detect writes during export/signing.
cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- checkpoint-payload > "$TMP/recheck.json"
python3 - "$LOCAL" "$TMP/recheck.json" <<'PY'
import json,pathlib,sys
a=json.loads(pathlib.Path(sys.argv[1]).read_text()); b=json.loads(pathlib.Path(sys.argv[2]).read_text())
fields=("database_sha256","schema_objects","verification_runs","conjectures","proof_reports","human_decisions")
if any(a[k]!=b[k] for k in fields):
    raise SystemExit("ledger changed during checkpoint signing; refusing publication")
PY

digest="$(python3 - "$LOCAL" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text())["database_sha256"])
PY
)"
key="$PREFIX/$(printf '%020d' "$current_ms")-$digest.json"
retain_until="$(date -u -d "+$RETENTION_DAYS days" '+%Y-%m-%dT%H:%M:%SZ')"
put="$("$AWS_BIN" s3api put-object --bucket "$BUCKET" --key "$key" --body "$ENVELOPE"   --content-type application/json --object-lock-mode COMPLIANCE   --object-lock-retain-until-date "$retain_until" --if-none-match '*' --output json)"   || die "S3 rejected the immutable checkpoint write"
version_id="$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("VersionId",""))' <<<"$put")"
[[ -n "$version_id" && "$version_id" != "None" ]] || die "S3 did not return an immutable object version ID"
head="$("$AWS_BIN" s3api head-object --bucket "$BUCKET" --key "$key" --version-id "$version_id" --output json)"   || die "cannot verify stored WORM object"
python3 -c 'import json,sys; d=json.load(sys.stdin); assert d.get("ObjectLockMode")=="COMPLIANCE" and d.get("ObjectLockRetainUntilDate")' <<<"$head"   || die "stored object does not report COMPLIANCE retention"
actual_latest="$(latest_key)"
[[ "$actual_latest" == "$key" ]] || die "another checkpoint became the latest anchor during publication; inspect remote state and retry"
load_latest "$actual_latest" >/dev/null
compare_state
echo "MIZAN_WORM_ANCHOR_PUBLISHED key=$key version_id=$version_id retain_until=$retain_until"

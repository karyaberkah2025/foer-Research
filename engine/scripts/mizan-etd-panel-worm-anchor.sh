#!/usr/bin/env bash
# Anchor the independent EtD panel approval chain in S3 Object Lock COMPLIANCE.
# SQLite triggers/hash chains are local integrity controls; this remote versioned
# WORM anchor detects wholesale deletion, rollback, and replacement of that chain.
set -euo pipefail
umask 077

usage() {
  echo "Usage: MIZAN_WORM_BUCKET=<bucket> MIZAN_WORM_PUBLIC_KEY=<public.pem> [MIZAN_WORM_PRIVATE_KEY=<private.pem> MIZAN_WORM_RETENTION_DAYS=<days>] $0 publish|verify" >&2
  exit 2
}
[[ $# -eq 1 ]] || usage
ACTION="$1"
[[ "$ACTION" == "publish" || "$ACTION" == "verify" ]] || usage

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUCKET="${MIZAN_WORM_BUCKET:-}"
PREFIX="${MIZAN_ETD_WORM_PREFIX:-mizan/etd-panel-approval-checkpoints}"
PUBLIC_KEY="${MIZAN_WORM_PUBLIC_KEY:-}"
PRIVATE_KEY="${MIZAN_WORM_PRIVATE_KEY:-}"
RETENTION_DAYS="${MIZAN_WORM_RETENTION_DAYS:-}"
AWS_BIN="${MIZAN_AWS_BIN:-aws}"
OPENSSL_BIN="${MIZAN_OPENSSL_BIN:-openssl}"

[[ -n "$BUCKET" && -n "$PUBLIC_KEY" && -r "$PUBLIC_KEY" ]] || usage
if [[ "$ACTION" == "publish" ]]; then
  [[ -n "$PRIVATE_KEY" && -r "$PRIVATE_KEY" ]] || usage
  [[ "$RETENTION_DAYS" =~ ^[0-9]+$ ]] && (( RETENTION_DAYS >= 365 )) || {
    echo "Set MIZAN_WORM_RETENTION_DAYS explicitly (integer, minimum 365)." >&2
    exit 2
  }
fi
command -v "$AWS_BIN" >/dev/null 2>&1 || { echo "AWS CLI not found: $AWS_BIN" >&2; exit 2; }
command -v "$OPENSSL_BIN" >/dev/null 2>&1 || { echo "OpenSSL not found: $OPENSSL_BIN" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "python3 is required" >&2; exit 2; }
command -v xxd >/dev/null 2>&1 || { echo "xxd is required to encode Ed25519 signatures" >&2; exit 2; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
LOCAL="$TMP/local-checkpoint.json"
ENVELOPE="$TMP/envelope.json"
PAYLOAD="$TMP/checkpoint.payload"
SIGBIN="$TMP/checkpoint.sig"
REMOTE="$TMP/remote-envelope.json"
REMOTE_PAYLOAD="$TMP/remote-checkpoint.json"

die() { echo "MIZAN EtD WORM anchor: $*" >&2; exit 1; }

assert_bucket_lock() {
  local lock version policy
  lock="$("$AWS_BIN" s3api get-object-lock-configuration --bucket "$BUCKET" --output json)" \
    || die "cannot read S3 Object Lock configuration"
  python3 - "$ACTION" "$RETENTION_DAYS" "$lock" <<'PY'
import json,sys
d=json.loads(sys.argv[3])["ObjectLockConfiguration"]
assert d.get("ObjectLockEnabled")=="Enabled"
default=d.get("Rule",{}).get("DefaultRetention",{})
assert default.get("Mode")=="COMPLIANCE"
days=int(default.get("Days",0))
assert days>=365
if sys.argv[1]=="publish":
    assert days==int(sys.argv[2]), "publish retention must match bucket default retention"
PY
  version="$("$AWS_BIN" s3api get-bucket-versioning --bucket "$BUCKET" --output json)" \
    || die "cannot read bucket versioning"
  python3 -c 'import json,sys; assert json.load(sys.stdin).get("Status")=="Enabled"' <<<"$version" \
    || die "bucket versioning must be Enabled"
  policy="$("$AWS_BIN" s3api get-bucket-policy --bucket "$BUCKET" --query Policy --output text)" \
    || die "cannot read WORM bucket policy"
  python3 - "$policy" <<'PY'
import json,sys
policy=json.loads(sys.argv[1])
statements=policy.get("Statement",[])
assert any(s.get("Effect")=="Deny" and set(s.get("Action",[])) >= {"s3:DeleteObject","s3:DeleteObjectVersion"} for s in statements)
assert any(s.get("Effect")=="Deny" and s.get("Condition",{}).get("Bool",{}).get("aws:SecureTransport")=="false" for s in statements)
PY
  [[ $? -eq 0 ]] || die "bucket policy must deny object/version deletion and insecure transport"
}

latest_anchor() {
  local listing="$TMP/object-versions.json"
  "$AWS_BIN" s3api list-object-versions --bucket "$BUCKET" --prefix "$PREFIX/" --output json > "$listing" \
    || die "cannot list remote EtD approval checkpoint versions"
  python3 - "$listing" <<'PY'
import json,pathlib,sys
d=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
markers=[x for x in d.get("DeleteMarkers",[]) if x.get("Key","").endswith(".json")]
if markers:
    raise SystemExit("delete marker found in EtD WORM prefix")
versions=[x for x in d.get("Versions",[]) if x.get("Key","").endswith(".json")]
if not versions:
    raise SystemExit(0)
key=max(x["Key"] for x in versions)
same=[x for x in versions if x["Key"]==key]
version=max(same,key=lambda x:(x.get("LastModified",""),x.get("VersionId","")))
print(key+"\t"+version["VersionId"])
PY
}

decode_and_verify() {
  local envelope="$1" output="$2" signature_hex
  python3 - "$envelope" "$output" <<'PY'
import json,pathlib,sys
env=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
assert set(env)=={"format","checkpoint","signature_hex"}
assert env.get("format")=="MIZAN-S3-WORM-ETD-PANEL-CHECKPOINT-v1"
cp=env["checkpoint"]
required={"domain","schema_version","created_at_unix_ms","decision_count","chain_head_sha256",
          "latest_decision_id","latest_registry_epoch","latest_registry_sha256"}
assert set(cp)==required
assert cp["domain"]=="MIZAN-ETD-PANEL-APPROVAL-WORM-CHECKPOINT-v1" and cp["schema_version"]==1
sig=env["signature_hex"]
assert isinstance(sig,str) and len(sig)==128 and all(c in "0123456789abcdefABCDEF" for c in sig)
pathlib.Path(sys.argv[2]).write_text(json.dumps(cp,separators=(",",":"),ensure_ascii=False,sort_keys=True),encoding="utf-8")
PY
  signature_hex="$(python3 - "$envelope" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["signature_hex"])
PY
)"
  python3 - "$signature_hex" "$SIGBIN" <<'PY'
import pathlib,sys
pathlib.Path(sys.argv[2]).write_bytes(bytes.fromhex(sys.argv[1]))
PY
  "$OPENSSL_BIN" pkeyutl -verify -pubin -inkey "$PUBLIC_KEY" -rawin \
    -in "$output" -sigfile "$SIGBIN" >/dev/null 2>&1 \
    || die "remote EtD approval WORM checkpoint signature is invalid"
}

load_latest() {
  local key="$1" version_id="$2" head
  [[ -n "$key" && -n "$version_id" ]] || die "remote EtD checkpoint key/version is missing"
  "$AWS_BIN" s3api get-object --bucket "$BUCKET" --key "$key" --version-id "$version_id" "$REMOTE" >/dev/null \
    || die "cannot download latest EtD WORM checkpoint version"
  head="$("$AWS_BIN" s3api head-object --bucket "$BUCKET" --key "$key" --version-id "$version_id" --output json)" \
    || die "cannot inspect latest EtD WORM checkpoint version"
  python3 -c 'import json,sys; d=json.load(sys.stdin); assert d.get("ObjectLockMode")=="COMPLIANCE" and d.get("ObjectLockRetainUntilDate")' <<<"$head" \
    || die "latest EtD checkpoint is not protected by COMPLIANCE retention"
  decode_and_verify "$REMOTE" "$REMOTE_PAYLOAD"
}

compare_prefix() {
  cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- \
    clinical-etd-approval-checkpoint-prefix-verify "$REMOTE_PAYLOAD" >/dev/null \
    || die "local EtD approval chain is not an append-only extension of the latest external WORM checkpoint"
}

assert_bucket_lock
cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- clinical-etd-approval-checkpoint-payload > "$LOCAL"

if [[ "$ACTION" == "verify" ]]; then
  anchor="$(latest_anchor)" || die "cannot determine latest external EtD WORM checkpoint"
  [[ -n "$anchor" ]] || die "no external EtD WORM checkpoint exists yet"
  IFS=$'\t' read -r key version_id <<<"$anchor"
  load_latest "$key" "$version_id"
  compare_prefix
  echo "MIZAN_ETD_WORM_ANCHOR_VALID key=$key version_id=$version_id"
  exit 0
fi

previous_anchor="$(latest_anchor)" || die "cannot determine latest external EtD WORM checkpoint"
if [[ -n "$previous_anchor" ]]; then
  IFS=$'\t' read -r previous_key previous_version_id <<<"$previous_anchor"
  load_latest "$previous_key" "$previous_version_id"
  compare_prefix
fi

python3 - "$LOCAL" "$PAYLOAD" <<'PY'
import json,pathlib,sys
cp=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
pathlib.Path(sys.argv[2]).write_text(json.dumps(cp,separators=(",",":"),ensure_ascii=False,sort_keys=True),encoding="utf-8")
PY
signature="$("$OPENSSL_BIN" pkeyutl -sign -inkey "$PRIVATE_KEY" -rawin -in "$PAYLOAD" -out "$SIGBIN" >/dev/null 2>&1 && xxd -p -c 100000 "$SIGBIN")" \
  || die "cannot sign EtD approval WORM checkpoint"
python3 - "$LOCAL" "$signature" "$ENVELOPE" <<'PY'
import json,pathlib,sys
cp=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
pathlib.Path(sys.argv[3]).write_text(json.dumps({
  "format":"MIZAN-S3-WORM-ETD-PANEL-CHECKPOINT-v1",
  "checkpoint":cp,
  "signature_hex":sys.argv[2]
},separators=(",",":"),ensure_ascii=False,sort_keys=True),encoding="utf-8")
PY
decode_and_verify "$ENVELOPE" "$REMOTE_PAYLOAD"

# Recheck the chain head after signing so a concurrent approval append cannot
# silently produce a stale external anchor.
cargo run --locked --manifest-path "$ROOT/Cargo.toml" -- clinical-etd-approval-checkpoint-payload > "$TMP/recheck.json"
python3 - "$LOCAL" "$TMP/recheck.json" <<'PY'
import json,pathlib,sys
a=json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
b=json.loads(pathlib.Path(sys.argv[2]).read_text(encoding="utf-8"))
fields=("domain","schema_version","decision_count","chain_head_sha256",
        "latest_decision_id","latest_registry_epoch","latest_registry_sha256")
if any(a.get(key)!=b.get(key) for key in fields):
    raise SystemExit("EtD approval chain changed during checkpoint signing; refusing publication")
PY

current_ms="$(python3 - "$LOCAL" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["created_at_unix_ms"])
PY
)"
if [[ -n "$previous_anchor" ]]; then
  previous_ms="${previous_key##*/}"
  previous_ms="${previous_ms%%-*}"
  [[ "$previous_ms" =~ ^[0-9]{20}$ ]] || die "latest EtD WORM key has an invalid monotonic timestamp"
  (( current_ms > 10#$previous_ms )) || die "local EtD checkpoint timestamp is not newer than the latest remote anchor"
fi
digest="$(python3 - "$LOCAL" <<'PY'
import json,pathlib,sys
print(json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))["chain_head_sha256"])
PY
)"
key="$PREFIX/$(printf "%020d" "$current_ms")-$digest.json"
retain_until="$(python3 - "$RETENTION_DAYS" <<'PY'
from datetime import datetime,timedelta,timezone
import sys
print((datetime.now(timezone.utc)+timedelta(days=int(sys.argv[1]))).strftime("%Y-%m-%dT%H:%M:%SZ"))
PY
)"
put="$("$AWS_BIN" s3api put-object --bucket "$BUCKET" --key "$key" --body "$ENVELOPE" \
  --content-type application/json --object-lock-mode COMPLIANCE \
  --object-lock-retain-until-date "$retain_until" --if-none-match '*' --output json)" \
  || die "S3 rejected immutable EtD approval checkpoint write"
version_id="$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("VersionId",""))' <<<"$put")"
[[ -n "$version_id" && "$version_id" != "None" ]] || die "S3 did not return an immutable EtD checkpoint version ID"
head="$("$AWS_BIN" s3api head-object --bucket "$BUCKET" --key "$key" --version-id "$version_id" --output json)" \
  || die "cannot verify stored EtD WORM object"
python3 -c 'import json,sys; d=json.load(sys.stdin); assert d.get("ObjectLockMode")=="COMPLIANCE" and d.get("ObjectLockRetainUntilDate")' <<<"$head" \
  || die "stored EtD object does not report COMPLIANCE retention"

actual_anchor="$(latest_anchor)" || die "cannot determine latest external EtD WORM checkpoint after publication"
[[ "$actual_anchor" == "$key"$'\t'"$version_id" ]] \
  || die "another EtD checkpoint became latest during publication; inspect remote state"
load_latest "$key" "$version_id"
compare_prefix
echo "MIZAN_ETD_WORM_ANCHOR_PUBLISHED key=$key version_id=$version_id retain_until=$retain_until"

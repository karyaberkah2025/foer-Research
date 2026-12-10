#!/usr/bin/env bash
# Create a dedicated, private S3 bucket with Object Lock COMPLIANCE enabled.
# COMPLIANCE retention is intentionally irreversible for each stored object until expiry.
set -euo pipefail
umask 077

BUCKET="${MIZAN_WORM_BUCKET:-}"
REGION="${AWS_REGION:-${AWS_DEFAULT_REGION:-}}"
RETENTION="${MIZAN_WORM_RETENTION_DAYS:-}"
AWS_BIN="${MIZAN_AWS_BIN:-aws}"

[[ "$BUCKET" =~ ^[a-z0-9][a-z0-9.-]{1,61}[a-z0-9]$ ]] || { echo "Set a valid globally-unique MIZAN_WORM_BUCKET name." >&2; exit 2; }
[[ -n "$REGION" ]] || { echo "Set AWS_REGION explicitly." >&2; exit 2; }
[[ "$RETENTION" =~ ^[0-9]+$ ]] && (( RETENTION >= 365 )) || {
  echo "Set MIZAN_WORM_RETENTION_DAYS explicitly (integer, minimum 365); COMPLIANCE retention cannot be shortened." >&2
  exit 2
}
command -v "$AWS_BIN" >/dev/null 2>&1 || { echo "AWS CLI not found: $AWS_BIN" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "python3 is required" >&2; exit 2; }

if "$AWS_BIN" s3api head-bucket --bucket "$BUCKET" >/dev/null 2>&1; then
  echo "Refusing to modify an existing bucket. Use a new dedicated bucket name or verify existing Object Lock settings manually." >&2
  exit 1
fi

if [[ "$REGION" == "us-east-1" ]]; then
  "$AWS_BIN" s3api create-bucket --bucket "$BUCKET" --object-lock-enabled-for-bucket >/dev/null
else
  "$AWS_BIN" s3api create-bucket --bucket "$BUCKET" --region "$REGION" \
    --create-bucket-configuration "LocationConstraint=$REGION" \
    --object-lock-enabled-for-bucket >/dev/null
fi

"$AWS_BIN" s3api put-public-access-block --bucket "$BUCKET" \
  --public-access-block-configuration BlockPublicAcls=true,IgnorePublicAcls=true,BlockPublicPolicy=true,RestrictPublicBuckets=true
"$AWS_BIN" s3api put-bucket-versioning --bucket "$BUCKET" \
  --versioning-configuration Status=Enabled
"$AWS_BIN" s3api put-bucket-encryption --bucket "$BUCKET" \
  --server-side-encryption-configuration '{"Rules":[{"ApplyServerSideEncryptionByDefault":{"SSEAlgorithm":"AES256"}}]}'
"$AWS_BIN" s3api put-object-lock-configuration --bucket "$BUCKET" \
  --object-lock-configuration "{\"ObjectLockEnabled\":\"Enabled\",\"Rule\":{\"DefaultRetention\":{\"Mode\":\"COMPLIANCE\",\"Days\":$RETENTION}}}"
POLICY="$(python3 - "$BUCKET" <<'PY'
import json,sys
arn="arn:aws:s3:::"+sys.argv[1]
print(json.dumps({"Version":"2012-10-17","Statement":[
  {"Sid":"DenyObjectAndVersionDeletion","Effect":"Deny","Principal":"*",
   "Action":["s3:DeleteObject","s3:DeleteObjectVersion"],"Resource":arn+"/*"},
  {"Sid":"DenyInsecureTransport","Effect":"Deny","Principal":"*","Action":"s3:*",
   "Resource":[arn,arn+"/*"],"Condition":{"Bool":{"aws:SecureTransport":"false"}}}
]}))
PY
)"
"$AWS_BIN" s3api put-bucket-policy --bucket "$BUCKET" --policy "$POLICY"

LOCK="$("$AWS_BIN" s3api get-object-lock-configuration --bucket "$BUCKET" --output json)"
VERSIONING="$("$AWS_BIN" s3api get-bucket-versioning --bucket "$BUCKET" --output json)"
PUBLIC="$("$AWS_BIN" s3api get-public-access-block --bucket "$BUCKET" --output json)"
POLICY_CHECK="$("$AWS_BIN" s3api get-bucket-policy --bucket "$BUCKET" --query Policy --output text)"
python3 - "$LOCK" "$VERSIONING" "$PUBLIC" "$RETENTION" "$POLICY_CHECK" <<'PY'
import json,sys
lock,versioning,public=map(json.loads,sys.argv[1:4])
policy=json.loads(sys.argv[5])
days=int(sys.argv[4])
cfg=lock["ObjectLockConfiguration"]
assert cfg["ObjectLockEnabled"]=="Enabled"
assert cfg["Rule"]["DefaultRetention"]["Mode"]=="COMPLIANCE"
assert int(cfg["Rule"]["DefaultRetention"]["Days"])==days
assert versioning.get("Status")=="Enabled"
block=public["PublicAccessBlockConfiguration"]
assert all(block.get(k) is True for k in ("BlockPublicAcls","IgnorePublicAcls","BlockPublicPolicy","RestrictPublicBuckets"))
statements=policy.get("Statement",[])
assert any(s.get("Effect")=="Deny" and set(s.get("Action",[])) >= {"s3:DeleteObject","s3:DeleteObjectVersion"} for s in statements)
assert any(s.get("Effect")=="Deny" and s.get("Condition",{}).get("Bool",{}).get("aws:SecureTransport")=="false" for s in statements)
PY

echo "MIZAN_S3_WORM_BUCKET_READY bucket=$BUCKET region=$REGION mode=COMPLIANCE retention_days=$RETENTION public_access=blocked versioning=enabled"

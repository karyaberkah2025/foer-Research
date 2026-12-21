# MIZAN EtD Panel Credential and Signature Governance v1

## Purpose and authority boundary

This package adds cryptographic provenance to a human-entered GRADE Evidence-to-Decision (EtD) panel record. It does not change GRADE derivation, EtD criteria, vote arithmetic, quorum rules, or recommendation content. It authenticates control of an enrolled Ed25519 key and binds each eligible panel member's signature to the exact EtD decision and its source-bound validation context.

A signature proves possession of the enrolled key. It does **not**, by itself, prove the civil identity of the person who was enrolled to that key. The responsible institution must verify identity, role, appointment, and key custody before adding a member credential to its signed registry.

A member signature attests that member's own recorded attendance, conflict-management status, vote, and assigned criterion assessments. A member who voted against a recommendation signs their dissenting contribution; that signature is not represented as support for the recommendation. A fully signed record remains pending external guideline adoption. It does not authorize treatment, experiments, or patient-level decisions.

## Trust model

There are two separate signing levels:

1. The organization authority key signs the panel credential registry. The organization keeps its private key outside MIZAN. MIZAN verifies the envelope against the configured `MIZAN_TRUSTED_PUBLIC_KEY_PEM` trust anchor and the compiled `AUTHORITY_KEY_ID`.
2. Each eligible panel member signs their own per-member challenge with their personal Ed25519 private key. Those private keys never enter MIZAN, its SQLite ledger, the repository, or CI artifacts.

OpenSSL is used to parse Ed25519 public keys and verify signatures. The key fingerprint is SHA-256 over the DER SubjectPublicKeyInfo bytes, not over the PEM text.

## Credential registry schema

The organization-managed registry has schema ID `MIZAN-ETD-PANEL-CREDENTIAL-REGISTRY-v1`, version 1:

```json
{
  "schema_id": "MIZAN-ETD-PANEL-CREDENTIAL-REGISTRY-v1",
  "schema_version": 1,
  "registry_id": "organization-clinical-guideline-panel",
  "epoch": 1,
  "issued_at_unix_ms": 1797379200000,
  "expires_at_unix_ms": 1799971200000,
  "members": [
    {
      "member_id": "clinician-1",
      "credential_id": "clinician-1-credential-v1",
      "status": "ACTIVE",
      "public_key_pem": "-----BEGIN PUBLIC KEY-----\n... \n-----END PUBLIC KEY-----",
      "key_fingerprint_sha256": "64 lowercase hexadecimal characters",
      "valid_from_unix_ms": 1797379200000,
      "valid_until_unix_ms": 1799971200000,
      "allowed_roles": ["CLINICIAN"]
    }
  ]
}
```

The registry must contain between 1 and 1,000 members. Its validity window may not exceed 90 days. Every credential validity window must lie inside the registry validity window. `member_id`, `credential_id`, and public-key fingerprint must be unique. The same public key may not be enrolled under multiple member identities. Allowed roles must be non-empty and match the role recorded in the validated EtD panel.

Credential status is `ACTIVE` or `REVOKED`. A revoked entry must include `revoked_at_unix_ms` within its credential validity window. An active entry must not include a revocation timestamp. Changing any registry content requires incrementing `epoch`; the ledger rejects a different registry digest at an already-recorded epoch and rejects epoch rollback.

## Enrollment and registry signing

Generate the member key pair in the member's approved organizational key-management environment. The following is an example for a new Ed25519 key; adapt key custody, access control, backup, rotation, and identity proof to organizational policy:

```bash
umask 077
openssl genpkey -algorithm ED25519 -out clinician-1-private.pem
chmod 600 clinician-1-private.pem
openssl pkey -in clinician-1-private.pem -pubout -out clinician-1-public.pem
openssl pkey -pubin -in clinician-1-public.pem -outform DER | sha256sum
```

Place the PEM public key and the SHA-256 fingerprint of its DER SubjectPublicKeyInfo into the registry. Never upload or paste `clinician-1-private.pem` into MIZAN or GitHub.

Generate the organization-authority signing payload:

```bash
mizan clinical-etd-credential-registry-payload panel-credentials.json > panel-registry-signing-payload.json
python3 - <<'PY'
import json
from pathlib import Path
payload = json.loads(Path("panel-registry-signing-payload.json").read_text())
Path("panel-registry.payload").write_bytes(bytes.fromhex(payload["payload_hex"]))
print(payload["registry_sha256"], payload["authority_key_id"])
PY
openssl pkeyutl -sign -inkey organization-authority-private.pem -rawin \
  -in panel-registry.payload -out panel-registry.sig
xxd -p -c 100000 panel-registry.sig
```

Create the signed envelope using the exact registry JSON, the `registry_sha256` returned by MIZAN, the `authority_key_id` returned by MIZAN, and the signature bytes encoded as lowercase hex:

```json
{
  "schema_id": "MIZAN-ETD-PANEL-CREDENTIAL-ENVELOPE-v1",
  "schema_version": 1,
  "authority_key_id": "VALUE_RETURNED_BY_MIZAN",
  "registry": {},
  "registry_sha256": "VALUE_RETURNED_BY_MIZAN",
  "signature_hex": "64-byte-Ed25519-signature-as-128-hex-characters"
}
```

Keep the original registry, signed envelope, organization signing records, member enrollment evidence, and revocation records in the institution's controlled records system.

## Panel signing workflow

Set the organization public trust anchor in the process environment. The private key is never set in MIZAN:

```bash
export MIZAN_TRUSTED_PUBLIC_KEY_PEM="$(cat organization-authority-public.pem)"
```

After the existing EtD validator has accepted the human-entered decision and its bound workspace/source reports, create per-member signing payloads:

```bash
mizan clinical-etd-signing-payload \
  decision.json workspace.json verified-source-reports.json \
  signed-panel-credential-registry.json > panel-signing-challenge.json
```

The challenge contains one exact `payload_hex` per eligible signatory, plus the signed input digests and a signature-bundle template. The common `challenge_issued_at_unix_ms` is generated by MIZAN when the challenge is created; it is included in every member's signed payload and is **not** a trusted record of the time that member actually performed the signing operation. Send only the payload intended for a given member to that member's approved signing environment. The member signs the decoded bytes with their own private key:

```bash
python3 - <<'PY'
import json
from pathlib import Path
challenge = json.loads(Path("panel-signing-challenge.json").read_text())
for row in challenge["signature_payloads"]:
    Path(f'{row["member_id"]}.payload').write_bytes(bytes.fromhex(row["payload_hex"]))
PY
openssl pkeyutl -sign -inkey clinician-1-private.pem -rawin \
  -in clinician-1.payload -out clinician-1.sig
xxd -p -c 100000 clinician-1.sig
```

Build the member signature bundle by copying `signature_bundle_template` exactly and populating `signatures[]` with one row per challenge:

- `member_id`
- `credential_id`
- `key_fingerprint_sha256`
- `challenge_issued_at_unix_ms` (copy the exact value from that member's challenge)
- `signature_hex` (the 64-byte Ed25519 signature, hex encoded)

Do not change the top-level bundle digests or member challenge values. If the decision, workspace, source reports, disease registry, credential registry, or member panel record changes, discard the old bundle and generate new challenges. MIZAN verifies the signature over the reconstructed payload; a changed input or stale credential cannot be silently reused.

The required signatories are all panel members who were present and were not recused from deliberation. The EtD chair, GRADE certainty confirmer, and every criterion assessor must be eligible members. Members absent from deliberation or recused from deliberation do not sign. A member recused only from voting but present for deliberation signs their own recorded contribution if the validator deems them eligible.

## Verification and append-only approval ledger

Verify the signed decision without persistence:

```bash
mizan clinical-etd-signature-verify \
  decision.json workspace.json verified-source-reports.json \
  signed-panel-credential-registry.json member-signature-bundle.json \
  > signed-etd-record.json
```

When the organization is ready to record the signed panel decision in the local ledger:

```bash
mizan clinical-etd-approve \
  decision.json workspace.json verified-source-reports.json \
  signed-panel-credential-registry.json member-signature-bundle.json
```

The command revalidates the full input set, verifies the organization registry signature, verifies every required member signature, and appends the signed record to the separate `clinical_etd_panel_decisions` SQLite chain. The signed artifact retains the exact UTF-8 decision, workspace, verified source reports, and disease registry inputs so later verification can replay the EtD validator offline. The chain is idempotent for an exact repeat of the same `decision_id` and signed bytes; a different record under an existing `decision_id` is rejected.

Verify the complete chain or view its records:

```bash
mizan clinical-etd-approval-verify
mizan clinical-etd-approval-list 20
```

The approval chain has append-only update/delete triggers and verifies:

- the organization-signed credential-registry envelope;
- the exact input byte digests and replayed EtD validation report;
- all required member Ed25519 signatures and credential fingerprints;
- the decision/workspace identity binding;
- monotonically non-decreasing registry epochs, with no same-epoch registry mutation;
- each chain predecessor and record digest.

The EtD approval chain is deliberately separate from the existing MIZAN proof/dossier ledger and is excluded from the legacy v3 checkpoint digest domain. It does not rewrite or reinterpret prior proof, dossier, or Human Review records.

## Revocation, rotation, and audit

A compromised or departing member key must be revoked in a new organization-signed registry epoch. New panel decisions signed against a registry containing that revoked credential are rejected. A new key enrollment requires a new credential ID, public key, fingerprint, and registry epoch. Existing historical records remain verifiable against their embedded, historically signed registry envelope; the record therefore preserves the exact registry used at signing time. The chain audit separately enforces that registry epochs do not move backwards.

The challenge issue time is generated by MIZAN and signed as part of every member payload; it is not the member's actual signing time and is not a trusted timestamp. A challenge expires after 24 hours. A new decision must be verified and appended while the organization credential registry is still active. Historical stored records remain verifiable after registry expiry because their exact signed registry is retained. Organizations needing qualified proof of when each person actually signed must use an external timestamp service or organizational signing platform and retain its timestamp token alongside the record.

## External S3 Object Lock anchoring

The SQLite EtD approval chain is append-only and cryptographically verifiable, but a local database owner could still remove an entire database or restore an older file. For protection against whole-chain rollback/deletion, publish the independent EtD chain head to an external S3 Object Lock bucket in COMPLIANCE mode:

```bash
export MIZAN_TRUSTED_PUBLIC_KEY_PEM="$(cat organization-authority-public.pem)"
export MIZAN_WORM_BUCKET="organization-mizan-worm"
export MIZAN_WORM_PUBLIC_KEY="/secure/keys/worm-checkpoint-public.pem"
export MIZAN_WORM_PRIVATE_KEY="/secure/keys/worm-checkpoint-private.pem"
export MIZAN_WORM_RETENTION_DAYS=3650

# Run from the engine workspace directory. Publish after an approved EtD record
# is appended; the WORM key is separate from the organization panel-root key.
bash scripts/mizan-etd-panel-worm-anchor.sh publish

# Verify the local EtD chain is still an append-only extension of the latest
# externally signed, versioned, COMPLIANCE-retained checkpoint.
bash scripts/mizan-etd-panel-worm-anchor.sh verify
```

The WORM checkpoint signing key is separate from the organization authority key used to sign panel credential registries. The private checkpoint key remains outside MIZAN and should be held in the organization's approved key-management environment. The bucket must have versioning enabled, Object Lock COMPLIANCE default retention of at least 365 days (and equal to `MIZAN_WORM_RETENTION_DAYS` when publishing), a policy denying `s3:DeleteObject` and `s3:DeleteObjectVersion`, and TLS-only access.

The separate EtD WORM checkpoint stores the approval-chain count, chain-head digest, last decision ID, and last credential registry epoch/digest. A later local chain is accepted only if the externally anchored record is still present at the same position with the same digest and registry metadata. The script rejects delete markers, missing version IDs, invalid retention, malformed checkpoint envelopes, wrong signatures, and concurrent chain changes during publication. It uses a dedicated prefix (`mizan/etd-panel-approval-checkpoints` by default) and does not alter the legacy proof/dossier v3 checkpoint contract or its existing WORM objects.

Publish an external anchor after every operational batch of signed EtD decisions and verify it during routine integrity checks. A local append that has not yet been externally anchored remains detectable locally but does not have the added whole-database rollback protection of the remote WORM copy.

## Synthetic data and production boundary

`--allow-synthetic-fixtures` is available only in debug builds for automated tests. Optimized/release binaries reject this flag. Synthetic fixtures may not be recorded as production panel decisions. Production approval and history verification fail closed when `MIZAN_TRUSTED_PUBLIC_KEY_PEM` is empty.

The signed record does not make the source publisher or extraction independently authentic; it binds the exact source-report bytes and the MIZAN EtD validation result supplied to the panel. The source packet's separately documented authentication and extraction-fidelity limitations remain in force.

MIZAN does not generate or alter the panel's recommendation, does not convert an opposing vote into support, does not decide guideline adoption, and does not authorize treatment, experiments, or patient-level care. External guideline governance remains the panel and institution's responsibility.

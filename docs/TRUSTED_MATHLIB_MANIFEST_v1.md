# MIZAN CORE — Trusted Mathlib Manifest v1

**Version:** 1.0.0  
**Manifest path at implementation:** `engine/trust/trusted-mathlib.toml`  
**Detached signature path:** `engine/trust/trusted-mathlib.toml.sig`  
**Signature:** Ed25519 over exact UTF-8 manifest bytes (including final LF)

## 1. Security contract

The Mathlib manifest binds the exact upstream source revision and the locally consumed compiled artifacts to a baseline approved by the release-pinned trust key. A Git tag or commit ID alone is not sufficient: v1 requires commit, Git tree hash, manifest digest and an OLean marker digest. The full OLean dependency closure is separately enumerated in the Verification Report and checked against observed reads.

The manifest signature must be checked against the public key pinned in the trusted MIZAN release. Never trust a public key merely because it is stored beside this manifest. Baseline creation is manual; CI validates an existing approved baseline and must not create or auto-approve one.

## 2. TOML v1 fields

| Field | Type | Meaning |
|---|---|---|
| manifest_format | integer | Exactly 1. |
| deployment_status | string | Required; production manifests MUST be PRODUCTION. TEST_ONLY is forbidden in production verification. |
| key_id | string | Approved signing key identifier. |
| created_at | RFC 3339 UTC | Baseline creation time. |
| repository | URI | Canonical Mathlib repository. |
| commit | 40-hex Git commit | Exact source commit. |
| tree_hash | 40-hex Git tree object | Exact source tree at that commit. |
| manifest_digest | SHA-256 | Digest of canonical dependency manifest bytes (e.g. Lake manifest plus normalized dependency lock metadata). |
| olean_marker_path | string | Stable marker artifact path inside compiled Mathlib output. |
| olean_marker_sha256 | SHA-256 | Digest of exact marker OLean bytes. |

The runtime verification report must additionally include the full set of consumed OLean artifacts and their hashes, plus an `olean_closure_hash`. The marker is a sentinel and is not a substitute for the full closure.

## 3. Manifest digest definition

The manifest digest is SHA-256 over a canonical UTF-8 representation of the exact dependency lock inputs. The canonicalization procedure MUST be versioned and deterministic: normalized relative paths, sorted entries, LF line endings, no duplicate paths, and one record per locked dependency with repository, revision and tree identity. If the implementation cannot produce the canonical dependency manifest, the audit is INCOMPLETE and cannot PASS.

The OLean closure digest is computed separately over sorted tuples of normalized artifact path, byte length and SHA-256. The report must retain the tuple list or a content-addressed artifact containing it. A marker digest alone does not prove all imported OLean files are intact.

## 4. Example manifest (illustrative only)

The following exact bytes are a TEST_ONLY fixture signed with a dedicated fixture key. The fixture exists only under `engine/trust/fixtures/`; it is not a deployable baseline. Commit/tree/digest values are placeholders and MUST NOT be deployed.

```toml
manifest_format = 1
deployment_status = "TEST_ONLY"
key_id = "mizan-spec-example-test-only"
created_at = "2026-12-11T00:00:00Z"
repository = "https://github.com/leanprover-community/mathlib4"
commit = "0000000000000000000000000000000000000000"
tree_hash = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"
manifest_digest = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
olean_marker_path = ".lake/build/lib/lean/Mathlib/Init.olean"
olean_marker_sha256 = "1111111111111111111111111111111111111111111111111111111111111111"
```

Detached signature `trusted-mathlib.toml.sig` as lowercase hexadecimal Ed25519 signature:

```text
e8753267947d646f427049083ba8653440ec8ef1e2e35428554868b02f24ae4dbf46fbc58a2449615503a725f5b67e6a5e9480682c59ef163da28d961da61103
```

TEST-ONLY public key:

```pem
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAhrcC3JZVsLTezWlgiZo16jZnfUbBfC/FwpoI+QtpvHM=
-----END PUBLIC KEY-----
```

OpenSSL Ed25519 verification succeeded for the exact sample bytes. This key is not release-pinned, is not a production trust anchor and must never be used to sign a real baseline.

## 5. Verification procedure

1. Verify the detached signature against the release-pinned public key and independently verified fingerprint.
2. Parse and validate TOML only after signature verification.
3. Fetch/checkout the exact repository commit; verify its tree hash.
4. Recompute canonical dependency manifest digest and compare with `manifest_digest`.
5. Verify OLean marker bytes and digest.
6. Enumerate the complete consumed OLean closure using Lean/Lake dependency declarations and filesystem/runtime observation.
7. Compare declared closure to observed reads; undeclared reads or incomplete trace => UNKNOWN/UNDECLARED_DEPENDENCY or INCOMPLETE.
8. Retain source manifest, tree identity, marker, full OLean closure list and trace as independently retrievable artifacts.

## 6. TEST_ONLY versus PRODUCTION separation

- Production manifest paths are reserved exclusively for `deployment_status = "PRODUCTION"` and signatures from the release-pinned production key.
- Signed examples and test keys MUST live only under `engine/trust/fixtures/`, using fixture-specific filenames. They MUST NOT be copied or symlinked into production manifest paths.
- Production verification rejects `deployment_status = "TEST_ONLY"` before any baseline is loaded, and rejects any manifest resolved from a fixture path even if its signature is valid.
- CI MUST test both rejection conditions with a valid fixture signature. The field is an additional safety gate, not a substitute for key pinning or path enforcement.

## 7. Acceptance tests

- Alter commit/tree/manifest digest or OLean marker hash without valid signature: reject.
- Valid signature from an unpinned key: reject.
- Checkout with correct tag but wrong tree hash: reject.
- Alter OLean marker bytes: reject / UNKNOWN.
- Add an OLean file that is consumed but absent from declared closure: UNKNOWN/UNDECLARED_DEPENDENCY.
- Disable or truncate observation: audit INCOMPLETE, never PASS.
- Fetch report artifacts on a second machine and independently recompute hashes.

## 8. Yang belum dibuktikan

- No production Mathlib commit/tree/manifest/OLean baseline has been measured and signed.
- The example values are deliberately invalid placeholders; the sample signature demonstrates cryptographic mechanics only.
- The exact canonical dependency-manifest encoding still requires implementation and conformance tests.
- A single OLean marker cannot establish integrity of all Mathlib artifacts; full closure capture remains an A2 requirement.
- Availability and long-term retention of Mathlib source/build artifacts for third-party reproduction are not yet deployed.

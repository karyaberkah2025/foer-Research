# MIZAN CORE — Verification Report Schema v1

**Schema ID:** `https://mizan.invalid/schemas/verification_report_v1.json` (identifier placeholder; replace with a controlled project URI before external publication)  
**Version:** 1.0.0  
**Canonical encoding:** UTF-8 JSON, RFC 8785 JSON Canonicalization Scheme (JCS), no duplicate keys  
**Normative schema:** `schemas/verification_report_v1.json`

## 1. Purpose and trust semantics

This report is an evidence envelope. It is not a human decision and a Witness signature is not a mathematical proof. `FORMALLY_PROVEN` is allowed only when the named Lean kernel accepted the supplied proof term for the exact Lean statement under the declared axiom policy and dependency closure.

A third party must be able to obtain the report, the Lean statement, proof term, manifests and referenced artifacts, validate hashes/signatures, and independently run the prescribed verification procedure. An artifact URI without retrievable bytes is not sufficient for independent verification.

## 2. Required top-level fields

| Field | Type | Meaning |
|---|---|---|
| schema_version | integer, exactly 1 | Major report schema version. |
| report_id | string | Unique report identifier. |
| run_id | string | Unique verifier run identifier. |
| created_at | RFC 3339 UTC timestamp | Report creation time. |
| verification_result | enum | FORMALLY_PROVEN, PROOF_FAILED, UNKNOWN, CONDITIONAL. |
| statement | object | Lean source text, module/theorem identifiers and SHA-256. |
| proof_term | object | Artifact reference, SHA-256 and media type for actual proof term. |
| source_closure | object | Manifest and artifact references plus closure digest. |
| olean_closure | object | Exact imported compiled artifact list and closure digest. |
| toolchain | object | Lean/Lake/Elan/ELF interpreter/runtime dependency identities. |
| mathlib | object | Commit, tree hash, manifest digest and OLean marker digest. |
| axiom_policy | object | Domain, version, policy hash, allowed/forbidden axioms and actual observed axioms. |
| execution | object | Exit classification, timing, resource observations and dependency audit. |
| evidence | object | Required artifacts and their content hashes. |

## 3. Canonical serialization and hashing

1. Serialize the report as UTF-8 JSON using RFC 8785 JCS. Reject duplicate object keys, invalid Unicode, NaN/Infinity, and non-canonical numeric representations.
2. Compute `report_hash = SHA-256(JCS(report_without_witness_attestation))`. The hash field is carried in the Witness envelope, not recursively inside the hashed report.
3. Every artifact is addressed by SHA-256 of its exact bytes. The artifact store must return bytes that are re-hashed by the consumer.
4. Detached manifest signatures cover exact manifest bytes under the specified canonical newline convention; they do not cover a parsed/re-serialized approximation.
5. The Witness payload binds report_hash, statement_hash, source_closure_hash, olean_closure_hash, toolchain_hash, mathlib_hash, axiom_policy_hash, verification_result, timestamp, challenge and nonce.
6. Human acceptance is a separate signed decision object and is not part of the verifier's mathematical result.

## 4. Versioning and migration

- A change to required fields, trust semantics, digest coverage, accepted status values or canonicalization is a breaking major version.
- A minor revision may add optional non-trust-affecting descriptive fields only when the schema explicitly permits them.
- Unknown schema versions are rejected.
- Unknown fields that could influence a trust decision are rejected. This v1 schema uses `additionalProperties: false` throughout trust-bearing objects.
- Migrations are explicit, deterministic, version-to-version transformations. A migrated report is a new derived artifact with its own digest and provenance; it does not inherit an old Witness signature as if the bytes were unchanged.
- Never silently reinterpret a v1 report using v2 semantics.

## 5. Third-party verification procedure

1. Fetch report bytes and verify the canonical JSON representation and schema.
2. Fetch every artifact by URI; verify each SHA-256 against the report.
3. Verify trusted-toolchain and trusted-Mathlib manifest signatures against the release-pinned public key fingerprint obtained through an independent channel.
4. Verify toolchain, ELF interpreter, runtime library, Mathlib tree and OLean marker hashes.
5. Reconstruct the declared source and OLean dependency closures; compare them with retained observation trace and mapped-file evidence. Missing or incomplete observation => INCOMPLETE/UNKNOWN.
6. Run the pinned Lean kernel on the exact statement and proof term using the documented command/procedure and axiom policy.
7. Compare the independently obtained result and actual axiom set with the report.
8. Verify Witness signature and challenge/nonce evidence if attestation is being evaluated.
9. Evaluate human acceptance separately; a signed Witness report does not imply HUMAN_ACCEPTED.

## 6. Yang belum dibuktikan

- The schema's semantic constraints are not fully expressible in JSON Schema; a separate semantic validator is required.
- RFC 8785 canonicalization and duplicate-key rejection are not yet implemented or tested in MIZAN.
- A third-party artifact store, durable availability guarantee and retention policy are not yet deployed.
- The placeholder schema identifier is not a production-controlled URI.
- The report schema does not itself prove the correctness of Lean, the host kernel, the formalization or the Witness implementation.

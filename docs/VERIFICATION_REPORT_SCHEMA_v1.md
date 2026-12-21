# MIZAN CORE — Verification Report Schema v1

**Schema ID:** `https://mizan.invalid/schemas/verification_report_v1.json` (placeholder; replace with a controlled project URI before external publication)  
**Version:** 1.0.1 adversarial revision  
**Canonical encoding:** UTF-8 JSON, RFC 8785 JSON Canonicalization Scheme (JCS), duplicate keys rejected  
**Normative schema:** `schemas/verification_report_v1.json`

## 1. Purpose and trust semantics

This report is a technical evidence envelope; it is not an approval or authorization object. `FORMALLY_PROVEN` is permitted only when the exact target Lean source has been rebuilt from the complete pinned source closure and accepted by the named Lean kernel under the declared options, toolchain, Mathlib and axiom policy.

The `proof_term` property is a content-addressed Lean source artifact containing the theorem declaration to elaborate. It is NOT a serialized Lean Expr or a portable kernel-proof binary. A supplied `.olean` is not accepted as the source of truth for FORMALLY_PROVEN.

## 2. Required top-level fields

The JSON Schema is normative. All trust-bearing objects set `additionalProperties: false` recursively.

| Field | Meaning |
|---|---|
| schema_version, report_id, run_id, created_at | Version and report identity/time. |
| verification_result | FORMALLY_PROVEN, PROOF_FAILED, UNKNOWN or CONDITIONAL. |
| statement | Module, declaration, exact Lean source and SHA-256. |
| statement_canonical_form | Canonical binding object defined in §3. |
| proof_term | Artifact reference to exact target Lean source declaration; not serialized Expr. |
| proof_artifact_mode | REBUILD_FROM_SOURCE or LOAD_OLEAN; FORMALLY_PROVEN conditionally requires REBUILD_FROM_SOURCE. |
| proof_artifact_hash | SHA-256 of exact target source bytes. |
| source_closure | Complete project + Mathlib source dependency bundle and closure digest. |
| olean_closure | OLean artifacts produced by the clean build; these are outputs/evidence, not trusted build inputs. |
| elaboration_options | Exact option set, invocation and plugin policy plus digest. |
| toolchain | Lean/Lake/Elan/ELF interpreter/runtime hashes and retrievable signed manifest. |
| mathlib | Commit/tree/manifest/OLean marker hashes and retrievable signed manifest. |
| axiom_policy | Actual axioms, allowed/forbidden sets, policy hash, approval and retrievable policy bytes. |
| artifact_store | Retrieval protocol, base URI, retention and redirect policy. |
| execution, evidence | Exit classification, sanitized environment, resource/dependency audit, trace and logs. |

## 3. Canonical statement identity

V1 deliberately does not claim semantic normalization, alpha-equivalence or whitespace-insensitive identity.

1. Construct an object with exactly `module`, `declaration` and `lean_source`.
2. `lean_source` is the exact UTF-8 source string submitted for elaboration. Do not trim whitespace, rewrite line endings, normalize identifiers, alpha-rename binders or otherwise transform source.
3. Serialize that object with RFC 8785 JCS.
4. `statement_canonical_form.kind` MUST be `LEAN_SOURCE_BINDING_JCS_V1`; `value` contains those exact three fields; `sha256` is SHA-256 of the JCS bytes.
5. The report's `statement.sha256` is SHA-256 of exact UTF-8 bytes of `statement.lean_source`. The canonical binding hash additionally binds module and declaration.
6. Different source bytes, including whitespace differences, intentionally produce different identities. Semantic equivalence is a separate theorem-level question and is not inferred by this serializer.

## 4. Proof artifact mode and source rebuild

- `proof_artifact_mode` values: `REBUILD_FROM_SOURCE` or `LOAD_OLEAN`.
- For `verification_result = FORMALLY_PROVEN`, JSON Schema requires `REBUILD_FROM_SOURCE`. Semantic validators and Witness MUST enforce the same rule independently.
- Witness MUST rebuild the complete source closure in a clean workspace from pinned project/Mathlib source. It MUST NOT consume untrusted prebuilt OLean artifacts from Generator/Verifier or reuse untrusted build caches.
- `proof_artifact_hash` is SHA-256 of exact target source bytes. `source_closure.closure_sha256` binds every source dependency and lock/manifest artifact used for rebuild.
- `olean_closure` records the outputs produced by the trusted clean build. It is useful for audit/reproducibility but is not a substitute for source rebuild.
- A report marked LOAD_OLEAN may be retained as diagnostic evidence, but it cannot be FORMALLY_PROVEN, Witness-attested or promoted into empirical/clinical truth.

## 5. Elaboration options

`elaboration_options` MUST contain:
- A sorted list of exact option name/value pairs affecting elaboration or kernel execution.
- Exact Lean invocation argument vector (no shell-concatenated ambiguous command string).
- Plugin list; default policy is no third-party plugins unless individually pinned/approved.
- `options_sha256`: SHA-256 of RFC 8785 JCS over the options object excluding the digest field itself.

The effective environment is constructed from a minimal allowlist. LEAN_PATH, LD_PRELOAD and LD_LIBRARY_PATH are explicitly empty. Witness recomputes the options digest and rejects any mismatch. A toolchain version string alone is not an elaboration configuration.

## 6. Axiom policy hash

`axiom_policy.policy_hash` is SHA-256 of RFC 8785 JCS serialization of the complete policy document, including:
- domain_id and policy_version;
- allowed_axioms and forbidden_axioms (sorted, unique identifiers);
- policy rules for transitive axioms and conditional outcomes;

The exact policy document bytes MUST be retrievable through `policy_artifact`, and the consumer recomputes the hash. A hash without policy bytes is insufficient. Actual transitive axioms are separately reported and checked; domain label does not determine the axiom set.

## 7. Artifact retrieval protocol

The `artifact_store` object declares `https-sha256-v1`, a base URI, retention policy and redirect policy. Each artifact reference contains an HTTPS URI, SHA-256 and exact byte length.

Consumer procedure:
1. GET the exact URI over HTTPS.
2. Reject redirects unless the destination origin is explicitly allowed by the declared policy.
3. Check exact byte length and recompute SHA-256 locally. Never trust a server-provided digest header.
4. Verify media type against the artifact role.
5. Treat missing/unavailable artifacts as INCOMPLETE; hash mismatch as REJECTED.
6. Never require access to the original MIZAN host as an undocumented retrieval dependency.

Toolchain and Mathlib objects MUST include retrievable manifest artifact references. Source closure and axiom policy bytes must also be retrievable. Artifact integrity and artifact availability are separate properties.

## 8. Canonical report serialization and signature binding

1. Serialize UTF-8 JSON using RFC 8785 JCS. Reject duplicate keys, invalid Unicode, NaN/Infinity and unsupported number forms.
2. Compute `report_hash = SHA-256(JCS(report_without_witness_attestation))`.
3. Every artifact is addressed by SHA-256 of exact bytes.
4. Detached manifest signatures cover exact UTF-8 manifest bytes under the manifest's specified final-LF convention.
5. Witness payload binds report_hash, statement canonical hash, proof_artifact_hash, source_closure_hash, olean_closure_hash, elaboration_options_hash, toolchain_hash, mathlib_hash, axiom_policy_hash, proof_artifact_mode, verification_result, timestamp, challenge and nonce.
6. No human-acceptance or approval object is part of this schema.

## 9. Versioning and migration

- Any change to required fields, trust semantics, digest coverage, accepted statuses or canonicalization is a breaking major version.
- Unknown schema versions are rejected.
- Unknown trust-affecting fields are rejected recursively; v1 schema uses `additionalProperties: false` for every object.
- Migrations are explicit deterministic transformations. A migrated report is a new derived artifact with its own digest/provenance; it does not inherit the old Witness signature.
- Never silently reinterpret v1 bytes using later semantics.

## 10. Third-party verification procedure

1. Fetch report; reject duplicate JSON keys; verify JCS and JSON Schema.
2. Fetch and hash all artifacts using `https-sha256-v1`.
3. Verify toolchain/Mathlib manifest signatures against the release-pinned public key/fingerprint obtained independently.
4. Verify toolchain, ELF interpreter, runtime, Mathlib commit/tree/manifest and source closure hashes.
5. Rebuild all dependencies from pinned source in a clean workspace; do not import untrusted OLean.
6. Recompute statement canonical hash and elaboration options hash.
7. Run Lean on exact target source and compare actual transitive axioms to retrieved policy bytes.
8. Verify Witness signature and challenge/nonce evidence.
9. Evaluate empirical and clinical claims using their own evidence and validation methods.

## 11. Yang belum dibuktikan

- JSON Schema semantic checks do not replace source-closure, canonicalization, signature and Lean rebuild validation.
- JCS implementation and duplicate-key rejection are not yet implemented or tested in MIZAN.
- Source rebuild from the complete Mathlib source closure has not been implemented or measured for cost.
- Artifact store, retention, redirect controls and clean-room retrieval are not deployed.
- No production release-pinned public key, signed baseline or Witness exists.
- Schema v1 does not prove Lean, host kernel, formalization or Witness software correct.

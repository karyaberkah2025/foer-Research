# MIZAN CORE — Witness Protocol v1

**Version:** 1.0.1 (adversarial revision)  
**Protocol status:** normative design; implementation is not yet present  
**Transport:** authenticated local IPC or mutually authenticated channel; production endpoint, peer identity and service manager MUST be documented.

## 1. Roles and process ownership

- **Generator (untrusted):** proposes theorem source and complete source bundle. It has no Witness key and cannot alter independently verified technical records.
- **Verifier:** checks provenance and dependencies, runs its own clean verification, creates canonical report/evidence. It cannot use the Witness private key.
- **Witness:** independently launched service with a dedicated identity, durable store, independent source rebuild and signing authority.

Witness MUST NOT be spawned as a child/descendant of Generator or Verifier. A service manager (e.g. systemd) or separately administered supervisor launches it. Generator/Verifier submit authenticated requests to its IPC endpoint.

## 2. Same-host isolation requirements and limits

The minimum same-host deployment MUST:
- Run Witness as a dedicated UID/GID, distinct from Generator and Verifier.
- Keep private key in an HSM or a file owned by Witness, mode 0400, with parent directories not writable/searchable by Generator/Verifier. Key bytes must never enter Generator/Verifier memory, environment, logs or artifacts.
- Verify `kernel.yama.ptrace_scope >= 2` at runtime (or a stricter supported LSM policy); record the effective value. Configuration-file presence alone is not evidence.
- Apply a versioned seccomp allowlist to Witness and its child Lean process, with only required syscalls. The allowlist must be derived from actual runtime needs and tested; a blanket permissive profile is not acceptable.
- Run Witness in dedicated PID, mount and IPC namespaces; drop all unnecessary capabilities, especially CAP_SYS_PTRACE; prohibit privileged containers.
- Restrict procfs visibility and authenticate IPC peers. No inherited file descriptors are accepted except explicitly enumerated descriptors.
- Verify process ancestry, namespace IDs, capabilities, seccomp mode, ptrace policy and key owner/mode at startup and in adversarial tests.

**Security statement:** same-host UID separation, namespaces, ptrace restrictions and seccomp are defense in depth, not an independent root of trust. A host-root or kernel attacker can still inspect/alter Witness memory or execution. Stronger independence requires a separately administered remote Witness and/or hardware-backed signing.

## 3. Signed attestation payload

The canonical payload MUST bind:
- `report_hash`
- `statement_hash`
- `source_closure_hash`
- `proof_artifact_hash`
- `elaboration_options_hash`
- `olean_closure_hash` (Witness-generated output closure, not trusted input)
- `toolchain_hash`
- `mathlib_hash`
- `axiom_policy_hash`
- `verification_result` independently observed by Witness
- `verification_mode = REBUILD_FROM_SOURCE`
- `timestamp`, exact 32-byte `challenge`, unique `nonce`
- protocol version, Witness key ID, run ID, challenge ID and action type.

Canonicalize using RFC 8785 JCS. Sign the domain-separated bytes:

`MIZAN-WITNESS-v1\n || JCS(payload)`

Signature means the identified Witness key attested to these exact bytes and checks. It is not a mathematical proof and does not prove the Witness host/software/key uncompromised.

## 4. Source rebuild protocol — mandatory for FORMALLY_PROVEN

A serialized Lean Expr is not treated as a stable portable proof format in this protocol. The report's proof artifact is the exact Lean source declaration that Lean must elaborate.

For any `FORMALLY_PROVEN` result or Witness attestation:
1. Witness fetches report, target Lean source, complete source closure, toolchain manifest, Mathlib manifest, axiom policy and all referenced artifacts.
2. Witness verifies every artifact's exact byte length and SHA-256, verifies manifest signatures against the release-pinned public key, and verifies the source closure includes all imported project and Mathlib source dependencies.
3. Witness creates a clean isolated workspace. It MUST NOT import Generator/Verifier-supplied `.olean` files or use an untrusted prebuilt Lake/Lean cache. Build dependencies from the pinned source closure using the pinned Lean/Lake toolchain.
4. Witness elaborates the exact target source/declaration in the rebuilt workspace, under the exact reported elaboration options. It independently inspects the actual transitive axiom set.
5. Witness records the resulting OLean closure as output evidence, along with the command, environment, Lean hash, source closure hash, options hash, exit classification and kernel result.
6. Witness compares its independently obtained result and axioms with the Verifier report. Any mismatch or missing source artifact => no signature; result INCOMPLETE/UNKNOWN.

`proof_artifact_hash` is SHA-256 of exact target source bytes. `source_closure_hash` binds the complete source bundle. A supplied OLean is untrusted input and MUST be ignored/rejected. `LOAD_OLEAN` is not permitted for FORMALLY_PROVEN or Witness attestation.

## 5. Challenge issuance, registration and freshness

1. Verifier generates a 32-byte challenge using a cryptographically secure random generator and a unique challenge ID.
2. Before issuing it to a client, Verifier registers the challenge with Witness through authenticated IPC. Witness persists state `ISSUED` with issued_at, expires_at, run_id, statement_hash, report_hash, action_type, nonce and authenticated Verifier identity.
3. TTL is 10 minutes; clock skew tolerance is 5 minutes. Challenges bind `(challenge_id, challenge, run_id, statement_hash, report_hash, action_type)`.
4. Witness uses UTC wall clock synchronized by the configured NTP service for persisted timestamps; it rejects new authorization if synchronization/offset is unverifiable. CLOCK_MONOTONIC is used only for in-process elapsed time.
5. Challenge freshness applies to new technical attestations only. Historical signed reports remain auditable after expiry.
6. A challenge cannot be transferred to another statement, run, report, authenticated Verifier or action.

## 6. Atomic consume, nonce and attestation persistence

Witness owns the authoritative challenge/nonce/attestation database. Verifier cannot directly mutate it.

For SQLite/WAL implementation:
- Enable WAL and foreign keys; use `BEGIN IMMEDIATE` for every state-changing operation; set production `synchronous=FULL`; enforce unique constraints on challenge_id and nonce.
- Challenge consume, nonce insert and attestation record/signature persistence MUST occur in one transaction. A split T1/T2 sequence is forbidden.
- Witness authenticates Verifier and validates request binding/freshness before beginning the transaction. Under `BEGIN IMMEDIATE`, it conditionally transitions ISSUED→CONSUMED, inserts nonce and attestation row, signs the canonical payload, stores signature bytes, then commits.
- Signature bytes MUST NOT be returned/published before commit succeeds.
- Crash before commit: rollback leaves challenge ISSUED and no attestation. Retry may proceed.
- Crash after commit but before response: authenticated idempotent retry returns the already committed byte-identical attestation; it MUST NOT create a second ledger row or signature.
- Concurrent duplicate submission: exactly one new transaction succeeds; the other receives CHALLENGE_REPLAY unless it is an identical idempotent retry by the same authenticated principal.
- If separate stores are ever unavoidable, a durable outbox/idempotency protocol with equivalent crash guarantees is required; best-effort cross-store writes are prohibited.

State model:

```text
Verifier generates challenge
        |
        v
Witness registers ISSUED (durable)
        |
        v
Verifier submits authenticated report + nonce
        |
        v
Witness verifies source rebuild, bindings and freshness
        |
        v
BEGIN IMMEDIATE
  ISSUED -> CONSUMED
  INSERT nonce
  INSERT attestation + signature
COMMIT
        |
        v
Return committed signature
        |
        v
Append technical attestation only; no human disposition is created
```

## 7. Artifact retrieval protocol

All report artifacts use content-addressed HTTPS retrieval protocol `https-sha256-v1`:
- Each artifact reference contains an HTTPS URI, SHA-256, exact byte length and media type.
- Consumer performs GET, verifies expected length and SHA-256 locally; server-provided digest headers are not trusted.
- Redirects are rejected unless destination origin is explicitly allowlisted by deployment policy.
- Authentication may use short-lived read-only credentials; secrets never enter the report.
- Artifact store must retain source, toolchain/Mathlib manifests, axiom policy, trace, target source and generated evidence for the declared retention period.
- Missing/unavailable artifact => INCOMPLETE; hash mismatch => REJECTED. No original-host access is permitted as a hidden dependency for clean-room verification.

## 8. Technical attestation boundary

A Witness signature attests only to the exact technical checks and artifact bytes named in its payload. It is not a mathematical proof by itself, empirical evidence, clinical truth, or research acceptance. The research execution path has no `HUMAN_ACCEPTED` state, human disposition record, panel approval, or human-approval endpoint. Technical attestation never grants permission to run unrelated research or use a clinical result.

No production-key-unavailable fallback to test key is allowed. Test fixtures reside only under `engine/trust/fixtures/` and MUST carry `deployment_status = "TEST_ONLY"`. Production verification rejects that status and rejects fixture paths.

## 9. Acceptance tests

- Verifier reports PROVEN with invalid source → Witness independently rebuilds and refuses to sign.
- Supplied forged OLean alongside clean-looking source → Witness ignores/rejects OLean and rebuilds from source.
- `LOAD_OLEAN` report with FORMALLY_PROVEN → reject.
- Missing source dependency or unavailable artifact → INCOMPLETE/UNKNOWN.
- Alter proof source after report → hash mismatch.
- Generator ptrace attach to Witness → EPERM; read `/proc/<witness_pid>/mem` → EACCES.
- Verify Witness is not Generator/Verifier descendant; check ptrace_scope, seccomp, namespace IDs, capabilities and key file ownership/mode.
- Two concurrent requests with one challenge → exactly one new attestation; duplicate is CHALLENGE_REPLAY.
- Crash before commit → rollback; retry may proceed.
- Crash after commit before response → retry returns same committed attestation, no duplicate.
- Reuse nonce or bind challenge to another statement/run/action → reject.
- Expired challenge or unsynchronized clock → reject new authorization.
- Modify signed report/artifact after attestation → signature/hash verification fails.
- TEST_ONLY fixture cannot pass production verification even when its fixture signature is valid.
- Witness attestation creates only a technical attestation record; no research-acceptance or human-disposition state exists.

## 10. Yang belum dibuktikan

- Separate service launch, UID/GID, ptrace policy, seccomp allowlist, namespaces and key custody are not implemented.
- Same-host Witness remains vulnerable to host-root/kernel compromise.
- Independent clean source rebuild and complete source closure are not implemented.
- Atomic SQLite/WAL challenge/nonce/attestation transactions and crash-recovery behavior are not implemented or tested.
- NTP configuration and clock-step detection are not operationally exercised.
- Content-addressed artifact store, redirect policy, retention and clean-room fetch are not deployed.
- No production Witness key or production baseline exists.

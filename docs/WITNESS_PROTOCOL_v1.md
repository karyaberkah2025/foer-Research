# MIZAN CORE — Witness Protocol v1

**Version:** 1.0.0  
**Protocol status:** normative design; implementation is not yet present  
**Transport:** authenticated local IPC or mutually authenticated channel; production deployment must document endpoint and peer identity

## 1. Roles and separation

- **Generator (untrusted):** proposes candidate, Lean statement and proof term. It has no Witness signing key and cannot write HUMAN_ACCEPTED records.
- **Verifier (trusted verification boundary):** validates toolchain/dependencies, executes sandboxed verification, creates canonical report and evidence bundle. It cannot use the Witness private key.
- **Witness (human-governed attestation):** separate process and credentials. It independently validates report schema/provenance/digests/challenge/evidence and independently runs the pinned Lean kernel on the exact statement and proof term.
- **Human Authority:** separately approves or rejects knowledge through an authenticated human decision. Witness signature does not imply human acceptance.

The Witness MUST NOT sign a JSON field saying `PROVEN` without independently checking the actual proof term. It must retrieve or receive the statement and proof term bytes, hash them, verify their bindings, and run the approved Lean kernel itself.

## 2. Trust boundaries

```text
Generator (untrusted)
  | candidate + statement + proof term
  v
Verifier (verification boundary)
  | canonical report + complete evidence bundle
  v
Witness (separate process / separate credentials)
  | independent Lean check + provenance + freshness + signature
  v
Human Authority
  | explicit authenticated accept/reject decision
  v
Human-Accepted Knowledge
```

No direct edge exists from Generator to Witness signing, or from Verifier to Human-Accepted Knowledge. Same-host process separation does not defeat host-root/kernel compromise; that remains in the TCB.

## 3. Signed attestation payload

The canonical payload MUST bind all of the following fields:

| Field | Meaning |
|---|---|
| report_hash | SHA-256 of canonical Verification Report bytes, excluding the attestation envelope. |
| statement_hash | SHA-256 of exact Lean statement source bytes. |
| source_closure_hash | Digest of normalized source closure. |
| olean_closure_hash | Digest of complete consumed OLean closure. |
| toolchain_hash | Digest of signed toolchain manifest and its pinned artifacts. |
| mathlib_hash | Digest binding Mathlib commit/tree/manifest/OLean marker and closure. |
| axiom_policy_hash | Digest of exact domain policy applied. |
| verification_result | Result independently observed by Witness, not copied from untrusted report. |
| timestamp | Witness timestamp in UTC. |
| challenge | Exact 32-byte challenge, encoded unambiguously (hex or base64url). |
| nonce | Unique, unpredictable, single-use nonce. |

Also include protocol version, Witness key ID, run ID, challenge ID, action type and algorithm/canonicalization identifier. Canonicalize the payload using RFC 8785 JCS before signing. The signature input is domain-separated, for example:

`MIZAN-WITNESS-v1\n || JCS(payload)`

The signature proves that the identified Witness key attested to these bytes. It does not independently prove that the Witness software or key was uncompromised.

## 4. Challenge issuance and binding

1. Verifier creates a 32-byte challenge using a cryptographically secure random generator and a unique challenge ID.
2. Challenge record is stored with state `ISSUED`, issued_at, expires_at, run_id, statement_hash and action_type.
3. Challenge TTL is 10 minutes. Clock skew tolerance is 5 minutes. Expiration applies to new authorization actions; historical reports remain auditable.
4. Challenge is bound to `(challenge_id, run_id, statement_hash, action_type, report_hash)`; it cannot be transferred to another statement, run or action.
5. Witness validates timestamp, challenge length, nonce uniqueness, expected bindings and current status before checking/signing.
6. Challenge is not reusable, even if a prior request failed after consumption.

## 5. Atomic consume and replay resistance

Challenge state transitions:

```text
ISSUED
  | atomic compare-and-swap / serializable transaction
  v
CONSUMED
  | signature verified + attestation ledger row committed
  v
ATTESTED

Any stale, duplicate, mismatched or already-consumed request -> REJECTED
```

The challenge store MUST provide atomic compare-and-swap or a serializable transaction with a uniqueness constraint on challenge ID and nonce. On receipt of a signed approval request:

1. Validate cryptographic signature, report digest, statement binding and freshness.
2. Begin a serializable transaction.
3. Atomically change challenge state from ISSUED to CONSUMED only if challenge ID, nonce, run, statement, action and expiry match.
4. Insert attestation record and nonce record in the same transaction.
5. Commit. If any step fails, rollback. A crash after commit cannot make the challenge reusable.
6. Two parallel submissions for the same challenge: exactly one transaction succeeds; the other receives `CHALLENGE_REPLAY`.

If the implementation uses separate stores, it must provide equivalent atomicity through a durable idempotency protocol; a best-effort read-then-write is not acceptable.

## 6. Independent kernel verification

Witness MUST:

- Verify report schema and reject unsupported versions/unknown trust-affecting fields.
- Fetch and hash statement and proof term bytes; compare to report hashes.
- Verify source/OLean closure, signed toolchain and Mathlib manifests against the release-pinned key.
- Verify required evidence and dependency observation completeness.
- Independently invoke the pinned Lean kernel on the exact statement and proof term; verify the result is successful and the statement identity is exact.
- Independently extract or validate the actual axiom set against the policy hash.
- Compare its result with the Verifier report. Any disagreement => reject attestation.
- Record Lean binary hash, invocation parameters, output/exit classification and evidence hashes in the Witness record.

The Witness may share the same pinned Lean binary as the Verifier, but it must verify the binary's hash itself and execute the kernel independently. If the Witness cannot obtain the exact proof term or statement bytes, it MUST refuse to sign.

## 7. Human acceptance boundary

Witness attestation is not human approval. The human authority operation is a distinct action, requires its own authenticated credential/signature and records actor, rationale, timestamp, report hash, Witness attestation hash and decision. `FORMALLY_PROVEN` and Witness-attested reports remain unaccepted until a valid human decision is committed.

No production-key-unavailable fallback to test key is allowed. Test keys are isolated from production and clearly marked.

## 8. Acceptance tests

- Verifier sends `PROVEN` with invalid proof term: Witness independently runs Lean and refuses to sign.
- Proof term changed after report generation: hash mismatch; reject.
- Statement A challenge submitted for statement B: reject.
- Challenge older than 10 minutes (outside permitted skew): reject.
- Timestamp outside allowed 5-minute clock skew: reject or mark freshness unverifiable.
- Two concurrent approval requests use the same challenge: one succeeds, one returns `CHALLENGE_REPLAY`.
- Reuse nonce under a new challenge: reject.
- Modify any signed report field: signature verification fails.
- Witness private key is unreadable to Generator and Verifier identities.
- Witness attestation without human action does not create HUMAN_ACCEPTED state.
- Test key cannot be used when production key is missing.

## 9. Yang belum dibuktikan

- A separate Witness executable/process, credential boundary and key custody are not implemented.
- Independent Lean execution by Witness is a design requirement, not current behavior.
- Atomic challenge/nonce persistence and crash consistency have not been implemented or concurrency-tested.
- The selected IPC/network transport, peer authentication and denial-of-service controls remain to be implemented.
- Same-host Witness remains exposed to host-root/kernel compromise.
- No production Witness key, human authority key provisioning or multi-actor governance policy has been operationally validated.

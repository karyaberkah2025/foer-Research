# MIZAN CORE — Trust Architecture v1

**Version:** 1.0.0  
**Status:** normative specification before A1  
**Repository:** `karyaberkah2025/foer-Research`, branch `main`

## 1. Governing principle

**MIZAN tidak boleh menganggap sesuatu tepercaya hanya karena MIZAN sendiri yang menyatakannya tepercaya.**

Trust claims must be anchored outside the component making the claim, bound to verifiable bytes, checked by a separately governed process, and remain subject to explicit human authority. A specification is a contract to test, not evidence that the implementation is secure.

## 2. Three trust domains and human authority

```text
DISCOVERY (untrusted)
    candidate + statement + proof term
              |
              v
VERIFICATION (trusted verification boundary)
    toolchain + dependency + sandbox + Lean kernel + axiom policy
              |
              v
WITNESS (separate process, credentials and independent Lean run)
    schema + provenance + digests + challenge + nonce + evidence
              |
              v
HUMAN AUTHORITY
    explicit authenticated acceptance / rejection
              |
              v
HUMAN ACCEPTED KNOWLEDGE
```

There is no direct Discovery → Human Accepted Knowledge path. The Generator does not possess the Witness key. The Verifier does not decide human acceptance. The Witness does not turn its signature into mathematical truth. Human acceptance is a distinct authenticated action.

## 3. Decisions locked by Challenges #1–#3

The following decisions are normative and MUST NOT be changed by implementation convenience:

1. **Trust anchor:** signed hash pinning with out-of-band bootstrap. Toolchain and Mathlib manifests live at `engine/trust/trusted-toolchain.toml` and `engine/trust/trusted-mathlib.toml`, each with detached signature. Public key is pinned in MIZAN release binary; humans verify fingerprint independently. Baseline changes require valid signature. Hash pinning binds bytes to an identity already trusted; it does not prove the artifact is uncompromised.
2. **Dependency observation:** Lean/Lake `--deps` and `--src-deps` remain declarations. `strace` or equivalent observation is a cross-check, not a trust root. Declaration/observation mismatch => UNKNOWN. Full trace is retained as CI artifact. Failed observation => INCOMPLETE, never PASS. Host kernel remains in TCB.
3. **Witness:** Generator → Verifier → Witness → Human Authority. Witness validates schema, provenance, digest, challenge and required evidence; it independently runs Lean on exact statement/proof term. Signature payload binds report_hash, statement_hash, source_closure_hash, olean_closure_hash, toolchain_hash, mathlib_hash, axiom_policy_hash, verification_result, timestamp, challenge and nonce. Signature proves provenance/integrity of the attested bytes, not formal truth by itself. No test-key fallback.
4. **Useful lemma:** utility is a property of lemma × target × algorithm × configuration × resource budget. Record proof_search_algo, algorithm_version, configuration_hash, seed, timeout_ms, baseline vs with-lemma metrics, proof_term_hash, elapsed time and memory. Outcomes: USEFUL_FOR_ALGORITHM_A, NEUTRAL, HARMFUL, INCONCLUSIVE. Never claim universal lemma usefulness.
5. **Determinism:** semantic reproducibility is primary; byte-identical proof output is not required. Statement, kernel acceptance, axiom policy, toolchain provenance and result must be consistent.
6. **Axiom policy:** domain-aware profiles (e.g. pure_arith, classical_math, verified_computation) each contain domain_id, policy_version, allowed_axioms, forbidden_axioms, policy_hash and human_approval. Actual transitive axioms are inspected. An axiom outside the profile yields CONDITIONAL with AXIOM_OUT_OF_DOMAIN.
7. **Freshness:** 10-minute challenge TTL; 32-byte CSPRNG challenge; single-use; 5-minute clock-skew tolerance. Historical reports remain auditable; freshness gates new authorization actions only.
8. **Human acceptance:** fail-closed until separate test/production keypairs, sign→verify→approve→ledger readback E2E, CI replay test, post-signature tamper rejection and auditable production key provisioning/custody all pass. Multi-actor approval is tested when governance policy requires it. FORMALLY_PROVEN ≠ HUMAN_ACCEPTED.
9. **Technical corrections:** `ldd` alone is insufficient (static binaries, `dlopen`, mapped libraries and ELF interpreter matter); Mathlib tag must be supplemented by tree hash and artifact digest; `--map-root-user` does not remove host-access risk; exit 137 is not automatically OOM; report schema is versioned, canonical and explicitly migrated.
10. **Implementation order:** Spec v1 → A1 → A2 → A3 → A4 → B → C → D. Pantograph and Goedel-Architect do not enter the trust environment before A and B pass.

## 4. Five final adversarial questions

### 4.1 Can the trust anchor still be replaced through repository compromise?

**Answer: yes, if the attacker can replace the release trust anchor or compromise the signing authority.** A repository-only attacker must not be able to replace the effective trust anchor by changing a public key stored beside the manifest.

**Failure model**
- Attacker pushes a replacement `trusted-toolchain.toml` and a matching signature under an attacker-controlled key.
- Attacker edits a repository-stored public key or CI variable and attempts to make CI trust the new key.
- A legitimate signing key is stolen or an operator signs a malicious baseline.

**Mitigations**
- Pin the public key/fingerprint in the trusted MIZAN release binary; verification must not load its root key from the same mutable repository.
- Verify manifest signature against that pinned key and compare the fingerprint with a human-verified value obtained through an independent channel.
- Initial baseline is manually generated and reviewed, never auto-generated by CI.
- Changes to baseline require a valid signature from the pinned key; key rotation requires a separately reviewed release transition.
- Prefer offline signing or hardware-backed YubiKey/HSM custody, with auditable ceremony and revocation process.
- Be explicit: if an attacker can replace the trusted release binary itself or compromise the signing key and release process, the root can still be compromised. Release distribution therefore needs its own external integrity controls.

**Acceptance test**
1. PR changes `trusted-toolchain.toml` without a valid signature: CI rejects.
2. PR carries a valid signature from a key whose fingerprint differs from release-pinned key: CI rejects.
3. Repository changes its public-key file but not the trusted release pin: verification still uses release pin and rejects.
4. Key rotation without approved transition/release pin: reject.

### 4.2 Can Witness sign false evidence supplied by Verifier?

**Answer: yes, if Witness only validates JSON schema and digests.** Schema-valid evidence can still be false. Witness is an attestation of checks it actually performed, not a passive report-signing service.

**Failure model**
- Compromised or buggy Verifier claims PROVEN and supplies a syntactically valid report.
- Proof term is invalid, belongs to another statement, or was not the artifact checked.
- Witness signs report without running a kernel.

**Mitigations**
- Witness receives or fetches actual statement and proof term bytes, not only report JSON.
- It verifies their hashes and binding to report.
- It independently runs Lean kernel on exact statement/proof term using a Lean executable whose hash matches the pinned toolchain manifest.
- It independently validates dependency closure, axiom policy and required evidence; compares its result with Verifier.
- Signed payload explicitly states what was independently checked: Lean executable hash, statement hash, proof-term hash, result, report hash, closure hashes, policy hash, timestamp, challenge and nonce.
- Signature meaning is limited to provenance and integrity of that attestation. It does not prove Witness software/key uncompromised or that formalization matches real-world intent.

**Acceptance test**
- Verifier sends report `FORMALLY_PROVEN` with invalid proof term: Witness runs Lean and refuses to sign.
- Alter proof term or statement after Witness check: hash mismatch and signature verification fails.
- Witness cannot obtain artifact bytes: no attestation.

### 4.3 Does dependency observation cover every artifact affecting elaboration?

**Answer: not yet.** `--deps` and `--src-deps` are declarations; observation is needed to detect undeclared runtime inputs.

**Failure model**
- Lean plugin/tactic extension is loaded through `dlopen`.
- Runtime reads a library or OLean file absent from declared closure.
- Environment variables or Elan/Lake user configuration redirect dependency resolution.
- Output parsing or locale/timezone affects interpretation of the run.
- Trace is incomplete or the process exits before mapped-file capture.

**Mitigations**
- Retain `--deps`/`--src-deps` as declarations and cross-check with `strace` or equivalent syscall observation.
- Capture `/proc/<pid>/maps` while the checker is alive, or use equivalent namespace-aware mapped-file capture; hash mapped executables and libraries, including dynamic loads.
- Snapshot relevant environment in report; force `LEAN_PATH`, `LD_PRELOAD` and `LD_LIBRARY_PATH` empty unless a separately signed explicit policy requires otherwise.
- Control and record `PATH`, `LAKE_HOME`, `ELAN_HOME`, HOME, locale and timezone.
- Hash `~/.elan/settings.toml` or use an isolated controlled home/config; do not trust mutable user settings.
- Use structured Lean process status/diagnostics and kernel acceptance, not free-form success-string matching.
- Trace failure, truncation, unknown mapping or mismatch => INCOMPLETE/UNKNOWN; never PASS.

**Acceptance test**
- Set `LEAN_PATH` to a directory containing an extra malicious/undeclared OLean: audit reports ENV_MISMATCH or UNDECLARED_DEPENDENCY and result UNKNOWN.
- Load an undeclared plugin through `dlopen`: observed mapping differs from manifest/declaration and audit fails closed.
- Disable trace or mapped-file capture: audit INCOMPLETE, never PASS.
- Change Elan settings: config/provenance mismatch is reported.

### 4.4 Is challenge protocol safe against race and double submission?

**Answer: not without atomic state transition.** A read-then-write challenge check is raceable.

**Failure model**
- Two concurrent approval requests validate the same still-ISSUED challenge and both write an attestation.
- Challenge for statement A is replayed for statement B or another action.
- Process crashes between challenge consumption and ledger write, leaving ambiguous reusable state.

**Mitigations**
- Verifier generates 32-byte CSPRNG challenge and stores challenge ID, nonce, issue/expiry time, run ID, statement hash and action type.
- Witness signs canonical payload hash bound to challenge and nonce.
- Challenge is single-use with 10-minute TTL and 5-minute clock-skew tolerance.
- Consume with compare-and-swap or serializable database transaction; challenge consume, nonce insert and attestation ledger write occur atomically.
- Bind challenge to `(statement_hash, run_id, action_type, report_hash)`.
- If transaction fails, rollback; if it commits, challenge remains consumed even if the client loses the response. Idempotent retrieval may return the committed result but cannot create a second attestation.

**Acceptance test**
- Submit two parallel approval requests with same challenge: exactly one succeeds; other returns CHALLENGE_REPLAY.
- Use valid challenge for statement A against statement B: reject.
- Reuse nonce under new challenge: reject.
- Crash at transaction boundaries and restart: no duplicate ledger record and no consumed challenge becomes reusable.

### 4.5 Is report schema sufficient for third-party verification without original MIZAN host?

**Answer: not if it contains only hashes and status fields.** Third-party verification requires actual bytes or stable retrievable references plus a procedure.

**Failure model**
- Report contains proof-term hash but proof term is unavailable.
- Statement source, toolchain or Mathlib artifacts cannot be fetched.
- Manifest hash is present but actual manifest/tree/artifact closure is missing.
- Third party cannot determine axiom policy or how to invoke the checker.

**Mitigations**
- Report contains Lean statement source and reference to actual proof term artifact with hash, byte length and media type.
- Include source closure and complete OLean closure manifests as retrievable content-addressed artifacts.
- Include toolchain manifest and hashes for Lean/Lake/Elan/ELF interpreter/runtime dependencies.
- Include Mathlib commit, tree hash, dependency manifest digest and OLean marker hash.
- Include complete axiom policy definition and actual observed axioms.
- Define exact independent verification procedure, canonicalization, command/environment requirements and expected result semantics.
- Include Witness signature, pinned key ID/fingerprint and signed payload fields.
- Artifact store references must be fetchable without access to original MIZAN host; consumer re-hashes every byte. Missing artifact means independent verification INCOMPLETE, not PASS.

**Acceptance test**
- A clean third-party machine, with only report + artifact store + MIZAN specification + Lean binary matching signed manifest, fetches all referenced bytes, validates hashes/signatures, runs Lean independently and reproduces the kernel result without access to original host.
- Remove or alter any required artifact: independent verification fails closed.

## 5. Epistemic and proof semantics

- A finite dataset supports empirical hypotheses; it does not establish uniqueness of a universal mathematical rule.
- A Lean kernel proof is relative to exact definitions, imported artifacts, axioms and toolchain reported. It is not a guarantee that the formal statement faithfully models a real-world question.
- `FORMALLY_PROVEN` means kernel acceptance only.
- `INDEPENDENTLY_CHECKED` requires a separately executed checker (including Witness's independent Lean run).
- `HUMAN_ACCEPTED` requires a distinct, authenticated human decision. It cannot be inferred from proof or Witness signature.
- Domain policy checks actual transitive axioms, not merely a human-readable domain label.
- Useful lemma status is algorithm-, target-, config- and budget-relative, not universal.
- The four methodological inspirations (TARTEEB, TAHAQQIQ, ISTIDLAL, UMRAN) are research-method analogues. Their actual implementation maturity must be reported separately; naming a module does not prove the methodology is implemented.

## 6. Implementation gates

1. **Spec v1:** eight normative artifacts exist on main; schema parses; example signatures verify; threat/test contracts reviewed.
2. **A1:** signed toolchain manifest, release-pinned key, pre/post hashes for Lean/Lake/Elan/ELF interpreter/runtime dependencies.
3. **A2:** signed Mathlib manifest, tree and artifact digests, trace and declared-vs-observed dependency audit.
4. **A3:** user/PID/IPC/network namespace isolation, private `/dev/shm`, read-only checkout and cgroup v2 limits.
5. **A4:** evidence-based failure classification; only parseable trusted Lean error may be PROOF_FAILED.
6. **B:** separate Witness, independent Lean check, atomic challenge/nonce, freshness, replay and tamper tests.
7. **C:** genuine lemma discovery with algorithm-relative utility metrics.
8. **D:** four methodology operations become measurable and adversarially testable.

Pantograph and Goedel-Architect remain outside the trust environment until A and B have passed their acceptance tests.

## 7. Yang belum dibuktikan

- This architecture and its eight specification artifacts are not implementation evidence.
- The release binary does not yet demonstrate an embedded production trust anchor and out-of-band fingerprint process.
- Production signing keys, baseline manifests and key custody are not yet established.
- Witness does not yet independently run Lean or hold separate production credentials.
- Atomic challenge/nonce storage and replay resistance are not yet implemented.
- Dependency observation completeness, mapped-library capture and third-party artifact availability are not yet demonstrated.
- A3 namespaces/cgroups and A4 classification are not yet implemented and tested.
- A clean-room third-party verification has not yet been performed.
- The host kernel remains in TCB; no same-host sandbox claim removes this dependency.

# MIZAN CORE — Trust Architecture v1

**Version:** 1.0.1 (adversarial revision)  
**Status:** normative specification; A1 remains blocked until the revision's acceptance tests are implemented and pass  
**Repository:** `karyaberkah2025/foer-Research`, branch `main`

## 1. Governing principle

**MIZAN tidak boleh menganggap sesuatu tepercaya hanya karena MIZAN sendiri yang menyatakannya tepercaya.**

Trust claims must be anchored outside the component making the claim, bound to verifiable bytes, checked by a separately governed process, and remain subject to independent technical verification. A specification is a contract to test, not evidence that the implementation is secure.

## 2. Three technical trust domains

```text
DISCOVERY (untrusted)
    candidate + source bundle
              |
              v
VERIFICATION (trusted verification boundary)
    clean source rebuild + Lean kernel + provenance + dependency audit
              |
              v
WITNESS (separately launched, separately credentialed)
    independent clean source rebuild + Lean kernel + atomic attestation
              |
              v
INDEPENDENT TECHNICAL AUDIT
    source + provenance + digest + kernel checks
              |
              v
VERIFIED TECHNICAL ARTIFACT
```

There is no direct Discovery → Verified Technical Artifact path. The Generator does not possess the Witness key. The Verifier independently checks the exact claim and artifacts. The Witness signature records technical attestation only; no human-acceptance state, approval actor, or clinical authorization is created.

## 3. Decisions locked by Challenges #1–#3

The following decisions remain normative and MUST NOT be changed by implementation convenience:

1. **Trust anchor:** signed hash pinning with out-of-band bootstrap. Production manifests are located at `engine/trust/trusted-toolchain.toml` and `engine/trust/trusted-mathlib.toml`, each with detached signature. Public key is pinned in MIZAN release binary; an independent release-verification process checks the fingerprint. Baseline changes require valid signature. Hash pinning binds bytes to an identity already trusted; it does not prove the artifact is uncompromised.
2. **Dependency observation:** Lean/Lake `--deps` and `--src-deps` remain declarations. `strace` or equivalent observation is a cross-check, not a trust root. Declaration/observation mismatch => UNKNOWN. Full trace is retained as CI artifact. Failed observation => INCOMPLETE, never PASS. Host kernel remains in TCB.
3. **Witness:** Generator → Verifier → Witness → Verified Knowledge Ledger. Witness validates schema, provenance, digest, challenge and required evidence; independently rebuilds the full source closure and runs the pinned Lean kernel. Signature binds report_hash, statement_hash, statement_canonical_hash, proof_artifact_hash, source_closure_hash, olean_closure_hash, elaboration_options_hash, toolchain_hash, mathlib_hash, axiom_policy_hash, proof_artifact_mode, verification_result, timestamp, challenge and nonce. Signature proves provenance/integrity of the attested bytes, not formal truth by itself. No test-key fallback.
4. **Useful lemma:** utility is a property of lemma × target × algorithm × configuration × resource budget. Record proof_search_algo, algorithm_version, configuration_hash, seed, timeout_ms, baseline vs with-lemma metrics, proof_term_hash, elapsed time and memory. Outcomes: USEFUL_FOR_ALGORITHM_A, NEUTRAL, HARMFUL, INCONCLUSIVE. Never claim universal lemma usefulness.
5. **Determinism:** semantic reproducibility is primary; byte-identical proof output is not required. Statement, kernel acceptance, axiom policy, toolchain provenance and result must be consistent.
6. **Axiom policy:** domain-aware profiles (e.g. pure_arith, classical_math, verified_computation) each contain domain_id, policy_version, allowed_axioms, forbidden_axioms, policy_hash and policy_provenance. Actual transitive axioms are inspected. An axiom outside the profile yields CONDITIONAL with AXIOM_OUT_OF_DOMAIN.
7. **Freshness:** 10-minute challenge TTL; 32-byte CSPRNG challenge; single-use; 5-minute clock-skew tolerance. Historical reports remain auditable; freshness gates new technical attestations only.
8. **No approval state:** the research and proof-verification pipeline emits technical statuses only. There is no HUMAN_ACCEPTED state, signed human disposition, panel approval, or human-review gate. FORMALLY_PROVEN is not equivalent to empirical or clinical truth.
9. **Technical corrections:** `ldd` alone is insufficient; Mathlib tag must be supplemented by tree hash and artifact digest; `--map-root-user` does not remove host-access risk; exit 137 is not automatically OOM; report schema is versioned, canonical and explicitly migrated.
10. **Implementation order:** Spec v1 → A1 → A2 → A3 → A4 → B → C → D. Pantograph and Goedel-Architect do not enter the trust environment before A and B pass.

## 4. Five final adversarial questions

### 4.1 Can the trust anchor still be replaced through repository compromise?

**Answer: yes, if the attacker can replace the trusted release or compromise the authorized signing authority.** A repository-only attacker must not be able to replace the effective trust anchor by changing a repository-stored public key.

**Failure model**
- Attacker pushes a replacement manifest and signature under an attacker-controlled key.
- Attacker edits a repository-stored public key or CI variable and attempts to make CI trust the new key.
- Signing key is stolen, or an operator signs a malicious baseline.

**Mitigations**
- Pin the public key/fingerprint in the trusted MIZAN release binary. Runtime and CI verification MUST obtain the trust root from that release pin, never from a key file adjacent to the manifest.
- Verify manifest signature against that pinned key and compare the fingerprint with a release-pinned value obtained through an independent channel.
- Initial production baseline is manually generated and reviewed; CI never generates or blesses it.
- Baseline changes require a valid signature from the currently authorized key. Key rotation requires a reviewed transition record and a new release pin.
- Prefer offline signing or hardware-backed YubiKey/HSM custody, with audited ceremony and revocation.
- Explicit residual: compromise of the release distribution/root signing process or authorized signing key can compromise the trust anchor.

**Acceptance tests**
1. Manifest changed without a valid pinned-key signature → CI/runtime reject.
2. Manifest signed by valid but unpinned key → reject.
3. Repository public-key substitution while release pin is unchanged → still reject.
4. Key rotation without approved transition and new release pin → reject.

### 4.2 Can Witness sign false evidence supplied by Verifier?

**Answer: yes, if Witness only validates schema and digests.** Schema-valid evidence can still be false. Witness is an attestation of checks it actually performed, not a passive report-signing service.

**Failure model**
- Compromised or buggy Verifier claims PROVEN and supplies a syntactically valid report.
- A supplied `.olean` is forged, substituted, or not generated from the supplied source.
- Witness loads that `.olean` and treats successful import as independent kernel verification.

**Normative proof-artifact rule**
- A Lean Expr is not treated as a portable, stable proof serialization in this protocol. The report's `proof_term` artifact is the source declaration that asks Lean to elaborate the theorem; it is not a serialized kernel Expr.
- For `FORMALLY_PROVEN` and Witness attestation, the only accepted mode is `REBUILD_FROM_SOURCE`.
- Witness MUST create a clean workspace, fetch the complete signed/pinned source closure (including all imported project and Mathlib source dependencies), verify every artifact hash, and rebuild dependencies from source using the pinned Lean/Lake toolchain. It MUST NOT trust or import Generator/Verifier-supplied `.olean` files as inputs to the proof check.
- Witness then elaborates the exact target source in that rebuilt workspace, checks the declaration and actual transitive axioms, and records the generated OLean closure as output evidence. Any prebuilt OLean supplied by Generator/Verifier is untrusted input and MUST be ignored or rejected.
- `LOAD_OLEAN` may be represented in a report for diagnostic/history purposes, but it MUST NOT yield `FORMALLY_PROVEN`, Witness attestation, or a claim of empirical/clinical truth.
- The report's `proof_artifact_hash` is the SHA-256 of the exact target source artifact; `source_closure_hash` binds the complete source bundle. It is not a hash of a purported portable Lean Expr.

**Failure model**
- Verifier reports PROVEN but supplies an invalid theorem source.
- Verifier supplies valid target source alongside poisoned prebuilt OLean files.
- Witness builds against a partial source closure or silently uses a prebuilt cache.

**Mitigations**
- Witness receives/fetches exact target source and complete source closure, verifies all hashes and manifest pins, disables untrusted build caches and prebuilt OLean inputs, then performs a clean source build.
- The Witness process and its Lean executable are independently launched and hash-checked. Result, source closure, options and axiom set are independently recomputed.
- Signature states explicitly: `REBUILD_FROM_SOURCE`, Lean binary hash, source/proof artifact hash, statement canonical hash, options hash and independently observed result.
- A same-host Witness is not an independent hardware trust root; see §4.6.

**Acceptance tests**
1. `LOAD_OLEAN` + `FORMALLY_PROVEN` report → schema/semantic validator rejects.
2. Verifier claims PROVEN but target source fails elaboration → Witness refuses to sign.
3. Valid source plus forged OLean → Witness ignores/rejects supplied OLean and rebuilds from source; result is determined by rebuilt source.
4. Missing source dependency or unavailable artifact → INCOMPLETE/UNKNOWN, never attested.

### 4.3 Does dependency observation cover every artifact affecting elaboration?

**Answer: not by `strace open` alone.** Declared dependencies and runtime observation are separate evidence sources; neither alone is complete.

**Failure model**
- A malicious process opens an OLean file before tracing and inherits the file descriptor into Lean.
- A runtime plugin is loaded with `dlopen`, then unmapped before a final maps snapshot.
- File access is performed through an inherited descriptor, `memfd_create`, or `io_uring`.
- Environment is changed between pre-run capture and process execution.
- A trace is truncated or begins after loader activity.

**Mitigations**
- Preserve `--deps`/`--src-deps` as declarations and use `strace` or equivalent syscall observation as a cross-check; trace exec, file, descriptor, memory-mapping and process operations, not only `open/openat`.
- Supervisor MUST close all inherited descriptors except explicitly allowed standard streams before exec. Capture `/proc/<pid>/fd` at the exec boundary and reject unexpected descriptors as `UNDECLARED_FD`. Use close-on-exec and a close-range sweep; the test must deliberately attempt descriptor inheritance.
- Prohibit `io_uring` for the Lean checker through a seccomp policy or monitor all relevant io_uring operations. Treat unsupported/unobserved access mechanisms as INCOMPLETE.
- Supervisor captures `/proc/<pid>/maps` at process start and at a controlled stop immediately before process exit, and traces mmap/munmap and exec events during the entire run. A maps snapshot taken after process death is invalid. Any missing capture or unexplained mapping => INCOMPLETE/UNKNOWN.
- Construct the execution environment with `env -i` / `clearenv` semantics; explicitly set a minimal allowlist (PATH, HOME, locale, timezone and required Lean variables). Set LEAN_PATH, LD_PRELOAD and LD_LIBRARY_PATH empty. Hash the effective environment passed to exec; do not inherit Generator's environment.
- Hash or eliminate Elan/Lake user configuration using an isolated HOME and pinned settings. Record locale/timezone.
- Trace failure, truncation, unknown mapping, inherited FD or declaration/observation mismatch => INCOMPLETE/UNKNOWN; never PASS.

**Acceptance tests**
1. Poisoned LEAN_PATH / LD_PRELOAD / LD_LIBRARY_PATH → ENV_MISMATCH.
2. Generator opens an undeclared OLean, passes its FD through fork/exec, and Lean consumes it → UNDECLARED_FD.
3. An undeclared `dlopen` plugin appears in mappings/syscall trace → UNDECLARED_DEPENDENCY.
4. Disable maps capture, truncate trace, or attempt prohibited io_uring → INCOMPLETE/UNKNOWN.
5. Maps capture must be timestamped while process is alive; a post-exit-only capture is rejected.

### 4.4 Is the technical-attestation challenge protocol safe against race and double submission?

**Answer: not if challenge consumption and attestation persistence are separate transactions or separate uncoordinated stores.**

**Failure model**
- Challenge is consumed in transaction T1; process crashes before ledger write T2, losing the technical attestation record.
- Witness signs the same challenge twice because it does not own or atomically consume the challenge state.
- Two parallel requests both pass a read-before-write check.
- Process crashes after durable commit but before returning the signature; retry creates a duplicate record.

**Normative ownership and transaction rule**
- Verifier remains the challenge generator, preserving the locked protocol decision. The challenge MUST be registered with Witness's durable challenge store through an authenticated Verifier request before it is issued to a client.
- Witness owns the authoritative challenge/nonce/attestation store and performs the single-use consume. Verifier cannot directly mutate Witness state.
- For SQLite/WAL, all challenge, nonce and attestation rows MUST be changed in one transaction using `BEGIN IMMEDIATE`, uniqueness constraints on challenge_id and nonce, foreign-key enforcement, and a documented durability setting (production default `synchronous=FULL`). No T1/T2 split is allowed.
- Witness validates the authenticated Verifier request, payload binding, challenge TTL and nonce before the transaction. It then starts `BEGIN IMMEDIATE`, atomically changes ISSUED→CONSUMED, inserts nonce and attestation record, signs the exact canonical payload while the transaction is held, stores signature bytes, and commits. The signature MUST NOT be returned/published before commit succeeds.
- If commit fails or the process crashes before commit, SQLite rollback leaves challenge ISSUED and no attestation; retry may proceed. If commit succeeds but the response is lost, an idempotent retry returns the already committed attestation and MUST NOT create a second signature/ledger row.
- Two parallel submissions serialize; exactly one consumes the challenge. The other receives CHALLENGE_REPLAY or the already-committed idempotent response only when it is byte-identical to the same request and authenticated principal.
- If Witness and Verifier cannot share this transaction boundary, the protocol must use a durable outbox/idempotency design with equivalent crash guarantees; best-effort distributed writes are forbidden.

**Acceptance tests**
1. Two parallel same-challenge requests → exactly one new attestation; the other is CHALLENGE_REPLAY.
2. Same challenge bound to statement A but submitted for B → reject.
3. Kill Witness/Verifier before commit → rollback; challenge remains ISSUED; no attestation row.
4. Kill process after commit but before response → restart and retry returns same committed attestation; no duplicate.
5. Reuse nonce with another challenge → reject.
6. Verify SQLite WAL crash recovery and uniqueness under concurrent processes, not only threads.

### 4.5 Is report schema sufficient for third-party verification without original MIZAN host?

**Answer: not until statement identity, proof mode, options, policy bytes and artifact retrieval are precisely bound.**

**Failure model**
- Third party cannot reproduce statement hash because whitespace/Unicode/binder normalization is undefined.
- Third party does not know whether the verifier rebuilt source or loaded an OLean.
- Different elaboration options produce different environments/results.
- A policy hash is present but policy bytes are unavailable.
- Manifest hash exists but no retrieval mechanism exists.

**Mitigations**
- Define statement canonical form as JCS over an object containing module, declaration and the exact UTF-8 Lean source bytes. No whitespace stripping, alpha-renaming or semantic normalization is performed in v1. The exact-byte rule avoids pretending a text normalizer can prove semantic equivalence. Semantically equivalent source with different bytes has a different statement identity.
- Add `proof_artifact_mode` with values `REBUILD_FROM_SOURCE` and `LOAD_OLEAN`; conditional schema rule rejects LOAD_OLEAN whenever result is FORMALLY_PROVEN. Witness policy rejects LOAD_OLEAN for attestation regardless of report status.
- Add `proof_artifact_hash` over exact target source bytes and `source_closure_hash` over the complete source dependency bundle.
- Add canonical `elaboration_options` plus `options_sha256`; include Lean version, Lake invocation, maxHeartbeats/maxRecDepth, plugins disabled/allowlisted, and all effective options. Witness recomputes this digest.
- Define `axiom_policy_hash = SHA-256(JCS(policy_document))`; report includes the policy artifact reference and exact policy document bytes, including policy provenance record.
- Every artifact reference uses a content-addressed HTTPS retrieval protocol (`https-sha256-v1`): GET exact URI, require expected media type/length, verify SHA-256 locally, reject redirects to unapproved origins unless explicitly pinned, and never trust server-provided digest headers. Missing artifacts => INCOMPLETE.
- Include retrievable toolchain and Mathlib manifest artifacts and the release-pinned Witness public key/fingerprint. A third party rebuilds the source closure in a clean workspace using the manifest-matched Lean/Lake toolchain and compares the kernel result and axiom set.
- Unknown trust-affecting fields are rejected recursively (`additionalProperties: false` on every trust-bearing object).

**Acceptance tests**
1. Different whitespace/source bytes yield different canonical statement hashes; same exact bytes yield the same hash.
2. `FORMALLY_PROVEN + LOAD_OLEAN` is rejected by JSON Schema and semantic validator.
3. Different elaboration options change options hash and invalidate report/Witness binding.
4. Altered or unavailable policy/manifest/artifact bytes fail hash verification.
5. A clean third-party runner fetches all artifacts, rebuilds source, verifies the statement and reproduces the kernel result without original-host access.

### 4.6 Does same-host Witness provide meaningful independence?

**Answer: only limited process/credential separation; not an independent hardware or kernel trust boundary.** UID separation alone is insufficient.

**Failure model**
- Generator is an ancestor of Witness and can ptrace it under permissive Yama settings.
- Generator has CAP_SYS_PTRACE or can read Witness memory through procfs.
- Generator can influence Witness startup, environment, descriptors, namespaces or key-file permissions.
- Shared host root/kernel compromise can read Witness memory or replace its executable.

**Mitigations**
- Witness MUST be launched by a separately administered service manager (e.g. systemd unit) or independent supervisor, never spawned as a child by Generator/Verifier.
- Witness runs under a dedicated UID/GID; private key file is owned by Witness and mode 0400, or resides in an HSM. Generator/Verifier cannot read or mount its key storage.
- On supported Linux deployments set and verify `kernel.yama.ptrace_scope >= 2`; document LSM policy and procfs restrictions. Runtime checks must verify effective settings, not merely configuration files.
- Witness uses a seccomp allowlist tailored to its actual syscalls, with only the minimum required process execution, file access, IPC and signing operations. The allowlist itself is versioned and tested.
- Witness runs in its own PID, mount and IPC namespaces; Generator/Verifier cannot control its namespace init or inspect its procfs memory. No CAP_SYS_PTRACE or privileged container is permitted.
- Authenticate Verifier-to-Witness IPC; do not accept arbitrary local sockets or inherited descriptors.
- Residual boundary: same-host UID/namespace/seccomp controls are defense in depth, not an independent root of trust. A host-root or kernel attacker can still compromise Witness. Stronger independence requires a separately administered remote Witness and/or hardware-backed signing.

**Acceptance tests**
1. Generator attempts ptrace attach to Witness → EPERM.
2. Generator attempts read of `/proc/<witness_pid>/mem` → EACCES/permission denied.
3. Witness runtime reports ptrace_scope, seccomp mode, namespace IDs, capabilities and key ownership/mode; CI rejects missing controls.
4. Generator is not parent/ancestor of Witness; process ancestry and service manager unit are verified.
5. Run the same checks with an adversarial process holding no special UID assumptions; UID separation alone is not accepted as test evidence.

## 5. Trusted time, baseline rotation and ledger durability

### 5.1 Trusted time policy

- Witness host uses UTC wall clock disciplined by an explicitly configured NTP client/service (e.g. chrony or systemd-timesyncd); the selected source set and synchronization status are recorded in deployment configuration.
- Challenge issued_at/expires_at and signed timestamp use UTC wall-clock time. Witness rejects new authorization when time synchronization is absent, clock offset is unknown, or a detected clock step makes freshness unverifiable.
- Use CLOCK_MONOTONIC for in-process elapsed-time measurement and timeout enforcement; it is not a cross-reboot timestamp and is never substituted for UTC in signed reports.
- Apply the locked 10-minute TTL and ±5-minute skew tolerance. NTP is an operational time source, not a cryptographic timestamp authority; the design does not claim RFC 3161-grade trusted timestamping.
- Historical verification remains auditable after expiry. Expiry blocks new authorization only.

### 5.2 Baseline rotation procedure

1. Operator proposes a new toolchain/Mathlib baseline from a clean, reviewed build environment; CI does not generate or approve it.
2. Produce canonical manifest bytes, complete artifact inventory and hashes; independently inspect release notes, source provenance and known vulnerabilities.
3. Authorized offline/HSM key signs the new manifest. For key rotation, the currently trusted key signs a transition statement binding old/new key IDs, new fingerprint, activation time and revocation policy.
4. An independent release-verification process checks the new key fingerprint through a channel outside the repository.
5. Build a new MIZAN release embedding the approved key pin (and any approved revocation data). Publish the release with its own externally verifiable integrity metadata.
6. CI accepts the new baseline only when release pin, signature, manifest version and transition policy all agree. No automatic fallback to old/test key.
7. Retain old manifests, signatures, public keys, revocation records and reports for historical audit. New runs use the active baseline; historical reports are verified against the baseline that was active when they were signed.
8. Emergency recovery when old key is unavailable requires an independently governed recovery quorum and a new release; it is not a repository-only override.

### 5.3 Ledger format, integrity and recovery

- The current MIZAN authority ledger is SQLite. Witness challenge/nonce/attestation state MUST use a dedicated SQLite database owned by the Witness service (or a separately reviewed transactional store); it must not be writable by Generator or Verifier.
- Use WAL mode, foreign keys, unique constraints, `BEGIN IMMEDIATE` for state-changing challenge/nonce/attestation operations, and `synchronous=FULL` for the production attestation database. Document filesystem and storage assumptions; WAL on unsupported/network filesystems is not accepted.
- Attestation records are append-only at the application layer, protected by database triggers/permissions, and each record contains previous_entry_hash plus current_entry_hash = SHA-256(canonical record || previous_entry_hash). The Witness signs technical attestation entries.
- A hash chain detects internal modification only if a trusted checkpoint is retained independently. Periodically export canonical ledger checkpoints, sign them with the relevant authority key, and store them outside the host (e.g. immutable/object-lock storage). Do not claim WORM/remote anchoring until it is provisioned and verified.
- Backup procedure: checkpoint/export under a consistent SQLite snapshot; include database integrity_check result, schema version, chain head, sequence range and signed checkpoint; copy database plus WAL state using SQLite backup API or a documented quiesced procedure. Verify restoration on a clean host and compare chain head and signed checkpoint before resuming.
- Recovery procedure: restore latest verified backup, replay later independently retained signed entries if available, reject rollback behind the latest external checkpoint, and record recovery operator/time. Missing or mismatched checkpoint => ledger state INCOMPLETE; no PASS status writes until reconciled.
- No human-acceptance ledger event is defined. A proof or Witness attestation records only its technical scope and never asserts empirical or clinical truth.

## 6. Epistemic and proof semantics

- A finite dataset supports empirical hypotheses; it does not establish uniqueness of a universal mathematical rule.
- A Lean kernel proof is relative to exact definitions, imported artifacts, axioms and toolchain reported. It is not a guarantee that formalization matches real-world intent.
- `FORMALLY_PROVEN` means the proof was rebuilt from source and accepted by the named Lean kernel under the reported environment and axiom policy.
- `INDEPENDENTLY_CHECKED` requires a separately executed Witness clean rebuild and kernel check.
- No HUMAN_ACCEPTED status or human-decision ledger event is defined. Proof and Witness signatures retain only their technical scope.
- Domain policy checks actual transitive axioms, not merely a declared domain label.
- Useful lemma status is algorithm-, target-, config- and budget-relative, not universal.
- TARTEEB, TAHAQQIQ, ISTIDLAL and UMRAN are research-method analogues; naming a module does not prove a methodology is fully implemented.

## 7. Implementation gates

1. **Spec v1.1 revision:** documents, schema, fixtures, and adversarial acceptance contracts are committed and validated. A1 remains blocked until the five blocker tests are implemented and pass.
2. **A1:** signed toolchain manifest, release-pinned key, pre/post hashes for Lean/Lake/Elan/ELF interpreter/runtime dependencies.
3. **A2:** signed Mathlib manifest, tree and artifact digests, trace and declared-vs-observed dependency audit.
4. **A3:** user/PID/IPC/network namespace isolation, private `/dev/shm`, read-only checkout and cgroup v2 limits.
5. **A4:** evidence-based failure classification; only parseable trusted Lean error may be PROOF_FAILED.
6. **B:** separate Witness, independent clean source rebuild, atomic challenge/nonce, freshness, replay and tamper tests.
7. **C:** genuine lemma discovery with algorithm-relative utility metrics.
8. **D:** four methodology operations become measurable and adversarially testable.

Pantograph and Goedel-Architect remain outside the trust environment until A and B have passed their acceptance tests.

## 8. Yang belum dibuktikan

- This architecture and its specification artifacts are not implementation evidence.
- The release binary does not yet demonstrate an embedded production trust anchor and out-of-band fingerprint process.
- Production signing keys, baseline manifests and key custody are not established.
- Witness is not yet independently launched, hardened with seccomp/ptrace controls, or provisioned with a production key.
- Witness clean source rebuild, complete source closure and rejection of all untrusted OLean inputs are not implemented.
- Runtime FD/mapping/environment observation is not implemented or shown complete.
- Atomic challenge registration/consumption, idempotent crash recovery and durable Witness ledger are not implemented or tested.
- NTP synchronization policy, baseline rotation ceremony, external ledger checkpoints and restore drills are not operationally exercised.
- A3 namespaces/cgroups, A4 classification and B acceptance tests are not implemented.
- Clean-room third-party verification has not been performed.
- Host kernel remains in the TCB; same-host isolation does not defeat host-root/kernel compromise.

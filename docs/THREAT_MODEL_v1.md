# MIZAN CORE — Threat Model v1

**Status:** normative specification, pre-A1  
**Version:** 1.0.0  
**Scope:** trust, verification, provenance, witness attestation, human acceptance  
**Repository:** `karyaberkah2025/foer-Research`, branch `main`

## 1. Security objectives

1. A result is `FORMALLY_PROVEN` only when the pinned Lean toolchain rebuilds the complete pinned source closure and accepts the exact target source/declaration under the recorded options and axiom policy; untrusted prebuilt OLean inputs are never accepted.
2. A report is attributable to a verifier run and cannot be silently substituted after signing.
3. A witness attests only to checks it actually performed; its signature is not itself a mathematical proof.
4. No candidate can move directly from Discovery to human-accepted knowledge.
5. Failures of integrity, observation, isolation, freshness, or evidence completeness fail closed to `UNKNOWN` or rejection.
6. Verification is reproducible by a third party from retained artifacts and pinned provenance, subject to the documented TCB.

## 2. Assets

- Lean statement, proof term, source files, imported modules, generated artifacts.
- Lean, Lake, Elan, ELF interpreter, runtime shared libraries, plugins, and Mathlib source/build artifacts.
- Trusted toolchain and Mathlib manifests, signatures, pinned public-key fingerprints.
- Verifier report, canonical report bytes, source and dependency closure digests.
- Witness signing key, verifier challenge state, nonce state, human authority credentials.
- Human decisions, append-only decision ledger, audit logs, CI traces and retained artifacts.
- Host kernel, sandbox configuration, cgroup state, environment, clocks, and artifact store.
- Domain-specific axiom policy and its approval record.

## 3. Adversaries and capabilities

The threat model considers: malicious or compromised Discovery generator; malicious candidate source or proof term; repository writer with ordinary push rights; compromised CI job or dependency mirror; local unprivileged process; process running inside the checker sandbox; compromised verifier process; malicious or buggy Witness; replaying network client; compromised artifact store; operator error; and an attacker with host-root/kernel control.

Capabilities are bounded per threat. Host-root/kernel compromise is not claimed to be contained by a same-host sandbox.

## 4. Trust boundaries and TCB

### 4.1 Domains

```text
DISCOVERY (untrusted)
  candidate + statement + proof term
          |
          v
VERIFICATION (trusted verification boundary)
  pinned checker + dependency audit + sandbox + axiom policy
          |
          v
WITNESS (separate process and credentials)
  independent kernel check + provenance + challenge + evidence
          |
          v
HUMAN AUTHORITY
  authenticated explicit acceptance
          |
          v
HUMAN ACCEPTED KNOWLEDGE
```

There is no Discovery-to-Human-Accepted path.

### 4.2 Trusted computing base

The declared TCB includes: pinned MIZAN release and its embedded trust-anchor public key; trusted manifest verification code; Lean kernel binary and runtime dependencies; the host kernel and relevant namespace/cgroup implementations; verifier and witness implementations; cryptographic primitives and key custody; canonical serialization/parser; the axiom-policy evaluator; durable challenge/nonce store; and human authority authentication.

The Witness independently rebuilds the complete source closure and runs Lean against the exact target source/declaration using the pinned Lean executable. It must not load untrusted prebuilt OLean or trust the Verifier's `PROVEN` field. The Witness is externally launched with separate credentials, ptrace restrictions, seccomp and namespaces; same-host process separation still does not defend against host-root or kernel compromise.

## 5. Attack surface

- Git repository, branch protections, commits, release packaging and CI workflows.
- Manifest files, detached signatures, embedded public-key pin and key rotation.
- Package/toolchain download, Elan configuration, Lake manifest and Mathlib checkout.
- Lean elaboration, plugins, tactics, `dlopen`, ELF loader and runtime libraries.
- Environment variables, user configuration, filesystem paths, symlinks and mounts.
- Verifier subprocess, stdout/stderr, exit status, timeout and resource exhaustion.
- Bubblewrap namespaces, mount table, `/proc`, `/dev/shm`, cgroup v2 controls.
- Trace collection and comparison of declared versus observed dependencies.
- Report serialization, artifact references, digest calculation and schema migration.
- Witness RPC/API, challenge issuance, nonce store, signature and ledger transaction.
- Human approval interface, key provisioning, audit export and artifact retention.

## 6. Threat register

| ID | Threat / failure model | Required mitigation | Acceptance evidence |
|---|---|---|---|
| T01 | Repository compromise replaces a trusted manifest. | Public key fingerprint pinned in MIZAN release binary; verify detached signature against that key; human verifies fingerprint out-of-band. | Unsigned and wrong-key manifest changes fail CI and runtime verification. |
| T02 | Attacker replaces both manifest and signature in repository. | Signature is checked against release-pinned key, not a key read from the same mutable repository. | Valid signature under an unpinned key is rejected. |
| T03 | Signing key theft permits malicious baseline update. | Offline or hardware-backed signing key; audited rotation and revocation; two-person release review where policy requires. | Key-custody drill and revoked-key test. |
| T04 | Lean executable is modified before or during verification. | Hash executable before and after run and compare to signed manifest; mismatch => `UNKNOWN/TOOLCHAIN_INTEGRITY`. | Lean tamper test. |
| T05 | Runtime library or ELF interpreter is replaced. | Hash ELF interpreter and every resolved/mapped runtime dependency; reject undeclared libraries. | `libgmp` and interpreter tamper tests. |
| T06 | `dlopen` loads an undeclared plugin after startup. | Capture mapped files during execution and cross-check trace and declared closure; incomplete observation => audit INCOMPLETE. | Plugin load produces mismatch/UNKNOWN. |
| T07 | Environment redirects Lean to malicious artifacts. | Snapshot relevant environment; set `LEAN_PATH`, `LD_PRELOAD`, `LD_LIBRARY_PATH` to controlled empty values; record `PATH`, `LAKE_HOME`, `ELAN_HOME`. | Poisoned `LEAN_PATH` rejected. |
| T08 | User Elan/Lake settings alter toolchain resolution. | Hash and report relevant settings/configuration; use controlled home/config paths. | Modified settings cause config/provenance mismatch. |
| T09 | Declared `--deps` omits a file actually opened. | Treat `--deps`/`--src-deps` as declarations; use `strace` or equivalent observation as cross-check. | Extra opened dependency => UNKNOWN/UNDECLARED_DEPENDENCY. |
| T10 | Trace collection is unavailable or truncated. | Mark audit INCOMPLETE; never PASS on missing evidence. Retain trace artifact. | Disabled/failed tracer cannot produce PASS. |
| T11 | Malicious proof term exploits parser or output-string matching. | Parse structured process result and Lean diagnostics; require kernel acceptance for exact statement; do not infer success from arbitrary stdout text. | Fake “success” output rejected. |
| T12 | Proof term is valid for a different statement. | Bind statement hash into report, Witness payload, challenge and signature; Witness checks exact statement. | Statement substitution rejected. |
| T13 | Axiom outside approved domain is used. | Evaluate actual transitive axiom set against versioned domain policy; out-of-profile => CONDITIONAL / AXIOM_OUT_OF_DOMAIN. | Inject forbidden axiom and verify conditional/rejection. |
| T14 | Checker escapes sandbox or writes into checkout. | User, PID, IPC and network namespaces; read-only checkout; private tmpfs; cgroup v2 resource limits. | Namespace, filesystem and cgroup adversarial tests. |
| T15 | Sandbox shares host PID namespace or shared memory. | `--unshare-pid`, `--unshare-ipc`, private `/dev/shm`, `--proc` mounted inside namespace. | PID 1 kill test returns ESRCH; shm isolation test. |
| T16 | Memory exhaustion is mislabeled as mathematical failure. | Inspect cgroup v2 memory events; distinguish OOM from timeout, external kill, crash and proof failure. | MemoryMax OOM => UNKNOWN/OOM. |
| T17 | SIGKILL/exit 137 is assumed to mean OOM. | Exit code alone is insufficient; absent OOM evidence classify EXTERNAL_KILL/UNKNOWN. | SIGKILL without cgroup OOM event => EXTERNAL_KILL. |
| T18 | A stale challenge or signature is replayed. | 32-byte CSPRNG challenge, 10-minute TTL, single-use nonce, atomic consume operation and statement/run/action binding. | Parallel duplicate submissions yield exactly one success. |
| T19 | Two concurrent requests consume the same challenge. | Compare-and-swap or serializable transaction on challenge state; consume before ledger write. | Concurrency race test. |
| T20 | Artifact store substitutes or deletes proof artifacts. | Content-addressed artifacts; hash verification on fetch; signed report binds artifact hashes; retention and independent mirror where configured. | Altered artifact rejected; missing artifact makes third-party verification incomplete. |
| T21 | Witness signs a false Verifier report without checking proof. | Witness independently runs Lean on exact statement/proof term and validates provenance, schema, digest, challenge and evidence. | Fake PROVEN with invalid proof term is not signed. |
| T22 | Witness signing key is exposed to Generator/Verifier. | Separate process identity, filesystem permissions and key custody; no key material in repo/logs; offline/HSM option. | Credential boundary and key access test. |
| T23 | Report schema parser accepts unknown trust-affecting fields or versions. | Versioned schema, canonical serialization, reject unknown trust-affecting fields and unsupported versions; explicit migrations only. | Unknown field/version rejection tests. |
| T24 | Clock skew or rollback defeats freshness. | 10-minute TTL, 5-minute skew tolerance, trusted time policy and monotonic/ledger checks; freshness only for new authorization. | Expired/future timestamp and skew tests. |
| T25 | Human approval is confused with proof status. | Separate signed human decision; no automatic acceptance or fallback test key. | FORMALLY_PROVEN report remains unaccepted absent valid human action. |
| T26 | Host root/kernel compromises all same-host controls. | Explicitly include host kernel in TCB; optionally move Witness to independently administered host/HSM in a later threat-model revision. | Documentation and deployment review; not claimed solved by bwrap. |
| T27 | Locale/timezone changes affect parsing or output. | Fix locale/timezone for verifier invocation and record effective values. | Environment variation produces deterministic normalized report or explicit mismatch. |
| T28 | CI green is misrepresented as proof of system security. | Report test scope and untested assumptions; CI only demonstrates declared tests passed. | Reports include limits and unresolved evidence. |


## 7. Additional adversarial threats from Spec v1.1 review

| ID | Threat / failure model | Required mitigation | Acceptance evidence |
|---|---|---|---|
| T29 | Generator is parent/ancestor of Witness and can ptrace it. | Witness launched by external service manager; ptrace_scope >= 2, dedicated namespaces, seccomp, no CAP_SYS_PTRACE. | ptrace => EPERM; /proc/PID/mem => EACCES. |
| T30 | Witness trusts forged OLean rather than rebuilding source. | Clean rebuild complete project/Mathlib source; no Generator/Verifier OLean/cache input. | LOAD_OLEAN + FORMALLY_PROVEN rejected; forged OLean ignored. |
| T31 | Statement hash is not reproducible. | JCS binding over exact module/declaration/UTF-8 source; no semantic normalization claimed. | Independent canonical hash test. |
| T32 | Elaboration options differ. | Exact option pairs, invocation vector, plugin policy and JCS digest. | Changed option invalidates attestation. |
| T33 | Inherited FD exposes undeclared OLean without open syscall in child. | Close inherited FDs; inspect /proc/PID/fd at exec; unexpected descriptor => UNDECLARED_FD. | Fork/exec inherited-FD test. |
| T34 | Maps snapshot occurs after exit or misses transient mapping. | Capture maps while alive at exec/pre-exit; trace mmap/munmap/exec; missing evidence => INCOMPLETE. | Live timestamped capture and transient plugin test. |
| T35 | Environment changes between capture and exec. | clearenv/env-i allowlist; explicitly empty LEAN_PATH, LD_PRELOAD, LD_LIBRARY_PATH; hash effective exec environment. | Poisoned environment rejected. |
| T36 | Challenge consume and attestation write are separate, or Witness signs same challenge twice. | Witness owns store; BEGIN IMMEDIATE atomically consumes challenge, inserts nonce/attestation/signature; idempotent crash recovery. | Concurrent replay and crash-before/after-commit tests. |
| T37 | TEST_ONLY fixture is promoted to production. | Fixtures only under engine/trust/fixtures; deployment_status required; production rejects TEST_ONLY and fixture paths. | Valid fixture signature rejected in production. |
| T38 | NTP loss/clock rollback makes freshness ambiguous. | Synchronized UTC wall clock for new authorization; monotonic only for elapsed time; fail closed if unsynchronized. | NTP unavailable/clock-step test. |
| T39 | SQLite ledger is modified or rolled back. | Witness-owned SQLite/WAL, append-only hash chain, signed external checkpoints and restore verification. | Tamper/rollback/restore tests. |
| T40 | Axiom policy hash cannot be independently checked. | Hash JCS of full policy bytes and retain policy artifact. | Third party fetches and recomputes digest. |
| T41 | Artifact URI is dangling or redirects to attacker-controlled origin. | HTTPS content-addressed retrieval, length/hash checks, redirect allowlist and retention. | Missing/altered/redirected artifact tests. |

## 8. Out of scope and residual assumptions


- Compromise of host kernel, firmware, CPU microcode, hypervisor or physical hardware is not solved by same-host bwrap.
- Cryptographic algorithms and implementations are assumed secure unless separately audited.
- A trusted release-signing key can authorize a malicious baseline if its custodian is compromised.
- A valid Lean proof proves the encoded statement relative to its definitions, imports and axioms; it does not prove that the formalization captures the intended real-world claim.
- Artifact availability is distinct from artifact integrity. A hash cannot retrieve a missing artifact.
- Human judgment can be mistaken; this architecture preserves authority and traceability, not infallibility.
- A same-host Witness provides process/credential separation, not independent hardware or administrative trust.

## 9. Security status vocabulary

- **PASS:** all required checks and evidence completed for the specified scope.
- **INCOMPLETE:** required observation/evidence unavailable or truncated.
- **UNKNOWN:** integrity, runtime or execution result cannot be safely classified.
- **REJECTED:** an explicit policy, signature, schema, freshness or replay check failed.
- **CONDITIONAL:** formal proof may exist, but actual axioms exceed the selected domain policy.
- **FORMALLY_PROVEN:** Lean kernel accepted the exact proof term for the exact statement.
- **HUMAN_ACCEPTED:** a separate authorized human decision was verified and committed.

## 10. Yang belum dibuktikan

- That the host kernel, firmware, hypervisor and hardware are uncompromised.
- That every possible runtime dependency can be observed on every supported platform; the implementation must fail closed when observation is incomplete.
- That CI runners provide all required namespace and cgroup v2 capabilities.
- That the selected Lean/Mathlib closure is complete until A1/A2 tests demonstrate it.
- That the Witness process is independently administered or hardware-isolated.
- That key custody, revocation and recovery procedures have been operationally exercised.
- That all 28 threat tests exist or pass; this document defines requirements, not evidence of implementation.


## 11. Yang belum dibuktikan — tambahan adversarial review

- Runtime ptrace/seccomp/namespace isolation for Witness has not been implemented or tested.
- Independent clean source rebuild and rejection of untrusted OLean inputs have not been demonstrated.
- Inherited-FD detection, live maps capture, transient mmap observation and io_uring denial have not been implemented.
- Witness-owned atomic SQLite transactions, idempotent crash recovery, NTP gate and external ledger checkpoint/restore have not been tested.
- TEST_ONLY production rejection is a specification requirement; no production manifest verifier exists yet.
- Third-party artifact retrieval, policy hash recomputation and clean-room rebuild remain unimplemented.

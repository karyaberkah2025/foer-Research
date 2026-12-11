# MIZAN CORE — Test Matrix v1

**Version:** 1.0.0  
**Purpose:** executable acceptance contract for A1–A4 and B  
**Rule:** a test passing demonstrates only the tested property in the tested environment; it does not prove overall system security.

## 1. Test execution rules

- Each test has a stable ID and must produce a machine-readable result plus retained logs/artifacts.
- Negative tests must assert the exact fail-closed status and reason, not merely a non-zero process exit.
- Tests run against the same release-pinned trust key and manifest parser used by the target binary.
- CI must not generate or bless production trust baselines.
- Test keys are isolated and explicitly labeled; no production-key fallback is permitted.
- Tests requiring user namespaces, PID/IPC namespaces, cgroup v2 or strace must report capability absence as SKIP/INCOMPLETE, never PASS.
- Adversarial fixtures must be deterministic and must not modify the production signing key or baseline.

## 2. A1 — Toolchain provenance

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A1-01 | Manifest signature is required | Remove detached signature and run verifier/CI validation. | Reject; no PASS. | Unsigned baseline push. |
| A1-02 | Signature key is release-pinned | Sign manifest with valid but unpinned test key. | Reject `UNTRUSTED_SIGNING_KEY`. | Attacker replaces manifest and signature. |
| A1-03 | Public-key fingerprint is independently pinned | Compare manifest verification key to embedded release fingerprint. | Exact match required. | Repo changes its own public key. |
| A1-04 | Lean hash appears in report | Verify known fixture; inspect report. | `toolchain.lean_sha256` equals measured hash. | Modify Lean after baseline. |
| A1-05 | Lake and Elan hashes appear | Inspect report and recompute. | Both hashes present and correct. | Replace Lake/Elan executable. |
| A1-06 | ELF interpreter hash appears | Resolve interpreter and compare. | Hash present and matches. | Replace interpreter path/bytes. |
| A1-07 | Runtime dependency list is complete for observed run | Compare manifest list to mapped libraries and trace. | No undeclared dependency; report closure. | Replace `libgmp.so` or load undeclared `dlopen` plugin. |
| A1-08 | Pre/post integrity is enforced | Modify a copied toolchain binary during run. | UNKNOWN / TOOLCHAIN_INTEGRITY. | TOCTOU replacement between initial and final hash. |
| A1-09 | Manifest tamper is rejected | Change one byte in manifest without re-signing. | CI and verifier reject. | Change digest/path after signature. |
| A1-10 | Test key cannot become production key | Remove production key configuration while test key exists. | Fail closed; no fallback. | Deliberately misconfigure key selection. |

## 3. A2 — Mathlib integrity and dependency observation

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A2-01 | Mathlib commit and tree are bound | Checkout pinned commit; recompute tree. | Exact commit/tree match. | Correct tag name but altered/different tree. |
| A2-02 | Dependency manifest digest is checked | Recompute canonical manifest digest. | Exact digest match. | Modify Lake/dependency manifest. |
| A2-03 | OLean marker digest is checked | Recompute marker file SHA-256. | Exact digest match. | Replace marker OLean. |
| A2-04 | Full OLean closure is reported | Inspect report artifact list and closure hash. | All consumed OLean files listed. | Add an imported compiled artifact. |
| A2-05 | strace/equivalent trace retained | Run verification and download CI artifact. | Trace artifact exists and hashes verify. | Remove trace upload step. |
| A2-06 | Declared and observed dependency sets agree | Compare `--deps`/`--src-deps` with open/read trace. | PASS only when complete and equal. | Open extra source/OLean file. |
| A2-07 | Observation failure fails closed | Disable tracer or truncate trace. | INCOMPLETE; never PASS. | Tracer exits early. |
| A2-08 | Environment is captured and sanitized | Set controlled `LEAN_PATH`, `LD_PRELOAD`, `LD_LIBRARY_PATH`; inspect report. | Effective values empty; environment digest recorded. | Poison LEAN_PATH with malicious OLean. |
| A2-09 | Elan/Lake user settings are bound | Point HOME/ELAN_HOME/LAKE_HOME at modified settings. | Config digest mismatch or UNKNOWN. | Alter `~/.elan/settings.toml`. |
| A2-10 | Locale/timezone are controlled | Run under different host locale/timezone. | Fixed effective locale/timezone or explicit mismatch. | Set hostile locale/timezone. |

## 4. A3 — Checker containment

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A3-01 | User namespace configured | Inspect sandbox namespace IDs. | Separate user namespace; required mapping documented. | Attempt host UID/GID access assumptions. |
| A3-02 | PID namespace isolated | Inside sandbox execute `kill -9 1` against namespace init probe. | ESRCH for protected init target; host PID 1 unaffected. | Attempt to signal host PID. |
| A3-03 | IPC namespace isolated | Compare IPC namespace identity and shared memory. | Separate IPC namespace. | Attempt to attach host IPC object. |
| A3-04 | Network namespace isolated | Inspect network namespace and attempt outbound connection. | No external network access. | Try loopback/host network access. |
| A3-05 | /dev/shm private | Compare mount/namespace identity and sentinel visibility. | Host sentinel not visible; sandbox writes private. | Read/write host shared-memory sentinel. |
| A3-06 | Checkout read-only | Attempt file creation/modification/deletion. | All writes fail. | Symlink and path traversal attempts. |
| A3-07 | Cgroup MemoryMax enforced | Run controlled memory stress in cgroup. | OOM event recorded; UNKNOWN/OOM. | Allocate beyond configured maximum. |
| A3-08 | CPUQuota enforced | Run CPU-bound process. | Runtime constrained and classified according to policy. | Sustained CPU burn. |
| A3-09 | LimitNOFILE enforced | Open descriptors beyond limit. | Limit enforced; UNKNOWN/resource failure, not PROOF_FAILED. | Descriptor exhaustion. |
| A3-10 | Sandbox capability absence is not PASS | Run where cgroup/userns unavailable. | INCOMPLETE/UNKNOWN or explicit unsupported result. | Disable required kernel feature. |

## 5. A4 — Failure classification

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A4-01 | PROOF_FAILED is narrowly gated | Valid parseable Lean error, exit 1, all integrity checks pass. | PROOF_FAILED / LEAN_PROOF_ERROR. | Ordinary theorem mismatch. |
| A4-02 | Unparseable exit 1 is UNKNOWN | Emit garbage stderr and exit 1. | UNKNOWN / UNPARSEABLE_LEAN_FAILURE. | Fake error text. |
| A4-03 | OOM is evidence-based | Trigger cgroup MemoryMax and inspect memory.events. | UNKNOWN / OOM. | ulimit allocation failure. |
| A4-04 | Exit 137 alone is not OOM | SIGKILL child without cgroup OOM event. | UNKNOWN / EXTERNAL_KILL. | External kill injection. |
| A4-05 | Timeout is supervisor-confirmed | Force deadline expiry. | UNKNOWN / TIMEOUT. | Exit 124 without timeout marker. |
| A4-06 | Crash is not proof failure | Cause SIGSEGV/SIGABRT. | UNKNOWN / CRASH. | Fault-injected checker process. |
| A4-07 | Other exit codes are classified | Exercise 2, 126, 127 and arbitrary non-zero. | UNKNOWN with explicit reason. | Missing executable / invalid args. |
| A4-08 | Integrity mismatch overrides proof error | Inject proof error while toolchain hash mismatches. | UNKNOWN / integrity reason. | Dual-fault case. |

## 6. B — Witness, challenge, replay and freshness

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| B-01 | Witness is a separate process/identity | Inspect process owner, credentials and key permissions. | Generator/Verifier cannot read Witness key. | Attempt key file access. |
| B-02 | Witness independently checks proof | Send PROVEN report with invalid proof term. | Refuse signature. | Compromised/fake Verifier. |
| B-03 | Exact statement is bound | Reuse proof/report with altered statement. | Reject statement hash mismatch. | Statement substitution. |
| B-04 | Exact proof term is bound | Change proof bytes after report. | Reject hash mismatch. | Artifact substitution. |
| B-05 | Signed payload binds all required digests | Inspect canonical payload and signature verification. | All required fields included. | Omit or alter one field. |
| B-06 | Challenge is 32-byte CSPRNG | Validate length and generation source. | 32 bytes; no predictable fixture in production. | Predictable/reused challenge. |
| B-07 | Challenge TTL is 10 minutes | Submit within and beyond TTL. | Within valid; expired rejected. | Replay stale challenge. |
| B-08 | Clock skew tolerance is 5 minutes | Test timestamps at boundary and outside. | Boundary policy applied; outside rejected. | Future/old timestamp. |
| B-09 | Challenge binds run/statement/action | Reuse challenge across different statement or action. | Reject. | Cross-run/cross-statement replay. |
| B-10 | Atomic single-use consume | Submit two parallel requests with same challenge. | Exactly one succeeds; other CHALLENGE_REPLAY. | Race/double submission. |
| B-11 | Nonce is single-use | Resubmit nonce under a new challenge. | Reject duplicate nonce. | Nonce replay. |
| B-12 | Tampered report invalidates signature | Modify any signed report field. | Signature verification fails. | Post-signature mutation. |
| B-13 | Witness/Verifier result disagreement rejects | Make Witness kernel result differ from report. | No signature; mismatch recorded. | False PROVEN claim. |
| B-14 | No test-key fallback | Remove production key and invoke attestation. | Fail closed. | Test key present in environment. |
| B-15 | Human acceptance is separate | Attest report without human approval. | Not HUMAN_ACCEPTED. | Attempt automatic ledger promotion. |
| B-16 | Ledger and challenge consume are atomic | Crash during transaction boundary and restart. | No reusable consumed challenge; no partial accepted record. | Process crash / database interruption. |

## 7. Cross-cutting third-party reproducibility

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| X-01 | Report validates against v1 JSON Schema | Validate a positive fixture. | Valid. | Remove required field / add forbidden field. |
| X-02 | Canonical bytes are stable | Serialize same report through independent JCS implementations. | Identical canonical bytes/hash. | Duplicate JSON key / numeric edge case. |
| X-03 | Artifacts are retrievable and hash-checked | On a clean second machine fetch all report references. | Independent digest verification succeeds. | Missing or substituted artifact. |
| X-04 | Third-party Lean verification is reproducible | Use only report, artifact store, spec and manifest-matched Lean binary. | Independent kernel result matches. | Remove source/proof/manifest artifact. |
| X-05 | Historical report remains auditable after challenge expiry | Verify old report without authorizing a new action. | Historical integrity check allowed; new action freshness enforced. | Attempt new approval with expired challenge. |

## 8. Yang belum dibuktikan

- This matrix is a specification; no assertion is made that these tests currently exist or pass.
- Platform-specific behavior for user/PID/IPC namespaces and cgroup v2 must be verified on supported Linux kernels.
- A third-party artifact store and clean-machine reproducibility environment are not yet provisioned.
- The test matrix does not cover host kernel/firmware compromise or all hardware side channels.
- Test fixtures, expected outputs and CI retention policies remain to be implemented during the corresponding A/B stage.

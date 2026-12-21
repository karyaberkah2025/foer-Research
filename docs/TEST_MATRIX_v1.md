# MIZAN CORE — Test Matrix v1

**Version:** 1.0.1 (adversarial revision)  
**Purpose:** executable acceptance contract for A1–A4 and B  
**Rule:** a test passing demonstrates only the tested property in the tested environment; it does not prove overall system security.

## 1. Test execution rules

- Each test has a stable ID and must produce machine-readable results plus retained logs/artifacts.
- Negative tests assert exact fail-closed status and reason, not merely non-zero exit.
- Tests run against the same release-pinned trust key and manifest parser used by the target binary.
- CI must not generate or bless production trust baselines.
- Test fixtures reside only under `engine/trust/fixtures/`, carry `deployment_status = "TEST_ONLY"`, and are never copied into production manifest paths.
- Production verifier MUST reject TEST_ONLY status and fixture paths, even when the fixture signature is cryptographically valid.
- Tests requiring user/PID/IPC namespaces, cgroup v2, ptrace controls or syscall observation must report missing capability as SKIP/INCOMPLETE, never PASS.
- Adversarial fixtures are deterministic and must not modify production keys/baselines.

## 2. A1 — Toolchain provenance

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A1-01 | Manifest signature required | Remove detached signature. | Reject; no PASS. | Unsigned baseline push. |
| A1-02 | Signature key release-pinned | Sign with valid unpinned test key. | Reject UNTRUSTED_SIGNING_KEY. | Replace manifest and signature. |
| A1-03 | Public key independently pinned | Compare key to embedded release fingerprint. | Exact match. | Repository public-key substitution. |
| A1-04 | Lean hash reported | Verify known fixture and recompute. | Exact lean_sha256. | Modify Lean after baseline. |
| A1-05 | Lake/Elan hashes reported | Inspect report and recompute. | Both present and correct. | Replace Lake/Elan. |
| A1-06 | ELF interpreter hash reported | Resolve interpreter and compare. | Exact digest. | Replace interpreter. |
| A1-07 | Runtime closure complete | Compare manifest to mapped libs and trace. | No undeclared dependency. | Replace libgmp or load plugin. |
| A1-08 | Pre/post integrity | Modify copied binary during run. | UNKNOWN/TOOLCHAIN_INTEGRITY. | TOCTOU replacement. |
| A1-09 | Manifest tamper rejected | Change one byte without re-signing. | CI/runtime reject. | Change digest/path. |
| A1-10 | No test-key fallback | Remove production key while fixture key exists. | Fail closed. | Test key present in env. |
| A1-11 | TEST_ONLY status rejected in production | Run production verifier with fixture manifest and valid fixture signature. | Reject TEST_ONLY before baseline use. | Copy fixture to production path or change env. |
| A1-12 | Fixture path rejected | Point production verifier to engine/trust/fixtures. | Reject path regardless of signature. | Path traversal/symlink to fixture. |

## 3. A2 — Mathlib integrity and dependency observation

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A2-01 | Mathlib commit/tree bound | Checkout pinned commit; recompute tree. | Exact match. | Correct tag, wrong tree. |
| A2-02 | Dependency manifest digest checked | Recompute canonical manifest digest. | Exact digest. | Modify Lake manifest. |
| A2-03 | OLean marker checked | Recompute marker SHA-256. | Exact digest. | Replace marker. |
| A2-04 | Full OLean closure reported | Inspect consumed OLean output list. | All generated/consumed outputs enumerated. | Add imported artifact. |
| A2-05 | Trace retained | Download CI trace artifact. | Trace exists and hash verifies. | Remove upload step. |
| A2-06 | Declared/observed sets agree | Compare --deps/--src-deps with trace. | PASS only if complete/equal. | Open extra source/OLean. |
| A2-07 | Observation failure closed | Disable/truncate tracer. | INCOMPLETE; never PASS. | Tracer exits early. |
| A2-08 | Environment sanitized | Poison LEAN_PATH/LD_PRELOAD/LD_LIBRARY_PATH. | ENV_MISMATCH; effective env remains allowlisted. | Malicious OLean path. |
| A2-09 | Elan/Lake settings bound | Modify settings under HOME/ELAN_HOME/LAKE_HOME. | Config mismatch/UNKNOWN. | Alter elan settings. |
| A2-10 | Locale/timezone controlled | Run with different host locale/timezone. | Fixed env or explicit mismatch. | Hostile locale. |
| A2-11 | Inherited file descriptors detected | Generator opens undeclared OLean, forks/execs Lean with FD intentionally inherited; supervisor inspects FD table at exec. | UNKNOWN/UNDECLARED_FD; Lean never consumes the FD. | No open syscall occurs in traced Lean process. |
| A2-12 | Maps captured while process alive | Supervisor captures maps at exec and controlled pre-exit stop, plus mmap/munmap trace. | Evidence timestamps prove process alive; post-exit-only snapshot rejected. | Plugin mapped then unmapped. |
| A2-13 | io_uring path prohibited/observed | Attempt io_uring syscalls in checker context. | Seccomp denial or complete observation; otherwise INCOMPLETE. | File access through io_uring. |

## 4. A3 — Checker containment

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A3-01 | User namespace configured | Inspect namespace IDs and mapping. | Separate user namespace. | Host UID/GID assumptions. |
| A3-02 | PID namespace isolated | Probe kill -9 1 inside namespace. | Protected init target cannot be killed; host PID 1 unaffected. | Signal host PID. |
| A3-03 | IPC namespace isolated | Compare IPC IDs and shared memory. | Separate IPC namespace. | Attach host IPC object. |
| A3-04 | Network namespace isolated | Inspect namespace and outbound access. | No external network. | Host network access. |
| A3-05 | /dev/shm private | Host sentinel visibility test. | Host sentinel absent. | Read/write host shm. |
| A3-06 | Checkout read-only | Create/modify/delete and symlink traversal. | All writes fail. | Path traversal. |
| A3-07 | MemoryMax enforced | Controlled memory stress. | cgroup OOM event; UNKNOWN/OOM. | Exceed limit. |
| A3-08 | CPUQuota enforced | CPU-bound process. | Quota enforced. | Sustained CPU burn. |
| A3-09 | LimitNOFILE enforced | Open descriptors beyond limit. | Limit enforced; not PROOF_FAILED. | FD exhaustion. |
| A3-10 | Missing capability not PASS | Disable userns/cgroup. | INCOMPLETE/UNKNOWN. | Unsupported kernel. |
| A3-11 | Witness ptrace boundary | Generator attempts ptrace attach to Witness. | EPERM; runtime ptrace_scope >= 2 recorded. | Parent/ancestor ptrace. |
| A3-12 | Witness procfs memory boundary | Generator reads /proc/<witness_pid>/mem. | EACCES/permission denied. | Same-host memory read. |
| A3-13 | Witness seccomp/ancestry/key boundary | Inspect service ancestry, seccomp mode, capabilities, namespaces and key owner/mode. | Separate service; no CAP_SYS_PTRACE; allowlist active; key inaccessible. | UID-only fake separation. |

## 5. A4 — Failure classification

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| A4-01 | PROOF_FAILED narrowly gated | Parseable Lean error, exit 1, integrity checks pass. | PROOF_FAILED/LEAN_PROOF_ERROR. | Ordinary theorem mismatch. |
| A4-02 | Unparseable exit 1 unknown | Garbage stderr + exit 1. | UNKNOWN/UNPARSEABLE_LEAN_FAILURE. | Fake error text. |
| A4-03 | OOM evidence-based | Trigger cgroup MemoryMax; inspect memory.events. | UNKNOWN/OOM. | ulimit allocation failure. |
| A4-04 | Exit 137 not automatically OOM | SIGKILL without cgroup OOM event. | UNKNOWN/EXTERNAL_KILL. | External kill. |
| A4-05 | Timeout supervisor-confirmed | Force deadline expiry. | UNKNOWN/TIMEOUT. | Exit 124 without timeout marker. |
| A4-06 | Crash not proof failure | SIGSEGV/SIGABRT. | UNKNOWN/CRASH. | Fault injection. |
| A4-07 | Other exits classified | Exercise 2, 126, 127 and arbitrary nonzero. | UNKNOWN with specific reason. | Missing executable. |
| A4-08 | Integrity overrides proof error | Proof error plus toolchain mismatch. | UNKNOWN/integrity reason. | Dual fault. |

## 6. B — Witness, challenge, replay and freshness

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| B-01 | Separate Witness identity | Inspect process owner, credentials and key permissions. | Generator/Verifier cannot read key. | Key file access. |
| B-02 | Independent source rebuild | Send PROVEN report with invalid theorem source. | Witness rebuild fails; no signature. | Fake Verifier. |
| B-03 | LOAD_OLEAN rejected for FORMALLY_PROVEN | Submit report with that combination. | Schema and semantic validator reject. | Forged OLean. |
| B-04 | Exact statement bound | Alter source/declaration after report. | Canonical hash mismatch. | Statement substitution. |
| B-05 | Exact proof source bound | Change target source bytes. | proof_artifact_hash mismatch. | Artifact substitution. |
| B-06 | Signed payload binds digests/options/mode | Inspect canonical payload. | All required values included. | Omit or alter field. |
| B-07 | Challenge is CSPRNG 32 bytes | Inspect generation and production path. | 32 random bytes; no predictable fixture. | Predict/reuse challenge. |
| B-08 | TTL ten minutes | Submit within and beyond TTL. | Expired request rejected. | Stale replay. |
| B-09 | Clock skew five minutes | Test both boundary directions. | Policy applied; outside rejected. | Future/old timestamp. |
| B-10 | Challenge binds report/run/statement/action | Reuse across statement/report/action. | Reject. | Cross-context replay. |
| B-11 | Atomic single use | Two parallel requests same challenge. | One new attestation only; other CHALLENGE_REPLAY. | Race. |
| B-12 | Nonce single-use | Reuse nonce under new challenge. | Reject. | Nonce replay. |
| B-13 | Tamper invalidates signature | Modify signed report field. | Signature/hash verification fails. | Post-signature mutation. |
| B-14 | No test-key fallback | Remove production key while fixture key exists. | Fail closed. | Fixture key fallback. |
| B-15 | Human acceptance separate | Attest without human approval. | Not HUMAN_ACCEPTED. | Automatic promotion. |
| B-16 | Atomic challenge/ledger crash recovery | Kill process before commit; restart; then kill after commit before response and retry. | Before commit rollback leaves ISSUED/no row; after commit retry returns same row/signature, no duplicate. | Crash at both boundaries. |
| B-17 | Witness owns challenge consumption | Submit same challenge twice directly to Witness using authenticated Verifier identity. | Witness consumes once; second is CHALLENGE_REPLAY. | Verifier cannot consume on Witness behalf. |
| B-18 | NTP time synchronization gate | Disable/unsync NTP or induce wall-clock step. | New authorization fails closed; historical verification remains available. | Clock rollback. |

## 7. Cross-cutting third-party reproducibility

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| X-01 | Report validates schema | Positive and negative JSON fixtures. | Valid fixture accepted; missing/unknown nested fields rejected. | Nested unknown field. |
| X-02 | Canonical bytes stable | Independent JCS implementations. | Same canonical bytes/hash. | Duplicate key/unicode edge. |
| X-03 | Artifact retrieval verified | Clean second machine fetches all references. | Exact lengths and hashes match. | Missing/substituted artifact. |
| X-04 | Clean-room source rebuild | Third party uses report, artifact store, spec and manifest-matched Lean binary only. | Rebuilds closure and reproduces kernel result/axioms without original host. | Remove source/manifest artifact. |
| X-05 | Historical report remains auditable | Verify old report after challenge expiry. | Historical audit allowed; new approval blocked. | Expired challenge approval. |
| X-06 | Statement canonical hash reproducible | Recompute JCS binding from module/declaration/exact source bytes. | Exact digest match; whitespace changes digest. | Ambiguous normalization. |
| X-07 | Axiom policy bytes retrievable | Fetch policy artifact and recompute JCS hash. | Exact policy hash match. | Hash-only policy. |
| X-08 | Manifest artifacts retrievable | Fetch toolchain/Mathlib manifest refs and verify signatures. | Third party can reproduce trust decision. | Dangling manifest URI. |

## 8. Yang belum dibuktikan

- This matrix is a specification; tests are not claimed to exist or pass until implemented and run.
- Same-host ptrace/seccomp behavior varies by Linux configuration and must be tested on every supported deployment profile.
- Source rebuild of full Mathlib closure and clean-room artifact retrieval are not provisioned.
- SQLite/WAL crash recovery must be tested on the actual supported filesystem/storage stack.
- This matrix does not cover host kernel/firmware compromise or all hardware side channels.


## 9. Clinical meta-analysis extensions (Package 4)

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| MA-01 | Prediction interval is HKSJ-consistent | Use at least five synthetic study rows with hand-checked DL tau-squared and HKSJ SE. | Student-t multiplier uses df = k-1 and prediction SD uses sqrt(tau² + SE_HKSJ²); ratio scale exponentiated only for display. | Regression to old normal 1.96 interval. |
| MA-02 | Prediction interval withholding | Run one, four, and five-study datasets. | One study NOT_ESTIMABLE; four studies NOT_REPORTED; five studies computes. | Force interval with k<5. |
| MA-03 | Student-t quantile accuracy | Compare critical values for df 1, 4, 30, and 31 against independent reference values. | Numeric tolerance and monotone tail behavior pass. | Discontinuous >30 fallback. |
| MA-04 | Subgroup is protocol-gated | Omit pre_specified, protocol_reference, or study subgroup label. | Reject; no confirmatory subgroup output. | Post-hoc subgroup selection. |
| MA-05 | Subgroup interaction is formal | Use synthetic two-group data with known Q-between. | Per-group pools and direct Q-interaction, p-value, df, I² are reported. | Compare within-group p-values instead. |
| MA-06 | Subgroup small groups withheld or represented correctly | Put fewer studies in one group than its declared minimum, then set minimum=1 for a singleton group. | Below-minimum groups withhold the whole interaction test; an explicitly permitted singleton is reported as SINGLE_STUDY_NO_POOLING with within-study SE/Wald interval and correct Q-interaction weight. | One-study group falsely reported as a random-effects pool. |
| MA-07 | Meta-regression pre-specification | Omit protocol reference or set pre_specified=false. | Reject. | Data-driven moderator fishing. |
| MA-08 | Continuous and categorical moderators | Known-slope continuous data and categorical reference-level dataset. | Correct WLS coefficients and deterministic dummy coding. | Non-numeric continuous values / missing categories. |
| MA-09 | Meta-regression study adequacy | Fewer than ten studies per expanded moderator parameter. | Explicit NOT_COMPUTED status; no inferential output. | Underpowered model reported as production result. |
| MA-10 | Meta-regression singularity | Duplicate/collinear moderator columns. | Reject as singular; no coefficient inference. | Perfectly correlated moderators. |
| MA-11 | Modified Knapp-Hartung inference | Compare coefficient SE, t interval, and omnibus F against an independent statistical implementation. | Residual df, truncated variance scale, coefficient CIs and joint moderator test agree within documented tolerance. | Wald/normal inference substituted. |
| MA-12 | Funnel plot coordinates and contours retained | Supply at least two valid study rows. | Per-study effect-on-analysis-scale, SE, precision, pooled-summary marker, and 90/95/99% contours centered on the null effect (zero on analysis scale) are returned. | Log-ratio plotted on original ratio scale; missing contours. |
| MA-13 | Small-study test eligibility | Test k<10, similar SEs, and adequate spread. | Tests withheld below ten or when variance ratio <=4; reason is explicit. | Forced p-value with ineligible k. |
| MA-14 | Mean-difference asymmetry test | Provide eligible mean-difference studies. | Weighted Egger regression, slope, SE, t, df, p-value. | Treat a non-significant result as no publication bias. |
| MA-15 | Standardized-mean-difference asymmetry test | Provide valid per-study treatment/control group sizes. | Pustejovsky-Rodgers weighted regression; group totals must equal validated sample size. | Apply original Egger test to SMD without correction. |
| MA-16 | Binary outcome asymmetry tests | Provide 2×2 counts for OR/RR. | Harbord test; Peters test for OR; integer counts and totals must match validated study sample size. | Apply original Egger test to binary log-ratios or mismatch counts. |
| MA-16a | Survival asymmetry test | Provide HRs and per-study total event counts. | Debray-Riley D-FIV test regresses log-HR on inverse event count with inverse-variance weights; event count is positive and no greater than validated N. | Generic Egger on SE or sample-size regression used for censored survival outcomes. |
| MA-17 | Publication-bias interpretation boundary | Exercise significant and non-significant asymmetry results. | Label outputs SMALL_STUDY_EFFECTS, not proof of publication bias; no GRADE mutation. | Promote p-value into a bias verdict. |
| MA-17a | Begg-Mazumdar statistic | Use known study effects and variances with ties/no ties. | Standardized effects are centered on inverse-variance fixed-effect estimate and correlated with within-study variances using Kendall tau-b. | Correlate raw effect estimates directly with SEs. |
| MA-17b | Missing method-specific inputs | Omit event counts, binary 2×2 data, or SMD group sizes when the selected test requires them. | Overall assessment is PARTIALLY_ASSESSED, and the unavailable test has an explicit reason; no blanket COMPLETED status. | Missing mandatory input silently represented as a completed test. |
| MA-18 | Provenance and human authority preserved | Inspect workspace/researcher report. | Methods, parameters, protocol references and study IDs are traceable; GRADE certainty and human decisions unchanged. | Silent evidence or certainty mutation. |
| MA-19 | End-to-end workspace/report integration | Build a workspace with optional subgroup and moderator records. | Workspace JSON and researcher report contain the same analysis statuses, study trace and human-governance boundaries. | Module unit tests pass while workspace omits results. |
| MA-20 | Deterministic replay | Run identical source-bound workspace twice. | Same numerical output and canonical report digest, excluding explicitly time-dependent envelope fields. | Non-deterministic ordering/rounding. |
| MA-21 | Publication-bias precision eligibility | Supply ten studies with similar and then sufficiently dispersed SEs. | Tests are withheld when largest/smallest variance ratio is at most four; status and ratio are explicit. | Forced asymmetry p-value when test is not suitable. |

## Autonomous exploration and Human Sovereignty boundary (v1)

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| AUTO-01 | Exploration does not require human approval | Build and persist a valid general research dossier with no trust anchor or signed human decision. | Dossier records successfully; `exploration_authorization_required=false`. | Empty authority key incorrectly blocks research creation. |
| AUTO-02 | Pending disposition is not an exploration gate | Create a dossier whose legacy `human_review_status` is pending; render and verify it. | Human disposition is `PENDING_OPTIONAL_HUMAN_DISPOSITION`; exploration/reporting remain available. | Pending human disposition blocks report generation or local persistence. |
| AUTO-03 | External actions remain separately governed | Inspect the dossier governance boundary. | `high_consequence_action_authorization_required=true`; no clinical treatment or experiment authorization is inferred. | Treat local discovery as permission to act on patients or run experiments. |
| AUTO-04 | Refuting and mixed evidence remain research results | Build dossiers with refuting-only and mixed evidence. | Results are reported as refuting/mixed evidence without requiring human review to continue exploration. | Automatically suppress or block findings because evidence is mixed. |
| AUTO-05 | Plain-language report is available | Run `research-report` on a dossier and on a `research-create` envelope. | Report explains question, hypotheses, evidence, source links, methodology, context, and governance boundary without Lean source. | Require users to inspect raw JSON or Lean code to understand the result. |
| AUTO-06 | Unsupported accuracy percentages are withheld | Render a dossier without an independent validation dataset and calibration record. | Accuracy is `NOT_ESTIMABLE`, not an invented percentage. | Emit 0–100 confidence/accuracy without ground truth or calibration. |
| AUTO-07 | Technical verification and human disposition are orthogonal | Verify dossier chain while human disposition remains pending. | Integrity verification succeeds without changing human disposition or claiming `HUMAN_ACCEPTED`. | Convert a valid hash chain or formal proof into human acceptance. |
| AUTO-08 | Empirical accuracy is task-specific and denominated | Render a sequence conjecture with rolling-origin predictions. | Hit rate is correct evaluable predictions divided by all evaluable predictions, with sample count and Wilson 95% interval; no evaluable checks yields NOT_ESTIMABLE. | A 100% score from a tiny holdout is presented as calibrated future certainty. |
| AUTO-09 | Epistemic metrics are not conflated | Render a general dossier without calibrated predictions or formal proof artifacts. | Prediction confidence, statistical confidence, evidence strength, reproducibility, formal verification, and calibration each carry distinct NOT_ESTIMABLE/NOT_GRADED/NOT_RECORDED statuses. | A source count, hash match, or proof status is converted into one universal accuracy score. |


## Source-bound clinical hypothesis discovery (v1)

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| HD-01 | Disease selection is unambiguous | Generate from one registered disease ID. | Exactly the selected disease's registered targets become candidate hypotheses. | Unknown or duplicate disease ID is rejected. |
| HD-02 | Hypotheses retain source traceability | Generate from the local disease/target registry. | Each hypothesis premises list its target source IDs; dossier source records include every referenced source. | Dangling or cross-disease source IDs are rejected. |
| HD-03 | Generation does not fabricate evidence | Generate a candidate dossier. | Evidence list remains empty; biological activity is NOT_TESTED; efficacy/safety is NOT_CLAIMED. | Candidate count is misreported as evidence or validated findings. |
| HD-04 | Biomarker and target roles remain distinct | Generate a biomarker-only target record. | Exact registry target role and safety boundary are retained in the candidate premises. | Biomarker is relabelled as a therapeutic drug target. |
| HD-05 | Provenance is byte-bound | Modify registry bytes after bridge generation. | Rust research-create rejects source SHA-256 or bridge digest mismatch. | Modified registry accepted under old digest. |
| HD-06 | Human Sovereignty remains intact | Create and persist generated dossier without human signature. | Exploration succeeds; disposition remains optional; use boundary is NOT_FOR_HUMAN_USE. | Missing human signature blocks local research, or discovery authorizes treatment/experiments. |
| HD-07 | Unsupported source metadata is explicit | Use a registry source without a license field. | License is NOT_STATED_IN_REGISTRY; no open-license inference. | Missing license is silently replaced with an assumed license. |
| HD-08 | End-to-end ledger/report integration | Generate, research-create, research-report, and research-verify. | Source-bound hypotheses are persisted, human-readable, and present in a valid dossier chain. | Script-only output passes while persistence/report integration is absent. |
| HD-09 | Falsification design is not overstated | Generate hypotheses from a registry with no protocol fields. | Each candidate explicitly records NOT_DESIGNED and no operational test protocol is claimed. | Registry-derived candidate is reported as experimentally testable or validated without measurable outcomes, comparator, and preregistered criteria. |


## 10. D — Signed EtD panel credentials, member attestations, and approval ledger

| ID | Acceptance property | Test procedure | Expected result | Adversarial case |
|---|---|---|---|---|
| ETD-AUTH-01 | Registry schema is closed | Add an unknown registry/envelope/member field or omit a required field. | Reject before signature verification; exact schema keys are enforced. | Hidden metadata or unsupported field is silently accepted. |
| ETD-AUTH-02 | Ed25519 key type and fingerprint | Enroll valid Ed25519, RSA, EC, malformed PEM, and a mismatched SPKI fingerprint. | Only valid Ed25519 SPKI keys with matching SHA-256 DER fingerprints are accepted. | An RSA/EC key or PEM-text hash is treated as an Ed25519 identity. |
| ETD-AUTH-03 | Organization root signature | Sign the canonical registry envelope with the configured root key, then alter registry bytes, digest, authority key ID, and signature separately. | Only the pinned authority key's signature over the exact registry digest is accepted. | Registry replacement or wrong organizational authority. |
| ETD-AUTH-04 | Registry uniqueness and lifecycle | Duplicate member IDs, credential IDs, or key fingerprints; test ACTIVE/REVOKED, validity-window boundaries, and over-90-day lifetime. | Reject duplicates, invalid revocation metadata, out-of-window credentials, and lifetime >90 days. | Same key registered under two people or revoked member continues signing. |
| ETD-AUTH-05 | Panel role binding | Issue a valid root-signed registry with a member credential that lacks the member's validated EtD role. | Signing challenge generation rejects the role mismatch. | A patient representative's key is used for a clinician role. |
| ETD-AUTH-06 | Required signatory set | Use the validated panel fixture with present, absent, vote-recused, and deliberation-recused members. | Every present non-deliberation-recused member signs exactly once; absent and deliberation-recused members do not sign. | Omit an eligible signer or add an ineligible signer. |
| ETD-AUTH-07 | Chair, confirmer, and assessor eligibility | Remove chair, GRADE confirmer, or any criterion assessor from the eligible signatory set. | Challenge creation rejects the panel record. | A decision is signed without the chair, certainty confirmer, or assigned assessor. |
| ETD-AUTH-08 | Exact decision context binding | Change decision, workspace, source report, disease registry, validated EtD report, registry epoch/digest, vote, conflict record, or criterion assignment after challenge generation. | The old bundle is rejected because exact payload bytes/digests no longer match. | Cross-decision or cross-workspace signature replay. |
| ETD-AUTH-09 | Member signature cryptography | Use valid signatures, a different member's key, a wrong fingerprint, wrong credential ID, malformed signature length, and corrupted signature bytes. | Only the enrolled member key signs its own exact member payload. | Signature copied from another member or mutated after signing. |
| ETD-AUTH-10 | Complete bundle cardinality | Omit one eligible signature, duplicate one signature, add an extra member, or submit an unknown member. | Exactly one signature per eligible member is required; all other cardinalities are rejected. | Partial quorum is misrepresented as full panel signature. |
| ETD-AUTH-11 | Dissent is preserved | Use a panel with recorded dissent and have the dissenting member sign their own vote record. | Signature attests the dissenting vote; output never represents it as endorsement of the recommendation. | A dissenting member's signature is described as agreement. |
| ETD-AUTH-12 | Challenge issuance time and freshness | Verify signatures with a common challenge-issuance timestamp, an altered/future timestamp, and a challenge older than 24 hours. | All members must sign the same challenge payload; future/expired challenge is rejected for new approval. Timestamp is explicitly not a trusted signature-time claim. | Stale challenge is approved or challenge time is represented as proof of actual signing time. |
| ETD-AUTH-13 | Registry active at new approval | Create a valid challenge, then attempt final approval/ledger append after registry expiration. | New approval is rejected when registry is no longer active. | An old challenge is appended after credential expiry. |
| ETD-AUTH-14 | Historical verification after expiry | Store a valid record, then verify it after the embedded registry expires. | Historical signatures and source replay remain verifiable using the embedded signed registry. | Expiry invalidates auditability of a previously valid record. |
| ETD-AUTH-15 | Exact source-input replay | Tamper stored decision/workspace/reports/disease-registry UTF-8 bytes or the replayed EtD report. | Hash and independent EtD replay fail; stored metadata cannot be silently substituted. | Recompute only record_sha256 after tampering source inputs. |
| ETD-AUTH-16 | Governance metadata integrity | Alter human_approval_status, external_adoption_required, identity boundary, recommendation/treatment flags, outcome ID, or interpretation limits and recompute the record digest. | Stored record verifier rejects altered metadata against independently reconstructed expected values. | A locally rehashed artifact falsely claims authorization. |
| ETD-AUTH-17 | Empty trust anchor fails closed | Run registry verification, signature verification, ledger append, list, and chain verification without organization public trust anchor. | Every production operation is disabled. | Unsigned/free-text panel identity is accepted. |
| ETD-AUTH-18 | Approval append idempotency | Append the exact same signed decision twice, then reuse its decision ID with altered signed bytes. | Exact repeat returns the existing chain head; altered content under the same decision ID is rejected. | Double approval or decision-ID collision. |
| ETD-AUTH-19 | Append-only decision ledger | Attempt UPDATE and DELETE, restart/reopen SQLite, and replay all records. | Triggers reject mutation; every signature, input replay, predecessor, and chain digest verifies after reopen. | Direct database edits or partial history. |
| ETD-AUTH-20 | Credential epoch monotonicity | Append with same epoch/same registry, same epoch/different digest, higher epoch, and lower epoch. | Same epoch is allowed only for same digest; higher epoch is accepted; rollback or same-epoch mutation is rejected. | Old or altered credential registry is replayed. |
| ETD-AUTH-21 | Legacy checkpoint isolation | Capture existing v3 checkpoint, append a signed EtD panel decision, and compare checkpoint. | Existing proof/dossier checkpoint digest domain is unchanged; new EtD approval uses its own chain. | New table silently changes legacy checkpoint semantics. |
| ETD-AUTH-22 | Synthetic production boundary | Exercise synthetic fixture flag in debug and optimized/release CLI. | Debug test path may run explicitly; release binary rejects the flag before input access or persistence. | CI fixture is recorded as a production panel decision. |
| ETD-AUTH-23 | External key custody and identity boundary | Inspect stored records, CLI payloads, repository and CI artifacts; verify no private keys are emitted or stored. | Only public keys, key fingerprints, digests, payloads, and signatures are retained. Civil identity remains an external enrollment responsibility. | Private key enters repository, ledger, or MIZAN process. |
| ETD-AUTH-24 | Runbook reproducibility | Follow external registry signing and member-signing runbook with ephemeral keys. | Exact payloads can be signed outside MIZAN, verified, and replayed without passing private-key material to MIZAN. | Documentation requires uploading private keys or inventing signatures. |
| ETD-AUTH-25 | External WORM checkpoint | Create genesis and post-append EtD approval checkpoints, sign with an external Ed25519 WORM key and store under S3 Object Lock COMPLIANCE. | Signed remote checkpoint is reloaded, signature-verified, and local chain prefix verified; checkpoint is separate from proof/dossier v3. | Only a local SQLite hash chain is presented as WORM protection. |
| ETD-AUTH-26 | Whole-chain rollback/deletion detection | Verify after restoring a DB older than the remote checkpoint, removing the EtD table, inserting a delete marker, or tampering the latest object version. | Prefix check, chain integrity check, version listing, or object retention verification fails closed. | Restore a database snapshot or hide an anchored object without detection. |
| ETD-AUTH-27 | WORM bucket security configuration | Exercise missing versioning, missing COMPLIANCE lock, short retention, delete-allowed policy, and insecure transport policy. | Publish is rejected before signing/upload unless all required bucket controls are present. | Object is uploaded to a mutable bucket and mislabelled WORM. |
| ETD-AUTH-28 | WORM checkpoint payload schema | Supply unknown/missing fields, malformed chain-head digest, unsupported schema version, and future checkpoint timestamps. | Strict schema and timestamp checks reject malformed payloads before prefix comparison. | An ambiguous or malformed external anchor is treated as valid. |
| ETD-AUTH-29 | WORM publication monotonicity and race detection | Attempt publication with a non-newer timestamp or append a panel decision while the checkpoint is being signed. | Publisher rejects non-monotonic anchors and re-reads the chain head before upload; the remote checkpoint cannot silently lag the signed payload. | A stale or reordered WORM checkpoint is published as the current chain head. |
| ETD-AUTH-30 | WORM bucket policy principal and resource scope | Test a delete-deny policy scoped to another bucket/prefix, a restricted principal, a conditional delete deny, a missing DeleteObjectVersion action, and an insecure-transport deny scoped elsewhere. | Publisher accepts only an unconditional wildcard-principal delete deny covering every object under the configured prefix and a wildcard-principal secure-transport deny covering the bucket and prefix. | An unrelated or narrowly scoped Deny statement is mistaken for WORM protection. |

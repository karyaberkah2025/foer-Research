# MIZAN CORE — Failure Classification v1

**Version:** 1.0.0  
**Normative rule:** an execution failure is not a mathematical counterexample. Only a parseable Lean proof/elaboration failure under a completed, integrity-valid run may be classified `PROOF_FAILED`.

## 1. Result model

| Classification | Verification result | Meaning |
|---|---|---|
| SUCCESS | FORMALLY_PROVEN only after kernel acceptance | Process and kernel checks completed successfully. |
| PROOF_FAILED | PROOF_FAILED | Lean emitted a recognized, parseable proof/elaboration error for the exact statement; no integrity or environment failure occurred. |
| TIMEOUT | UNKNOWN | Wall-clock deadline expired. |
| OOM | UNKNOWN | Cgroup memory event or equivalent reliable resource evidence confirms memory exhaustion. |
| EXTERNAL_KILL | UNKNOWN | Process was killed without reliable timeout/OOM evidence. |
| CRASH | UNKNOWN | Signal, abnormal termination, runtime fault or malformed output. |
| UNKNOWN | UNKNOWN | Insufficient evidence to classify safely. |

The process exit code is only one input. Classification also uses wrapper state, signal, cgroup v2 events, timeout marker, structured Lean diagnostics, integrity checks and observation completeness.

## 2. Exit code and signal table

| Observed exit / condition | Classification | Verification result | Required reason |
|---|---|---|---|
| Exit 0, valid structured success, exact kernel check accepted | SUCCESS | FORMALLY_PROVEN | `KERNEL_ACCEPTED` |
| Exit 0 but no parseable structured result or proof term missing | CRASH | UNKNOWN | `INVALID_SUCCESS_OUTPUT` |
| Exit 0 but report/statement/dependency/toolchain integrity mismatch | UNKNOWN | UNKNOWN | Specific integrity/dependency reason |
| Exit 1 with recognized, parseable Lean proof/elaboration error and complete trusted environment | PROOF_FAILED | PROOF_FAILED | `LEAN_PROOF_ERROR` |
| Exit 1 with malformed/unrecognized output | CRASH | UNKNOWN | `UNPARSEABLE_LEAN_FAILURE` |
| Exit 1 plus OOM evidence | OOM | UNKNOWN | `OOM` |
| Exit 2 (usage/configuration/command error) | UNKNOWN | UNKNOWN | `COMMAND_OR_CONFIGURATION_ERROR` |
| Exit 124 with wrapper timeout marker/deadline evidence | TIMEOUT | UNKNOWN | `TIMEOUT` |
| Exit 124 without timeout evidence | UNKNOWN | UNKNOWN | `AMBIGUOUS_EXIT_124` |
| Exit 137 with cgroup `oom_kill` counter increase attributable to run | OOM | UNKNOWN | `OOM` |
| Exit 137 without cgroup OOM evidence | EXTERNAL_KILL | UNKNOWN | `EXTERNAL_KILL` |
| Exit 126/127 (cannot execute / command missing) | UNKNOWN | UNKNOWN | `EXECUTION_SETUP_FAILURE` |
| Exit 128+n with signal n, including SIGKILL/SIGTERM, no OOM/timeout evidence | EXTERNAL_KILL | UNKNOWN | `EXTERNAL_KILL` |
| SIGSEGV, SIGABRT, SIGBUS, SIGILL, SIGFPE | CRASH | UNKNOWN | `RUNTIME_CRASH` |
| SIGXCPU with enforced CPU limit and cgroup/process evidence | TIMEOUT | UNKNOWN | `CPU_LIMIT_EXCEEDED` |
| SIGXFSZ or file-size limit | UNKNOWN | UNKNOWN | `RESOURCE_LIMIT_EXCEEDED` |
| Signal/exit unavailable, wrapper lost, runner disappeared | UNKNOWN | UNKNOWN | `EXECUTION_EVIDENCE_MISSING` |
| Any other non-zero exit code | UNKNOWN | UNKNOWN | `UNCLASSIFIED_EXIT_CODE` |

This table classifies every observed numeric exit value by rule: explicit values above take precedence; all remaining values are `UNCLASSIFIED_EXIT_CODE` and UNKNOWN. No generic non-zero exit is automatically PROOF_FAILED.

## 3. OOM detection with cgroup v2

- Create a dedicated cgroup per verification run.
- Record initial and final `memory.events` and `memory.events.local` counters, including `oom` and `oom_kill`.
- Record configured `memory.max`/MemoryMax and observed peak memory where available.
- Attribute OOM only when the relevant counter increases during the run and the process identity/cgroup mapping is intact.
- A non-zero `oom_kill` delta is strong OOM evidence. Exit 137 alone is not.
- If the cgroup is unavailable or counters cannot be read, OOM classification is unavailable; use EXTERNAL_KILL or UNKNOWN according to observed termination evidence, never infer OOM from exit code alone.
- `ulimit -v` failure may cause allocation failure, abort or other termination without a cgroup OOM event. Classify as OOM only with reliable memory-exhaustion evidence; otherwise UNKNOWN / RESOURCE_LIMIT_EXCEEDED or CRASH.

## 4. Timeout detection

A timeout requires an explicit supervisor deadline event or a recorded monotonic deadline expiry. The supervisor records start/end monotonic times, configured timeout, termination signal and whether escalation occurred. Exit 124 without the supervisor marker is ambiguous and cannot be assumed to be timeout.

## 5. PROOF_FAILED guard

`PROOF_FAILED` is permitted only if all are true:

1. Exit code is exactly 1.
2. Lean diagnostics parse according to the supported structured diagnostic grammar.
3. The diagnostic identifies a proof/elaboration/type-checking failure for the exact statement.
4. Toolchain and source/Mathlib integrity checks passed.
5. Dependency observation is complete and has no mismatch.
6. No timeout, OOM, external kill, crash or sandbox failure occurred.
7. The result is not merely a missing command, malformed input, unsupported feature or environment error.

If any condition is false or unknown, classify as UNKNOWN.

## 6. Report requirements

Every run records: raw exit code or signal; wrapper termination reason; monotonic start/end; wall-clock timestamps; timeout setting; cgroup path and memory event snapshots; resource limits; stdout/stderr artifact hashes; parser version; structured diagnostic code; dependency audit state; integrity state; and final classification. Missing evidence is explicit and never silently defaulted to success.

## 7. Acceptance tests

- Exit 1 with valid Lean proof error and trusted complete run => PROOF_FAILED.
- Exit 1 with garbage output => UNKNOWN/CRASH.
- Exit 0 with fake success text but no kernel acceptance => UNKNOWN.
- Exit 137 with cgroup OOM event delta => UNKNOWN/OOM.
- SIGKILL/137 without OOM event => UNKNOWN/EXTERNAL_KILL.
- Timeout supervisor event => UNKNOWN/TIMEOUT.
- Exit 124 without timeout marker => UNKNOWN/AMBIGUOUS_EXIT_124.
- `ulimit -v 100000` failure is not PROOF_FAILED; OOM only if reliable OOM evidence exists.
- Missing cgroup counters => no OOM claim.
- Exit 2, 126, 127 and all unlisted non-zero codes => UNKNOWN with specific reason.
- Any toolchain/dependency mismatch overrides a mathematical failure and produces UNKNOWN.

## 8. Yang belum dibuktikan

- The current runtime does not yet implement this complete classifier.
- Cgroup v2 availability, delegation and event attribution are not validated on all target hosts.
- The structured Lean diagnostic grammar and parser have not been implemented or fuzz-tested.
- Timeout supervisor behavior and signal escalation have not been exercised end-to-end.
- The classification table defines policy; it is not evidence that all platform-specific exit modes are observable.

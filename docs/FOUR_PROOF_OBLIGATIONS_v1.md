# MIZAN — Four Proof Obligations Assurance Contract

**Status:** implementation contract v1; not a declaration that all MIZAN capabilities satisfy it.  
**Applies to:** capability claims evaluated by `engine/src/capability_assurance.rs`.

This contract turns four recurring criticisms into machine-checkable obligations. A GREEN CI run proves only the checks actually executed by that run. It does not upgrade untested capabilities or domains.

## Decision rule

A capability claim must address all four obligations:

1. **Scope boundary:** identify the exact domain, task class, assumptions, input envelope, exclusions, and supported/unsupported cases.
2. **Operational acceptance:** provide stable test identifiers, retained artifact digests, reproducibility evidence, and negative cases.
3. **Formalization boundary:** state whether the capability is formally proven, bounded, unsupported, or unknown. A bounded result may pass only when its boundary is explicit and the corresponding evidence is verified. `UNKNOWN` and `UNSUPPORTED` never count as proof.
4. **Runtime enforcement:** provide evidence from the actual execution environment, including an environment fingerprint. A configuration file or static declaration is not runtime evidence.

The evaluator returns one of:

- `PASS`: all four obligations have verified evidence, each verified record has a test ID, valid SHA-256 artifact digest, and reproduction confirmation, and runtime evidence has an environment fingerprint.
- `FAIL`: at least one evidence record explicitly reports failure.
- `INCOMPLETE`: evidence is missing, unknown, malformed, unreproduced, or a required obligation is omitted.
- `UNSUPPORTED`: the capability itself is declared unsupported.

Failure and missing evidence take precedence over optimistic prose. The evaluator does not infer proof from a file's existence or from CI's overall conclusion.

## Human authority is a separate axis

`technical_verification = FOUR_OBLIGATIONS_VERIFIED` does not mean `HUMAN_ACCEPTED`.

The report preserves `human_disposition` independently. An accepted or rejected human decision does not rewrite the technical evidence, and technical PASS does not create human acceptance. This module evaluates claims only; it does not sign, accept, reject, execute, or persist decisions.

## Initial vertical-slice policy

The initial review set is deliberately narrow:

- Mathematics: existing integer-sequence discovery/formalization and the existing bounded number-theory capability.
- Medicine: existing systematic-review / clinical evidence workflows, with their design-specific instruments and outcome-level boundaries.

These are review targets, not blanket declarations that every mathematical or medical task is supported. Each specific capability must declare its actual scope and attach its own evidence. Other disciplines remain `UNSUPPORTED` or `UNKNOWN` until a concrete capability has passed the same contract.

## Required adversarial acceptance cases

| ID | Case | Required result |
|---|---|---|
| FO-01 | All four obligations have verified, reproducible evidence and valid artifact digests | PASS |
| FO-02 | Any obligation has no evidence | INCOMPLETE |
| FO-03 | Capability declares itself unsupported | UNSUPPORTED |
| FO-04 | Any evidence explicitly fails | FAIL |
| FO-05 | Artifact digest is malformed or absent | INCOMPLETE |
| FO-06 | Evidence has no stable test ID | INCOMPLETE |
| FO-07 | Evidence has not been reproduced | INCOMPLETE |
| FO-08 | Runtime evidence has no environment fingerprint | INCOMPLETE |
| FO-09 | Claim omits any one of the four obligations | INCOMPLETE |
| FO-10 | Formalization status is UNKNOWN or UNSUPPORTED | INCOMPLETE |
| FO-11 | Formalization is BOUNDED and the boundary is explicit, with all four evidence gates satisfied | PASS with limitation recorded |
| FO-12 | Human disposition is PENDING while technical gates pass | Technical PASS; human remains PENDING |
| FO-13 | Human disposition is REJECTED while technical gates pass | Technical PASS; human remains REJECTED |

The executable unit tests for these cases are in `capability_assurance.rs`. CI integration must run them through the repository's existing Rust test workflow.

## Runtime evidence boundary

This module validates the structure and completeness of runtime evidence. The current Linux checker harness now actively launches Bubblewrap with a read-only root filesystem, private network/PID/IPC namespaces, private writable /tmp and /dev/shm, and a bounded subprocess deadline. Its adversarial integration test compares the host and child namespace identifiers, checks the private shared-memory mount is writable, and attempts a write into the read-only checkout.

This is concrete evidence for those specific controls only. It does **not** establish cgroup v2 CPU/memory/PID limits, seccomp syscall policy, AppArmor policy, syscall-level dependency observation, host-kernel integrity, or protection against host-root/kernel compromise. Those controls remain INCOMPLETE until independently probed and their outputs retained as evidence records. A successful sandbox test cannot be generalized to all runtime controls.

## Release / completion gate

Do not mark a capability mature merely because this evaluator exists. Before a capability can be advertised as verified:

- attach the exact test and artifact identifiers to the claim;
- reproduce from declared inputs in a pinned environment;
- exercise at least one relevant negative/adversarial case;
- retain the environment fingerprint for runtime evidence;
- publish the evaluator report and its limitations;
- obtain human review separately where acceptance is required.

## Known implementation boundary

Version 1 evaluates a supplied in-memory claim and returns a report. It is not yet wired to the SQLite ledger, does not discover tests automatically, does not execute runtime probes, and does not create trusted signatures. The CI unit tests validate evaluator behavior; they do not prove every existing MIZAN module meets this contract.


## Signed human disposition for assurance records

Capability assurance records remain immutable technical evidence with
`human_disposition = PENDING`. Human decisions are stored separately in
`capability_assurance_decisions`, an append-only SHA-256 chain. Each signed
decision binds all of the following:

- the exact capability assurance `record_sha256`;
- the canonical SHA-256 digest of that record's stored assurance report;
- `ACCEPTED` or `REJECTED`;
- the configured authority key ID, rationale, and decision timestamp;
- an Ed25519 signature over the canonical decision payload.

The decision chain has its own predecessor and content digests. SQLite update
and delete triggers reject mutation. A record may receive only one decision;
a later reversal requires a separately specified supersession protocol and is
not silently supported by this version.

`ACCEPTED` is rejected unless the bound technical report is `PASS`.
`REJECTED` may be recorded for PASS, FAIL, INCOMPLETE, or UNSUPPORTED records.
Neither decision changes the technical report or the original claim. The
existing production trust anchor remains fail-closed while
`TRUSTED_PUBLIC_KEY_PEM` is empty; CI test keys are not production authority.

Commands:

- `assurance-decision-payload RECORD_SHA256 accept|reject RATIONALE...`
- `assurance-human-accept RECORD_SHA256 TIMESTAMP_MS SIGNATURE_HEX RATIONALE...`
- `assurance-human-reject RECORD_SHA256 TIMESTAMP_MS SIGNATURE_HEX RATIONALE...`
- `assurance-human-list [1..100]`
- `assurance-human-verify`

This provides signed, record-bound human disposition and local tamper evidence.
It does not provide an external timestamp authority, hardware-backed key
custody, or a remote transparency anchor.

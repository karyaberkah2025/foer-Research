# Research Evidence Ledger Integration v1

## Purpose

Persist the output of the four-obligation capability assurance evaluator in MIZAN's existing SQLite ledger. This is an append-only, hash-chained evidence record stream. It does not replace the existing research dossier, signed human-review, sequence-artifact, or v3 ledger-checkpoint mechanisms.

## CLI

- `mizan assurance-record CLAIM_JSON`: parse a `CapabilityClaim`, require `human_disposition = PENDING`, evaluate it with the existing fail-closed evaluator, and append the claim plus its computed report.
- `mizan assurance-list [1..100]`: list the most recent persisted records.
- `mizan assurance-verify`: scan the full chain from its zero-hash genesis, validate predecessor links and record hashes, and recompute every report from its stored claim.

The record command returns exit code 0 only for technical `PASS`; a validly recorded `FAIL`, `INCOMPLETE`, or `UNSUPPORTED` report is still persisted and returns exit code 1. Persistence or input errors return exit code 2.

## Integrity construction

Each record contains a creation timestamp, predecessor digest, canonical serialized claim, and evaluator-produced report. The record digest is:

`SHA256("MIZAN-CAPABILITY-ASSURANCE-CHAIN-v1\\0" || previous_sha256 || 0x00 || serialized_payload)`

The first predecessor is 64 zeroes. SQLite triggers reject UPDATE and DELETE. Verification checks:
1. The predecessor digest equals the preceding record digest.
2. The claim is still pending human disposition.
3. The stored report exactly equals a fresh evaluation of the stored claim.
4. The recomputed record digest equals the stored digest.

This is tamper-evidence, not protection against an attacker who can rewrite the entire database and recompute every hash. External signing/anchoring remains a separate requirement.

## Human authority boundary

The ingestion API rejects claims whose human disposition is ACCEPTED or REJECTED. Technical PASS is never converted into human acceptance. This package does not add a human decision command; a separate authenticated and signed review workflow must be designed before a capability claim can be accepted or rejected.

## Checkpoint compatibility

Capability assurance records form a separate integrity domain in v1. The existing v3 signed ledger checkpoint intentionally excludes the new table and its triggers, preserving the established v3 checkpoint contract. This means a v3 checkpoint does not authenticate this new chain. A future checkpoint version must explicitly include it before claiming whole-ledger coverage.

## Explicit limitations

- The evaluator validates the supplied evidence metadata and report contract; it does not independently run the cited tests or runtime probes.
- A caller can submit fabricated evidence metadata. The hash chain preserves what was submitted, not the truth of the underlying experiment.
- Artifact SHA-256 values are references; artifact bytes are not copied into this table.
- Runtime enforcement is not proven by this package. Real cgroup/namespace/seccomp/AppArmor or equivalent probes and environment-bound artifacts remain required.
- There is no signed human disposition in this package.
- The chain has no external trusted timestamp or immutable remote anchor.
- No claim is made that every MIZAN discipline is supported or mature.

## Acceptance tests

The ledger unit test checks persistence across reopen, report recomputation, chain verification, append-only database triggers, and refusal to ingest an already accepted human disposition. Existing v3 checkpoint tests remain the compatibility guard.

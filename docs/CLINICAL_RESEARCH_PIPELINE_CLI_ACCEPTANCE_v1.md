# Clinical Research Pipeline CLI Acceptance v1

## Purpose

This package adds a CI invocation of the actual `clinical-research-pipeline` CLI and verifies its fail-closed behavior for an unsupported bundle schema. It complements the module-level schema rejection test.

## CI acceptance

The workflow must:

1. Invoke the compiled Rust CLI with a deliberately unsupported bundle schema.
2. Require the documented input-rejection exit status (1).
3. Require the specific schema-rejection diagnostic.
4. Confirm that no output artifact is written.
5. Verify the capability-assurance hash chain before and after rejection and require the verified record count to remain unchanged.
6. Exercise atomic artifact publication and failure ordering with unit tests: failed publication must not append an assurance record; ledger rejection must remove the newly published artifact; an existing output must never be overwritten.

The fixture is intentionally invalid and contains no clinical observations. It is a negative-path software test only.

## Rejection side-effect isolation

The CI acceptance step runs `assurance-verify` immediately before and after the rejected CLI invocation. Both checks must report a valid capability-assurance chain, and the verified record count must be identical. This verifies that an unsupported bundle does not append a capability-assurance record. The test does not claim that every other ledger table is covered by this specific assertion.

## Positive-path limitation

This repository currently has synthetic source-verification fixtures, while the production pipeline deliberately calls the extraction and workspace validators with synthetic-fixture bypass disabled. The existing CI therefore does not yet have a rights-cleared, source-authenticated primary-source packet suitable for a successful production-path pipeline run. This package does not weaken that gate or relabel synthetic data as clinical evidence.

A positive-path end-to-end acceptance test remains pending until a properly rights-cleared and source-authenticated primary-source packet, compatible PRISMA decisions, dual extraction, and matching workspace inputs are available. Until then, this CI step proves CLI dispatch and fail-closed schema rejection only; it does not prove a successful clinical pipeline execution.

## Research execution and assurance

No capability assurance record is created for a rejected bundle, no output artifact is accepted, and no approval state is emitted. Formalization and runtime enforcement remain outside this pipeline's demonstrated scope.

## Artifact and ledger publication ordering

The successful CLI path writes the complete output artifact to a same-directory staging file, syncs it, and publishes it using an atomic no-clobber hard link. Only after publication succeeds does it append the capability assurance record. A failed artifact publication therefore cannot create an assurance record. If ledger append fails, the CLI attempts to remove the just-published artifact and reports if cleanup fails. Existing output files are never overwritten.

SQLite and the filesystem do not share a transaction. A process crash in the narrow interval after artifact publication and before ledger append can leave an unledgered artifact; it must not be represented as ledger-backed evidence. This is an explicit recoverability boundary, not a claim of cross-resource atomic commit. The artifact SHA-256 remains the binding digest in the assurance claim, while the ledger record SHA-256 is emitted to standard output after successful append.

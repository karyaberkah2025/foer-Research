# Clinical Research Pipeline & Four-Methodology Integration v1

## Purpose

This package orchestrates existing clinical research validators into one reproducible command. It orchestrates PRISMA reconciliation, researcher-supplied screening/extraction records, appraisal, GRADE, synthesis, and the technical assurance ledger; panel EtD approval is not part of this pipeline.

## CLI

`mizan clinical-research-pipeline BUNDLE_JSON VERIFIED_SOURCE_REPORTS_JSON OUTPUT_ARTIFACT_JSON`

The bundle is JSON with schema ID `MIZAN-CLINICAL-RESEARCH-PIPELINE-v1`, version 1, and these required objects:

- `reconciliation`: input accepted by the existing PRISMA screening reconciliation validator.
- `extraction`: input accepted by the existing dual-review study data extraction validator.
- `workspace`: input accepted by the existing clinical research workspace builder.

The disease/target registry is loaded from the engine corpus. Verified source reports are supplied as the second CLI file.

## Execution and evidence

The command executes the pipeline twice from the same declared inputs and rejects output if the serialized results differ. It serializes a JSON artifact containing stage reports, the four-methodology trace, SHA-256, replay status, and technical assurance status. The artifact is atomically published without replacing an existing destination before the append-only capability assurance ledger is updated. The ledger record SHA-256 and assurance status are printed to standard output; the artifact SHA-256 is the binding value carried by the claim.

The assurance claim intentionally remains INCOMPLETE: scope and deterministic replay have evidence; formalization and runtime enforcement remain UNKNOWN. No human disposition or approval state is emitted. A non-zero exit for this incomplete assurance is expected and does not mean that the clinical validators failed. If the artifact cannot be atomically published, no assurance record is appended. If ledger append fails after publication, the CLI attempts to remove the newly published artifact and reports any cleanup failure explicitly. Output paths are no-clobber: an existing destination is rejected rather than overwritten.

## Four methodology mappings

- TARTEEB (Al-Khwarizmi): schema, identity, and cross-stage contract normalization.
- ISTIDLAL (Ibn Sina): bounded evidence synthesis from researcher-supplied extraction and source-bound appraisal/GRADE; supplied judgements remain identified as inputs.
- TAHAQQIQ (Ibn al-Haytham): byte-identical deterministic replay and identity consistency checks.
- UMRAN (Ibn Khaldun): disease/target/population/comparator/outcome context, with explicit population, comparator, outcome, and generalization boundaries; no EtD approval panel.

These are modern engineering interpretations inspired by the named scholars, not claims that the historical scholars designed software systems.

## Limits

A validated artifact is not a clinical efficacy conclusion, a formal proof, an independently replicated clinical study, or a production runtime security attestation. Source authenticity, extraction fidelity, external validity remain bounded by existing source and appraisal modules. Filesystem publication and SQLite commit cannot form one cross-resource atomic transaction: a process crash after artifact publication but before ledger append can leave an unledgered artifact, but this ordering prevents a ledger record from being appended before successful artifact publication. Such an artifact must not be treated as ledger-recorded evidence.

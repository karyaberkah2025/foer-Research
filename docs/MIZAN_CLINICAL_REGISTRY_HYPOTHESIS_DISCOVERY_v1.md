# MIZAN Clinical Registry Hypothesis Discovery v1

## Purpose

This package closes one bounded gap in Autonomous Discovery: MIZAN can transform its local, source-linked disease/target registry into explicit candidate research hypotheses and persist the resulting dossier without requiring a human signature for exploration. It does not yet operationalize those candidates into measurable, preregistered test protocols.

The generator is deterministic and offline. It is not a language model, a universal hypothesis generator, or a novelty detector. It does not invent targets or evidence. It only creates candidate hypotheses from target records already registered for the selected disease.

## Input and provenance

Input: engine/corpus/disease_research_targets.json.

The generator requires:
- the exact v1 disease/target registry schema;
- one unambiguous disease_id;
- at least one registered target for that disease;
- non-empty target rationale and role;
- target source IDs that exist in the registry source catalog and are also declared by the disease record;
- source title, publisher, and HTTPS URL.

The complete registry byte stream is SHA-256 bound as source_report_sha256. The bridge envelope is canonically digested and verified by the existing Rust research-create command. Each generated hypothesis records its target role, registry evidence-state label, research status, rationale, safety boundary, generation method, and source IDs in its premises. The dossier also contains the referenced source records.

If a source license is absent from the registry, the output says NOT_STATED_IN_REGISTRY; it does not infer an open license. Source publisher authenticity and source-content fidelity remain unverified by this generator.

## Generation semantics

One hypothesis is emitted per registered target. The generated statement is a candidate for investigation, not a declaration of truth. It is not yet an operational test hypothesis: the generator does not define measurable outcomes, comparators, or preregistered acceptance/rejection criteria. Every generated candidate records its falsification protocol as NOT_DESIGNED. The generator does not:
- create supporting, refuting, or inconclusive evidence records;
- upgrade registry labels into independent evidence appraisal;
- convert a biomarker into a therapeutic target;
- infer drug efficacy, safety, dose, clinical benefit, or regulatory approval;
- authorize treatment, laboratory work, animal studies, or human experiments;
- claim that a candidate is novel.

The dossier explicitly records zero evidence items, NOT_TESTED biological activity, NOT_CLAIMED clinical efficacy/safety, NOT_FOR_HUMAN_USE, NOT_DESIGNED falsification protocols, and pending optional human disposition. Independent appraisal, test design, falsification, and replication remain separate obligations.

## Run locally

From the engine/ directory:

```bash
python3 scripts/mizan-clinical-hypothesis-discovery.py --self-test
python3 scripts/mizan-clinical-hypothesis-discovery.py \
  --registry corpus/disease_research_targets.json \
  --disease-id adult-glioblastoma \
  --output .mizan/clinical-hypothesis-discovery.json
cargo run --locked -- research-create \
  .mizan/clinical-hypothesis-discovery.json \
  corpus/disease_research_targets.json \
  > .mizan/clinical-hypothesis-discovery-dossier.json
cargo run --locked -- research-report \
  .mizan/clinical-hypothesis-discovery-dossier.json \
  > .mizan/clinical-hypothesis-discovery-report.md
cargo run --locked -- research-verify
```

The research-create step verifies the registry's exact bytes against the source digest and persists the dossier in the existing append-only research ledger. The workflow repeats the same end-to-end path and checks the dossier, report, and ledger.

## Acceptance boundary

A successful run demonstrates that MIZAN can autonomously produce source-bound candidate hypotheses from this bounded registry and persist an inspectable report. It does not demonstrate general-purpose discovery across arbitrary natural-language questions, unregistered diseases, all scientific disciplines, or novel therapeutic targets. Those capabilities must be implemented and independently tested before MIZAN is described as a universal autonomous researcher.

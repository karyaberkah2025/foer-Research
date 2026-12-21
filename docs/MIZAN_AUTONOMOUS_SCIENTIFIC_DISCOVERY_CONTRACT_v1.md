# MIZAN Autonomous Scientific Discovery Contract v1

## Mission

MIZAN CORE is a local/offline-first, cross-disciplinary scientific discovery engine. It helps any user — including learners and independent researchers without academic credentials — explore research questions, formulate and test hypotheses, solve problems, and produce inspectable research findings.

A degree, institutional appointment, panel membership, or human signature is not a prerequisite for scientific exploration, computational experimentation, local evidence recording, report generation, or independent verification.

## Three constitutional principles

### 1. Autonomous Discovery

MIZAN should actively perform the supported research work rather than merely organize work supplied by a researcher:

- normalize a question, assumptions, variables, units, scope, and provenance (TARTEEB);
- search available local corpora and declared source collections;
- generate candidate hypotheses and alternative explanations (ISTIDLAL);
- run supported calculations, formal proof attempts, simulations, and adversarial tests;
- attempt falsification and preserve failures and UNKNOWN outcomes (TAHAQQIQ);
- inspect context, confounders, causal boundaries, and generalization limits (UMRAN);
- compare candidate solutions and produce a readable research report.

The mathematical proof-search currently includes number theory, algebra, combinatorics, and a general proposition portfolio, all under finite tactic portfolios; molecular discovery remains bounded to its configured disease/target campaign. A CLI that records a user-supplied dossier is not represented as an autonomous end-to-end discovery engine. Unsupported work must be labelled NOT_IMPLEMENTED, NOT_ESTIMABLE, or UNKNOWN rather than simulated.

### 2. Independent Verification

A finding must carry enough information to inspect and challenge it:

- exact input and source identities, source digests, provenance, licenses, and relevant excerpts;
- methods, parameters, software/toolchain versions, and execution status;
- evidence that supports, evidence that refutes, and inconclusive evidence;
- reproducibility status and retained artifacts;
- formal verification status where a formal proof is applicable;
- explicit assumptions, limitations, uncertainty, and failed attempts.

A successful hash check proves byte identity, not source authenticity or scientific truth. A Lean proof proves the encoded proposition relative to its definitions, assumptions, imports, and axioms; it does not prove an empirical or clinical claim. A timeout or exhausted search is UNKNOWN, not a refutation.

Reports must be understandable without reading Rust, Python, or Lean source. Technical proof and audit artifacts remain available as a separate dossier.

### 3. Autonomous operation and external-action boundary

No human-review, signature, trust-anchor, or approval workflow is part of MIZAN's computational research path. Researchers can explore, test hypotheses, verify results, and persist findings without waiting for an approval state.

MIZAN is a software research engine: it does not itself perform patient care, administer treatments, or physically execute wet-lab or animal experiments. This operational boundary is not an approval gate inside research workflows.

Technical verification, formal proof, source integrity, and empirical evidence remain separate claims. No HUMAN_ACCEPTED or pending-human-disposition status is required or emitted.

## Accuracy and confidence reporting

MIZAN must not collapse distinct epistemic quantities into one invented percentage. Reports distinguish, when supported by data:

- predictive confidence and calibration;
- empirical accuracy on a declared held-out dataset;
- statistical uncertainty and confidence intervals;
- evidence strength and risk of bias;
- reproducibility;
- formal verification status.

A percentage from 0–100 is allowed only when its definition, denominator, ground truth, validation set, evaluation protocol, and calibration method are recorded. The sequence predictor may report an empirical rolling-origin hit rate only from evaluable held-out predictions, with its denominator and Wilson 95% interval; this is not a calibrated future probability. If these are absent, report NOT_ESTIMABLE or UNKNOWN. Prediction confidence is not a measured accuracy rate.

## Medical and botanical research boundary

Users without medical degrees may investigate diseases, plants, compounds, molecular structures, targets, docking, ADMET descriptors, toxicity signals, and research hypotheses. MIZAN should expose candidate ranking and evidence limitations, not block exploration by credential status.

Structural similarity, docking scores, in-silico predictions, or traditional-use records do not establish therapeutic efficacy or safety. Experimental dose records must retain population/model, route, schedule, duration, and source. A predicted dose must never be represented as a safe/effective human dose without adequate evidence. MIZAN does not authorize treatment or execute laboratory, animal, or human experiments.

## Current implementation contract

The general research dossier records questions, hypotheses, evidence, and methodology traces. It is not yet a universal autonomous researcher. Dossier schemas and reports contain no human-review status, optional disposition, signature, or trust-anchor requirement.

The CLI must report:
- no human-review or approval status fields;
- no public-key trust anchor or private-key signature requirement;
- an explicit research-only execution boundary for actions the software cannot physically perform.

The human-readable dossier report must expose the question, findings, supporting/refuting/inconclusive evidence, sources, methodology, context, uncertainty, and explicit NOT_ESTIMABLE accuracy status when calibration data are absent.

## Acceptance properties

1. A dossier can be created, persisted, listed, verified, and rendered without a human signature or trust-anchor key.
2. The dossier, report, and ledger contain no pending human-disposition state.
3. The report states the software's research-only execution boundary without creating an approval workflow.
4. Conflicting and refuting evidence is reported as a research result; it does not stop the computational pipeline.
5. Accuracy is NOT_ESTIMABLE when there is no valid independent evaluation dataset and calibration protocol.
6. Formal proof, source integrity, and scientific evidence remain distinct statuses.
7. No clinical, therapeutic, or experimental authorization is inferred from a computational finding.

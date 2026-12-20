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

### 3. Human Sovereignty

Human authority is not an exploration gate. A user may continue research, test a hypothesis, save a local finding, and inspect a report without human approval at every stage.

Human authorization remains separate and may be required for high-consequence external actions involving human responsibility, such as patient care, human/animal experiments, regulated clinical use, institutional adoption, or other legally controlled actions. These requirements do not retroactively prevent discovery or local research.

A human disposition (accepted/rejected) is orthogonal to technical verification. FORMALLY_PROVEN is not HUMAN_ACCEPTED. A pending optional disposition must not block exploration, verification, report generation, or local persistence.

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

The general research dossier currently records supplied questions, hypotheses, evidence, and methodology traces. It is not yet a universal autonomous researcher. Its legacy `human_review_status=PENDING_HUMAN_REVIEW` field is retained for compatibility and means only that no optional human disposition has been recorded; it is not a prerequisite for exploration.

The CLI must report:
- `exploration_authorization_required=false`;
- `human_disposition_status=PENDING_OPTIONAL_HUMAN_DISPOSITION`;
- `high_consequence_action_authorization_required=true` as a conservative boundary for actions that require human responsibility.

The human-readable dossier report must expose the question, findings, supporting/refuting/inconclusive evidence, sources, methodology, context, uncertainty, and explicit NOT_ESTIMABLE accuracy status when calibration data are absent.

## Acceptance properties

1. A dossier can be created, persisted, listed, verified, and rendered without a human signature or trust-anchor key.
2. Pending optional human disposition does not block local exploration or report generation.
3. The report distinguishes exploration authorization from external-action authorization.
4. Conflicting and refuting evidence is reported as a research result, not as a requirement to stop and wait for a human reviewer.
5. Accuracy is NOT_ESTIMABLE when there is no valid independent evaluation dataset and calibration protocol.
6. Human disposition, formal proof, source integrity, and scientific evidence remain distinct statuses.
7. No clinical, therapeutic, or experimental authorization is inferred from a computational finding.

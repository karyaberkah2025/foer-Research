# MIZAN Clinical Research Operations v1

## Purpose

This package adds a researcher-facing orchestration layer over the existing clinical source packet verifier, evidence binding, RoB 2, ROBINS-I, and GRADE validators. It does not replace or reimplement those already merged modules.

The command is:

`mizan clinical-research-workspace WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON`

The workspace JSON contains:
- `schema_version: 1`
- a stable `workspace_id`
- a complete GRADE `assessment` using the existing GRADE schema
- `meta_analysis.effect_measure` and `meta_analysis.studies[]`
- `translation_plan.target_id` and `translation_plan.stage_records[]`
- optional `risk_of_bias_assessments[]` using existing RoB 2 or ROBINS-I schemas
- optional `registry_extension` with `diseases[]`, `targets[]`, and `sources[]`

The command uses the canonical disease registry under `engine/corpus/disease_research_targets.json`. Synthetic source reports are rejected by the production CLI. The test-only override exists only at the internal function boundary and is not exposed by the CLI.

## Five technical decisions implemented in this package

### 1. Evidence acquisition and provenance

The workspace consumes the existing source-packet integrity reports and evidence-binding result. Every GRADE excerpt must resolve to a supplied report. The report preserves packet IDs, source IDs, digest references, and excerpt resolution status.

This is not publisher authentication. The current packet workflow still does not independently authenticate the publisher/download chain or extraction fidelity. The workspace states these limits explicitly and requires human source review.

### 2. Risk-of-bias integration

Optional RoB 2 and ROBINS-I assessments are passed through the already existing validators and evidence-binding resolver. This avoids rebuilding the GREEN modules. A failed assessment or unbound excerpt blocks workspace completion.

Important boundary: the existing RoB 2 and ROBINS-I modules remain structured reviewer worksheets. Their official signalling algorithms and automatic domain/overall judgement derivation are not implemented by this package. The workspace does not fabricate judgements.

### 3. Outcome-level GRADE certainty derivation v1

Run: `mizan clinical-grade-derive ASSESSMENT_JSON VERIFIED_SOURCE_REPORTS_JSON`.

The command first validates the existing outcome-level GRADE assessment and resolves every evidence excerpt against the supplied verified source-packet reports. Production mode rejects synthetic source packets. The optional `--allow-synthetic-fixtures` flag is reserved for CI and explicit test fixtures.

The derivation is fail-closed. All five downgrade domains (risk of bias, inconsistency, indirectness, imprecision, and publication bias) and all three upgrade domains (large effect, dose-response, and plausible residual confounding) must have explicit reviewer judgements. Any `NOT_ASSESSED` domain, unassessed study-level risk-of-bias judgement, or unbound excerpt blocks derivation. The command does not infer missing judgements from confidence intervals, sample sizes, or signalling-question responses.

MIZAN v1 applies a transparent arithmetic policy to those reviewer decisions:
- RCT evidence starts HIGH; the supported intervention-cohort evidence set starts LOW.
- A SERIOUS downgrade contributes one level; VERY_SERIOUS contributes two. Total downgrading is capped at three levels (VERY_LOW).
- Upgrading is restricted to observational evidence, requires an explicit `upgrade_levels` value on every applicable upgrade domain, and is capped at two levels overall. LARGE_EFFECT may contribute one or two levels; DOSE_RESPONSE and PLAUSIBLE_RESIDUAL_CONFOUNDING may contribute one level each.
- No upgrade is applied when any downgrade level is applied. RCT upgrade domains must be NOT_APPLICABLE.

The legacy reviewer-entered `final_certainty` field is optional for this command and is never used as the derived result. The output records the starting level, each domain contribution, raw and applied totals, derivation policy, evidence-binding status, and the provisional derived certainty. A human review group must confirm the final certainty; this command does not make clinical conclusions or recommendations.

This v1 policy is deterministic aggregation of reviewer-assigned domain levels, not an implementation of every context-sensitive GRADE deliberation rule. It currently does not support mixed design sets, diagnostic/prognostic/qualitative evidence frameworks, ROBINS-I-based high starting certainty for selected observational bodies, or GRADE Evidence-to-Decision recommendations. Reviewers remain responsible for clinical comparability, domain judgements, and any justified departures from the default arithmetic policy.

References:
- CDC ACIP GRADE Handbook, Chapter 7, criteria for determining certainty: https://www.cdc.gov/acip-grade-handbook/hcp/chapter-7-grade-criteria-determining-certainty-of-evidence/
- CDC ACIP GRADE Handbook, Chapter 9, domains increasing certainty: https://www.cdc.gov/acip-grade-handbook/hcp/chapter-9-domains-increasing-ones-certainty-in-the-evidence/
- NHMRC, Assessing certainty of evidence: https://www.nhmrc.gov.au/guidelinesforguidelines/develop/assessing-certainty-evidence

### 4. GRADE Evidence-to-Decision (EtD) and human panel governance v1

Run: `mizan clinical-etd-validate DECISION_JSON WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON`.

The EtD validator binds one human decision record to one validated clinical research workspace and its selected GRADE outcome. It recomputes the provisional v1 GRADE certainty from the source-bound outcome profile, requires an explicit human confirmation, and requires a documented rationale plus bound evidence when the panel confirms a different certainty level. It also surfaces the legacy reviewer-entered `final_certainty` value and whether it matches the human-confirmed certainty; the legacy value is not used to calculate the result.

The decision record contains the 12 standard criteria used in intervention Evidence-to-Decision frameworks: priority of the problem, desirable effects, undesirable effects, certainty of effects, values, balance of effects, resources required, certainty of resource use, cost-effectiveness, equity, acceptability, and feasibility. `PROBLEM_PRIORITY` is one of the standard criteria, not an extra MIZAN-only criterion. The `CERTAINTY_OF_EFFECTS` criterion is not free text: it must exactly match the human-confirmed outcome-level GRADE certainty recorded in the separate `certainty_confirmation` block.

Each criterion records a judgement, rationale, evidence basis, and one or more `assessed_by_member_ids`. Every assessor must be a configured panel member who attended deliberation and was not recused from deliberation. This makes the origin of each judgement auditable; the structural EtD validator itself does not authenticate the member's identity. The signed panel-governance layer below authenticates control of an organization-enrolled Ed25519 key for each eligible signatory, while civil identity and role verification remain the institution's external enrollment responsibility. Evidence may be linked to verified excerpts from the selected workspace's registered primary-study packets, or explicitly recorded as unavailable, panel-judgement-only, or not applicable. A directional recommendation is blocked unless at least one desirable/undesirable effects criterion has verified excerpt support.

The panel record captures membership, roles, attendance, conflict-of-interest disclosure and management, votes, a declared quorum, a predeclared approval threshold, dissenting views, recommendation direction, strength, wording, rationale, population, intervention, comparator, setting, and date. CONSENSUS requires a declared UNANIMOUS threshold; VOTE requires SIMPLE_MAJORITY, TWO_THIRDS, or THREE_QUARTERS before tallying. The record captures `approval_threshold_declared_on` and requires it to be no later than both the GRADE certainty confirmation date and the recommendation date; these are date-level audit assertions, not cryptographic proof that a protocol was locked before deliberation. Quorum counts FOR, AGAINST, and ABSTAIN ballots; the approval threshold is applied to directional FOR/AGAINST ballots. MIZAN checks vote/quorum/threshold consistency; a tie, unmet quorum, or unmet approval threshold must result in NO_RECOMMENDATION. Conflicts requiring recusal cannot cast a directional vote. Every opposing voter must have a corresponding dissent record.

The recommendation itself is human-entered. The EtD certainty-of-effects criterion is tied to the output of the GRADE certainty derivation and the panel's documented human confirmation; MIZAN does not infer a certainty rating from other EtD criteria. MIZAN does not infer benefit-harm balance, patient values, cost-effectiveness, equity, acceptability, feasibility, recommendation direction, or strength. The standalone `clinical-etd-validate` command remains a structural validation step and does not authenticate panel identities. The separate signed workflow verifies an organization-signed credential registry and each eligible member's Ed25519 signature; it proves control of an enrolled key, not civil identity. Neither path authorizes treatment, guideline adoption, or experiments. The signed record remains pending external adoption.

Version 1 is intentionally bounded to one outcome/workspace per EtD record and evidence excerpts in the selected workspace's verified primary-clinical-study source set. As a result, it cannot yet directly bind independent economic evaluations, resource-use studies, qualitative syntheses, or separate equity datasets unless those records are first admitted through a supported source workflow. It does not yet provide a multi-outcome EtD bundle, diagnostic-test EtD, independent pre-deliberation criterion ratings from every panel member, anonymous criterion polling, qualified trusted timestamping, or independent third-party proof of civil identity. The panel quorum minimum of two and the supported approval thresholds are MIZAN governance options; guideline groups must define thresholds in their own protocol.

### 4.1 Organization-enrolled panel credentials and signed EtD decisions

The structural EtD validator remains available through `clinical-etd-validate`. To authenticate panel contributions, the separate `clinical-etd-signing-payload`, `clinical-etd-signature-verify`, and `clinical-etd-approve` commands add a two-level Ed25519 workflow:

- An organization authority key signs a bounded panel credential registry. The registry binds each member ID to a unique public-key fingerprint, a credential ID, allowed EtD roles, validity window, active/revoked status, and monotonically increasing registry epoch.
- Every panel member who was present and not recused from deliberation signs their own exact contribution. The signed payload binds the decision, workspace, verified source reports, disease registry, validated EtD report, credential registry epoch/digest, member role, attendance/conflict record, vote, and criteria they assessed. The common challenge-issuance timestamp is generated by MIZAN, is not a trusted timestamp of the member's actual signing operation, and expires after 24 hours.
- The chair, GRADE certainty confirmer, and every criterion assessor must be among the eligible signatories. Missing, duplicate, extra, revoked, expired, role-mismatched, or stale signatures are rejected.
- The member's private key stays outside MIZAN. The organization public trust anchor is read from `MIZAN_TRUSTED_PUBLIC_KEY_PEM`; an empty trust anchor disables verification.
- The signed record contains the exact source inputs and can replay the EtD validator offline. `clinical-etd-approve` appends it to a separate immutable approval chain only while the credential registry is active and the challenge is fresh. Repeated append of the exact same signed record is idempotent; a changed record under an existing decision ID is rejected. Historical records remain verifiable after registry expiry.

A valid signature proves control of the enrolled key. Identity proof, appointment, role authorization, and private-key custody must be completed by the institution before enrollment. A dissenting member's signature attests their recorded opposing vote and does not mean that the member endorses the panel recommendation. The signed record remains pending external guideline adoption and does not authorize treatment or experiments.

Operational enrollment, external signing, revocation, replay, and ledger verification are documented in `docs/CLINICAL_ETD_PANEL_AUTHENTICATION_v1.md`. Synthetic fixture bypasses are debug-only; optimized/release binaries reject `--allow-synthetic-fixtures`. The signed EtD approval chain is separate from the existing proof/dossier ledger and is excluded from the legacy v3 checkpoint digest domain.

Rights and distribution boundary:
- The official RoB 2, ROBINS-I, ROBINS-E, and ROB ME instruments are listed by their maintainers under CC BY-NC-ND 4.0. Any commercial redistribution or adaptation of official instrument text or algorithms requires a rights/licensing review and appropriate permission. This EtD package does not reproduce or implement those official scoring algorithms. See https://www.riskofbias.info/ and the RoB 2 template licence notice: https://www.bristol.ac.uk/population-health-sciences/projects/rob2/ .
 
Method references:
- NHMRC, Evidence to decision and making recommendations: https://www.nhmrc.gov.au/guidelinesforguidelines/develop/evidence-decision
- GRADE Book, Introduction to the Evidence-to-Decision Frameworks: https://book.gradepro.org/guideline/introduction-to-the-evidence-to-decision-frameworks

### 5. Outcome-level evidence synthesis

The workspace validates a one-to-one mapping between each meta-analysis study result and the selected outcome's GRADE evidence-set record. It requires matching result/source IDs, effect estimate, effect measure, and sample size, plus positive finite standard errors. Supported effect measures are risk ratio, odds ratio, hazard ratio (ratio estimates with standard errors on the log scale), mean difference, and standardized mean difference.

For two or more studies, the primary model remains DerSimonian-Laird random-effects inverse-variance pooling. It reports the pooled effect, Cochran's Q, I-squared, tau-squared, and a modified Hartung-Knapp Student-t confidence interval. A single study is returned as `SINGLE_STUDY_NO_POOLING`, never as a meta-analysis. Quantitative results do not alter GRADE certainty and are not clinical recommendations.

### 6. Prediction interval, subgroup analysis, and meta-regression

The 95% prediction interval is aligned to the selected modified Hartung-Knapp confidence-interval method. For at least five studies it uses:

`M ± t_(k-1,0.975) × sqrt(tau_squared + SE_HKSJ(M)^2)`

where `k` is the number of studies, `M` is the random-effects mean, and `SE_HKSJ(M)` is the modified Hartung-Knapp standard error. Ratio-scale bounds are exponentiated for display. One study is not estimable; fewer than five studies receive an explicit withheld status. The method and degrees of freedom are emitted in the report.

Optional pre-specified subgroup analysis is supplied under `meta_analysis.subgroup_analysis`:
- `pre_specified: true`, a non-empty `protocol_reference`, a study-level `variable`, and optional `minimum_studies_per_group` (default 2; accepted range 1–1000).
- Every study supplies the selected subgroup label as `meta_analysis.studies[].subgroups.<variable>`.
- Subgroups with two or more studies are pooled with random-effects inverse-variance weights and modified Hartung-Knapp intervals. A single-study subgroup is retained as `SINGLE_STUDY_NO_POOLING` with its within-study standard error and Wald interval, consistent with the Cochrane Q-interaction algorithm; it is not represented as a random-effects pool.
- Between-subgroup differences are tested directly using a Cochran Q-interaction test across subgroup summaries, weighted by the inverse squared subgroup standard errors (HKSJ for multi-study subgroups; within-study SE for a single-study subgroup), with an I-squared description. The engine never infers interaction by comparing within-group p-values.

Optional random-effects meta-regression is supplied under `meta_analysis.meta_regression`:
- `pre_specified: true`, a non-empty `protocol_reference`, and one to three moderator declarations.
- Continuous moderators use `type: "CONTINUOUS"`; categorical moderators use `type: "CATEGORICAL"` with deterministic reference-level dummy coding.
- Each study supplies its values under `meta_analysis.studies[].moderators.<name>`.
- The model uses a generalized DerSimonian-Laird method-of-moments estimate of residual tau-squared, weighted least squares, modified Knapp-Hartung coefficient inference, and an omnibus moderator F test.
- The default minimum is ten studies per expanded moderator parameter. Underpowered, singular, or non-finite models are withheld or rejected rather than reported as valid estimates.

Both analyses are study-level observational investigations. Confounding, ecological bias, model misspecification, multiple testing, and uneven moderator distributions can produce misleading results. They require scientific rationale and protocol pre-specification. Neither changes GRADE certainty or replaces human assessment.

### 7. Small-study effects and publication-bias assessment

The workspace always retains funnel-plot coordinates (study effect on the analysis scale and standard error). Statistical asymmetry tests are withheld unless there are at least ten studies and the largest-to-smallest within-study variance ratio exceeds four. The latter is an operational precision-spread check; it is not proof that a funnel plot is informative.

Effect-specific regression methods are selected to avoid known mathematical coupling:
- Mean difference: weighted Egger regression of study effect on its standard error.
- Standardized mean difference: weighted Pustejovsky-Rodgers regression; study records must include `group_sizes.treatment_n` and `group_sizes.control_n`, and their sum must match the validated study sample size.
- Odds ratio: Harbord score regression and Peters weighted regression; study records must include integer `binary_data.treatment_events`, `binary_data.treatment_total`, `binary_data.control_events`, and `binary_data.control_total`, with totals matching the validated sample size.
- Risk ratio: Harbord score regression using the same validated 2×2 event counts.
- Hazard ratio: a survival-specific Debray-Riley D-FIV regression is used, regressing log hazard ratio on inverse total event count with inverse-variance weights. Study records must include integer `survival_data.total_events`, greater than zero and no larger than the validated sample size. Generic Egger regression on standard error is not substituted for censored survival data.
- Other unsupported inputs: no effect-specific regression is claimed; the report retains funnel data and the supplementary Begg-Mazumdar statistic when eligible.

The per-study `study_trace` preserves the study-level subgroup assignments, moderator values, group sizes, binary 2×2 counts, and survival total-event counts when supplied. These fields are the data used by the optional analyses and allow a reviewer to reproduce or challenge the corresponding subgroup, meta-regression, and asymmetry calculations. Missing optional inputs are explicitly represented as null; they are not inferred. 

The funnel-plot payload includes the random-effects summary marker, study coordinates (effect on analysis scale and standard error), and 90%, 95%, and 99% theoretical significance contours centered on the null effect (zero on the analysis scale). Ratio measures remain on the log scale for plotting. Contours are not centered on the pooled estimate. The payload is plotting data, not an automatically interpreted visual diagnosis.

Begg-Mazumdar is reported as a supplementary, lower-priority diagnostic, not as the preferred primary test. It correlates standardized study effects (centered on the inverse-variance fixed-effect estimate and scaled by the variance of each study effect minus the variance of that estimate) with the within-study variances using Kendall tau-b. The output records each test's method, statistic, degrees of freedom, p-value, or explicit not-estimable/not-applicable reason. Overall status distinguishes a completed effect-specific test from a partially assessed analysis where required study-level inputs were not supplied. A small-study-effects signal is not proof of publication bias; non-significance does not rule out missing evidence. True heterogeneity, methodological differences, artefacts, and chance are alternative explanations. The tests do not replace registry searches, source-recovery work, or ROB-ME assessment, and they never change GRADE certainty.

### 8. Leave-one-study-out influence diagnostic

Leave-one-study-out analysis refits the DerSimonian-Laird model after omitting each study when at least three studies are available. With fewer than three, it returns an explicit not-computed status. This is an influence diagnostic, not a substitute for protocol-defined sensitivity analyses.

References:
- Cochrane Handbook for Systematic Reviews of Interventions, v6.5.1, Chapter 10 and Technical Supplement to Chapter 10 (updated October 2026): https://www.cochrane.org/authors/handbooks-and-manuals/handbook/current/chapter-10 and https://www.cochrane.org/authors/handbooks-and-manuals/handbook/current/technical-supplement-chapter-10-statistical-algorithms
- Cochrane Handbook v6.5.1, Chapter 13, risk of bias due to missing evidence: https://www.cochrane.org/authors/handbooks-and-manuals/handbook/current/chapter-13
- Stata `meta bias` methods and formulas, Harbord and Peters score/regression tests: https://www.stata.com/manuals/metametabias.pdf

## 9. Disease-registry expansion

The canonical source-backed registry has been expanded from 9 to 15 diseases, 15 to 21 targets, and 13 to 19 registered sources. Six new disease areas were added: breast cancer, colorectal cancer, type 2 diabetes, coronary artery disease, tuberculosis, and rheumatoid arthritis. Each new disease and target is linked to registered HTTPS sources, with subtype and safety boundaries retained. The six new disease records remain `PENDING_HUMAN_SOURCE_REVIEW`; source linkage is not represented as completed expert clinical review.

An optional future registry extension is checked for unique disease/target/source IDs, HTTPS source URLs, valid disease-target-source links, and a mandatory `PENDING_HUMAN_SOURCE_REVIEW` state for new diseases.

The result is a preview only. It does not write to or silently alter the canonical registry. Human review of each source and clinical claim is required before a separate, reviewed registry change is merged.

### 8. Research-to-experiment pipeline

The workspace validates the ordered translational stages from target validation through post-market pharmacovigilance. It prevents a later stage from being marked AUTHORIZED before every earlier stage is authorized, and requires evidence IDs, a decision actor, and rationale for each authorization.

This is a human-governed planning/state record. It does not execute wet-lab, animal, or human experiments, authenticate reviewer identity, or authorize treatment.

## Research-platform architecture reference

The design adopts selected reproducibility concepts from the Galaxy Project: inspectable analysis histories, explicit workflow inputs, reusable workflows, and provenance. Galaxy is a computational research platform, not a general-purpose research operating system or a replacement for MIZAN's local human-governed reasoning core. MIZAN keeps its local-first and human-authority architecture.

References:
- Galaxy documentation: https://docs.galaxyproject.org/en/latest/
- Galaxy 2026 platform paper: https://academic.oup.com/nar/article/54/W1/W105/8704296
- Galaxy reproducibility tutorial: https://training.galaxyproject.org/training-material/topics/introduction/tutorials/galaxy-reproduce/tutorial.html

## Acceptance criteria

The CI test module `clinical_research_workspace::tests` covers:
- hand-calculated two-study DerSimonian-Laird pooling and heterogeneity
- mismatched effect scales and dangling result IDs
- registry extension structural validation and human-review gating
- skipped translational stages and missing authorization evidence
- first eligible stage calculation without execution
- current registry disease/target/source referential integrity
- end-to-end GRADE evidence binding, meta-analysis, human-gated translation, and synthetic-fixture rejection by the production policy

The CI workflow separately tests the GRADE derivation arithmetic, all three upgrade constraints, downgrade caps, incomplete-domain rejection, legacy-field non-use, source-excerpt binding, EtD criteria completeness, human certainty confirmation, panel quorum, vote consistency, conflict-of-interest handling, and dissent recording. A GREEN CI result demonstrates these bounded software behaviors. It does not establish clinical efficacy, complete guideline compliance, or completion of the full medical research domain.

## Systematic review selection and PRISMA 2020 flow accounting

The `systematic-review-prisma-validate` command validates researcher-entered counts for database/register and other-methods pathways. It checks records identified, pre-screening removals, human versus automation title/abstract exclusions, reports sought and not retrieved, full-text exclusion reasons, and the distinction between included reports and distinct included studies. It records protocol registration, reviewer configuration, disagreement resolution, and named automation tools.

This is a flow-accounting validator, not a search engine, deduplication engine, screening classifier, document retriever, eligibility adjudicator, or full PRISMA checklist. It does not authenticate reviewer identity or establish search completeness, evidence quality, or scientific conclusions. It rejects unbalanced counts and duplicate source/report identifiers.

Run: `mizan systematic-review-prisma-validate REVIEW_FLOW_JSON`.

Reference: Page MJ et al., *The PRISMA 2020 statement: an updated guideline for reporting systematic reviews*, BMJ 2021;372:n71. https://www.prisma-statement.org/prisma-2020-flow-diagram


## Per-record screening decisions, adjudication, and source audit trail

The `systematic-review-decisions-validate` command validates a researcher-entered record-level decision ledger. Each screened record links to a source document identifier; each source document carries a source identifier, locator, and declared SHA-256 digest. Every configured reviewer must record one title/abstract decision for each manually screened record. Records advanced to full-text assessment require one full-text decision from each configured full-text reviewer.

When reviewers disagree or any reviewer records `UNCERTAIN`, explicit adjudication is mandatory. The adjudicator must be distinct from the initial reviewers for that stage and must record a final INCLUDE or EXCLUDE decision, rationale, and timestamp. The validator rejects unnecessary adjudications, duplicate decisions, unregistered reviewers, missing votes, dangling source references, and mismatched record/decision provenance.

Optional ledger fields support `identification_path` (`DATABASES_REGISTERS` by default or `OTHER_METHODS`), `automation_exclusions[]` for records excluded by a declared screening tool, `not_retrieved_reports[]` for records whose full text could not be obtained, and `pre_screening_removals[]` for duplicate, automation-ineligible, or other records removed before reviewer screening. Automation exclusions are explicitly separate from human votes; not-retrieved records do not receive fabricated full-text decisions. Pre-screening removals retain record and source-document provenance.

The validator derives per-record dispositions and aggregate counts from recorded decisions. It does not make inclusion decisions, fetch documents, authenticate reviewer identities, or independently recompute supplied SHA-256 values. A locator and digest are traceability metadata, not proof of publisher authenticity or extraction fidelity. Human reviewers retain responsibility for eligibility criteria and final selection.

Input schema: `MIZAN-SYSTEMATIC-REVIEW-DECISION-LEDGER-v1`, version 1.

Run: `mizan systematic-review-decisions-validate DECISIONS_JSON`.

CI includes regression tests for reviewer decisions and adjudication, missing or unnecessary conflict resolution, duplicate/unregistered reviewer decisions, broken source provenance, invalid digests, unresolved uncertain votes, not-retrieved reports, automation exclusions, other-methods records, and pre-screening removals.


## PRISMA-to-screening decision reconciliation

The `systematic-review-reconciliation-validate` command cross-checks the database/register and other-methods PRISMA 2020 pathways against the per-record decision ledger. It reconciles pre-screening removals by type, human and automation screening exclusions, reports sought and not retrieved, full-text assessments and exclusion reasons, and exact included report-to-study mappings. The crosswalk must contain one row for every screened record and every pre-screening removal.

Input schema: `MIZAN-PRISMA-SCREENING-RECONCILIATION-v1`, version 1. The input embeds the existing PRISMA flow and decision ledger plus `record_report_links`. A pre-screening removal carries `record_id` and matching `removal_type`; a title/abstract-excluded or automation-excluded record carries only `record_id`; a not-retrieved report requires `report_id`; a full-text-excluded record requires `report_id` and `exclusion_reason`; an included record requires `report_id` and `study_id`. Automation tool names must match a tool declared in the PRISMA screening process.

Other-methods records are retained as a separate identification path and reconciled against the corresponding PRISMA counts and report/study mappings. The ledger uses the same recorded reviewer stages for those records as an internal traceability mechanism; it does not imply that PRISMA 2020 depicts a separate title/abstract screening count for the other-methods pathway.

This remains a structural reconciliation of researcher-supplied records and metadata. It does not search, retrieve, authenticate source documents or reviewer identities, decide eligibility, or certify PRISMA compliance. Human review remains authoritative.

Run: `mizan systematic-review-reconciliation-validate RECONCILIATION_JSON`.

CI includes regression tests for balanced reconciliation, aggregate and pathway count mismatches, report/study mapping, exclusion-reason mismatches, not-retrieved reports, automation exclusions, other-methods records, pre-screening removals, and missing or duplicate record links.

## Dual-reviewer study data extraction and source provenance

The `clinical-study-data-extraction-validate` command validates a researcher-defined extraction template and independent item-level extractions for every study represented by an INCLUDED report in a validated PRISMA-to-screening reconciliation report. Multiple reports may map to one study; every included report must be mapped exactly once to its study and a verified primary-source packet.

Each configured reviewer must independently extract every template field for every included study. Supported field types are TEXT, INTEGER, NUMBER, BOOLEAN, and CATEGORICAL. Numeric fields declare whether units are REQUIRED, OPTIONAL, or NOT_APPLICABLE. Every extracted value must cite at least one verified source excerpt from a report linked to that study. Reviewer values and units are compared field-by-field. A disagreement requires an explicit resolution from an adjudicator who is not one of the extraction reviewers, with rationale, timestamp, and source excerpt evidence. Unnecessary adjudications, missing reviewer fields, invalid value types, unverified excerpts, and report/study mapping mismatches are rejected.

The validator does not read or interpret article contents, infer extracted values, authenticate reviewer identities, or decide which value is scientifically correct. A verified excerpt is a byte-anchored text reference supplied by the source-packet verification workflow; source authenticity and extraction fidelity remain pending human review. The module does not calculate risk of bias, GRADE certainty, pooled effects, or clinical recommendations. Its output is a structured extraction record for subsequent human review and downstream appraisal.

Input schema: `MIZAN-CLINICAL-STUDY-DATA-EXTRACTION-v1`, version 1. The input includes `review_id`, `template_id`, `disease_id`, `target_id`, `reviewers[]`, `fields[]`, `study_reports[]` (each with `report_id`, `study_id`, `source_id`, and `packet_id`), `extractions[]`, and `adjudications[]`. The command also requires the validated screening reconciliation report and verified source-packet reports. Every source packet must match the extraction's disease and target.

Run: `mizan clinical-study-data-extraction-validate EXTRACTION_JSON SCREENING_RECONCILIATION_REPORT_JSON VERIFIED_SOURCE_REPORTS_JSON`.

CI covers dual-reviewer agreement, multiple reports per study, mandatory adjudication for conflicting values, rejection of unnecessary or non-independent adjudication, included-report mapping, reviewer completeness, value/unit validation, excerpt provenance, and rejection of synthetic source packets by the production policy.

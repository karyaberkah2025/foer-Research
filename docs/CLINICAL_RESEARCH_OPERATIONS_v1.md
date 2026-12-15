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

The decision record contains the eleven standard intervention EtD criteria from the NHMRC/GRADE table: desirable effects, undesirable effects, certainty of effects, values, balance of effects, cost-effectiveness, resources, certainty of resource use, equity, acceptability, and feasibility. MIZAN adds a twelfth, decision-context field, `PROBLEM_PRIORITY`, so the research group must also record why the problem warrants attention. The `CERTAINTY_OF_EFFECTS` criterion is not free text: it must exactly match the human-confirmed outcome-level GRADE certainty recorded in the separate `certainty_confirmation` block.

Each criterion records a judgement, rationale, evidence basis, and one or more `assessed_by_member_ids`. Every assessor must be a configured panel member who attended deliberation and was not recused from deliberation. This makes the origin of each judgement auditable; it does not authenticate the member's identity. Evidence may be linked to verified excerpts from the selected workspace's registered primary-study packets, or explicitly recorded as unavailable, panel-judgement-only, or not applicable. A directional recommendation is blocked unless at least one desirable/undesirable effects criterion has verified excerpt support.

The panel record captures membership, roles, attendance, conflict-of-interest disclosure and management, votes, a declared quorum, a predeclared approval threshold, dissenting views, recommendation direction, strength, wording, rationale, population, intervention, comparator, setting, and date. CONSENSUS requires a declared UNANIMOUS threshold; VOTE requires SIMPLE_MAJORITY, TWO_THIRDS, or THREE_QUARTERS before tallying. The record captures `approval_threshold_declared_on` and requires it to be no later than both the GRADE certainty confirmation date and the recommendation date; these are date-level audit assertions, not cryptographic proof that a protocol was locked before deliberation. Quorum counts FOR, AGAINST, and ABSTAIN ballots; the approval threshold is applied to directional FOR/AGAINST ballots. MIZAN checks vote/quorum/threshold consistency; a tie, unmet quorum, or unmet approval threshold must result in NO_RECOMMENDATION. Conflicts requiring recusal cannot cast a directional vote. Every opposing voter must have a corresponding dissent record.

The recommendation itself is human-entered. The EtD certainty-of-effects criterion is tied to the output of the GRADE certainty derivation and the panel's documented human confirmation; MIZAN does not infer a certainty rating from other EtD criteria.  MIZAN does not infer benefit-harm balance, patient values, cost-effectiveness, equity, acceptability, feasibility, recommendation direction, or strength. It does not authenticate panel identities or authorize treatment, guideline adoption, or experiments. The output is a validated research decision record pending external adoption.

Version 1 is intentionally bounded to one outcome/workspace per EtD record and evidence excerpts in the selected workspace's verified primary-clinical-study source set. As a result, it cannot yet directly bind independent economic evaluations, resource-use studies, qualitative syntheses, or separate equity datasets unless those records are first admitted through a supported source workflow. It does not yet provide a multi-outcome EtD bundle, diagnostic-test EtD, independent pre-deliberation criterion ratings from every panel member, anonymous criterion polling, independently authenticated panel credentials, or cryptographic approval signatures. The panel quorum minimum of two and the supported approval thresholds are MIZAN governance options; guideline groups must define thresholds in their own protocol.

Rights and distribution boundary:
- The official RoB 2, ROBINS-I, ROBINS-E, and ROB ME instruments are listed by their maintainers under CC BY-NC-ND 4.0. Any commercial redistribution or adaptation of official instrument text or algorithms requires a rights/licensing review and appropriate permission. This EtD package does not reproduce or implement those official scoring algorithms. See https://www.riskofbias.info/ and the RoB 2 template licence notice: https://www.bristol.ac.uk/population-health-sciences/projects/rob2/ .
 
Method references:
- NHMRC, Evidence to decision and making recommendations: https://www.nhmrc.gov.au/guidelinesforguidelines/develop/evidence-decision
- GRADE Book, Introduction to the Evidence-to-Decision Frameworks: https://book.gradepro.org/guideline/introduction-to-the-evidence-to-decision-frameworks

### 5. Outcome-level evidence synthesis

The workspace computes a DerSimonian-Laird random-effects inverse-variance meta-analysis for:
- risk ratios, odds ratios, and hazard ratios (input estimates on the ratio scale; standard errors on the log scale)
- mean differences
- standardized mean differences

It checks that every pooled result maps one-to-one to a GRADE evidence-set result, has the same source ID, effect estimate, sample size, and declared effect measure, and has a positive finite standard error.

With two or more study results, it reports the pooled estimate, 95% normal-approximation confidence interval, Cochran's Q, I-squared, and tau-squared. A single study is explicitly returned as `SINGLE_STUDY_NO_POOLING`; it is never mislabeled as a meta-analysis. It does not change GRADE certainty. It reports a normal-approximation prediction interval only when at least five studies are available, explicitly labels the normal multiplier limitation, and computes a leave-one-study-out refit diagnostic when at least three studies are available. These are descriptive diagnostics, not substitutes for protocol-defined sensitivity analyses. It still does not implement Hartung-Knapp adjustment, subgroup analysis, small-study effects, or publication-bias testing. Clinical comparability still requires reviewer judgement.

### 6. Meta-analysis uncertainty and influence diagnostics

The outcome synthesis reports the existing DerSimonian-Laird pooled estimate and heterogeneity statistics, plus two bounded diagnostics:
- A normal-approximation 95% prediction interval is reported only for five or more studies. It is clearly labeled as a normal approximation, not a small-sample t-based interval; fewer than five studies produces an explicit not-reported status, and one study is marked not estimable.
- Leave-one-study-out analysis refits the DerSimonian-Laird model after omitting each study, when at least three studies are available. With fewer than three, it returns an explicit not-computed status, including a single-study record.

These diagnostics do not establish clinical comparability, explain why a study is influential, change GRADE certainty, or replace pre-specified sensitivity analyses. The engine still does not implement Hartung-Knapp adjustment, subgroup analysis, small-study effects, or publication-bias testing.

## 7. Disease-registry expansion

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

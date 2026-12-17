# Drug Discovery Assay Triage v1

## Purpose

This package adds an executable, offline assay-based candidate-triage path to MIZAN. It accepts a source-linked set of measured compound/target IC50 values, normalizes concentrations, ranks exact mutant-target measurements, calculates paired wild-type selectivity bounds, emits an auditable report, builds a four-methodology research dossier, and appends that dossier to the existing research ledger.

It is a deterministic evidence-processing capability, not a molecular-generation model, docking engine, QSAR predictor, or clinical decision system.

## Reproducible primary-study case

The checked-in example transcribes Table 2 (printed page 10) from:

Hend Kothayer et al., “Triple targeting of mutant EGFR L858R/T790M, COX-2, and 15-LOX: design and synthesis of novel quinazolinone tethered phenyl urea derivatives for anti-inflammatory and anticancer evaluation,” *Journal of Enzyme Inhibition and Medicinal Chemistry* (2023), DOI: [10.1080/14756366.2023.2199166](https://doi.org/10.1080/14756366.2023.2199166). The open-access article is distributed under CC BY 4.0.

Source locations:
- [Full-text article on PubMed Central](https://pmc.ncbi.nlm.nih.gov/articles/PMC10114980/)
- [Table 2 source PDF](https://pmc.ncbi.nlm.nih.gov/articles/PMC10114980/pdf/IENZ_38_2199166.pdf)

The study reports in-vitro inhibition values for 16 newly synthesized analogues and two reference inhibitors against EGFR L858R/T790M and wild-type EGFR. MIZAN does not claim to have synthesized or experimentally tested these compounds. The repository dataset is a human-review-required transcription of the published table; it must be checked against the article before its result is accepted as research knowledge.

## Computation

Command:

`cargo run --locked -- drug-discovery-prioritize examples/research/egfr-l858r-t790m-assay-triage.json`

The analysis:
1. requires every compound to have one IC50 measurement for the mutant target and one for wild-type EGFR;
2. validates each row's candidate ID, target context, endpoint, source ID, source locator, unit, relation, and numeric domain;
3. converts M, mM, uM/µM/μM, and nM values into µM before comparison;
4. ranks exact mutant IC50 measurements in ascending order, separately reporting the rank among synthesized analogues;
5. retains right- and left-censored values as bounds and excludes them from exact point-estimate ranks;
6. computes pIC50 as `-log10(IC50 in molar)`;
7. ranks and computes pIC50 from reported central mutant IC50 values only; uncertainty is not propagated into potency ranks;
8. computes the nominal selectivity ratio as `IC50(wild-type) / IC50(mutant)`, preserving a lower or upper bound when the wild-type value is censored.

No weighted score, prediction, cross-study pooling, or hidden imputation is performed. Reported plus/minus values are retained without assuming that the uncertainty notation is SEM or SD where Table 2 does not state that interpretation.

## Reproduced result

For the checked-in Table 2 transcription:
- Compound 6a is the top-ranked synthesized analogue by exact mutant IC50: 0.46 µM.
- Its wild-type IC50 is reported as >100 µM, producing a nominal selectivity-ratio lower bound >217.39 from the reported central IC50 values. Uncertainty is not propagated, so this is not a statistical confidence bound.
- Osimertinib remains more potent in the mutant assay: 7.83 nM (0.00783 µM), about 58.75-fold lower IC50 than compound 6a.
- Afatinib is also more potent than 6a by mutant IC50 (33.40 nM), while the reported wild-type/mutant selectivity index is about 0.11.

The useful research conclusion is therefore bounded: 6a is the strongest measured mutant-EGFR analogue among the new compounds in this particular table and has a high nominal wild-type selectivity-ratio bound based on the reported central values; uncertainty is not propagated. It is not more potent than the osimertinib reference, and it is not established as a safe, effective, approved, or patient-benefiting medicine.

## Ledger and human authority

The CLI builds a ResearchDossier that records:
- the source and exact table locator;
- 6a's mutant potency and wild-type selectivity;
- the counter-evidence that osimertinib is more potent in this assay;
- the absence of clinical efficacy/safety evidence;
- the IN_VITRO stage and `NOT_FOR_HUMAN_USE` boundary;
- TARTEEB, ISTIDLAL, TAHAQQIQ, and UMRAN methodology trace.

The dossier is appended through the existing research ledger and remains `PENDING_HUMAN_REVIEW`. This operation does not accept the finding, authorize a new experiment, recommend treatment, or change any production trust key.

## CI acceptance

The MIZAN workflow runs the focused Rust tests and the CLI against the published-study example. It checks:
- 6a is ranked first among synthesized analogues;
- osimertinib is still ranked ahead of 6a overall by mutant IC50;
- unit normalization, exact central-value potency ranks, and nominal selectivity bounds are correct;
- potency ranking and selectivity ratios explicitly state that uncertainty is not propagated and no statistical confidence bound is established;
- censored observations do not receive false point-estimate ranks;
- the dossier remains human-pending and IN_VITRO / NOT_FOR_HUMAN_USE;
- the research ledger contains the dossier and its chain verifies.

A GREEN CI run proves these software and arithmetic contracts against the checked-in transcription. It does not measure predictive accuracy, independently validate the transcription, replicate the experiments, or establish clinical efficacy or safety.

## Explicit limitations and next evidence obligations

- The example is one published assay table, not a broad drug-discovery benchmark.
- The transcription requires an independent source-to-table review. The v1 dossier template is intentionally pinned to this study and to compound 6a as its selected synthesized analogue; it rejects a different study identity or a different top analogue rather than mislabelling a new dataset.
- Chemical structures are represented by literature compound codes and article-reported descriptions; the example does not provide standardized machine-readable SMILES or InChIKeys.
- The assay is EGFR L858R/T790M. It must not be relabelled as EGFRvIII or assumed to apply to MIZAN's adult glioblastoma registry target.
- A follow-on package must add structurally standardized compounds, multi-assay data, assay-quality and selectivity controls, ADME/tox evidence, independent datasets, and prospective experimental validation before any general predictive-accuracy claim is possible.

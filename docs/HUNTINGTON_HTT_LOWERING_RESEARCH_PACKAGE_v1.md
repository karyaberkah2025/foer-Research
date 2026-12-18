# MIZAN Huntington Disease — HTT-Lowering / Allele-Selective Research Package v1

## Scope and claim boundary

This package organises source-bounded research intelligence, mechanistic hypotheses, and an experimental pathway for Huntington disease (HD) under the MIZAN four-methodology frame (TARTEEB, ISTIDLAL, TAHAQQIQ, UMRAN). It does not generate, claim, or authorise any medicine, dose, clinical recommendation, wet-lab result, animal result, or regulatory submission.

Status of every output of this package:
- Epistemic status: CONJECTURE / TARGET_CONCEPT
- Human authority: PENDING_HUMAN_REVIEW
- Use boundary: NOT_FOR_HUMAN_USE
- Experimental status: NO_WET_LAB_OR_ANIMAL_EXPERIMENTS_RECORDED

Disease context is already registered under `huntington-disease` in `engine/corpus/disease_research_targets.json`.

## Disease and unmet-need framing (source-bounded)

Huntington disease is an autosomal-dominant CAG-repeat expansion disorder of the HTT gene. No approved therapy currently stops or reverses disease progression; care remains largely symptomatic and supportive. Disease-modifying research concentrates on lowering mutant huntingtin (mHTT), preferably in an allele-selective manner that preserves wild-type huntingtin, together with delivery to relevant CNS regions and validated progression biomarkers.

Key public developments as of late 2026 (literature and trial-registry summaries only):
- AMT-130 (ifezuntirgene inilparvovec, uniQure) — one-time AAV5 gene-therapy approach delivering an artificial microRNA designed to lower huntingtin; 36-month data reported substantial slowing of progression on composite clinical scores in a small high-dose cohort; BLA accepted for Priority Review with target action date May 2027.
- Allele-selective ASO programmes (including RG6496 / POINT-HD) have faced discontinuations related to animal safety or other development decisions.
- Oral small-molecule HTT-lowering candidates (e.g., votoplam / PTC518) have advanced into Phase 3 efficacy trials.
- Additional ASO, siRNA, splicing-modulator and peptide approaches remain preclinical or early clinical.

None of the above is presented by MIZAN as proven disease-modifying therapy or as a completed discovery by this system.

## Primary research hypotheses structured by MIZAN

1. **HTT-lowering hypothesis (non-allele-selective)**  
   Reducing total huntingtin (or exon-1 fragments) in striatal neurons below a pathogenic threshold slows or arrests clinical progression. Delivery modality (intrathecal ASO/siRNA, intraparenchymal AAV, or systemic with CNS penetration) is a critical experimental variable.

2. **Allele-selective HTT-lowering hypothesis**  
   Preferential reduction of the mutant allele (via SNP targeting or repeat-length dependence) while largely preserving wild-type huntingtin improves the therapeutic index relative to non-selective lowering.

3. **Delivery and distribution hypothesis**  
   Achieving adequate, durable, and regionally appropriate exposure in caudate/putamen (and potentially cortex) is rate-limiting for clinical benefit; failure of distribution can produce biomarker success without functional benefit.

4. **Biomarker-to-clinical translation hypothesis**  
   CSF mHTT reduction and neurofilament light (NfL) changes are necessary but not sufficient; composite clinical endpoints (cUHDRS, TFC) and long-term functional capacity remain the decisive measures.

These hypotheses are research organising devices. They are not validated claims.

## TARTEEB / ISTIDLAL / TAHAQQIQ / UMRAN trace

- **TARTEEB**: Normalise the problem into (a) genetic target (HTT CAG expansion), (b) molecular species (full-length mHTT vs exon-1 fragment), (c) cellular compartment, (d) delivery route, (e) allele selectivity, (f) clinical endpoint hierarchy.
- **ISTIDLAL**: Generate alternative explanatory models (toxic gain-of-function dominant vs loss-of-function contribution of wild-type HTT; cell-autonomous vs non-cell-autonomous toxicity).
- **TAHAQQIQ**: Require explicit falsification tests — off-target lowering of wild-type HTT, inadequate striatal coverage, rebound or compensatory mechanisms, and dissociation between CSF biomarker and clinical progression.
- **UMRAN**: Contextualise against natural-history cohorts (e.g., Enroll-HD), patient heterogeneity (CAG length, age of onset, SNP eligibility for allele-selective agents), and regulatory precedent for accelerated pathways based on biomarker + clinical composite data.

## Experimental pathway (human-governed, non-executing)

Ordered translational stages that any concrete programme must traverse (already encoded in the clinical-research workspace schema):

1. TARGET_VALIDATION — confirm pathogenic contribution of the specific molecular species in relevant human cellular / organoid models.
2. ASSAY_QUALIFICATION — quantitative mHTT and total HTT assays with defined dynamic range and allele discrimination where claimed.
3. SCREENING_AND_HIT_CONFIRMATION — for oligonucleotide or small-molecule campaigns; for gene therapy, vector design and expression confirmation.
4. IN_VITRO_EFFICACY_AND_SELECTIVITY — dose–response, allele selectivity, off-target transcriptome assessment.
5. ADME_PK_PD — CNS exposure, durability, and relationship of exposure to biomarker change.
6. ANIMAL_PRECLINICAL — appropriate HD models with both biomarker and behavioural read-outs; safety toxicology including dorsal-root-ganglion and systemic findings for repeated-dose oligonucleotides.
7. GLP_TOXICOLOGY_AND_SAFETY_PHARMACOLOGY.
8. FORMULATION_AND_CMC.
9. INDEPENDENT_REPLICATION.
10. CLINICAL_TRIAL_AUTHORIZATION.
11. HUMAN_CLINICAL_TRIALS (Phase 1 safety → biomarker → efficacy).
12. REGULATORY_REVIEW.
13. POST_MARKET_PHARMACOVIGILANCE.

MIZAN records authorisation state for each stage but does not execute any laboratory or clinical activity.

## Computational / molecular-generation boundary

Unlike the EGFR kinase 4-anilinoquinazoline campaign already implemented for glioblastoma, the dominant contemporary approaches for HD are oligonucleotide and gene-therapy modalities. A classical small-molecule docking campaign against a crystallographic HTT structure is therefore not the primary path in this package. Any future small-molecule or peptide library generated by MIZAN for HD must be accompanied by:
- explicit chemical grammar and uniqueness checks,
- declared global-novelty status (NOT_DATABASE_VERIFIED until external verification),
- adversarial notes on the distance between the computational model and the true biological target (aggregated protein, RNA structure, splicing complex, etc.),
- the same human-authority and NOT_FOR_HUMAN_USE gates used for the GBM package.

## Failure modes that this package explicitly records

- Biomarker success without clinical benefit.
- Loss of wild-type HTT function producing new toxicity.
- Inadequate or non-uniform striatal distribution.
- Allele-selective agents limited to a minority of patients carrying the required SNP.
- Over-interpretation of small, open-label, or natural-history-controlled datasets.

## Sources (illustrative, not exhaustive)

- NINDS Huntington disease information pages and related reviews.
- Published clinical-trial updates (e.g., Huntington’s disease clinical trials update series, 2026).
- Public trial registry entries (AMT-130, votoplam/INVEST-HD, allele-selective ASO programmes).
- Peer-reviewed 36-month AMT-130 reports and regulatory announcements (FDA Priority Review, PDUFA May 2027).

All source claims remain subject to independent human source review before any knowledge-ledger acceptance.

## Acceptance criteria for this package

A future CI or human-review step may verify that:
- the package never elevates any candidate to FORMALLY_PROVEN, HUMAN_ACCEPTED, or clinical-use status without explicit human authority signature,
- every hypothesis carries the CONJECTURE / TARGET_CONCEPT label,
- the experimental pathway remains non-executing,
- the disease registry entry for huntington-disease continues to list the package as research organisation only.

This document is research scaffolding. It is not a discovery of a medicine.

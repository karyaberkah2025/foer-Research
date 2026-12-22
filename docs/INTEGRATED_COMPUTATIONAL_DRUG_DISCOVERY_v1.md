# MIZAN Integrated Computational Drug Discovery v1

## Scope

This package moves MIZAN beyond literature-table triage. It deterministically generates a bounded virtual molecular library, computes structure/property descriptors, prepares protein and ligand structures, docks candidate molecules with AutoDock Vina, and records a source-aware research dossier in the MIZAN knowledge ledger.

The first target is recurrent adult glioblastoma, with EGFRvIII-positive disease treated as a molecular research subgroup. This is not a claim that glioblastoma has no treatment: standard and salvage options exist, but recurrent disease remains high unmet need, outcomes are poor, and no universally accepted second-line standard exists. Disease context is already registered under adult-glioblastoma.

## Seven package standards

1. Disease/target intelligence: NCI, SNO/EANO and ASCO-SNO sources support the unmet-need framing. EGFRvIII heterogeneity and antigen loss remain explicit confounders.
2. Molecular generation: RDKit generates 392 distinct canonical 4-anilinoquinazoline virtual analogues from a bounded fragment grammar. Canonical SMILES and InChIKeys are retained. Global novelty remains NOT_DATABASE_VERIFIED.
3. Computational screening: ETKDGv3 conformers, MMFF/UFF minimisation, Meeko receptor/ligand preparation and AutoDock Vina scoring are run against EGFR PDB 1M17 and exploratory HER2 PDB 3PP0. For EGFR, both crystallographic alternate locations at Cys751 and Asp831 are preserved and all four A/A, A/B, B/A and B/B receptor combinations are docked; candidate rankings use the median across these explicit models and retain the score range.
4. Potency/selectivity/ADMET: MW, cLogP, TPSA, HBD/HBA, rotatable bonds, QED and PAINS are descriptor/heuristic filters only. Vina is not Ki/Kd/IC50. HER2 score is a non-calibrated counter-screen, not a selectivity ratio. BBB, CYP, hERG, solubility, permeability and other full ADMET endpoints remain UNKNOWN.
5. Adversarial research: The Rust gate records that 1M17 is wild-type EGFR, not EGFRvIII; docking is approximate; cross-target docking is not selectivity proof; and biological activity remains unknown. Native-ligand redocking/RMSD, multi-conformer validation and wet-lab assays are required falsification work.
6. Experimental pathway: Proposed steps include LC-MS/NMR identity confirmation, biochemical EGFR/HER2 concentration-response, EGFRvIII-positive/negative isogenic cells, target engagement, CNS permeability/efflux, then appropriately supervised PK/toxicology. No experiment is claimed to have run.
7. Research execution boundary: The dossier must identify the candidate stage as TARGET_CONCEPT and human use as NOT_FOR_HUMAN_USE; it must not claim physical experiment, treatment, or clinical execution.

## Structural boundary

RCSB identifies 1M17 as human EGFR with no mutations reported, crystallized at 2.60 Å. The PDB contains two alternate positions (A/B, 0.50 occupancy each) at chain A residues 751 and 831. MIZAN preserves the four combinations rather than silently selecting one, and records each model identifier, occupancy and receptor-file digest. It is not an EGFRvIII structure. This screen therefore assesses only a shared intracellular kinase-domain hypothesis using a wild-type surrogate; it cannot establish EGFRvIII-specific binding or dependency. PDB 3PP0 is a HER2 kinase structure at 2.25 Å and is used only as an exploratory cross-docking target. Raw scores across different receptors are not a calibrated selectivity metric.

## Reproduction from engine/

Python 3.11 and pinned dependencies (including Meeko runtime dependencies SciPy, Gemmi and tqdm) are required for full docking. CI checks imports and enumerator immediately after installation, before the longer MIZAN test sequence.

    python3 -m pip install -r scripts/requirements-molecular-discovery.txt
    python3 scripts/mizan-molecular-discovery.py --self-test
    python3 scripts/mizan-molecular-discovery.py --max-candidates 8 --output .mizan/gbm-egfr-computational-discovery.json
    cargo run --locked -- drug-discovery-integrate .mizan/gbm-egfr-computational-discovery.json

The full run requires network access to RCSB PDB downloads. The self-test checks the 392-structure enumeration, canonical uniqueness, InChIKey uniqueness, filters and a synthetic four-way alternate-location ensemble. The workflow separately checks the real 1M17 alternate-location model set before accepting docking scores.

## Failure policy and claim boundary

Missing/malformed PDB files, missing co-crystal ligands, Meeko preparation failures, invalid molecular structures, non-finite Vina scores, or incomplete reports stop the run. Rust rejects relabelled EGFR structures, novelty overclaims, ADMET pass claims, wet-lab claims, clinical claims, and unsupported claims of physical experiment, treatment, or clinical execution.

A green CI run demonstrates execution of the software pipeline on that runner. It does not prove global chemical novelty, pose accuracy, binding, potency, ADMET, BBB penetration, animal efficacy, clinical benefit or safety.

## Sources

- NCI Adult CNS Tumors Treatment (PDQ): https://www.cancer.gov/types/brain/hp/adult-brain-treatment-pdq
- SNO/EANO consensus review (2025): https://academic.oup.com/neuro-oncology/article/27/11/2751/8237727
- ASCO-SNO guideline: https://ascopubs.org/doi/10.1200/JCO.21.02036
- RCSB PDB 1M17: https://www.rcsb.org/structure/1M17
- RCSB PDB 3PP0: https://www.rcsb.org/structure/3PP0
- AutoDock Vina Python guide: https://autodock-vina.readthedocs.io/en/latest/docking_python.html
- Meeko receptor preparation: https://meeko.readthedocs.io/en/develop/cli_rec_prep.html

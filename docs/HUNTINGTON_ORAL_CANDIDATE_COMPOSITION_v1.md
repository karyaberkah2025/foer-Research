# MIZAN Huntington Oral Small-Molecule Candidate Composition v1

## Purpose

This package generates **candidate chemical composition profiles** and **heuristic research parameters** for an oral small-molecule angle on Huntington disease (HTT-lowering research concept).

It does **not** claim:
- any molecule lowers huntingtin,
- any measured potency or binding,
- any animal or human dose,
- any clinical efficacy or safety.

Every dose-related field is explicitly labelled `HEURISTIC_NOT_CLINICAL_DOSE`. The entire output remains `NOT_FOR_HUMAN_USE` and `PENDING_HUMAN_REVIEW`.

## How to run

From `engine/`:

```bash
python3 scripts/mizan-huntington-oral-candidate.py --self-test
python3 scripts/mizan-huntington-oral-candidate.py --max-candidates 12 --output examples/research/huntington-oral-candidates.json
```

Requires RDKit (see `scripts/requirements-molecular-discovery.txt`).

## What the researcher gets

For each candidate:
- Canonical SMILES + InChIKey
- Descriptors (MW, cLogP, TPSA, HBD/HBA, rotatable bonds, QED)
- Structural alert flags
- Heuristic research parameters clearly marked `HEURISTIC_NOT_CLINICAL_DOSE`
  - crude CNS-oriented BBB flag
  - in-vitro starting concentration range heuristic only

## Accuracy statement (read this)

| Item | Status |
|------|--------|
| Chemical structure validity | Deterministic (RDKit) |
| Descriptor calculation | Deterministic |
| HTT-lowering activity | **UNKNOWN / NOT CLAIMED** |
| Binding / IC50 | **UNKNOWN / NOT CLAIMED** |
| BBB / permeability | Heuristic flag only, **not measured** |
| Human dose | **NOT PROVIDED** (label: HEURISTIC_NOT_CLINICAL_DOSE) |
| Clinical efficacy / safety | **NOT CLAIMED** |

The researcher can immediately see what is solid (structure + descriptors) and what is only a research starting hypothesis that still needs experiment.

## Relation to other packages

- Builds on `docs/HUNTINGTON_HTT_LOWERING_RESEARCH_PACKAGE_v1.md`
- Complements the rare-disease dossier generator
- Does not replace ASO / gene-therapy paths that remain dominant in the field

## Acceptance

A green self-test only proves the generator runs and labels are present. It does **not** prove any biological or clinical claim.

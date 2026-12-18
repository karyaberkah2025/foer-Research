# MIZAN Medical Package Accuracy Profile v1

## Purpose

Every medical research output produced by MIZAN (dossier, candidate composition, assay triage, computational screen) must carry a standard `accuracy_profile` block so a researcher can immediately see what is deterministic, what is heuristic, and what remains unknown or not claimed.

## Required block

```json
"accuracy_profile": {
  "structure_or_identity": "DETERMINISTIC | SOURCE_TRANSCRIBED | UNKNOWN",
  "descriptors_or_calculations": "DETERMINISTIC | HEURISTIC | UNKNOWN",
  "biological_activity": "UNKNOWN | MEASURED_IN_SOURCE | NOT_CLAIMED",
  "human_dose": "NOT_PROVIDED | HEURISTIC_NOT_CLINICAL_DOSE | SOURCE_LABEL_ONLY",
  "clinical_efficacy_safety": "NOT_CLAIMED",
  "human_authority": "PENDING_HUMAN_REVIEW",
  "use_boundary": "NOT_FOR_HUMAN_USE",
  "researcher_note": "Short plain-language sentence stating what the researcher may and may not conclude."
}
```

## Rules

1. `clinical_efficacy_safety` is always `NOT_CLAIMED` until a signed human decision + external evidence elevates it.
2. `human_dose` may never be a bare number. It must carry one of the allowed labels.
3. Any output missing this block is incomplete and should be rejected by downstream ledger binding.
4. The profile does not replace epistemic_status; it makes accuracy legible to humans.

## Mapping for current packages

| Package | structure_or_identity | descriptors | biological_activity | human_dose |
|---------|----------------------|-------------|---------------------|------------|
| GBM computational discovery | DETERMINISTIC | DETERMINISTIC | NOT_CLAIMED | NOT_PROVIDED |
| Assay triage (EGFR table) | SOURCE_TRANSCRIBED | DETERMINISTIC (unit norm) | MEASURED_IN_SOURCE | NOT_PROVIDED |
| Rare-disease dossier | DETERMINISTIC (schema) | n/a | NOT_CLAIMED | NOT_PROVIDED |
| Huntington oral candidates | DETERMINISTIC | DETERMINISTIC | NOT_CLAIMED | HEURISTIC_NOT_CLINICAL_DOSE |

This document is the normative reference for accuracy_profile across the medical domain.

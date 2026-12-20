# MIZAN Clinical Publication Integrity Check v1

## Purpose

The publication-integrity check cross-references a registered primary clinical study against two bibliographic metadata services:
- Crossref Works API, using the registry DOI;
- NCBI PubMed EFetch, using the registry PMID.

It records identity matches, service response hashes, and correction/retraction-related metadata. The check is fail-closed: a network error, malformed response, or DOI/PMID mismatch produces `PUBLICATION_STATUS_UNVERIFIED`, never a clean result.

## CLI

Run from `engine/`:

```bash
python3 scripts/mizan-clinical-publication-integrity.py \
  --registry corpus/disease_research_targets.json \
  --source-id med-pancreas-polo-primary \
  --output .mizan/publication-integrity/med-pancreas-polo-primary.json
```

The source must be uniquely registered as `PRIMARY_CLINICAL_STUDY` and contain a DOI and PMID. The output file is created without overwriting an existing file.

## Status interpretation

- `PUBLICATION_STATUS_UNVERIFIED`: one or more registry services failed, returned malformed metadata, or did not match the registered identity.
- `CORRECTION_OR_RETRACTION_RELATION_REQUIRES_HUMAN_REVIEW`: at least one Crossref or PubMed relationship was reported. This is a review trigger, not an automatic exclusion.
- `NO_RELATION_FOUND_IN_CHECKED_REGISTRIES_NOT_PROOF_OF_NO_RETRACTION`: both services returned matching records and no correction/retraction relationship was found in the queried metadata.

## Limits

This is a metadata cross-check, not proof of publisher authenticity, completeness, or absence of retraction. Bibliographic registries can lag or omit relationships; humans must inspect the primary publisher record and the actual notice. It does not assess risk of bias, extraction fidelity, study findings, efficacy, safety, or clinical recommendations. A clean metadata result must never be interpreted as proof that a paper is valid or trustworthy.

The script is designed for network access at acquisition time. The resulting JSON report can be retained and audited offline; this v1 does not provide a signed registry response or trusted timestamp.

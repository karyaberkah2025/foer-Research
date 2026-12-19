# MIZAN Clinical Source Acquisition v1

## Purpose

This tool adds an explicit network-ingestion boundary for primary clinical sources. It retrieves a registered PMCID through the Europe PMC Open Access full-text XML endpoint, checks the returned bibliographic identifiers against the local MIZAN registry, extracts section-labelled JATS paragraph text, and retains the original bytes with SHA-256 digests.

This is source intake, not clinical appraisal. Later source verification and research analysis continue to operate on local artifacts.

## CLI

Run from the `engine/` directory:

```bash
python3 scripts/mizan-clinical-source-acquire.py \
  --registry corpus/disease_research_targets.json \
  --source-id med-pancreas-polo-primary \
  --disease-id metastatic-pancreatic-ductal-adenocarcinoma \
  --target-id pdac-brca1-brca2-palb2 \
  --output-dir .mizan/sources/med-pancreas-polo-primary
```

The source, disease, and target must exist in the local registry. The source must be a `PRIMARY_CLINICAL_STUDY` linked to both the selected disease and target. The PMCID comes from the registry; an arbitrary URL cannot be passed to the downloader.

The output directory contains:
- `source.xml`: exact JATS/XML bytes returned by Europe PMC.
- `extracted.txt`: extracted body paragraphs with section labels.
- `source-packet.json`: packet compatible with `clinical-source-verify`.
- `acquisition-manifest.json`: metadata cross-checks, license metadata, hashes, and epistemic limits.

Optional `--excerpts-json` takes researcher-prepared claim links. Every entry must provide `excerpt_id`, `claim_id`, `location`, and `exact_text`; the excerpt must occur exactly once in the extracted text. MIZAN does not invent excerpts or claim links. Without this option, the packet has an empty excerpt list and is not ready for claim-level verification.

To run the existing offline verifier after adding human-reviewed excerpts:

```bash
cargo run --locked -- clinical-source-verify \
  .mizan/sources/med-pancreas-polo-primary/source-packet.json \
  .mizan/sources/med-pancreas-polo-primary/source.xml \
  .mizan/sources/med-pancreas-polo-primary/extracted.txt
```

## Fail-closed rules

Acquisition fails when the source is missing from the registry, has the wrong source type, does not link to the selected disease and target, lacks a canonical PMCID, Europe PMC does not mark it Open Access, returned DOI/PMID/PMCID metadata disagrees, the JATS identifiers disagree, or no explicit JATS license element is present. Response sizes are bounded and an existing non-empty output directory is not overwritten unless `--overwrite` is supplied.

## Epistemic and legal boundaries

A successful acquisition records a matching registry-to-Europe-PMC metadata path, an Open Access flag, a JATS license element, retained original bytes, extracted text, hashes, and any human-supplied exact excerpts.

It does **not** authenticate the publisher, cryptographically authenticate the download chain, prove extraction fidelity, verify page/section locators, interpret results, assess risk of bias, grade certainty, or produce efficacy, safety, dose, or treatment conclusions. The manifest keeps source authentication and extraction fidelity explicitly `NOT_INDEPENDENTLY_VERIFIED`.

A hash proves byte identity relative to the retained artifact, not publisher authenticity or scientific truth. Keep licensed article files in the local workspace; do not commit them into Git without reviewing the exact license and redistribution rights.

v1 supports only PMCID-backed JATS full text returned by Europe PMC. It does not scrape publishers, bypass access controls, download subscription PDFs, or silently substitute mirrors.

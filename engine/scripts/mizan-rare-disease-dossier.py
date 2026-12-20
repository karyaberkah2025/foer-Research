#!/usr/bin/env python3
"""MIZAN rare-disease research dossier generator (Huntington / ALS / Dravet).

Deterministic, offline, research-use-only.
Produces a methodology-traced ResearchDossier that remains
PENDING_OPTIONAL_HUMAN_DISPOSITION / NOT_FOR_HUMAN_USE / NO_WET_LAB.
Does not claim discovery of any medicine.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path

SCHEMA = "MIZAN-RARE-DISEASE-RESEARCH-DOSSIER-v1"

DISEASES = {
    "huntington": {
        "disease_id": "huntington-disease",
        "disease_name": "Huntington disease",
        "primary_target": "HTT (mHTT lowering / allele-selective)",
        "modality_focus": ["ASO", "siRNA", "AAV gene therapy", "oral HTT-lowering small molecule"],
        "unmet_need": "No approved therapy currently stops or reverses progression; care remains largely symptomatic.",
        "key_hypotheses": [
            {
                "id": "HTT-LOWERING-NONSELECTIVE",
                "statement": "Reducing total or mutant huntingtin below a pathogenic threshold in striatal neurons slows clinical progression.",
                "status": "CONJECTURE",
            },
            {
                "id": "HTT-LOWERING-ALLELE-SELECTIVE",
                "statement": "Preferential reduction of the mutant allele while preserving wild-type HTT improves therapeutic index.",
                "status": "CONJECTURE",
            },
            {
                "id": "DELIVERY-DISTRIBUTION",
                "statement": "Adequate, durable striatal (caudate/putamen) exposure is rate-limiting for functional benefit.",
                "status": "CONJECTURE",
            },
        ],
        "failure_modes": [
            "Biomarker (CSF mHTT / NfL) success without clinical benefit",
            "Excessive wild-type HTT lowering producing new toxicity",
            "Inadequate or non-uniform striatal distribution",
            "Allele-selective agents limited to SNP-eligible minority",
        ],
        "public_pipeline_notes": [
            "AMT-130 (uniQure AAV) 36-month data reported substantial slowing; BLA Priority Review, PDUFA May 2027",
            "Several allele-selective ASO programmes discontinued or on hold for safety/partner reasons",
            "Oral HTT-lowering (votoplam) in Phase 3",
        ],
        "package_doc": "docs/HUNTINGTON_HTT_LOWERING_RESEARCH_PACKAGE_v1.md",
    },
    "als": {
        "disease_id": "amyotrophic-lateral-sclerosis",
        "disease_name": "Amyotrophic lateral sclerosis (genetic subgroups)",
        "primary_target": "SOD1 / FUS / C9orf72 (subgroup-specific)",
        "modality_focus": ["ASO", "siRNA", "small molecule (exploratory for C9orf72)"],
        "unmet_need": "No cure; existing therapies modest or subgroup-specific; most ALS remains without actionable genotype-directed option.",
        "key_hypotheses": [
            {
                "id": "SOD1-LOWERING",
                "statement": "Reduction of toxic SOD1 species slows progression in SOD1-ALS; earlier intervention may improve outcomes.",
                "status": "CONJECTURE",
            },
            {
                "id": "FUS-LOWERING",
                "statement": "Reduction of FUS protein (including mutant forms) produces clinically meaningful slowing on composite function-and-survival endpoints in FUS-ALS.",
                "status": "CONJECTURE",
            },
            {
                "id": "C9ORF72-MECHANISM-FAMILY",
                "statement": "Multiple non-exclusive mechanisms (DPR toxicity, RNA foci, haploinsufficiency) may contribute; each therapeutic strategy must specify the molecular species targeted.",
                "status": "CONJECTURE",
            },
        ],
        "failure_modes": [
            "NfL reduction without functional or survival benefit",
            "Over-generalisation from rare genetic subgroup to all ALS",
            "Inadequate spinal-cord exposure after intrathecal delivery",
            "Off-target or excessive wild-type protein lowering",
        ],
        "public_pipeline_notes": [
            "Tofersen approved for SOD1-ALS (US/EU)",
            "Ulefnersen (FUS-ALS) positive Phase 3 + Breakthrough Therapy Designation (Dec 2026)",
            "C9orf72 still lacks an approved disease-modifying therapy",
        ],
        "package_doc": "docs/ALS_GENETIC_SUBGROUP_RESEARCH_PACKAGE_v1.md",
    },
    "dravet": {
        "disease_id": "dravet-syndrome",
        "disease_name": "Dravet syndrome (SCN1A)",
        "primary_target": "SCN1A / NaV1.1 (haploinsufficiency correction)",
        "modality_focus": ["ASO up-regulation", "AAV gene-regulation", "symptomatic antiseizure"],
        "unmet_need": "Seizure medicines exist but many patients retain substantial seizure and developmental burden; no approved disease-modifying therapy as of package date.",
        "key_hypotheses": [
            {
                "id": "SCN1A-UPREGULATION",
                "statement": "Increasing functional NaV1.1 expression in inhibitory interneurons reduces seizure frequency and may improve developmental trajectories.",
                "status": "CONJECTURE",
            },
            {
                "id": "CELL-SELECTIVE-DELIVERY",
                "statement": "Restricting effect to inhibitory interneurons improves therapeutic index versus broad neuronal expression.",
                "status": "CONJECTURE",
            },
            {
                "id": "EARLY-INTERVENTION",
                "statement": "Treatment initiated in infancy/early childhood produces larger functional gains than later intervention.",
                "status": "CONJECTURE",
            },
        ],
        "failure_modes": [
            "Seizure reduction without developmental benefit",
            "Loss of efficacy or rebound after initial response",
            "Off-target effects on other sodium-channel isoforms",
            "Age-dependent ceilings on cognitive recovery",
        ],
        "public_pipeline_notes": [
            "Zorevunersen (Stoke/Biogen) Phase 3 EMPEROR ongoing; potential 2027 regulatory path",
            "ETX101 (Encoded) Phase 1/2 shows deepening seizure reduction and developmental signals",
            "No disease-modifying therapy fully approved for Dravet as of package date",
        ],
        "package_doc": "docs/DRAVET_SCN1A_RESEARCH_PACKAGE_v1.md",
    },
}


def methodology_trace(disease_key: str) -> dict:
    d = DISEASES[disease_key]
    return {
        "TARTEEB": {
            "description": "Problem normalisation into genetic target, molecular species, cellular compartment, delivery route, allele/selectivity claims, and endpoint hierarchy.",
            "actions": [
                f"Partition {d['disease_name']} by molecular target ({d['primary_target']})",
                "Separate biomarker endpoints from clinical/functional endpoints",
                "Record delivery modality constraints explicitly",
            ],
        },
        "ISTIDLAL": {
            "description": "Abductive generation of alternative explanatory models and competing hypotheses.",
            "hypotheses": d["key_hypotheses"],
        },
        "TAHAQQIQ": {
            "description": "Adversarial / falsification tests required before any claim elevation.",
            "required_falsifiers": d["failure_modes"],
        },
        "UMRAN": {
            "description": "Contextualisation against natural history, patient heterogeneity, and regulatory precedent.",
            "notes": d["public_pipeline_notes"],
        },
    }


def build_dossier(disease_key: str) -> dict:
    if disease_key not in DISEASES:
        raise SystemExit(f"unknown disease key: {disease_key}. Choose from {list(DISEASES)}")
    d = DISEASES[disease_key]
    generated_at = datetime.now(timezone.utc).isoformat()
    body = {
        "schema_id": SCHEMA,
        "schema_version": 1,
        "generated_at_utc": generated_at,
        "disease": {
            "disease_id": d["disease_id"],
            "disease_name": d["disease_name"],
            "primary_target": d["primary_target"],
            "modality_focus": d["modality_focus"],
            "unmet_need": d["unmet_need"],
        },
        "epistemic_status": {
            "status": "CONJECTURE",
            "stage": "TARGET_CONCEPT",
            "human_authority": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
            "use_boundary": "NOT_FOR_HUMAN_USE",
            "experimental_status": "NO_WET_LAB_OR_ANIMAL_EXPERIMENTS_RECORDED",
            "claim_boundary": "This dossier organises research hypotheses and experimental pathway planning. It does not claim discovery, efficacy, safety, dose, or regulatory approval of any medicine.",
        },
        "methodology_trace": methodology_trace(disease_key),
        "key_hypotheses": d["key_hypotheses"],
        "failure_modes": d["failure_modes"],
        "public_pipeline_notes": d["public_pipeline_notes"],
        "package_reference": d["package_doc"],
        "translational_stages_required": [
            "TARGET_VALIDATION",
            "ASSAY_QUALIFICATION",
            "SCREENING_AND_HIT_CONFIRMATION",
            "IN_VITRO_EFFICACY_AND_SELECTIVITY",
            "ADME_PK_PD",
            "ANIMAL_PRECLINICAL",
            "GLP_TOXICOLOGY_AND_SAFETY_PHARMACOLOGY",
            "FORMULATION_AND_CMC",
            "INDEPENDENT_REPLICATION",
            "CLINICAL_TRIAL_AUTHORIZATION",
            "HUMAN_CLINICAL_TRIALS",
            "REGULATORY_REVIEW",
            "POST_MARKET_PHARMACOVIGILANCE",
        ],
        "mizan_execution_status": "DOSSIER_GENERATED_ONLY_NO_EXPERIMENT_RUN",
    }
    # Stable content digest excluding the timestamp so repeated runs are comparable.
    digest_source = {k: v for k, v in body.items() if k != "generated_at_utc"}
    body["dossier_sha256"] = hashlib.sha256(
        json.dumps(digest_source, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    return body


def main() -> None:
    parser = argparse.ArgumentParser(description="MIZAN rare-disease research dossier generator")
    parser.add_argument(
        "disease",
        choices=sorted(DISEASES.keys()) + ["all"],
        help="Disease key or 'all'",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=Path("examples/research"),
        help="Directory to write dossier JSON files",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run deterministic self-checks and exit",
    )
    args = parser.parse_args()

    if args.self_test:
        for key in DISEASES:
            dossier = build_dossier(key)
            assert dossier["schema_id"] == SCHEMA
            assert dossier["epistemic_status"]["use_boundary"] == "NOT_FOR_HUMAN_USE"
            assert dossier["epistemic_status"]["human_authority"] == "PENDING_OPTIONAL_HUMAN_DISPOSITION"
            assert "TARTEEB" in dossier["methodology_trace"]
            assert "ISTIDLAL" in dossier["methodology_trace"]
            assert "TAHAQQIQ" in dossier["methodology_trace"]
            assert "UMRAN" in dossier["methodology_trace"]
            assert len(dossier["key_hypotheses"]) >= 1
            assert dossier["dossier_sha256"]
        print("self-test PASSED for all three disease dossiers")
        return

    args.output_dir.mkdir(parents=True, exist_ok=True)
    keys = list(DISEASES) if args.disease == "all" else [args.disease]
    for key in keys:
        dossier = build_dossier(key)
        out = args.output_dir / f"{key}-research-dossier.json"
        out.write_text(json.dumps(dossier, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"wrote {out}  sha256={dossier['dossier_sha256'][:16]}...")


if __name__ == "__main__":
    main()

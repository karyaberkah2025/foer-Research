#!/usr/bin/env python3
"""MIZAN Huntington oral small-molecule candidate composition generator.

Deterministic, offline, research-use-only.
Produces candidate molecular profiles + heuristic research parameters.
All dose-related numbers are explicitly labelled HEURISTIC_NOT_CLINICAL_DOSE.
Nothing is authorised for human use.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path

try:
    from rdkit import Chem, rdBase
    from rdkit.Chem import Crippen, Descriptors, Lipinski, QED, rdMolDescriptors
    RDKIT_OK = True
except ImportError:
    RDKIT_OK = False

SCHEMA = "MIZAN-HUNTINGTON-ORAL-CANDIDATE-COMPOSITION-v1"

# Bounded illustrative grammar inspired by oral CNS-penetrant small-molecule space.
# This is NOT a claim that these structures lower HTT or are active.
# It is a deterministic composition generator for research organisation only.
CORE = [
    "c1ccc(cc1)C(=O)N",
    "c1ccc(cc1)S(=O)(=O)N",
    "c1cncc(c1)C(=O)N",
]
LINKER = ["CC", "C", "CCO", "CCN"]
TAIL = ["c1ccccc1", "c1ccncc1", "C1CC1", "C(C)C", "c1ccc(F)cc1"]


def enumerate_candidates(max_n: int = 24) -> list[dict]:
    if not RDKIT_OK:
        raise RuntimeError("RDKit is required. Install via requirements-molecular-discovery.txt")
    unique = {}
    for core in CORE:
        for link in LINKER:
            for tail in TAIL:
                raw = f"{core}{link}{tail}"
                mol = Chem.MolFromSmiles(raw)
                if mol is None:
                    continue
                smiles = Chem.MolToSmiles(mol, canonical=True)
                if smiles in unique:
                    continue
                mw = float(Descriptors.MolWt(mol))
                logp = float(Crippen.MolLogP(mol))
                tpsa = float(rdMolDescriptors.CalcTPSA(mol))
                hbd = int(Lipinski.NumHDonors(mol))
                hba = int(Lipinski.NumHAcceptors(mol))
                rotb = int(Lipinski.NumRotatableBonds(mol))
                qed = float(QED.qed(mol))
                alerts = []
                if mw > 450:
                    alerts.append("MW_ABOVE_450")
                if logp < 0 or logp > 4.5:
                    alerts.append("CLOGP_OUTSIDE_CNS_HEURISTIC")
                if tpsa > 90:
                    alerts.append("TPSA_ABOVE_90")
                if hbd > 3:
                    alerts.append("HBD_ABOVE_3")
                if rotb > 8:
                    alerts.append("ROTATABLE_BONDS_ABOVE_8")
                key = hashlib.sha256(smiles.encode()).hexdigest()[:12]
                unique[smiles] = {
                    "candidate_id": f"MZ-HTT-{key}",
                    "canonical_smiles": smiles,
                    "inchi_key": Chem.MolToInchiKey(mol),
                    "descriptors": {
                        "molecular_weight": round(mw, 2),
                        "cLogP": round(logp, 2),
                        "TPSA_A2": round(tpsa, 2),
                        "HBD": hbd,
                        "HBA": hba,
                        "rotatable_bonds": rotb,
                        "QED": round(qed, 4),
                    },
                    "structural_alerts": alerts,
                    "rule_filter_pass": len(alerts) == 0,
                }
                if len(unique) >= max_n:
                    break
            if len(unique) >= max_n:
                break
        if len(unique) >= max_n:
            break
    return list(unique.values())


def heuristic_research_parameters(desc: dict) -> dict:
    """Return research-only heuristic parameters. Never clinical doses."""
    mw = desc["molecular_weight"]
    logp = desc["cLogP"]
    tpsa = desc["TPSA_A2"]

    # Extremely crude CNS heuristic flags (literature rules of thumb only).
    bbb_flag = "FAVORABLE_HEURISTIC" if (tpsa < 90 and 0 <= logp <= 4) else "UNFAVORABLE_OR_BORDERLINE_HEURISTIC"

    # Research starting-point suggestion for in-vitro / early PK modelling only.
    # Explicitly NOT a human dose.
    if mw < 350 and logp < 3.5:
        research_start = "1-10 uM (in-vitro starting range heuristic)"
    else:
        research_start = "3-30 uM (in-vitro starting range heuristic)"

    return {
        "label": "HEURISTIC_NOT_CLINICAL_DOSE",
        "bbb_penetration_heuristic": bbb_flag,
        "in_vitro_starting_concentration_heuristic": research_start,
        "oral_cns_space_comment": "Descriptors only; no measured permeability, no animal PK, no human dose.",
        "accuracy_note": "These numbers are rule-of-thumb filters used for research triage. They have no validated predictive accuracy for HTT lowering, clinical efficacy, or human dosing. Researcher must treat them as starting hypotheses only.",
    }


def build_report(max_candidates: int = 12) -> dict:
    library = enumerate_candidates(max_n=max_candidates * 3)
    passed = [c for c in library if c["rule_filter_pass"]]
    passed.sort(key=lambda x: (-x["descriptors"]["QED"], x["candidate_id"]))
    selected = passed[:max_candidates]

    rows = []
    for c in selected:
        rows.append({
            "candidate_id": c["candidate_id"],
            "canonical_smiles": c["canonical_smiles"],
            "inchi_key": c["inchi_key"],
            "descriptors": c["descriptors"],
            "structural_alerts": c["structural_alerts"],
            "heuristic_research_parameters": heuristic_research_parameters(c["descriptors"]),
        })

    report = {
        "schema_id": SCHEMA,
        "schema_version": 1,
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "disease": {
            "disease_id": "huntington-disease",
            "disease_name": "Huntington disease",
            "angle": "Oral small-molecule HTT-lowering research concept (inspired by public oral programmes such as votoplam/PTC518 class discussion)",
        },
        "epistemic_status": {
            "status": "CONJECTURE",
            "stage": "TARGET_CONCEPT",
            "use_boundary": "NOT_FOR_HUMAN_USE",
            "dose_label": "HEURISTIC_NOT_CLINICAL_DOSE",
            "experimental_status": "NO_WET_LAB_OR_ANIMAL_EXPERIMENTS_RECORDED",
            "claim_boundary": "Candidates are composition profiles only. No HTT-lowering activity, no efficacy, no safety, and no human dose is claimed or implied.",
        },
        "generation": {
            "method": "RDKit fragment enumeration + canonicalization + descriptor filters",
            "enumerated_unique": len(library),
            "passed_filters": len(passed),
            "reported_candidates": len(rows),
            "global_novelty_status": "NOT_DATABASE_VERIFIED",
            "rdkit_version": rdBase.rdkitVersion if RDKIT_OK else None,
        },
        "candidates": rows,
        "accuracy_and_limitations": {
            "what_this_is": "Deterministic generation of chemical composition profiles + crude CNS-oriented descriptor heuristics for research triage.",
            "what_this_is_not": [
                "Not a prediction of HTT lowering",
                "Not a measured binding affinity or IC50",
                "Not a validated BBB model",
                "Not a human or animal dose",
                "Not a clinical recommendation",
            ],
            "next_research_steps": "Use only as starting composition hypotheses. Further conclusions require source-backed synthesis, assay results, and PK/ADMET evidence. This output does not infer biological activity, efficacy, safety, or a human dose.",
        },
        "package_reference": "docs/HUNTINGTON_HTT_LOWERING_RESEARCH_PACKAGE_v1.md",
    }

    digest_source = {k: v for k, v in report.items() if k != "generated_at_utc"}
    report["report_sha256"] = hashlib.sha256(
        json.dumps(digest_source, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="MIZAN Huntington oral candidate composition generator")
    parser.add_argument("--max-candidates", type=int, default=12)
    parser.add_argument("--output", type=Path, default=Path("examples/research/huntington-oral-candidates.json"))
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        if not RDKIT_OK:
            raise SystemExit("RDKit missing — self-test cannot run")
        report = build_report(max_candidates=6)
        assert report["schema_id"] == SCHEMA
        assert report["epistemic_status"]["dose_label"] == "HEURISTIC_NOT_CLINICAL_DOSE"
        assert report["epistemic_status"]["use_boundary"] == "NOT_FOR_HUMAN_USE"
        assert "human_authority" not in report["epistemic_status"]
        assert len(report["candidates"]) > 0
        for c in report["candidates"]:
            assert "HEURISTIC_NOT_CLINICAL_DOSE" in c["heuristic_research_parameters"]["label"]
        print("self-test PASSED")
        return

    report = build_report(max_candidates=args.max_candidates)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {args.output}")
    print(f"candidates: {len(report['candidates'])}")
    print(f"report_sha256: {report['report_sha256'][:16]}...")
    print("All dose-related fields are labelled HEURISTIC_NOT_CLINICAL_DOSE / NOT_FOR_HUMAN_USE")


if __name__ == "__main__":
    main()

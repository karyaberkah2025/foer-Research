#!/usr/bin/env python3
"""Bridge rare-disease / Huntington outputs into MIZAN ResearchDossierInput shape.

Produces a JSON that can be fed to the existing Rust research path
(research dossier build + ledger append) while attaching the standard
accuracy_profile. Does not claim any medicine or human dose.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path

ACCURACY_PROFILE_TEMPLATE = {
    "structure_or_identity": "DETERMINISTIC",
    "descriptors_or_calculations": "DETERMINISTIC",
    "biological_activity": "NOT_CLAIMED",
    "human_dose": "NOT_PROVIDED",
    "clinical_efficacy_safety": "NOT_CLAIMED",
    "human_authority": "PENDING_HUMAN_REVIEW",
    "use_boundary": "NOT_FOR_HUMAN_USE",
    "researcher_note": "This is research organisation only. No biological activity, efficacy, safety, or human dose is claimed.",
}


def load_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def from_rare_disease_dossier(data: dict) -> dict:
    disease = data.get("disease", {})
    hyps = data.get("key_hypotheses", [])
    hypotheses = [
        {
            "hypothesis_id": h.get("id", f"H{i}"),
            "statement": h.get("statement", ""),
            "premises": [],
        }
        for i, h in enumerate(hyps, 1)
    ]
    if not hypotheses:
        hypotheses = [{
            "hypothesis_id": "PLACEHOLDER",
            "statement": "No explicit hypothesis supplied in source dossier",
            "premises": [],
        }]

    accuracy = dict(ACCURACY_PROFILE_TEMPLATE)
    accuracy["descriptors_or_calculations"] = "n/a"
    accuracy["researcher_note"] = (
        "Rare-disease research dossier. Hypotheses and failure modes are organised for human review. "
        "No medicine, dose, or clinical claim is made."
    )

    return {
        "question": f"Research organisation for {disease.get('disease_name', 'unknown disease')} under MIZAN methodology",
        "domain": ["medicine", "rare-disease", disease.get("disease_id", "unknown")],
        "variables": [],
        "assumptions": [
            "All outputs remain PENDING_HUMAN_REVIEW",
            "No wet-lab or animal experiment has been executed by MIZAN",
        ],
        "sources": [],
        "hypotheses": hypotheses,
        "evidence": [],
        "context": {
            "population": "",
            "time_period": "",
            "geography": "",
            "causal_mechanism": disease.get("primary_target", ""),
            "confounders": data.get("failure_modes", []),
            "generalization_boundary": "Research organisation only; not a treatment recommendation",
        },
        "drug_development": None,
        "accuracy_profile": accuracy,
        "source_package": data.get("package_reference") or data.get("schema_id"),
        "bridge_generated_at_utc": datetime.now(timezone.utc).isoformat(),
    }


def from_huntington_oral(data: dict) -> dict:
    candidates = data.get("candidates", [])
    hyps = [{
        "hypothesis_id": "HTT-ORAL-COMPOSITION-TRIAGE",
        "statement": "Enumerated oral small-molecule compositions with CNS-oriented descriptors may serve as starting research hypotheses for HTT-lowering triage; activity is unknown.",
        "premises": ["Descriptors are deterministic", "No HTT assay has been run"],
    }]

    accuracy = dict(ACCURACY_PROFILE_TEMPLATE)
    accuracy["human_dose"] = "HEURISTIC_NOT_CLINICAL_DOSE"
    accuracy["researcher_note"] = (
        "Candidate compositions and heuristic research parameters only. "
        "HEURISTIC_NOT_CLINICAL_DOSE. NOT_FOR_HUMAN_USE. No HTT-lowering activity claimed."
    )

    variables = []
    for c in candidates[:5]:
        desc = c.get("descriptors", {})
        variables.append({
            "name": c.get("candidate_id", "unknown"),
            "definition": f"SMILES={c.get('canonical_smiles', '')}; MW={desc.get('molecular_weight')}; cLogP={desc.get('cLogP')}",
            "unit": None,
        })

    return {
        "question": "Oral small-molecule composition triage for Huntington disease research concept",
        "domain": ["medicine", "huntington-disease", "oral-small-molecule"],
        "variables": variables,
        "assumptions": [
            "All dose-related fields are HEURISTIC_NOT_CLINICAL_DOSE",
            "No biological activity has been measured by MIZAN",
        ],
        "sources": [],
        "hypotheses": hyps,
        "evidence": [],
        "context": {
            "population": "",
            "time_period": "",
            "geography": "",
            "causal_mechanism": "HTT-lowering research concept (oral angle)",
            "confounders": [
                "No measured HTT lowering",
                "No animal PK",
                "No human dose",
            ],
            "generalization_boundary": "Composition profiles only; not a medicine",
        },
        "drug_development": None,
        "accuracy_profile": accuracy,
        "source_package": data.get("schema_id"),
        "bridge_generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "candidate_count": len(candidates),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Bridge medical package JSON into ResearchDossierInput shape")
    parser.add_argument("input_json", type=Path)
    parser.add_argument("--kind", choices=["rare-disease", "huntington-oral", "auto"], default="auto")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        # Minimal structural self-check without external files
        sample = {
            "disease": {"disease_id": "huntington-disease", "disease_name": "Huntington disease", "primary_target": "HTT"},
            "key_hypotheses": [{"id": "H1", "statement": "test hypothesis"}],
            "failure_modes": ["f1"],
            "package_reference": "docs/test.md",
        }
        out = from_rare_disease_dossier(sample)
        assert "accuracy_profile" in out
        assert out["accuracy_profile"]["clinical_efficacy_safety"] == "NOT_CLAIMED"
        assert out["accuracy_profile"]["use_boundary"] == "NOT_FOR_HUMAN_USE"
        print("self-test PASSED")
        return

    data = load_json(args.input_json)
    kind = args.kind
    if kind == "auto":
        schema = data.get("schema_id", "")
        if "RARE-DISEASE" in schema or "key_hypotheses" in data:
            kind = "rare-disease"
        elif "HUNTINGTON-ORAL" in schema or "candidates" in data:
            kind = "huntington-oral"
        else:
            raise SystemExit(f"cannot auto-detect kind for schema={schema}")

    if kind == "rare-disease":
        result = from_rare_disease_dossier(data)
    else:
        result = from_huntington_oral(data)

    # Stable digest for ledger binding later
    digest_body = {k: v for k, v in result.items() if k != "bridge_generated_at_utc"}
    result["bridge_sha256"] = hashlib.sha256(
        json.dumps(digest_body, sort_keys=True, separators=(",", ":")).encode()
    ).hexdigest()

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {args.output}")
    print(f"accuracy_profile.use_boundary = {result['accuracy_profile']['use_boundary']}")
    print(f"accuracy_profile.human_dose = {result['accuracy_profile']['human_dose']}")
    print(f"bridge_sha256 = {result['bridge_sha256'][:16]}...")


if __name__ == "__main__":
    main()

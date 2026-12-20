#!/usr/bin/env python3
"""Bridge medical research packages into MIZAN ResearchDossierInput.

The bridge preserves an explicit accuracy profile and byte-level provenance.
It never manufactures hypotheses, source records, or evidence.
"""
from __future__ import annotations
import argparse, hashlib, json
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

ACCURACY_PROFILE_TEMPLATE = {
    "structure_or_identity": "DETERMINISTIC",
    "descriptors_or_calculations": "DETERMINISTIC",
    "biological_activity": "NOT_CLAIMED",
    "human_dose": "NOT_PROVIDED",
    "clinical_efficacy_safety": "NOT_CLAIMED",
    "human_authority": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
    "use_boundary": "NOT_FOR_HUMAN_USE",
    "researcher_note": "Research organisation only. No biological activity, efficacy, safety, or human dose is claimed.",
}

def _require_object(data: Any) -> dict:
    if not isinstance(data, dict):
        raise ValueError("source package root must be a JSON object")
    return data

def _is_sha256(value: str) -> bool:
    return len(value) == 64 and all(ch in "0123456789abcdefABCDEF" for ch in value)

def _hypotheses(data: dict) -> list[dict]:
    raw = data.get("key_hypotheses")
    if not isinstance(raw, list) or not raw:
        raise ValueError("source package must contain at least one explicit hypothesis; bridge will not fabricate a placeholder")
    result = []
    for index, item in enumerate(raw, 1):
        if not isinstance(item, dict):
            raise ValueError(f"hypothesis #{index} must be an object")
        hypothesis_id = str(item.get("id", "")).strip()
        statement = str(item.get("statement", "")).strip()
        if not hypothesis_id or not statement:
            raise ValueError(f"hypothesis #{index} requires a non-empty id and statement")
        result.append({"hypothesis_id": hypothesis_id, "statement": statement, "premises": []})
    return result

def from_rare_disease_dossier(data: dict, source_report_sha256: str | None = None) -> dict:
    data = _require_object(data)
    disease = data.get("disease", {})
    if not isinstance(disease, dict):
        raise ValueError("disease must be an object")
    hypotheses = _hypotheses(data)
    disease_name = str(disease.get("disease_name", "unknown disease")).strip()
    disease_id = str(disease.get("disease_id", "unknown")).strip()
    if not disease_name or not disease_id:
        raise ValueError("disease name and identifier must be non-empty")
    failure_modes = data.get("failure_modes", [])
    if not isinstance(failure_modes, list) or not all(isinstance(x, str) for x in failure_modes):
        raise ValueError("failure_modes must be a list of strings")
    accuracy = dict(ACCURACY_PROFILE_TEMPLATE)
    accuracy["descriptors_or_calculations"] = "NOT_APPLICABLE"
    accuracy["researcher_note"] = (
        "Rare-disease research dossier. Hypotheses and failure modes are organised for human review. "
        "No medicine, dose, biological activity, or clinical claim is made."
    )
    result = {
        "question": f"Research organisation for {disease_name} under MIZAN methodology",
        "domain": ["medicine", "rare-disease", disease_id],
        "variables": [],
        "assumptions": ["All outputs remain PENDING_OPTIONAL_HUMAN_DISPOSITION", "No wet-lab or animal experiment has been executed by MIZAN"],
        "sources": [],
        "hypotheses": hypotheses,
        "evidence": [],
        "context": {
            "population": "", "time_period": "", "geography": "",
            "causal_mechanism": str(disease.get("primary_target", "")),
            "confounders": failure_modes,
            "generalization_boundary": "Research organisation only; not a treatment recommendation",
        },
        "drug_development": None,
        "accuracy_profile": accuracy,
        "source_package": str(data.get("package_reference") or data.get("schema_id") or "").strip(),
        "source_report_sha256": source_report_sha256,
        "bridge_generated_at_utc": datetime.now(timezone.utc).isoformat(),
    }
    if not result["source_package"]:
        raise ValueError("source package must provide package_reference or schema_id")
    if source_report_sha256 is not None and not _is_sha256(source_report_sha256):
        raise ValueError("source report digest must be a 64-character SHA-256 hex string")
    return result

def from_huntington_oral(data: dict, source_report_sha256: str | None = None) -> dict:
    data = _require_object(data)
    candidates = data.get("candidates", [])
    if not isinstance(candidates, list) or not candidates:
        raise ValueError("Huntington oral package must contain at least one candidate")
    variables = []
    for index, candidate in enumerate(candidates[:5], 1):
        if not isinstance(candidate, dict):
            raise ValueError(f"candidate #{index} must be an object")
        candidate_id = str(candidate.get("candidate_id", "")).strip()
        smiles = str(candidate.get("canonical_smiles", "")).strip()
        if not candidate_id or not smiles:
            raise ValueError(f"candidate #{index} requires candidate_id and canonical_smiles")
        desc = candidate.get("descriptors", {})
        if not isinstance(desc, dict):
            raise ValueError(f"candidate #{index} descriptors must be an object")
        variables.append({
            "name": candidate_id,
            "definition": f"SMILES={smiles}; MW={desc.get('molecular_weight')}; cLogP={desc.get('cLogP')}",
            "unit": None,
        })
    accuracy = dict(ACCURACY_PROFILE_TEMPLATE)
    accuracy["human_dose"] = "HEURISTIC_NOT_CLINICAL_DOSE"
    accuracy["researcher_note"] = (
        "Candidate compositions and heuristic research parameters only. "
        "HEURISTIC_NOT_CLINICAL_DOSE. NOT_FOR_HUMAN_USE. No HTT-lowering activity claimed."
    )
    source_package = str(data.get("schema_id") or "").strip()
    if not source_package:
        raise ValueError("source package must provide schema_id")
    if source_report_sha256 is not None and not _is_sha256(source_report_sha256):
        raise ValueError("source report digest must be a 64-character SHA-256 hex string")
    return {
        "question": "Oral small-molecule composition triage for Huntington disease research concept",
        "domain": ["medicine", "huntington-disease", "oral-small-molecule"],
        "variables": variables,
        "assumptions": ["All dose-related fields are HEURISTIC_NOT_CLINICAL_DOSE", "No biological activity has been measured by MIZAN"],
        "sources": [],
        "hypotheses": [{
            "hypothesis_id": "HTT-ORAL-COMPOSITION-TRIAGE",
            "statement": "Enumerated oral small-molecule compositions with CNS-oriented descriptors may serve as starting research hypotheses for HTT-lowering triage; activity is unknown.",
            "premises": ["Descriptors are deterministic", "No HTT assay has been run"],
        }],
        "evidence": [],
        "context": {
            "population": "", "time_period": "", "geography": "",
            "causal_mechanism": "HTT-lowering research concept (oral angle)",
            "confounders": ["No measured HTT lowering", "No animal PK", "No human dose"],
            "generalization_boundary": "Composition profiles only; not a medicine",
        },
        "drug_development": None,
        "accuracy_profile": accuracy,
        "source_package": source_package,
        "source_report_sha256": source_report_sha256,
        "bridge_generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "candidate_count": len(candidates),
    }

def compute_bridge_sha256(payload: dict) -> str:
    digest_body = {key: value for key, value in payload.items()
                   if key not in {"bridge_generated_at_utc", "bridge_sha256"}}
    canonical = json.dumps(digest_body, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()

def main() -> None:
    parser = argparse.ArgumentParser(description="Bridge medical package JSON into ResearchDossierInput shape")
    parser.add_argument("input_json", type=Path, nargs="?", help="source medical package JSON")
    parser.add_argument("--kind", choices=["rare-disease", "huntington-oral", "auto"], default="auto")
    parser.add_argument("--output", type=Path, help="destination bridge JSON")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        sample = {
            "schema_id": "MIZAN-RARE-DISEASE-RESEARCH-DOSSIER-v1",
            "disease": {"disease_id": "huntington-disease", "disease_name": "Huntington disease", "primary_target": "HTT"},
            "key_hypotheses": [{"id": "H1", "statement": "test hypothesis"}],
            "failure_modes": ["f1"], "package_reference": "docs/test.md",
        }
        out = from_rare_disease_dossier(sample, "a" * 64)
        assert out["accuracy_profile"]["clinical_efficacy_safety"] == "NOT_CLAIMED"
        assert out["accuracy_profile"]["use_boundary"] == "NOT_FOR_HUMAN_USE"
        assert _is_sha256(compute_bridge_sha256(out))
        try:
            from_rare_disease_dossier({**sample, "key_hypotheses": []}, "a" * 64)
        except ValueError:
            pass
        else:
            raise AssertionError("missing hypotheses must be refused, not fabricated")
        print("self-test PASSED")
        return
    if args.input_json is None or args.output is None:
        parser.error("input_json and --output are required unless --self-test is used")
    raw = args.input_json.read_bytes()
    data = _require_object(json.loads(raw.decode("utf-8")))
    source_sha = hashlib.sha256(raw).hexdigest()
    kind = args.kind
    if kind == "auto":
        schema = str(data.get("schema_id", ""))
        if "RARE-DISEASE" in schema or "key_hypotheses" in data:
            kind = "rare-disease"
        elif "HUNTINGTON-ORAL" in schema or "candidates" in data:
            kind = "huntington-oral"
        else:
            raise SystemExit(f"cannot auto-detect kind for schema={schema}")
    if kind == "rare-disease":
        result = from_rare_disease_dossier(data, source_sha)
    else:
        result = from_huntington_oral(data, source_sha)
    result["bridge_sha256"] = compute_bridge_sha256(result)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {args.output}")
    print(f"accuracy_profile.use_boundary = {result['accuracy_profile']['use_boundary']}")
    print(f"accuracy_profile.human_dose = {result['accuracy_profile']['human_dose']}")
    print(f"source_report_sha256 = {source_sha[:16]}...")
    print(f"bridge_sha256 = {result['bridge_sha256'][:16]}...")

if __name__ == "__main__":
    main()

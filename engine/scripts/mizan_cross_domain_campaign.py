#!/usr/bin/env python3
"""Bind Lean-checked mathematical results to the GBM computational dossier run."""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path
from typing import Any

SCHEMA_ID = "MIZAN-CROSS-DOMAIN-RESEARCH-CAMPAIGN-v1"
EXECUTION_BOUNDARY = "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION"
LEGACY_APPROVAL_FIELDS = {
    "human_review_status",
    "human_disposition_status",
    "human_acceptance",
    "exploration_authorization_required",
    "high_consequence_action_authorization_required",
    "treatment_or_experiment_execution_authorized",
    "experiment_or_treatment_authorized",
}


def reject_legacy_approval_state(value: Any, context: str) -> None:
    """Reject retired approval metadata recursively; it is not part of the schema."""
    if isinstance(value, dict):
        legacy = sorted(LEGACY_APPROVAL_FIELDS.intersection(value))
        if legacy:
            raise ValueError(f"{context} contains retired approval metadata: {', '.join(legacy)}")
        for child in value.values():
            reject_legacy_approval_state(child, context)
    elif isinstance(value, list):
        for child in value:
            reject_legacy_approval_state(child, context)


def digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def load_json(path: Path) -> tuple[dict[str, Any], bytes]:
    raw = path.read_bytes()
    value = json.loads(raw)
    if not isinstance(value, dict):
        raise ValueError(f"{path} must contain a JSON object")
    return value, raw


def canonical_report_digest(report: dict[str, Any]) -> str:
    body = dict(report)
    body.pop("report_sha256", None)
    canonical = json.dumps(body, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    return digest(canonical)


def build_campaign(math_path: Path, molecular_path: Path, integration_path: Path,
                   ledger_verification_path: Path, ledger_history_path: Path) -> dict[str, Any]:
    math_report, math_raw = load_json(math_path)
    molecular, molecular_raw = load_json(molecular_path)
    integration, integration_raw = load_json(integration_path)
    ledger_verification, ledger_verification_raw = load_json(ledger_verification_path)
    ledger_history, ledger_history_raw = load_json(ledger_history_path)

    reject_legacy_approval_state(math_report, "mathematical report")
    reject_legacy_approval_state(molecular, "molecular report")
    reject_legacy_approval_state(integration, "integrated dossier")

    if math_report.get("schema_id") != "MIZAN-GENERAL-MATHEMATICAL-DISCOVERY-v1":
        raise ValueError("mathematical report schema mismatch")
    if math_report.get("report_sha256") != canonical_report_digest(math_report):
        raise ValueError("mathematical report digest mismatch")
    math_results = math_report.get("results")
    if not isinstance(math_results, list) or not math_results:
        raise ValueError("mathematical report has no theorem search results")
    proven = [item for item in math_results if item.get("status") == "FORMALLY_PROVEN"]
    if math_report.get("status") != "MATHEMATICAL_DISCOVERY_COMPLETED" or math_report.get("unknown_count") != 0:
        raise ValueError("mathematical proof search did not complete cleanly; UNKNOWN remains")
    if math_report.get("formally_proven_count") != len(proven):
        raise ValueError("mathematical proof count differs from its result records")
    allowed_axioms = math_report.get("allowed_axioms")
    if not isinstance(allowed_axioms, list) or not allowed_axioms:
        raise ValueError("mathematical report has no trusted Lean axiom allowlist")
    if not proven:
        raise ValueError("campaign requires at least one Lean-kernel-checked mathematical theorem")
    for item in proven:
        if not item.get("theorem_name") or len(item.get("generated_lean_sha256", "")) != 64:
            raise ValueError("formally proven mathematical record is missing theorem or source digest")
        source_rel = item.get("source_artifact_path")
        if not isinstance(source_rel, str) or not source_rel or Path(source_rel).is_absolute() or ".." in Path(source_rel).parts:
            raise ValueError("formally proven mathematical record has an unsafe or missing retained-source path")
        retained_source = math_path.parent / source_rel
        if not retained_source.is_file() or digest(retained_source.read_bytes()) != item["generated_lean_sha256"]:
            raise ValueError("retained Lean proof source is missing or does not match its SHA-256")
        if not isinstance(item.get("axiom_dependencies"), list) or not set(item["axiom_dependencies"]).issubset(set(allowed_axioms)):
            raise ValueError("formally proven mathematical record contains non-allowlisted or malformed axioms")
        closure = item.get("import_closure")
        if not isinstance(closure, dict) or any(len(closure.get(k, "")) != 64 for k in ("source_sha256", "olean_sha256")):
            raise ValueError("formally proven mathematical record lacks transitive import closure digests")

    if molecular.get("schema_id") != "MIZAN-INTEGRATED-COMPUTATIONAL-DRUG-DISCOVERY-v1" \
            or molecular.get("report_status") != "COMPUTATIONAL_SCREEN_COMPLETED":
        raise ValueError("molecular report is not a completed MIZAN computational screen")
    structures = molecular.get("structures", {})
    egfr = structures.get("EGFR_WT_KINASE", {})
    if egfr.get("pdb") != "1M17" or egfr.get("mutation_status") != "NO_MUTATIONS_REPORTED":
        raise ValueError("campaign refuses relabelled or mismatched EGFR receptor provenance")
    if egfr.get("altloc_model_count") != 4:
        raise ValueError("campaign requires all four explicit EGFR alternate-location models")
    her2 = structures.get("HER2_COUNTERSCREEN", {})
    if her2.get("pdb") != "3PP0":
        raise ValueError("campaign requires the declared exploratory HER2 PDB 3PP0 counter-screen")
    if molecular.get("admet", {}).get("status") != "DESCRIPTOR_HEURISTICS_ONLY_FULL_ADMET_UNKNOWN":
        raise ValueError("campaign requires explicit full-ADMET UNKNOWN status")
    experimental = molecular.get("experimental_validation", {})
    if experimental.get("wet_lab_execution_by_mizan") is not False or experimental.get("status") != "PROPOSED_NOT_EXECUTED":
        raise ValueError("campaign must preserve the no-wet-lab-execution boundary")
    if molecular.get("governance", {}).get("clinical_efficacy") != "NOT_ESTABLISHED" or molecular.get("governance", {}).get("clinical_safety") != "NOT_ESTABLISHED":
        raise ValueError("campaign must preserve unknown clinical efficacy and safety status")
    governance = molecular.get("governance", {})
    if governance.get("execution_boundary") != EXECUTION_BOUNDARY \
            or governance.get("physical_intervention_executed_by_mizan") is not False \
            or governance.get("human_use_status") != "NOT_FOR_HUMAN_USE":
        raise ValueError("molecular report violates the declared computational execution boundary")
    if math_report.get("execution_boundary") != EXECUTION_BOUNDARY \
            or math_report.get("physical_intervention_executed_by_mizan") is not False:
        raise ValueError("mathematical report has an invalid physical-execution boundary")
    ranked = molecular.get("ranked_by_egfr_wt_kinase_vina_score")
    if not isinstance(ranked, list) or not ranked:
        raise ValueError("molecular report contains no ranked candidates")
    lead = ranked[0]
    egfr_docking = lead.get("docking", {}).get("EGFR_WT_KINASE", {})
    if not isinstance(egfr_docking.get("median_vina_score_kcal_mol"), (int, float)):
        raise ValueError("lead candidate has no numeric median EGFR Vina score")
    if lead.get("egfr_wt_vina_rank") != 1:
        raise ValueError("first ranked candidate is not explicitly rank 1")
    docking_scores = [item.get("docking", {}).get("EGFR_WT_KINASE", {}).get("median_vina_score_kcal_mol") for item in ranked]
    lead_score = egfr_docking["median_vina_score_kcal_mol"]
    if any(not isinstance(value, (int, float)) for value in docking_scores):
        raise ValueError("one or more ranked candidates are missing numeric EGFR scores")
    if lead_score != min(docking_scores):
        raise ValueError("rank-one candidate is not the minimum median EGFR docking score")
    if egfr_docking.get("conformer_count") != 4 or len(egfr_docking.get("conformer_scores", {})) != 4:
        raise ValueError("lead candidate does not preserve all four EGFR conformer scores")

    if integration.get("status") != "COMPUTATIONAL_DISCOVERY_DOSSIER_RECORDED":
        raise ValueError("GBM dossier was not recorded by the Rust research integration")
    if integration.get("execution_boundary") != EXECUTION_BOUNDARY \
            or integration.get("physical_intervention_executed_by_mizan") is not False:
        raise ValueError("integrated dossier violates the declared computational execution boundary")
    if integration.get("candidate_id") != lead.get("candidate_id"):
        raise ValueError("integrated dossier candidate differs from the molecular lead")
    dossier = integration.get("dossier", {})
    if dossier.get("execution_boundary") != EXECUTION_BOUNDARY:
        raise ValueError("integrated dossier has an invalid physical-execution boundary")
    drug_plan = dossier.get("drug_development", {})
    if drug_plan.get("development_stage") != "TARGET_CONCEPT" or drug_plan.get("human_use_status") != "NOT_FOR_HUMAN_USE":
        raise ValueError("integrated dossier has an invalid development-stage or human-use boundary")
    if integration.get("disease_id") != molecular.get("disease", {}).get("disease_id"):
        raise ValueError("integrated dossier disease does not match the molecular report")
    record_sha = integration.get("dossier_record_sha256", "")
    if len(record_sha) != 64:
        raise ValueError("integrated dossier has no SHA-256 record digest")

    if ledger_verification.get("status") != "RESEARCH_DOSSIER_CHAIN_VALID":
        raise ValueError("persistent research ledger chain is not valid")
    if ledger_verification.get("verified_records") != ledger_history.get("count"):
        raise ValueError("ledger verification count differs from research history count")
    dossier_id = integration.get("dossier", {}).get("dossier_id")
    if not dossier_id or not any(row.get("dossier_id") == dossier_id for row in ledger_history.get("dossiers", [])):
        raise ValueError("new GBM dossier is absent from the verified ledger history")

    report = {
        "schema_id": SCHEMA_ID,
        "schema_version": 1,
        "campaign_status": "CROSS_DOMAIN_CAMPAIGN_COMPLETED",
        "mathematics": {
            "engine": math_report.get("engine"),
            "lean_version": math_report.get("lean_version"),
            "problem_count": len(math_results),
            "formally_proven_count": len(proven),
            "proof_search_exhausted_count": math_report.get("proof_search_exhausted_count", 0),
            "unknown_count": math_report.get("unknown_count", 0),
            "proofs": [{
                "problem_id": item["problem_id"], "domain": item["domain"],
                "theorem_name": item["theorem_name"], "statement": item["statement"],
                "strategy": item["proof_strategy"], "source_artifact_path": item["source_artifact_path"],
                "generated_lean_sha256": item["generated_lean_sha256"],
                "axiom_dependencies": item["axiom_dependencies"], "import_closure": item["import_closure"],
            } for item in proven],
            "report_sha256": math_report["report_sha256"],
        },
        "medicine": {
            "disease": molecular.get("disease", {}).get("disease_id"),
            "research_subgroup": "EGFRvIII-positive subgroup; receptor screen itself uses wild-type EGFR",
            "virtual_library_size": molecular.get("generation", {}).get("enumerated_unique_structures"),
            "descriptor_filtered_count": molecular.get("generation", {}).get("descriptor_filtered_count"),
            "docked_candidate_count": molecular.get("generation", {}).get("docked_generated_candidates"),
            "lead_candidate_id": lead["candidate_id"],
            "lead_canonical_smiles": lead.get("canonical_smiles"),
            "lead_egfr_wt_median_vina_score_kcal_mol": egfr_docking["median_vina_score_kcal_mol"],
            "lead_her2_counter_screen_median_vina_score_kcal_mol": lead.get("docking", {}).get("HER2_COUNTERSCREEN", {}).get("median_vina_score_kcal_mol"),
            "egfr_structure": "PDB 1M17 wild-type EGFR kinase; not EGFRvIII",
            "admet_status": molecular["admet"]["status"],
            "dossier_id": dossier_id,
            "dossier_record_sha256": record_sha,
            "ledger_status": ledger_verification["status"],
            "ledger_verified_records": ledger_verification["verified_records"],
            "molecular_report_sha256": digest(molecular_raw),
            "integration_report_sha256": digest(integration_raw),
            "ledger_verification_sha256": digest(ledger_verification_raw),
            "ledger_history_sha256": digest(ledger_history_raw),
        },
        "governance": {
            "execution_boundary": EXECUTION_BOUNDARY,
            "physical_intervention_executed_by_mizan": False,
            "human_use_status": "NOT_FOR_HUMAN_USE",
        },
        "claim_boundary": [
            "The mathematics results are Lean-kernel-checked propositions within the exact statements recorded; this does not establish their novelty.",
            "The medical output is a computational virtual-candidate hypothesis and docking-priority report, not a validated drug.",
            "The EGFR receptor is wild-type PDB 1M17, not EGFRvIII; EGFRvIII-specific binding is not established.",
            "Vina scores are not measured affinity, potency, selectivity, safety, brain exposure, or clinical benefit.",
            "No wet-lab, animal, clinical, patient-benefit, treatment, or experiment execution is performed by MIZAN in this campaign.",
            "The integrated campaign does not imply that a mathematical theorem proves a biological or clinical claim.",
            "No human-review, human-disposition, or approval state is emitted or required by this computational campaign.",
        ],
        "artifact_provenance": {
            "mathematical_report_sha256": math_report["report_sha256"],
            "molecular_report_sha256": digest(molecular_raw),
            "integration_report_sha256": digest(integration_raw),
        },
    }
    canonical = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    report["campaign_sha256"] = digest(canonical)
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--math-report", type=Path, required=True)
    parser.add_argument("--molecular-report", type=Path, required=True)
    parser.add_argument("--integration-report", type=Path, required=True)
    parser.add_argument("--ledger-verification", type=Path, required=True)
    parser.add_argument("--ledger-history", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        report = build_campaign(args.math_report, args.molecular_report, args.integration_report,
                                args.ledger_verification, args.ledger_history)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(json.dumps({
            "campaign_status": report["campaign_status"],
            "formally_proven_count": report["mathematics"]["formally_proven_count"],
            "lead_candidate_id": report["medicine"]["lead_candidate_id"],
            "dossier_id": report["medicine"]["dossier_id"],
            "campaign_sha256": report["campaign_sha256"],
        }, indent=2))
        return 0
    except (OSError, ValueError, json.JSONDecodeError, KeyError) as error:
        print(f"cross-domain campaign rejected: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())

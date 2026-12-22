#!/usr/bin/env python3
import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from mizan_cross_domain_campaign import build_campaign


EXECUTION_BOUNDARY = "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION"


def digest(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def write_json(path: Path, value):
    path.write_text(json.dumps(value), encoding="utf-8")
    return path


def math_report():
    report = {
        "schema_id": "MIZAN-GENERAL-MATHEMATICAL-DISCOVERY-v1",
        "schema_version": 1,
        "engine": "MIZAN_GENERAL_MATHEMATICAL_DISCOVERY_V1",
        "lean_version": "Lean (version 4.19.0)",
        "status": "MATHEMATICAL_DISCOVERY_COMPLETED",
        "input_problem_count": 1,
        "formally_proven_count": 1,
        "proof_search_exhausted_count": 0,
        "unknown_count": 0,
        "allowed_axioms": ["propext", "Classical.choice", "Quot.sound"],
        "execution_boundary": EXECUTION_BOUNDARY,
        "physical_intervention_executed_by_mizan": False,
        "results": [{
            "problem_id": "test-theorem", "domain": "algebra", "status": "FORMALLY_PROVEN",
            "theorem_name": "mizan_discovered_test", "statement": "∀ a : Int, a = a",
            "proof_strategy": "simp", "source_artifact_path": "general-mathematical-discovery/sources/test.lean",
            "generated_lean_sha256": "0" * 64,
            "axiom_dependencies": ["propext"],
            "import_closure": {"source_sha256": "b" * 64, "olean_sha256": "c" * 64},
        }],
    }
    raw = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
    report["report_sha256"] = digest(raw)
    return report


def molecular_report():
    return {
        "schema_id": "MIZAN-INTEGRATED-COMPUTATIONAL-DRUG-DISCOVERY-v1",
        "report_status": "COMPUTATIONAL_SCREEN_COMPLETED",
        "disease": {"disease_id": "adult-glioblastoma"},
        "generation": {"enumerated_unique_structures": 392, "descriptor_filtered_count": 218, "docked_generated_candidates": 8},
        "structures": {
            "EGFR_WT_KINASE": {"pdb": "1M17", "mutation_status": "NO_MUTATIONS_REPORTED", "altloc_model_count": 4},
            "HER2_COUNTERSCREEN": {"pdb": "3PP0"},
        },
        "admet": {"status": "DESCRIPTOR_HEURISTICS_ONLY_FULL_ADMET_UNKNOWN"},
        "experimental_validation": {"wet_lab_execution_by_mizan": False, "status": "PROPOSED_NOT_EXECUTED"},
        "governance": {
            "execution_boundary": EXECUTION_BOUNDARY,
            "physical_intervention_executed_by_mizan": False,
            "human_use_status": "NOT_FOR_HUMAN_USE",
            "clinical_efficacy": "NOT_ESTABLISHED", "clinical_safety": "NOT_ESTABLISHED",
        },
        "ranked_by_egfr_wt_kinase_vina_score": [{
            "candidate_id": "MZ-test", "canonical_smiles": "C", "egfr_wt_vina_rank": 1,
            "docking": {"EGFR_WT_KINASE": {
                "median_vina_score_kcal_mol": -5.5, "conformer_count": 4,
                "conformer_scores": {"a": -5.4, "b": -5.5, "c": -5.6, "d": -5.7},
            }},
        }],
    }


class CrossDomainCampaignTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        source = self.root / "general-mathematical-discovery" / "sources" / "test.lean"
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_bytes(b"lean source fixture")
        report = math_report()
        report["results"][0]["generated_lean_sha256"] = digest(source.read_bytes())
        raw = json.dumps({k: v for k, v in report.items() if k != "report_sha256"},
                         sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
        report["report_sha256"] = digest(raw)
        self.math = write_json(self.root / "math.json", report)
        self.molecular = write_json(self.root / "molecular.json", molecular_report())
        self.integration = write_json(self.root / "integration.json", {
            "status": "COMPUTATIONAL_DISCOVERY_DOSSIER_RECORDED",
            "candidate_id": "MZ-test", "disease_id": "adult-glioblastoma",
            "execution_boundary": EXECUTION_BOUNDARY,
            "physical_intervention_executed_by_mizan": False,
            "dossier_record_sha256": "d" * 64,
            "dossier": {
                "dossier_id": "dossier-test",
                "execution_boundary": EXECUTION_BOUNDARY,
                "drug_development": {"development_stage": "TARGET_CONCEPT", "human_use_status": "NOT_FOR_HUMAN_USE"},
            },
        })
        self.ledger_verification = write_json(self.root / "verification.json", {
            "status": "RESEARCH_DOSSIER_CHAIN_VALID", "verified_records": 9,
        })
        self.ledger_history = write_json(self.root / "history.json", {
            "count": 9, "dossiers": [{"dossier_id": "dossier-test"}],
        })

    def tearDown(self):
        self.temp.cleanup()

    def run_campaign(self):
        return build_campaign(self.math, self.molecular, self.integration,
                              self.ledger_verification, self.ledger_history)

    def test_binds_formal_math_and_gbm_dossier_with_explicit_boundaries(self):
        result = self.run_campaign()
        self.assertEqual(result["campaign_status"], "CROSS_DOMAIN_CAMPAIGN_COMPLETED")
        self.assertEqual(result["mathematics"]["formally_proven_count"], 1)
        self.assertEqual(result["medicine"]["lead_candidate_id"], "MZ-test")
        self.assertEqual(result["governance"]["human_use_status"], "NOT_FOR_HUMAN_USE")
        self.assertEqual(result["governance"]["execution_boundary"], EXECUTION_BOUNDARY)
        self.assertFalse(result["governance"]["physical_intervention_executed_by_mizan"])
        self.assertNotIn("human_review_status", result["governance"])
        self.assertNotIn("human_disposition_status", result["governance"])
        self.assertTrue(any("does not imply" in item for item in result["claim_boundary"]))

    def test_rejects_wildtype_structure_relabelled_as_mutant(self):
        report = molecular_report()
        report["structures"]["EGFR_WT_KINASE"]["pdb"] = "EGFRvIII"
        write_json(self.molecular, report)
        with self.assertRaisesRegex(ValueError, "relabelled or mismatched"):
            self.run_campaign()

    def test_rejects_human_use_boundary_overclaim(self):
        report = molecular_report()
        report["governance"]["human_use_status"] = "FOR_HUMAN_USE"
        write_json(self.molecular, report)
        with self.assertRaisesRegex(ValueError, "declared computational execution boundary"):
            self.run_campaign()

    def test_rejects_reintroduced_approval_metadata(self):
        report = molecular_report()
        report["governance"]["human_disposition_status"] = "PENDING_HUMAN_REVIEW"
        write_json(self.molecular, report)
        with self.assertRaisesRegex(ValueError, "retired approval metadata"):
            self.run_campaign()

    def test_rejects_invalid_ledger_or_missing_dossier_record(self):
        write_json(self.ledger_history, {"count": 9, "dossiers": []})
        with self.assertRaisesRegex(ValueError, "absent from the verified ledger"):
            self.run_campaign()

    def test_rejects_math_report_digest_tampering(self):
        report = math_report()
        report["results"][0]["statement"] = "False"
        write_json(self.math, report)
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            self.run_campaign()


if __name__ == "__main__":
    unittest.main(verbosity=2)

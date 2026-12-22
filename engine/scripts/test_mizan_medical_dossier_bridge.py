from __future__ import annotations

import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("mizan-medical-dossier-bridge.py")
SPEC = importlib.util.spec_from_file_location("mizan_medical_dossier_bridge", SCRIPT)
assert SPEC and SPEC.loader
bridge = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bridge)

HUNTINGTON_SCRIPT = Path(__file__).with_name("mizan-huntington-oral-candidate.py")
HUNTINGTON_SPEC = importlib.util.spec_from_file_location("mizan_huntington_oral_candidate", HUNTINGTON_SCRIPT)
assert HUNTINGTON_SPEC and HUNTINGTON_SPEC.loader
huntington = importlib.util.module_from_spec(HUNTINGTON_SPEC)
HUNTINGTON_SPEC.loader.exec_module(huntington)


class MedicalDossierBridgeTests(unittest.TestCase):
    def sample(self):
        return {
            "schema_id": "MIZAN-RARE-DISEASE-RESEARCH-DOSSIER-v1",
            "disease": {"disease_id": "huntington-disease", "disease_name": "Huntington disease", "primary_target": "HTT"},
            "key_hypotheses": [{"id": "H1", "statement": "Testable hypothesis"}],
            "failure_modes": ["Biomarker response without clinical benefit"],
            "package_reference": "docs/huntington.md",
        }

    def test_rare_disease_output_preserves_accuracy_and_no_claims(self):
        result = bridge.from_rare_disease_dossier(self.sample(), "a" * 64)
        self.assertNotIn("human_authority", result["accuracy_profile"])
        self.assertEqual(result["accuracy_profile"]["use_boundary"], "NOT_FOR_HUMAN_USE")
        self.assertEqual(result["accuracy_profile"]["biological_activity"], "NOT_CLAIMED")
        self.assertEqual(result["sources"], [])
        self.assertEqual(result["evidence"], [])
        self.assertEqual(len(result["hypotheses"]), 1)

    def test_missing_hypotheses_are_rejected_not_fabricated(self):
        sample = self.sample()
        sample["key_hypotheses"] = []
        with self.assertRaisesRegex(ValueError, "will not fabricate"):
            bridge.from_rare_disease_dossier(sample, "a" * 64)

    def test_missing_hypothesis_identity_is_rejected(self):
        sample = self.sample()
        sample["key_hypotheses"] = [{"id": "H1", "statement": "  "}]
        with self.assertRaisesRegex(ValueError, "non-empty id and statement"):
            bridge.from_rare_disease_dossier(sample, "a" * 64)

    def test_input_digest_and_bridge_digest_are_stable_and_distinct(self):
        result = bridge.from_rare_disease_dossier(self.sample(), "a" * 64)
        digest = bridge.compute_bridge_sha256(result)
        self.assertEqual(len(digest), 64)
        self.assertNotEqual(digest, "a" * 64)
        changed = dict(result)
        changed["question"] += " altered"
        self.assertNotEqual(bridge.compute_bridge_sha256(changed), digest)

    def test_cli_records_sha256_of_exact_original_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source.json"
            output = root / "bridge.json"
            raw = (json.dumps(self.sample(), ensure_ascii=False) + "\n").encode("utf-8")
            source.write_bytes(raw)
            run = subprocess.run(
                [sys.executable, str(SCRIPT), str(source), "--kind", "rare-disease", "--output", str(output)],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(run.returncode, 0, run.stderr)
            payload = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(payload["source_report_sha256"], hashlib.sha256(raw).hexdigest())
            self.assertEqual(payload["bridge_sha256"], bridge.compute_bridge_sha256(payload))

    def test_cli_self_test_needs_no_positional_input_or_output(self):
        run = subprocess.run([sys.executable, str(SCRIPT), "--self-test"], capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertIn("self-test PASSED", run.stdout)

    def test_huntington_candidates_are_counted_without_activity_claim(self):
        payload = {
            "schema_id": "MIZAN-HUNTINGTON-ORAL-v1",
            "candidates": [{"candidate_id": "C1", "canonical_smiles": "CCO", "descriptors": {"molecular_weight": 46, "cLogP": -0.1}}],
        }
        result = bridge.from_huntington_oral(payload, "b" * 64)
        self.assertEqual(result["candidate_count"], 1)
        self.assertEqual(result["accuracy_profile"]["biological_activity"], "NOT_CLAIMED")
        self.assertEqual(result["accuracy_profile"]["human_dose"], "HEURISTIC_NOT_CLINICAL_DOSE")

    def test_huntington_generator_has_no_human_review_gate_and_preserves_research_boundaries(self):
        self.assertTrue(huntington.RDKIT_OK, "pinned CI environment must provide RDKit")
        report = huntington.build_report(max_candidates=2)
        self.assertNotIn("human_authority", report["epistemic_status"])
        self.assertNotIn("PENDING_HUMAN_REVIEW", json.dumps(report))
        self.assertEqual(report["epistemic_status"]["use_boundary"], "NOT_FOR_HUMAN_USE")
        self.assertEqual(report["epistemic_status"]["dose_label"], "HEURISTIC_NOT_CLINICAL_DOSE")
        self.assertIn("next_research_steps", report["accuracy_and_limitations"])
        self.assertNotIn("human review", report["accuracy_and_limitations"]["next_research_steps"].lower())

    def test_invalid_source_digest_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "64-character SHA-256"):
            bridge.from_rare_disease_dossier(self.sample(), "not-a-digest")


if __name__ == "__main__":
    unittest.main()

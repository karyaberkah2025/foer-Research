#!/usr/bin/env python3
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from mizan_general_mathematical_discovery import (
    DEFAULT_PROBLEMS, DiscoveryError, TACTIC_PORTFOLIOS,
    parse_axiom_dependencies, validate_axiom_dependencies, run_discovery, validate_problem,
)


class GeneralMathematicalDiscoveryTests(unittest.TestCase):
    def test_benchmark_set_covers_three_specialized_and_one_general_domain(self):
        domains = {validate_problem(problem)["domain"] for problem in DEFAULT_PROBLEMS}
        self.assertEqual(domains, {"number_theory", "algebra", "combinatorics", "general"})

    def test_each_domain_has_a_nonempty_deterministic_tactic_portfolio(self):
        for domain in ("number_theory", "algebra", "combinatorics", "general"):
            portfolio = TACTIC_PORTFOLIOS[domain]
            self.assertTrue(portfolio)
            self.assertEqual(len(portfolio), len(set(portfolio)))

    def test_rejects_multiline_statement_and_lean_command_injection(self):
        base = {"problem_id": "safe", "domain": "algebra", "statement": "True"}
        for statement in ("True\naxiom injected : False", "True := by trivial", "True -- comment", "True; #eval 1", "True := sorry"):
            with self.subTest(statement=statement):
                with self.assertRaises(DiscoveryError):
                    validate_problem({**base, "statement": statement})

    def test_rejects_unsupported_domain_and_unsafe_identifier(self):
        with self.assertRaises(DiscoveryError):
            validate_problem({"problem_id": "x", "domain": "physics", "statement": "True"})
        with self.assertRaises(DiscoveryError):
            validate_problem({"problem_id": "../escape", "domain": "algebra", "statement": "True"})

    def test_parses_allowlisted_axioms_and_rejects_sorry_axiom(self):
        self.assertEqual(
            parse_axiom_dependencies("'t' depends on axioms: [propext, Classical.choice, Quot.sound]", "t"),
            ["propext", "Classical.choice", "Quot.sound"],
        )
        validate_axiom_dependencies(["propext", "Classical.choice"], ["propext", "Classical.choice", "Quot.sound"])
        with self.assertRaises(RuntimeError):
            validate_axiom_dependencies(["sorryAx"], ["propext", "Classical.choice", "Quot.sound"])

    def test_axiom_parser_rejects_missing_or_ambiguous_reports(self):
        with self.assertRaises(RuntimeError):
            parse_axiom_dependencies("no axiom output", "t")
        with self.assertRaises(RuntimeError):
            parse_axiom_dependencies("'t' does not depend on any axioms\n't' depends on axioms: [sorryAx]", "t")

    def test_proof_search_records_a_lean_checked_theorem_and_hashes(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lean = root / "lean"
            lean.mkdir()
            (lean / "lean-toolchain").write_text("leanprover/lean4:v4.19.0\n", encoding="utf-8")
            (lean / "lakefile.lean").write_text("import Lake\n", encoding="utf-8")
            (lean / "lake-manifest.json").write_text("{}\n", encoding="utf-8")
            (root / "mizan.toml").write_text('[lean]\nallowed_axioms = ["propext", "Classical.choice", "Quot.sound"]\n', encoding="utf-8")

            def fake_run(command, cwd, timeout_seconds=180):
                if command == ["true"]:
                    return subprocess.CompletedProcess(command, 0, "", "")
                if command == ["lean", "--version"]:
                    return subprocess.CompletedProcess(command, 0, "Lean (version 4.19.0)\n", "")
                if command[:4] == ["lake", "env", "lean", "--trust=0"]:
                    source = (Path(cwd) / command[-1]).read_text(encoding="utf-8")
                    assert "  repeat intro" in source
                    import re
                    theorem = re.search(r"theorem (mizan_discovered_[A-Za-z0-9_]+)", source).group(1)
                    return subprocess.CompletedProcess(command, 0, f"'{theorem}' does not depend on any axioms\n", "")
                return subprocess.CompletedProcess(command, 1, "", "unexpected invocation")

            with patch("mizan_general_mathematical_discovery.run_isolated", side_effect=fake_run), \
                 patch("mizan_general_mathematical_discovery.import_closure_digest", return_value={"source_sha256": "b" * 64, "olean_sha256": "c" * 64}), \
                 patch("mizan_general_mathematical_discovery.shutil_which", return_value="/usr/bin/bwrap"):
                report = run_discovery([validate_problem(DEFAULT_PROBLEMS[1])], root, root / ".mizan/report.json")
            self.assertEqual(report["formally_proven_count"], 1)
            retained = root / ".mizan" / report["results"][0]["source_artifact_path"]
            self.assertTrue(retained.is_file())
            import hashlib
            self.assertEqual(hashlib.sha256(retained.read_bytes()).hexdigest(), report["results"][0]["generated_lean_sha256"])
            self.assertEqual(report["results"][0]["status"], "FORMALLY_PROVEN")
            self.assertEqual(report["execution_boundary"], "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION")
            self.assertIs(report["physical_intervention_executed_by_mizan"], False)
            for retired in ("human_review_status", "human_disposition_status", "human_acceptance", "exploration_authorization_required"):
                self.assertNotIn(retired, report)
            self.assertEqual(len(report["results"][0]["generated_lean_sha256"]), 64)
            self.assertEqual(len(report["report_sha256"]), 64)
            stored = json.loads((root / ".mizan/report.json").read_text(encoding="utf-8"))
            self.assertEqual(stored["report_sha256"], report["report_sha256"])

    def test_exhausted_tactic_portfolio_is_not_reported_as_refutation(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            lean = root / "lean"
            lean.mkdir()
            (lean / "lean-toolchain").write_text("leanprover/lean4:v4.19.0\n", encoding="utf-8")
            (lean / "lakefile.lean").write_text("import Lake\n", encoding="utf-8")
            (lean / "lake-manifest.json").write_text("{}\n", encoding="utf-8")
            (root / "mizan.toml").write_text('[lean]\nallowed_axioms = ["propext"]\n', encoding="utf-8")
            def fake_run(command, cwd, timeout_seconds=180):
                if command == ["true"]:
                    return subprocess.CompletedProcess(command, 0, "", "")
                if command == ["lean", "--version"]:
                    return subprocess.CompletedProcess(command, 0, "Lean (version 4.19.0)\n", "")
                return subprocess.CompletedProcess(command, 1, "", "unsolved goals")
            with patch("mizan_general_mathematical_discovery.run_isolated", side_effect=fake_run), \
                 patch("mizan_general_mathematical_discovery.shutil_which", return_value="/usr/bin/bwrap"):
                report = run_discovery([validate_problem(DEFAULT_PROBLEMS[0])], root, root / ".mizan/report.json")
            result = report["results"][0]
            self.assertEqual(result["status"], "PROOF_SEARCH_EXHAUSTED")
            self.assertEqual(report["unknown_count"], 0)
            self.assertIn("Proof search exhaustion is not a counterexample", report["claim_boundary"][2])
            self.assertEqual(len(result["proof_attempts"]), len(TACTIC_PORTFOLIOS["number_theory"]))
            self.assertTrue(all(attempt["status"] == "REJECTED" for attempt in result["proof_attempts"]))
            self.assertIn("unsolved goals", result["proof_attempts"][0]["stderr_tail"])
            for attempt in result["proof_attempts"]:
                retained = root / ".mizan" / attempt["source_artifact_path"]
                self.assertTrue(retained.is_file())
                import hashlib
                self.assertEqual(hashlib.sha256(retained.read_bytes()).hexdigest(), attempt["source_sha256"])


if __name__ == "__main__":
    unittest.main(verbosity=2)

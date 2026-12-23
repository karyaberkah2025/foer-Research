#!/usr/bin/env python3
from __future__ import annotations

import hashlib
import importlib.util
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).with_name("mizan-autonomous-research.py")
SPEC = importlib.util.spec_from_file_location("mizan_autonomous_research", SCRIPT)
assert SPEC and SPEC.loader
research = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(research)


class AutonomousResearchTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        (self.root / "corpus").mkdir()
        registry = json.loads(
            (SCRIPT.parent.parent / "corpus" / "research_domain_registry.json").read_text(encoding="utf-8")
        )
        (self.root / "corpus" / "research_domain_registry.json").write_text(
            json.dumps(registry), encoding="utf-8"
        )

    def tearDown(self):
        self.temp.cleanup()

    def connector(self):
        return {
            "backend": "OLLAMA_LOOPBACK",
            "endpoint": "http://127.0.0.1:11434",
            "model": "test-local-model",
            "model_digest": "a" * 64,
            "server_version": "0.1.0",
            "cloud_fallback_used": False,
        }

    def test_registry_exposes_all_agreed_research_domains(self):
        registry = research.load_domain_registry(self.root)
        self.assertEqual({row["domain_id"] for row in registry["domains"]}, research.DOMAIN_IDS)
        for domain in ("mathematics", "medicine", "pharmacy", "biology",
                       "chemistry", "physics", "computer_science"):
            self.assertEqual(research.resolve_domain(domain, registry), domain)

    def test_remote_or_cloud_model_endpoint_is_rejected(self):
        for endpoint in (
            "https://ollama.com",
            "http://192.168.1.10:11434",
            "http://example.com:11434",
            "http://127.0.0.1:1234",
            "http://user:password@127.0.0.1:11434",
        ):
            with self.subTest(endpoint=endpoint), self.assertRaises(research.ResearchRunError):
                research._local_endpoint(endpoint)
        self.assertEqual(
            research._local_endpoint("http://127.0.0.1:11434"),
            "http://127.0.0.1:11434"
        )

    def test_local_model_connection_requires_installed_model_digest(self):
        def fake_request(url, path, payload=None, timeout_seconds=30):
            if path == "/api/version":
                return {"version": "0.7.1"}
            if path == "/api/tags":
                return {"models": [{"name": "local-model:latest", "digest": "b" * 64}]}
            raise AssertionError(path)

        with patch.object(research, "_ollama_request", side_effect=fake_request):
            connector = research.connect_local_model("http://127.0.0.1:11434", "local-model:latest")
        self.assertEqual(connector["backend"], "OLLAMA_LOOPBACK")
        self.assertEqual(connector["model_digest"], "b" * 64)
        self.assertFalse(connector["cloud_fallback_used"])

    def test_local_model_connection_rejects_missing_or_ambiguous_model(self):
        with patch.object(research, "_ollama_request", side_effect=[
            {"version": "0.7.1"}, {"models": [{"name": "other", "digest": "c" * 64}]}
        ]):
            with self.assertRaisesRegex(research.ResearchRunError, "not installed"):
                research.connect_local_model("http://127.0.0.1:11434", "missing")

    def test_structured_model_call_is_loopback_chat_with_schema_and_zero_temperature(self):
        connector = self.connector()
        seen = {}
        def fake_request(url, path, payload=None, timeout_seconds=30):
            seen.update({"url": url, "path": path, "payload": payload})
            return {"message": {"content": json.dumps({"ok": True})}}

        with patch.object(research, "_ollama_request", side_effect=fake_request):
            result = research.call_local_model(connector, "system", {"question": "Q"},
                                                {"type": "object"})
        self.assertEqual(result, {"ok": True})
        self.assertEqual(seen["path"], "/api/chat")
        self.assertFalse(seen["payload"]["stream"])
        self.assertEqual(seen["payload"]["format"], {"type": "object"})
        self.assertEqual(seen["payload"]["options"]["temperature"], 0)
        self.assertEqual(seen["payload"]["model"], "test-local-model")

    def test_deduplication_prefers_rights_candidate_but_preserves_identifiers(self):
        rows = [
            {"source_id": "CROSSREF:1", "provider": "CROSSREF", "doi": "10.1234/ABC",
             "title": "Study", "abstract": "metadata", "canonical_url": "https://doi.org/10.1234/ABC"},
            {"source_id": "EUROPEPMC:1", "provider": "EUROPE_PMC", "doi": "10.1234/abc",
             "pmid": "123", "pmcid": "PMC123", "title": "Study", "abstract": "full abstract",
             "canonical_url": "https://europepmc.org/articles/PMC123",
             "open_access_flag": "REPORTED_OPEN_ACCESS",
             "full_text_availability": "OPEN_ACCESS_FULL_TEXT_CANDIDATE"}
        ]
        output = research.deduplicate_sources(rows)
        self.assertEqual(len(output), 1)
        self.assertEqual(output[0]["provider"], "EUROPE_PMC")
        self.assertEqual(output[0]["pmid"], "123")
        self.assertEqual(output[0]["pmcid"], "PMC123")

    def test_source_finding_is_rejected_when_quote_is_not_exact_or_too_long(self):
        source_text = "The treatment reduced the measured endpoint by twenty percent."
        raw = {
            "decision": "INCLUDE", "relevance_reason": "directly relevant",
            "study_design": "cohort", "population_or_system": "adult cohort",
            "methods_summary": "observational analysis",
            "findings": [
                {"claim": "endpoint reduced", "quote": "The treatment reduced the measured endpoint by twenty percent.",
                 "location": "Results", "relation_to_question": "SUPPORTS", "numeric_value": "20", "unit": "percent"},
                {"claim": "invented claim", "quote": "The intervention cured everyone.", "location": "Results",
                 "relation_to_question": "SUPPORTS", "numeric_value": "", "unit": ""},
                {"claim": "too long", "quote": " ".join(["word"] * 26), "location": "Results",
                 "relation_to_question": "INCONCLUSIVE", "numeric_value": "", "unit": ""}
            ],
            "limitations": [], "uncertainties": []
        }
        output = research.validate_source_analysis(source_text, raw, "source-1")
        self.assertEqual(len(output["findings"]), 1)
        self.assertEqual(len(output["rejected_model_findings"]), 2)
        self.assertEqual(output["findings"][0]["quote"], source_text)

    def test_local_corpus_search_verifies_chunk_hash_and_does_not_accept_tampered_text(self):
        db_dir = self.root / ".mizan"
        db_dir.mkdir()
        db = db_dir / "knowledge.sqlite3"
        connection = sqlite3.connect(db)
        connection.execute("""CREATE TABLE knowledge_chunks (
            chunk_id TEXT, source_id TEXT, scholar TEXT, methodology_module TEXT,
            work TEXT, page_or_folio TEXT, chunk_text TEXT, chunk_sha256 TEXT,
            license TEXT, source_url TEXT, evidence_type TEXT, epistemic_status TEXT,
            text_verification_status TEXT)""")
        text = "A verified local corpus record about Fourier analysis and wave mechanics."
        digest = hashlib.sha256(text.encode()).hexdigest()
        connection.execute("INSERT INTO knowledge_chunks VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", (
            "chunk-1", "src-1", "Author", "TAHAQQIQ", "Physics treatise", "p. 4",
            text, digest, "CC0-1.0", "https://example.org/source", "PRIMARY_TEXT",
            "TRANSCRIPTION_VERIFIED", "HASH_VERIFIED"
        ))
        connection.execute("INSERT INTO knowledge_chunks VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", (
            "chunk-2", "src-2", "Author", "TAHAQQIQ", "Tampered text", "p. 5",
            "A Fourier analysis record was tampered.", "0" * 64, "CC0-1.0",
            "https://example.org/tampered", "PRIMARY_TEXT", "UNVERIFIED", "HASH_MISMATCH"
        ))
        connection.commit()
        connection.close()
        rows, warning = research.search_local_corpus(self.root, "Fourier analysis", 10)
        self.assertIsNone(warning)
        self.assertEqual([row["local_chunk_id"] for row in rows], ["chunk-1"])

    def test_run_research_integrates_screening_extraction_synthesis_and_dossier(self):
        source_id = "CROSSREF:DOI:10.1234/example"
        source_text = "The intervention reduced the measured outcome by twenty percent in the study cohort."
        finding_id = f"f-{hashlib.sha256(source_id.encode()).hexdigest()[:10]}-1"

        def fake_call(model, system_prompt, user_payload, schema, timeout_seconds=180):
            if "Normalize the problem" in system_prompt:
                return {
                    "domain_id": "biology", "normalized_question": "Does intervention reduce outcome?",
                    "search_query": "intervention outcome reduction", "scope": "Compare observed research",
                    "subquestions": ["What effect was reported?"], "inclusion_criteria": ["relevant data"],
                    "exclusion_criteria": ["unrelated topics"], "population_or_system": "study cohort",
                    "time_horizon": "study period", "generalization_boundary": "limited to reported cohort"
                }
            if "Perform source screening" in system_prompt:
                return {
                    "decision": "INCLUDE", "relevance_reason": "directly relevant",
                    "study_design": "cohort", "population_or_system": "study cohort",
                    "methods_summary": "reported cohort analysis",
                    "findings": [{
                        "claim": "The measured outcome was reduced.",
                        "quote": source_text,
                        "location": "Results",
                        "relation_to_question": "SUPPORTS",
                        "numeric_value": "20",
                        "unit": "percent"
                    }],
                    "limitations": ["single cohort"], "uncertainties": ["replication needed"]
                }
            if "Use ISTIDLAL" in system_prompt:
                return {
                    "synthesis_summary": "One source reports a measured reduction in the study cohort.",
                    "hypotheses": [{
                        "hypothesis_id": "h1", "statement": "The intervention reduces the outcome.",
                        "mechanism": "mechanism is not independently established",
                        "premises": ["the reported outcome is valid"],
                        "supporting_finding_ids": [finding_id], "refuting_finding_ids": []
                    }],
                    "contradictions": [], "evidence_gaps": ["independent replication"],
                    "falsification_tests": [{
                        "test_id": "t1", "hypothesis_id": "h1",
                        "condition": "independent measurement in a separate cohort",
                        "observable_measure": "outcome change",
                        "comparator": "control group",
                        "refutation_condition": "no difference under a valid replication"
                    }],
                    "next_research_steps": ["replicate in an independent cohort"],
                    "epistemic_limitations": ["one study cannot establish causality"]
                }
            raise AssertionError("unknown model stage")

        records = [{
            "source_id": source_id, "provider": "CROSSREF", "doi": "10.1234/example",
            "pmid": None, "pmcid": None, "title": "Intervention and outcome",
            "authors": ["Author"], "journal": "Journal", "publication_date": "2025",
            "abstract": source_text, "canonical_url": "https://doi.org/10.1234/example",
            "licence_verification": "PROVIDER_METADATA_ONLY_NOT_INDEPENDENTLY_VERIFIED"
        }]
        with patch.object(research, "discover_sources", return_value=(records, [], [])), \
             patch.object(research, "source_text_for_analysis",
                          return_value=(source_text, {"status": "ABSTRACT_OR_METADATA_ONLY"})):
            report = research.run_research(
                "Does this intervention reduce the measured outcome?", self.root,
                domain="biology", model_connector=self.connector(), model_call=fake_call
            )
        self.assertEqual(report["status"], "RESEARCH_ANALYSIS_COMPLETED_WITH_SOURCE_EVIDENCE")
        self.assertEqual(report["execution"]["source_count_included"], 1)
        self.assertEqual(report["execution"]["extracted_finding_count"], 1)
        self.assertEqual(report["synthesis"]["hypotheses"][0]["hypothesis_id"], "h1")
        self.assertEqual(report["synthesis"]["falsification_tests"][0]["execution_status"], "PROPOSED_NOT_EXECUTED")
        self.assertFalse(report["model_runtime"]["cloud_fallback_used"])
        self.assertEqual(report["dossier_input"]["evidence"][0]["source_id"], source_id)
        self.assertEqual(report["epistemic_boundaries"][0].startswith("Search results reflect"), True)
        report_digest = report.pop("report_sha256")
        self.assertEqual(report_digest, hashlib.sha256(research.canonical_json_bytes(report)).hexdigest())

    def test_no_sources_is_unknown_exploration_not_claimed_as_science_disproved(self):
        def fake_call(model, system_prompt, user_payload, schema, timeout_seconds=180):
            if "Normalize the problem" in system_prompt:
                return {
                    "domain_id": "physics", "normalized_question": "Does model X explain observation Y?",
                    "search_query": "model X observation Y", "scope": "review the proposed explanation",
                    "subquestions": [], "inclusion_criteria": [], "exclusion_criteria": [],
                    "population_or_system": "physical system", "time_horizon": "not stated",
                    "generalization_boundary": "not established"
                }
            if "Perform source screening" in system_prompt:
                raise AssertionError("no source means no screening call")
            if "Use ISTIDLAL" in system_prompt:
                return {
                    "synthesis_summary": "No source-grounded finding was available.",
                    "hypotheses": [], "contradictions": [], "evidence_gaps": ["no retrieved source evidence"],
                    "falsification_tests": [], "next_research_steps": ["broaden source discovery"],
                    "epistemic_limitations": ["no retrieved evidence"]
                }
            raise AssertionError(system_prompt)
        with patch.object(research, "discover_sources", return_value=([], [], ["NO_PROVIDER_RESULTS"])):
            report = research.run_research(
                "Does model X explain observation Y?", self.root, domain="physics",
                offline=True, model_connector=self.connector(), model_call=fake_call
            )
        self.assertEqual(report["status"], "RESEARCH_EXPLORATION_COMPLETED_NO_VERIFIED_SOURCE_FINDINGS")
        self.assertEqual(report["execution"]["source_count_discovered"], 0)
        self.assertEqual(report["execution"]["extracted_finding_count"], 0)
        self.assertEqual(report["synthesis"]["hypotheses"], [])
        self.assertEqual(report["dossier_input"], {})
        self.assertFalse(any("NO_RESEARCH_EXISTS" in item for item in report["epistemic_boundaries"]))

    def test_dossier_input_is_not_built_when_model_emits_no_hypotheses(self):
        self.assertEqual(research._build_dossier_input("q", "physics", {}, [], [], {
            "hypotheses": [], "evidence_gaps": []
        }, []), {})


if __name__ == "__main__":
    unittest.main()

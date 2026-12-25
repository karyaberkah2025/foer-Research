#!/usr/bin/env python3
from __future__ import annotations

import hashlib
import importlib.machinery
import importlib.util
import json
import sqlite3
import tempfile
import unittest
from types import SimpleNamespace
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


    def test_long_source_analysis_uses_distributed_windows_and_records_coverage(self):
        document = "\n".join(
            f"PARAGRAPH-{index:04d}: " + ("A measured observation and scientific context. " * 8)
            for index in range(700)
        )
        result = research.build_analysis_context(document)
        self.assertGreater(len(document), research.ANALYSIS_WINDOW_CHARS * research.MAX_ANALYSIS_WINDOWS)
        self.assertEqual(result["window_count"], research.MAX_ANALYSIS_WINDOWS)
        self.assertGreater(result["coverage_ratio"], 0.1)
        self.assertLessEqual(result["coverage_ratio"], 1.0)
        self.assertIn("PARAGRAPH-0000", result["text"])
        self.assertIn("PARAGRAPH-0699", result["text"])
        self.assertEqual(result["source_document_chars"], min(len(document), research.MAX_SOURCE_DOCUMENT_CHARS))
        self.assertLessEqual(result["analysis_chars"], research.MAX_ANALYSIS_WINDOWS * (research.ANALYSIS_WINDOW_CHARS + 150))

    def test_local_ollama_redirect_cannot_escape_loopback_origin(self):
        handler = research._LocalOllamaRedirectHandler("127.0.0.1")
        request = research.urllib.request.Request("http://127.0.0.1:11434/api/chat")
        accepted = handler.redirect_request(
            request, None, 307, "Temporary Redirect", {},
            "http://127.0.0.1:11434/api/chat/v1"
        )
        self.assertEqual(accepted.full_url, "http://127.0.0.1:11434/api/chat/v1")
        for target in (
            "https://127.0.0.1:11434/api/chat",
            "http://example.com:11434/api/chat",
            "http://192.168.1.5:11434/api/chat",
            "http://127.0.0.1:8080/api/chat",
        ):
            with self.subTest(target=target), self.assertRaises(research.ResearchRunError):
                handler.redirect_request(request, None, 307, "Temporary Redirect", {}, target)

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


    def test_discovery_runs_bounded_subqueries_across_biomedical_providers(self):
        class Adapter:
            API_ROOT = "https://www.ebi.ac.uk/europepmc/webservices/rest"
            MAX_METADATA_BYTES = 1024
            MAX_ARTIFACT_BYTES = 2048
            def __init__(self):
                self.crossref_queries = []
                self.epmc_queries = []
            def discover_crossref_sources(self, query, page, page_size):
                self.crossref_queries.append(query)
                raw = b'{}'
                return {
                    "provider": "CROSSREF", "query": query, "status": "SOURCES_DISCOVERED_METADATA_ONLY",
                    "returned_count": 1, "provider_response_bytes": 2,
                    "provider_response_sha256": hashlib.sha256(raw).hexdigest(),
                    "provider_response_raw_hex": raw.hex(), "report_sha256": "a" * 64,
                    "search_endpoint": "https://api.crossref.org/works",
                    "records": [{
                        "source_id": "CROSSREF:" + str(len(self.crossref_queries)),
                        "doi": "10.1234/crossref-" + str(len(self.crossref_queries)),
                        "title": "Crossref " + query, "abstract_raw": "<jats:p>abstract</jats:p>",
                        "canonical_url": "https://doi.org/10.1234/crossref-" + str(len(self.crossref_queries))
                    }]
                }
            def discover_sources(self, query, page, page_size):
                self.epmc_queries.append(query)
                raw = b'{}'
                return {
                    "provider": "EUROPE_PMC", "query": query, "status": "SOURCES_DISCOVERED_METADATA_ONLY",
                    "returned_count": 1, "provider_response_bytes": 2,
                    "provider_response_sha256": hashlib.sha256(raw).hexdigest(),
                    "provider_response_raw_hex": raw.hex(), "report_sha256": "b" * 64,
                    "search_endpoint": "https://www.ebi.ac.uk/europepmc/webservices/rest/search",
                    "records": [{
                        "source_id": "EUROPEPMC:" + str(len(self.epmc_queries)),
                        "doi": "10.5678/epmc-" + str(len(self.epmc_queries)),
                        "title": "Europe PMC " + query, "abstract": "biomedical abstract",
                        "canonical_url": "https://europepmc.org/article/MED/" + str(len(self.epmc_queries))
                    }]
                }

        adapter = Adapter()
        with patch.object(research, "_load_source_adapter", return_value=adapter), \
             patch.object(research, "persist_provider_response",
                          side_effect=lambda _root, provider, raw, _media: {
                              "provider_response_artifact_path": f".mizan/research-provider-responses/{provider.lower()}-{hashlib.sha256(raw).hexdigest()}.json",
                              "provider_response_bytes_retained": len(raw),
                              "provider_response_sha256_retained": hashlib.sha256(raw).hexdigest()
                          }), \
             patch.object(research, "search_local_corpus", return_value=([], None)):
            records, summaries, warnings = research.discover_sources(
                self.root, "primary question", "biology", "auto", 10, False,
                subqueries=["subquestion one", "subquestion two", "subquestion one"]
            )
        expected = ["primary question", "subquestion one", "subquestion two"]
        self.assertEqual(adapter.crossref_queries, expected)
        self.assertEqual(adapter.epmc_queries, expected)
        self.assertEqual(len(summaries), 6)
        self.assertEqual(len(records), 6)
        self.assertEqual(warnings, [])
        self.assertTrue(all(row["abstract"] == "abstract" for row in records if row["provider"] == "CROSSREF"))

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
            "INGESTED_UNVERIFIED", "TRANSCRIPTION_UNVERIFIED"
        ))
        connection.execute("INSERT INTO knowledge_chunks VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", (
            "chunk-2", "src-2", "Author", "TAHAQQIQ", "Tampered text", "p. 5",
            "A Fourier analysis record was tampered.", "0" * 64, "CC0-1.0",
            "https://example.org/tampered", "PRIMARY_TEXT", "UNVERIFIED", "HASH_MISMATCH"
        ))
        pdm_text = "A quarantined Public Domain Mark source with Fourier analysis content."
        connection.execute("INSERT INTO knowledge_chunks VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", (
            "chunk-3", "src-3", "Author", "TAHAQQIQ", "PDM source", "p. 6",
            pdm_text, hashlib.sha256(pdm_text.encode()).hexdigest(), "PUBLIC-DOMAIN-MARK-1.0",
            "https://example.org/pdm", "PRIMARY_TEXT", "INGESTED_UNVERIFIED", "TRANSCRIPTION_UNVERIFIED"
        ))
        connection.commit()
        connection.close()
        rows, warning = research.search_local_corpus(self.root, "Fourier analysis", 10)
        self.assertIsNone(warning)
        self.assertEqual([row["local_chunk_id"] for row in rows], ["chunk-1"])
        self.assertNotIn("chunk-3", {row["local_chunk_id"] for row in rows}, "PDM is not a reuse licence and must not enter research retrieval")


    def test_provider_response_retention_is_content_addressed_and_verifiable(self):
        raw = b'{"message":{"total-results":1,"items":[]}}'
        details = research.persist_provider_response(self.root, "CROSSREF", raw, "application/json")
        retained = self.root / details["provider_response_artifact_path"]
        self.assertEqual(retained.read_bytes(), raw)
        self.assertEqual(details["provider_response_sha256_retained"], hashlib.sha256(raw).hexdigest())
        repeated = research.persist_provider_response(self.root, "CROSSREF", raw, "application/json")
        self.assertEqual(repeated, details)
        retained.write_bytes(b"tampered")
        with self.assertRaisesRegex(research.ResearchRunError, "failed its content hash"):
            research.persist_provider_response(self.root, "CROSSREF", raw, "application/json")

    def test_rights_cleared_text_cache_requires_allowlisted_license_and_preserves_bytes(self):
        source_text = "Licensed full text retained exactly as received after rights verification."
        source_xml = self.root / ".mizan" / "research-source-cache" / "source.jats.xml"
        source_xml.parent.mkdir(parents=True)
        source_xml.write_bytes(b"<article/>")
        source_xml_digest = hashlib.sha256(b"<article/>").hexdigest()
        rights = {
            "status": "FULL_TEXT_ACQUIRED_REUSE_LICENSE_VERIFIED",
            "license_id": "CC-BY-4.0",
            "source_xml_artifact_path": source_xml.relative_to(self.root).as_posix(),
            "artifact_sha256": source_xml_digest,
            "extracted_text_sha256": hashlib.sha256(source_text.encode()).hexdigest()
        }
        details = research.persist_rights_cleared_text(self.root, "source-1", source_text, rights)
        target = self.root / details["retained_text_path"]
        self.assertEqual(target.read_text(encoding="utf-8"), source_text)
        self.assertEqual(details["retained_text_sha256"], hashlib.sha256(source_text.encode()).hexdigest())
        with self.assertRaisesRegex(research.ResearchRunError, "allowlisted reuse licence"):
            research.persist_rights_cleared_text(self.root, "source-2", source_text, {
                "status": "FULL_TEXT_ACQUIRED_REUSE_LICENSE_VERIFIED",
                "license_id": "CC-BY-NC-SA-4.0"
            })

    def test_local_corpus_text_is_marked_unverified_even_when_chunk_hash_matches(self):
        db_dir = self.root / ".mizan"
        db_dir.mkdir()
        db = db_dir / "knowledge.sqlite3"
        connection = sqlite3.connect(db)
        connection.execute("""CREATE TABLE knowledge_chunks (
            chunk_id TEXT, source_id TEXT, scholar TEXT, methodology_module TEXT,
            work TEXT, page_or_folio TEXT, chunk_text TEXT, chunk_sha256 TEXT,
            license TEXT, source_url TEXT, evidence_type TEXT, epistemic_status TEXT,
            text_verification_status TEXT)""")
        text = "This chunk has a valid checksum but the underlying transcription is not verified."
        connection.execute("INSERT INTO knowledge_chunks VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", (
            "chunk-1", "src-1", "Author", "TAHAQQIQ", "Treatise", "folio 1",
            text, hashlib.sha256(text.encode()).hexdigest(), "CC0-1.0",
            "https://example.org/source", "TRANSCRIPTION_UNVERIFIED",
            "INGESTED_UNVERIFIED", "TRANSCRIPTION_UNVERIFIED"
        ))
        connection.commit()
        connection.close()
        rows, warning = research.search_local_corpus(self.root, "transcription verified", 5)
        self.assertIsNone(warning)
        self.assertEqual(len(rows), 1)
        analyzed_text, provenance = research.source_text_for_analysis(rows[0], None, self.root)
        self.assertEqual(analyzed_text, text)
        self.assertEqual(provenance["status"], "LOCAL_CHUNK_SHA256_MATCH_TEXT_UNVERIFIED")
        self.assertEqual(provenance["text_verification_status"], "TRANSCRIPTION_UNVERIFIED")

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
                    "exclusion_criteria": ["unrelated topics"], "variables": [],
                    "population_or_system": "study cohort", "setting": "multicenter",
                    "geography": "NOT_REPORTED", "time_horizon": "study period",
                    "generalization_boundary": "limited to reported cohort"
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
            if "Translate only a precise mathematical sub-claim" in system_prompt:
                return {"candidates": [], "not_formalized_reason": "The biomedical finding is empirical and is not a mathematical theorem."}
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
        self.assertEqual([stage["module_id"] for stage in report["methodology_trace"]], ["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"])
        self.assertEqual(report["methodology_trace"][2]["status"], "FALSIFICATION_TESTS_PROPOSED_NOT_EXECUTED")
        self.assertEqual(report["research_brief"]["variables"], [])
        self.assertEqual(report["synthesis"]["hypotheses"][0]["hypothesis_id"], "h1")
        self.assertEqual(report["synthesis"]["falsification_tests"][0]["execution_status"], "PROPOSED_NOT_EXECUTED")
        self.assertFalse(report["model_runtime"]["cloud_fallback_used"])
        self.assertEqual(report["dossier_input"]["evidence"][0]["source_id"], source_id)
        self.assertIsNone(report["dossier_input"]["evidence"][0]["source_chunk_id"])
        self.assertIsNone(report["dossier_input"]["evidence"][0]["source_chunk_sha256"])
        self.assertEqual(report["dossier_input"]["evidence"][0]["outcome"], "Supports")
        self.assertIsNone(report["dossier_input"]["source_package"])
        self.assertIsNone(report["dossier_input"]["source_report_sha256"])
        self.assertIsNone(report["dossier_input"]["bridge_sha256"])
        self.assertIsNone(report["dossier_input"]["candidate_count"])
        self.assertIn("# MIZAN Research Report", report["human_readable_report"])
        self.assertIn("Exact source quote", report["human_readable_report"])
        self.assertEqual(report["epistemic_boundaries"][0].startswith("Search results reflect"), True)
        report_digest = report.pop("report_sha256")
        self.assertEqual(report_digest, hashlib.sha256(research.canonical_json_bytes(report)).hexdigest())

    def test_local_corpus_dossier_link_uses_actual_ledger_chunk_and_keeps_unverified_claim_inconclusive(self):
        chunk_id = "f" * 64
        chunk_sha = "d" * 64
        quote_sha = "e" * 64
        source = {
            "source_id": "ledger-source-1",
            "provider": "MIZAN_LOCAL_CORPUS",
            "title": "Classical physics text",
            "authors": ["Author"],
            "canonical_url": "https://example.org/source",
            "licence_verification": "CC0-1.0",
            "local_chunk_id": chunk_id,
            "local_chunk_sha256": chunk_sha,
            "page_or_folio": "folio 4",
            "text_verification_status": "TRANSCRIPTION_UNVERIFIED",
            "rights_verification": {
                "status": "LOCAL_CHUNK_SHA256_MATCH_TEXT_UNVERIFIED",
                "license": "CC0-1.0",
                "text_verification_status": "TRANSCRIPTION_UNVERIFIED"
            }
        }
        finding = {
            "finding_id": "finding-1",
            "source_id": "ledger-source-1",
            "claim": "The source text states proposition P.",
            "quote": "The source text states proposition P.",
            "quote_sha256": quote_sha,
            "location": "folio 4",
            "relation_to_question": "SUPPORTS"
        }
        synthesis = {
            "hypotheses": [{
                "hypothesis_id": "h1",
                "statement": "Proposition P holds.",
                "premises": [],
                "mechanism": "NOT_ESTABLISHED",
                "supporting_finding_ids": ["finding-1"],
                "refuting_finding_ids": []
            }],
            "evidence_gaps": []
        }
        dossier = research._build_dossier_input(
            "Question about P", "mathematics",
            {
                "normalized_question": "Question about P",
                "population_or_system": "NOT_REPORTED",
                "time_horizon": "NOT_REPORTED",
                "generalization_boundary": "NOT_ESTABLISHED"
            },
            [source], [finding], synthesis, []
        )
        evidence = dossier["evidence"][0]
        self.assertEqual(evidence["source_id"], "ledger-source-1")
        self.assertEqual(evidence["source_chunk_id"], chunk_id)
        self.assertEqual(evidence["source_chunk_sha256"], chunk_sha)
        self.assertEqual(evidence["source_page_or_folio"], "folio 4")
        self.assertEqual(evidence["outcome"], "Inconclusive")

    def test_no_sources_is_unknown_exploration_not_claimed_as_science_disproved(self):
        def fake_call(model, system_prompt, user_payload, schema, timeout_seconds=180):
            if "Normalize the problem" in system_prompt:
                return {
                    "domain_id": "physics", "normalized_question": "Does model X explain observation Y?",
                    "search_query": "model X observation Y", "scope": "review the proposed explanation",
                    "subquestions": [], "inclusion_criteria": [], "exclusion_criteria": [], "variables": [],
                    "population_or_system": "physical system", "setting": "theoretical",
                    "geography": "NOT_APPLICABLE", "time_horizon": "not stated",
                    "generalization_boundary": "not established"
                }
            if "Perform source screening" in system_prompt:
                raise AssertionError("no source means no screening call")
            if "Translate only a precise mathematical sub-claim" in system_prompt:
                return {"candidates": [], "not_formalized_reason": "No source-grounded mathematical proposition was available."}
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



    def test_europe_pmc_jats_original_and_full_derived_text_are_retained_after_rights_checks(self):
        source_text = "A full article paragraph retained after identity and reuse-rights validation. " * 20
        raw_xml = b"<article><body><p>source bytes fixture</p></body></article>"
        responses = [b'{"resultList":{"result":[{"pmcid":"PMC123","doi":"10.1234/example","pmid":"123","isOpenAccess":"Y"}]}}', raw_xml]
        rights = {
            "license_id": "CC-BY-4.0",
            "license_url": "https://creativecommons.org/licenses/by/4.0/",
            "reuse_obligations": "ATTRIBUTION",
            "commercial_reuse_allowed": True,
            "verification_status": "LICENSE_URL_AND_JATS_TEXT_MATCHED_ALLOWLIST"
        }
        adapter = SimpleNamespace(
            API_ROOT="https://www.ebi.ac.uk/europepmc/webservices/rest",
            MAX_METADATA_BYTES=2 * 1024 * 1024,
            MAX_ARTIFACT_BYTES=32 * 1024 * 1024,
            http_get=lambda *_args, **_kwargs: responses.pop(0),
            _validate_metadata=lambda _metadata, _expected: {"verified": True},
            extract_jats_text=lambda _raw: (
                source_text,
                {"pmc": "PMC123", "doi": "10.1234/example", "pmid": "123"},
                rights
            )
        )
        record = {
            "source_id": "EUROPEPMC:MED:123",
            "provider": "EUROPE_PMC",
            "pmcid": "PMC123",
            "doi": "10.1234/example",
            "pmid": "123",
            "open_access_flag": "REPORTED_OPEN_ACCESS"
        }
        extracted, acquisition = research.acquire_europe_pmc_full_text(record, adapter, self.root)
        self.assertEqual(extracted, source_text)
        source_xml_path = self.root / acquisition["source_xml_artifact_path"]
        self.assertEqual(source_xml_path.read_bytes(), raw_xml)
        retained = research.persist_rights_cleared_text(self.root, record["source_id"], extracted, acquisition)
        retained_path = self.root / retained["retained_text_path"]
        self.assertEqual(retained_path.read_text(encoding="utf-8"), source_text)
        self.assertEqual(retained["retained_text_sha256"], hashlib.sha256(source_text.encode()).hexdigest())
        self.assertEqual(retained["artifact_sha256"], hashlib.sha256(raw_xml).hexdigest())

    def test_hypothesis_cannot_relabel_an_inconclusive_or_refuting_finding_as_support(self):
        finding = {
            "finding_id": "f1",
            "relation_to_question": "INCONCLUSIVE"
        }
        with self.assertRaisesRegex(research.ResearchRunError, "non-supporting finding"):
            research._validate_synthesis({
                "synthesis_summary": "summary",
                "hypotheses": [{
                    "hypothesis_id": "h1", "statement": "Hypothesis H",
                    "mechanism": "Unknown", "premises": [],
                    "supporting_finding_ids": ["f1"], "refuting_finding_ids": []
                }],
                "contradictions": [], "evidence_gaps": [],
                "falsification_tests": [], "next_research_steps": [],
                "epistemic_limitations": []
            }, [finding])

    def test_mathematical_formalization_uses_existing_lean_engine_and_binds_hypothesis(self):
        class FakeLoader:
            def create_module(self, spec):
                return None

            def exec_module(self, module):
                class FakeDiscoveryError(ValueError):
                    pass
                module.DiscoveryError = FakeDiscoveryError
                module.validate_problem = lambda value: {
                    "problem_id": value["problem_id"],
                    "domain": value["domain"],
                    "statement": value["statement"],
                    "description": value.get("description", "")
                }
                test_case = self
                def fake_run_discovery(problems, engine_dir, output_path):
                    test_case.assertEqual(len(problems), 1)
                    test_case.assertEqual(problems[0]["statement"], "∀ n : Nat, n ∣ n")
                    return {
                        "input_problem_count": 1,
                        "formally_proven_count": 1,
                        "proof_search_exhausted_count": 0,
                        "unknown_count": 0,
                        "results": [{
                            "problem_id": "math-identity",
                            "statement": "∀ n : Nat, n ∣ n",
                            "status": "FORMALLY_PROVEN",
                            "proof_strategy": "simp",
                            "axiom_dependencies": ["propext"],
                            "source_artifact_path": ".mizan/source.lean"
                        }]
                    }
                module.run_discovery = fake_run_discovery

        fake_spec = research.importlib.machinery.ModuleSpec(
            "mizan_general_mathematical_discovery", FakeLoader()
        )
        output = {
            "candidates": [{
                "problem_id": "math-identity",
                "domain": "number_theory",
                "statement": "∀ n : Nat, n ∣ n",
                "description": "Every natural number divides itself.",
                "related_hypothesis_ids": ["h1"],
                "related_finding_ids": ["f1"]
            }],
            "not_formalized_reason": ""
        }
        with patch.object(research.importlib.util, "spec_from_file_location", return_value=fake_spec):
            result = research.run_mathematical_formalization(
                self.root,
                self.connector(),
                {"domain_id": "mathematics", "normalized_question": "Show self divisibility", "scope": "Natural numbers"},
                [{"finding_id": "f1", "claim": "n divides n"}],
                {"hypotheses": [{"hypothesis_id": "h1", "statement": "Every natural number divides itself."}]},
                lambda *_args, **_kwargs: output
            )
        self.assertEqual(result["status"], "FORMAL_PROOF_SEARCH_COMPLETED")
        self.assertEqual(result["formally_proven_count"], 1)
        self.assertEqual(result["results"][0]["related_hypothesis_ids"], ["h1"])
        self.assertEqual(result["novelty_status"], "NOT_ESTABLISHED_LIBRARY_OR_LITERATURE_NOVELTY_NOT_CHECKED")

    def test_mathematical_formalization_rejects_unknown_finding_references(self):
        class FakeLoader:
            def create_module(self, spec):
                return None

            def exec_module(self, module):
                module.DiscoveryError = ValueError
                module.validate_problem = lambda value: value
                def run_discovery_must_not_run(*_args, **_kwargs):
                    raise AssertionError("invalid reference must fail before Lean")
                module.run_discovery = run_discovery_must_not_run
        fake_spec = research.importlib.machinery.ModuleSpec(
            "mizan_general_mathematical_discovery", FakeLoader()
        )
        with patch.object(research.importlib.util, "spec_from_file_location", return_value=fake_spec):
            with self.assertRaisesRegex(research.ResearchRunError, "unknown finding"):
                research.run_mathematical_formalization(
                    self.root, self.connector(),
                    {"domain_id": "mathematics", "normalized_question": "Q", "scope": "S"},
                    [{"finding_id": "f1", "claim": "A source-grounded mathematical finding"}],
                    {"hypotheses": [{"hypothesis_id": "h1", "statement": "A declared hypothesis"}]},
                    lambda *_args, **_kwargs: {
                        "candidates": [{
                            "problem_id": "invalid", "domain": "general", "statement": "True",
                            "description": "", "related_hypothesis_ids": ["h1"], "related_finding_ids": ["missing"]
                        }],
                        "not_formalized_reason": ""
                    }
                )

    def test_dossier_input_is_not_built_when_model_emits_no_hypotheses(self):
        self.assertEqual(research._build_dossier_input("q", "physics", {}, [], [], {
            "hypotheses": [], "evidence_gaps": []
        }, []), {})


if __name__ == "__main__":
    unittest.main()

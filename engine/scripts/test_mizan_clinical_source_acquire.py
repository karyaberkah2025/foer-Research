from __future__ import annotations

import hashlib
import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).with_name("mizan-clinical-source-acquire.py")
SPEC = importlib.util.spec_from_file_location("mizan_clinical_source_acquire", SCRIPT)
assert SPEC and SPEC.loader
acquire = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(acquire)

PMCID = "PMC1234567"
DOI = "10.5555/mizan.source.1"
PMID = "12345678"
EXACT = "The prespecified primary endpoint was assessed at twelve months."


def metadata(open_access="Y", doi=DOI, pmid=PMID, pmcid=PMCID):
    return {
        "hitCount": 1,
        "resultList": {"result": [{
            "pmcid": pmcid,
            "doi": doi,
            "pmid": pmid,
            "isOpenAccess": open_access,
            "title": "Test primary clinical study",
        }]},
    }


def article_xml(
    *, doi=DOI, pmcid=PMCID, include_license=True,
    license_url="https://creativecommons.org/licenses/by/4.0/",
    license_text="Creative Commons Attribution 4.0 International",
):
    license_xml = (
        f'<permissions><license xlink:href="{license_url}">'
        f'<license-p>{license_text}</license-p>'
        '</license></permissions>'
        if include_license else ""
    )
    return (
        '<article xmlns:xlink="http://www.w3.org/1999/xlink">'
        '<front><article-meta>'
        f'<article-id pub-id-type="pmc">{pmcid}</article-id>'
        f'<article-id pub-id-type="doi">{doi}</article-id>'
        f'<article-id pub-id-type="pmid">{PMID}</article-id>'
        f'{license_xml}'
        '</article-meta></front>'
        '<body><sec><title>Results</title>'
        f'<p>{EXACT}</p>'
        '<sec><title>Safety</title><p>No new safety conclusion is inferred by this fixture.</p></sec>'
        '</sec></body></article>'
    ).encode("utf-8")


def registry():
    return {
        "schema_version": 1,
        "registry_id": "MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1",
        "sources": [{
            "source_id": "study-primary-1",
            "source_type": "PRIMARY_CLINICAL_STUDY",
            "title": "Test primary clinical study",
            "publisher": "Test Journal",
            "url": "https://pubmed.ncbi.nlm.nih.gov/12345678/",
            "full_text_url": "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/",
            "doi": DOI,
            "pmid": PMID,
            "pmcid": PMCID,
        }],
        "diseases": [{"disease_id": "disease-1", "source_ids": ["study-primary-1"]}],
        "targets": [{"target_id": "target-1", "disease_id": "disease-1", "source_ids": ["study-primary-1"]}],
    }



def discovery_payload():
    return {
        "hitCount": 23,
        "resultList": {"result": [
            {
                "source": "MED", "id": "9001", "pmcid": "PMC7654321",
                "doi": DOI, "pmid": PMID, "isOpenAccess": "Y",
                "title": "Open access study", "authorString": "A. Researcher",
                "journalTitle": "Journal of Test Studies", "pubYear": "2026",
                "firstPublicationDate": "2026-01-02",
                "abstractText": "A traceable abstract for automated downstream analysis.",
            },
            {
                "source": "MED", "id": "9002", "pmcid": "", "doi": "",
                "pmid": "87654321", "isOpenAccess": "N",
                "title": "Metadata only study", "abstractText": "No full text access is confirmed.",
            },
        ]},
    }



def crossref_payload():
    return {
        "message": {
            "total-results": 57,
            "items": [{
                "DOI": DOI,
                "title": ["A reproducible cross-disciplinary research result"],
                "author": [{"given": "Ada", "family": "Researcher"}],
                "container-title": ["Journal of Reproducible Science"],
                "publisher": "Example Scholarly Publisher",
                "type": "journal-article",
                "published": {"date-parts": [[2026, 2, 3]]},
                "is-referenced-by-count": 17,
                "abstract": "<jats:p>Provider-deposited abstract text.</jats:p>",
                "license": [{
                    "URL": "https://creativecommons.org/licenses/by/4.0/",
                    "start": {"date-parts": [[2026, 2, 3]]},
                    "delay-in-days": 0,
                    "content-version": "vor",
                }],
                "link": [{
                    "URL": "https://publisher.example/fulltext.xml",
                    "content-type": "application/xml",
                    "content-version": "vor",
                    "intended-application": "text-mining",
                }],
                "relation": {},
            }],
        }
    }


class SourceAcquisitionTests(unittest.TestCase):
    def mocked_http(self, open_access="Y", article=None, meta=None):
        responses = [
            json.dumps(meta or metadata(open_access=open_access)).encode("utf-8"),
            article if article is not None else article_xml(),
        ]
        def fake_get(url, *, accept, max_bytes):
            value = responses.pop(0)
            if len(value) > max_bytes:
                raise AssertionError("test fixture unexpectedly exceeds response limit")
            return value
        return fake_get

    def test_query_discovery_returns_traceable_metadata_without_claiming_eligibility_or_licence(self):
        payload = json.dumps(discovery_payload()).encode("utf-8")
        with patch.object(acquire, "http_get", return_value=payload) as network:
            report = acquire.discover_sources("  breast cancer   immunotherapy  ", page=2, page_size=7)
        self.assertEqual(report["schema_id"], "MIZAN-CLINICAL-SOURCE-DISCOVERY-v1")
        self.assertEqual(report["status"], "SOURCES_DISCOVERED_METADATA_ONLY")
        self.assertEqual(report["query"], "breast cancer immunotherapy")
        self.assertEqual(report["returned_count"], 2)
        self.assertTrue(report["next_page_available"])
        self.assertEqual(len(report["provider_response_sha256"]), 64)
        self.assertEqual(bytes.fromhex(report["provider_response_raw_hex"]), payload)
        self.assertEqual(report["provider_response_bytes"], len(payload))
        self.assertEqual(report["provider_response_sha256"], hashlib.sha256(bytes.fromhex(report["provider_response_raw_hex"])).hexdigest())
        self.assertEqual(report["records"][0]["full_text_availability"], "OPEN_ACCESS_FULL_TEXT_CANDIDATE")
        self.assertEqual(report["records"][0]["licence_verification"], "NOT_VERIFIED_JATS_LICENCE_CHECK_REQUIRED")
        self.assertEqual(report["records"][0]["eligibility_assessment"], "NOT_ASSESSED")
        self.assertEqual(report["records"][1]["full_text_availability"], "METADATA_ONLY_OR_FULL_TEXT_ACCESS_NOT_CONFIRMED")
        self.assertEqual(report["records"][1]["licence_verification"], "NOT_VERIFIED_JATS_LICENCE_CHECK_REQUIRED")
        self.assertEqual(report["records"][0]["doi"], DOI)
        self.assertEqual(report["records"][0]["pmid"], PMID)
        self.assertEqual(network.call_count, 1)
        self.assertIn("page=2", network.call_args.args[0])
        self.assertIn("pageSize=7", network.call_args.args[0])

    def test_discovery_rejects_short_query_and_invalid_pagination_before_network_access(self):
        with patch.object(acquire, "http_get") as network:
            with self.assertRaisesRegex(acquire.AcquisitionError, "3..=512"):
                acquire.discover_sources("  ")
            with self.assertRaisesRegex(acquire.AcquisitionError, "page_size"):
                acquire.discover_sources("cancer research", page_size=101)
            with self.assertRaisesRegex(acquire.AcquisitionError, "page must"):
                acquire.discover_sources("cancer research", page=0)
            network.assert_not_called()

    def test_discovery_rejects_malformed_result_identity_and_duplicate_records(self):
        malformed = {"hitCount": 1, "resultList": {"result": [{"source": "MED", "id": ""}]}}
        with patch.object(acquire, "http_get", return_value=json.dumps(malformed).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "lacks provider identity"):
                acquire.discover_sources("cancer research")
        duplicate = {"hitCount": 2, "resultList": {"result": [
            {"source": "MED", "id": "1"}, {"source": "MED", "id": "1"}]}}
        with patch.object(acquire, "http_get", return_value=json.dumps(duplicate).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "duplicate record identity"):
                acquire.discover_sources("cancer research")

    def test_discovery_rejects_invalid_provider_count_and_result_list(self):
        malformed = {"hitCount": -1, "resultList": {"result": []}}
        with patch.object(acquire, "http_get", return_value=json.dumps(malformed).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "hitCount must be a non-negative integer"):
                acquire.discover_sources("cancer research")
        malformed = {"hitCount": 0, "resultList": "invalid"}
        with patch.object(acquire, "http_get", return_value=json.dumps(malformed).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "requires a resultList object"):
                acquire.discover_sources("cancer research")

    def test_discovery_report_digest_covers_normalized_search_results(self):
        payload = json.dumps(discovery_payload()).encode("utf-8")
        with patch.object(acquire, "http_get", return_value=payload):
            report = acquire.discover_sources("cancer research")
        claimed = report.pop("report_sha256")
        canonical = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
        self.assertEqual(claimed, hashlib.sha256(canonical).hexdigest())

    def test_crossref_discovery_preserves_auditable_metadata_without_claiming_licence_or_eligibility(self):
        payload = json.dumps(crossref_payload()).encode("utf-8")
        with patch.object(acquire, "http_get", return_value=payload) as network:
            report = acquire.discover_crossref_sources("  quantum   gravity  ", page=2, page_size=10)
        self.assertEqual(report["schema_id"], "MIZAN-SCHOLARLY-SOURCE-DISCOVERY-v1")
        self.assertEqual(report["provider"], "CROSSREF")
        self.assertEqual(report["query"], "quantum gravity")
        self.assertEqual(report["offset"], 10)
        self.assertEqual(report["returned_count"], 1)
        self.assertTrue(report["next_page_available"])
        self.assertEqual(report["records"][0]["doi"], DOI)
        self.assertEqual(report["records"][0]["authors"], ["Ada Researcher"])
        self.assertEqual(report["records"][0]["citation_count_reported_by_provider"], 17)
        self.assertEqual(report["records"][0]["licence_verification"], "PROVIDER_METADATA_ONLY_NOT_INDEPENDENTLY_VERIFIED")
        self.assertEqual(report["records"][0]["full_text_access"], "NOT_ESTABLISHED_BY_CROSSREF_METADATA")
        self.assertEqual(report["records"][0]["eligibility_assessment"], "NOT_ASSESSED")
        self.assertEqual(report["records"][0]["licence_metadata"][0]["url"], "https://creativecommons.org/licenses/by/4.0/")
        self.assertEqual(report["records"][0]["full_text_links"][0]["intended_application"], "text-mining")
        self.assertEqual(report["provider_response"], crossref_payload())
        self.assertEqual(report["provider_response_sha256"], hashlib.sha256(payload).hexdigest())
        self.assertEqual(bytes.fromhex(report["provider_response_raw_hex"]), payload)
        self.assertEqual(report["provider_response_bytes"], len(payload))
        self.assertEqual(network.call_count, 1)
        self.assertIn("api.crossref.org/works?", network.call_args.args[0])
        self.assertIn("offset=10", network.call_args.args[0])

    def test_crossref_rejects_invalid_doi_and_duplicate_doi_identity(self):
        invalid = crossref_payload()
        invalid["message"]["items"][0]["DOI"] = "not-a-doi"
        with patch.object(acquire, "http_get", return_value=json.dumps(invalid).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "invalid DOI identity"):
                acquire.discover_crossref_sources("quantum gravity")
        duplicate = crossref_payload()
        duplicate["message"]["items"].append(dict(duplicate["message"]["items"][0], DOI=DOI.upper()))
        with patch.object(acquire, "http_get", return_value=json.dumps(duplicate).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "duplicate DOI identity"):
                acquire.discover_crossref_sources("quantum gravity")

    def test_crossref_rejects_malformed_response_and_out_of_window_pagination(self):
        malformed = {"message": {"total-results": "many", "items": []}}
        with patch.object(acquire, "http_get", return_value=json.dumps(malformed).encode()):
            with self.assertRaisesRegex(acquire.AcquisitionError, "total-results must be a non-negative integer"):
                acquire.discover_crossref_sources("quantum gravity")
        with patch.object(acquire, "http_get") as network:
            with self.assertRaisesRegex(acquire.AcquisitionError, "10000-record window"):
                acquire.discover_crossref_sources("quantum gravity", page=102, page_size=100)
            network.assert_not_called()

    def test_crossref_cli_persists_a_non_overwriting_machine_readable_report(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "crossref-discovery.json"
            stdout = io.StringIO()
            payload = json.dumps(crossref_payload()).encode("utf-8")
            with patch.object(acquire, "http_get", return_value=payload):
                with contextlib.redirect_stdout(stdout):
                    status = acquire.main(["--discover-query", "quantum gravity", "--provider", "crossref", "--output", str(output)])
            self.assertEqual(status, 0)
            report = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(report["provider"], "CROSSREF")
            with patch.object(acquire, "http_get", return_value=payload):
                with contextlib.redirect_stdout(io.StringIO()):
                    rejected = acquire.main(["--discover-query", "quantum gravity", "--provider", "crossref", "--output", str(output)])
            self.assertEqual(rejected, 1)
            self.assertEqual(json.loads(output.read_text(encoding="utf-8"))["provider"], "CROSSREF")

    def test_redirect_handler_rejects_external_host_before_following(self):
        handler = acquire._SameHostHTTPSRedirectHandler("www.ebi.ac.uk")
        request = acquire.urllib.request.Request("https://www.ebi.ac.uk/original")
        with self.assertRaisesRegex(acquire.AcquisitionError, "outside the original HTTPS host"):
            handler.redirect_request(
                request, None, 302, "Found", {},
                "https://attacker.example/collect",
            )
        self.assertEqual(handler.redirect_count, 0)

    def test_redirect_handler_rejects_https_downgrade_and_nonstandard_port(self):
        handler = acquire._SameHostHTTPSRedirectHandler("www.ebi.ac.uk")
        request = acquire.urllib.request.Request("https://www.ebi.ac.uk/original")
        for target in (
            "http://www.ebi.ac.uk/downgrade",
            "https://www.ebi.ac.uk:8443/untrusted-port",
        ):
            with self.subTest(target=target), self.assertRaises(acquire.AcquisitionError):
                handler.redirect_request(request, None, 302, "Found", {}, target)
        self.assertEqual(handler.redirect_count, 0)

    def test_redirect_handler_bounds_same_host_redirect_chain(self):
        handler = acquire._SameHostHTTPSRedirectHandler("www.ebi.ac.uk", max_redirects=2)
        request = acquire.urllib.request.Request("https://www.ebi.ac.uk/original")
        for index in range(2):
            redirected = handler.redirect_request(
                request, None, 302, "Found", {},
                f"https://www.ebi.ac.uk/redirect-{index}",
            )
            self.assertEqual(redirected.full_url, f"https://www.ebi.ac.uk/redirect-{index}")
        with self.assertRaisesRegex(acquire.AcquisitionError, "redirect limit"):
            handler.redirect_request(
                request, None, 302, "Found", {},
                "https://www.ebi.ac.uk/redirect-overflow",
            )

    def test_acquires_jats_and_writes_verifiable_local_artifacts(self):
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "source-packet"
            with patch.object(acquire, "http_get", side_effect=self.mocked_http()):
                manifest = acquire.acquire_source(
                    registry(), "study-primary-1", "disease-1", "target-1", output
                )
            raw = (output / "source.xml").read_bytes()
            text = (output / "extracted.txt").read_bytes()
            packet = json.loads((output / "source-packet.json").read_text())
            self.assertEqual(manifest["status"], "SOURCE_ACQUIRED_OPEN_ACCESS_LICENSE_LOCATED_TEXT_EXTRACTED_READY_FOR_AUTOMATED_ANALYSIS")
            self.assertNotIn("human_review_status", manifest)
            self.assertEqual(manifest["artifact"]["sha256"], hashlib.sha256(raw).hexdigest())
            self.assertEqual(manifest["extracted_text"]["sha256"], hashlib.sha256(text).hexdigest())
            self.assertEqual(packet["rights_basis"], "VERIFIED_OPEN_REUSE_LICENSE")
            self.assertEqual(packet["license_id"], "CC-BY-4.0")
            self.assertEqual(packet["reuse_obligations"], "ATTRIBUTION")
            self.assertTrue(packet["commercial_reuse_allowed"])
            self.assertEqual(manifest["reuse_rights"]["verification_status"], "LICENSE_URL_AND_JATS_TEXT_MATCHED_ALLOWLIST")
            self.assertEqual(packet["excerpts"], [])
            self.assertEqual(packet["artifact_format"], "PMC_JATS_XML")
            self.assertEqual(manifest["source_authentication_status"], "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN")
            self.assertEqual(manifest["extraction_fidelity_status"], "NOT_INDEPENDENTLY_VERIFIED")
            self.assertIn(EXACT, text.decode("utf-8"))

    def test_human_supplied_excerpt_link_is_preserved_and_checked_exactly_once(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            excerpt_file = root / "excerpts.json"
            excerpt_file.write_text(json.dumps([{
                "excerpt_id": "excerpt-1",
                "claim_id": "claim-1",
                "location": "Results",
                "exact_text": EXACT,
            }]))
            with patch.object(acquire, "http_get", side_effect=self.mocked_http()):
                manifest = acquire.acquire_source(
                    registry(), "study-primary-1", "disease-1", "target-1",
                    root / "out", excerpt_file
                )
            packet = json.loads((root / "out/source-packet.json").read_text())
            self.assertEqual(packet["excerpts"][0]["exact_text"], EXACT)
            self.assertEqual(manifest["packet"]["excerpt_count"], 1)

    def test_non_open_access_article_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(acquire, "http_get", side_effect=self.mocked_http(open_access="N")):
                with self.assertRaisesRegex(acquire.AcquisitionError, "does not mark this record as Open Access"):
                    acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out")

    def test_jats_doi_mismatch_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(acquire, "http_get", side_effect=self.mocked_http(article=article_xml(doi="10.9999/wrong"))):
                with self.assertRaisesRegex(acquire.AcquisitionError, "JATS article doi identity mismatch"):
                    acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out")

    def test_noncommercial_no_derivatives_and_unknown_licences_are_rejected(self):
        unsupported = [
            ("https://creativecommons.org/licenses/by-nc/4.0/", "Creative Commons Attribution-NonCommercial 4.0 International"),
            ("https://creativecommons.org/licenses/by-nd/4.0/", "Creative Commons Attribution-NoDerivatives 4.0 International"),
            ("https://publisher.example/all-rights-reserved/", "All rights reserved"),
            ("https://creativecommons.org/publicdomain/mark/1.0/", "Public Domain Mark 1.0"),
        ]
        for license_url, license_text in unsupported:
            with self.subTest(license_url=license_url), tempfile.TemporaryDirectory() as temp:
                article = article_xml(license_url=license_url, license_text=license_text)
                with patch.object(acquire, "http_get", side_effect=self.mocked_http(article=article)):
                    with self.assertRaisesRegex(acquire.AcquisitionError, "not on the commercial reuse allowlist"):
                        acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out")

    def test_jats_licence_url_and_text_must_agree(self):
        article = article_xml(license_text="Creative Commons Attribution 3.0 Unported")
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(acquire, "http_get", side_effect=self.mocked_http(article=article)):
                with self.assertRaisesRegex(acquire.AcquisitionError, "URL/text mismatch"):
                    acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out")

    def test_jats_without_explicit_license_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(acquire, "http_get", side_effect=self.mocked_http(article=article_xml(include_license=False))):
                with self.assertRaisesRegex(acquire.AcquisitionError, "no explicit licence element"):
                    acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out")

    def test_missing_claim_excerpt_is_never_invented(self):
        with tempfile.TemporaryDirectory() as temp:
            with patch.object(acquire, "http_get", side_effect=self.mocked_http()):
                manifest = acquire.acquire_source(
                    registry(), "study-primary-1", "disease-1", "target-1", Path(temp) / "out"
                )
            packet = json.loads((Path(temp) / "out/source-packet.json").read_text())
            self.assertEqual(packet["excerpts"], [])
            self.assertEqual(manifest["packet"]["excerpt_count"], 0)

    def test_registry_link_mismatch_is_rejected_before_network_access(self):
        value = registry()
        value["targets"][0]["source_ids"] = []
        with patch.object(acquire, "http_get") as network:
            with tempfile.TemporaryDirectory() as temp:
                with self.assertRaisesRegex(acquire.AcquisitionError, "linked to both disease and target"):
                    acquire.acquire_source(value, "study-primary-1", "disease-1", "target-1", Path(temp) / "out")
            network.assert_not_called()

    def test_existing_output_directory_is_not_overwritten_implicitly(self):
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "out"
            output.mkdir()
            (output / "keep.txt").write_text("preserve")
            with patch.object(acquire, "http_get", side_effect=self.mocked_http()):
                with self.assertRaisesRegex(acquire.AcquisitionError, "output directory is not empty"):
                    acquire.acquire_source(registry(), "study-primary-1", "disease-1", "target-1", output)
            self.assertEqual((output / "keep.txt").read_text(), "preserve")

    def test_only_registry_bound_pmcid_is_used(self):
        value = registry()
        value["sources"][0]["pmcid"] = "../../example.com"
        with patch.object(acquire, "http_get") as network:
            with tempfile.TemporaryDirectory() as temp:
                with self.assertRaisesRegex(acquire.AcquisitionError, "canonical PMC"):
                    acquire.acquire_source(value, "study-primary-1", "disease-1", "target-1", Path(temp) / "out")
            network.assert_not_called()


if __name__ == "__main__":
    unittest.main()

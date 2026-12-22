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


def article_xml(*, doi=DOI, pmcid=PMCID, include_license=True):
    license_xml = (
        '<permissions><license xlink:href="https://creativecommons.org/licenses/by/4.0/">'
        '<license-p>Creative Commons Attribution 4.0 International</license-p>'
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
            self.assertEqual(packet["rights_basis"], "OPEN_ACCESS_LICENSE")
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

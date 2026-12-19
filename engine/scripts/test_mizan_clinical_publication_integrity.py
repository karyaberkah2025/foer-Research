from __future__ import annotations

import importlib.util
import json
import unittest
from pathlib import Path
from unittest.mock import patch
from urllib.error import URLError

SCRIPT = Path(__file__).with_name("mizan-clinical-publication-integrity.py")
SPEC = importlib.util.spec_from_file_location("mizan_publication_integrity", SCRIPT)
assert SPEC and SPEC.loader
integrity = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(integrity)

DOI = "10.5555/example.2026"
PMID = "12345678"


def registry():
    return {"sources": [{
        "source_id": "primary-1",
        "source_type": "PRIMARY_CLINICAL_STUDY",
        "doi": DOI,
        "pmid": PMID,
    }]}


def crossref(relation=None):
    return json.dumps({"message": {"DOI": DOI, "relation": relation or {}}}).encode()


def pubmed(ref_type=None):
    correction = ""
    if ref_type:
        correction = (
            '<CommentsCorrectionsList><CommentsCorrections RefType="' + ref_type + '">'
            '<PMID Version="1">87654321</PMID></CommentsCorrections></CommentsCorrectionsList>'
        )
    return (
        '<PubmedArticleSet><PubmedArticle><MedlineCitation>'
        f'<PMID>{PMID}</PMID>{correction}'
        '</MedlineCitation></PubmedArticle></PubmedArticleSet>'
    ).encode()


class PublicationIntegrityTests(unittest.TestCase):
    def run_check(self, crossref_bytes=None, pubmed_bytes=None):
        values = [crossref_bytes or crossref(), pubmed_bytes or pubmed()]
        def fake_get(url, *, accept):
            return values.pop(0)
        with patch.object(integrity, "http_get", side_effect=fake_get):
            return integrity.check_source(registry(), "primary-1")

    def test_clean_registry_cross_check_is_not_claimed_as_proof_of_no_retraction(self):
        report = self.run_check()
        self.assertEqual(report["status"], "NO_RELATION_FOUND_IN_CHECKED_REGISTRIES_NOT_PROOF_OF_NO_RETRACTION")
        self.assertEqual(report["services"]["crossref"]["status"], "IDENTITY_MATCHED")
        self.assertEqual(report["services"]["pubmed"]["status"], "IDENTITY_MATCHED")
        self.assertTrue(report["human_review_required"])

    def test_crossref_retraction_relation_requires_human_review(self):
        report = self.run_check(crossref_bytes=crossref({
            "is-retracted-by": [{"id-type": "doi", "id": "10.5555/retraction.1"}]
        }))
        self.assertEqual(report["status"], "CORRECTION_OR_RETRACTION_RELATION_REQUIRES_HUMAN_REVIEW")
        self.assertEqual(report["findings"][0]["relation_type"], "is-retracted-by")

    def test_pubmed_erratum_relation_is_preserved(self):
        report = self.run_check(pubmed_bytes=pubmed("ErratumFor"))
        self.assertEqual(report["status"], "CORRECTION_OR_RETRACTION_RELATION_REQUIRES_HUMAN_REVIEW")
        self.assertEqual(report["findings"][0]["relation_type"], "ErratumFor")

    def test_crossref_doi_identity_mismatch_is_unverified(self):
        wrong = json.dumps({"message": {"DOI": "10.9999/not-this-paper", "relation": {}}}).encode()
        report = self.run_check(crossref_bytes=wrong)
        self.assertEqual(report["status"], "PUBLICATION_STATUS_UNVERIFIED")
        self.assertEqual(report["services"]["crossref"]["status"], "UNVERIFIED")

    def test_pubmed_pmid_identity_mismatch_is_unverified(self):
        wrong = pubmed().replace(PMID.encode(), b"99999999")
        report = self.run_check(pubmed_bytes=wrong)
        self.assertEqual(report["status"], "PUBLICATION_STATUS_UNVERIFIED")

    def test_network_failure_never_becomes_clean_status(self):
        with patch.object(integrity, "http_get", side_effect=[URLError("offline"), pubmed()]):
            report = integrity.check_source(registry(), "primary-1")
        self.assertEqual(report["status"], "PUBLICATION_STATUS_UNVERIFIED")

    def test_non_primary_or_invalid_registry_record_is_rejected(self):
        value = registry()
        value["sources"][0]["source_type"] = "REVIEW"
        with self.assertRaisesRegex(integrity.IntegrityCheckError, "PRIMARY_CLINICAL_STUDY"):
            integrity.load_registered_source(value, "primary-1")

    def test_duplicate_source_id_is_rejected(self):
        value = registry()
        value["sources"].append(value["sources"][0].copy())
        with self.assertRaisesRegex(integrity.IntegrityCheckError, "exactly one"):
            integrity.load_registered_source(value, "primary-1")


if __name__ == "__main__":
    unittest.main()

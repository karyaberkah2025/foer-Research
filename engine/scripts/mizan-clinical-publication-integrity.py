#!/usr/bin/env python3
"""Cross-check registered clinical publication correction/retraction metadata.

This tool reports registry metadata, not publisher authenticity or scientific validity.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

MAX_RESPONSE_BYTES = 2_000_000
TIMEOUT_SECONDS = 20
CROSSREF_API = "https://api.crossref.org/works/"
PUBMED_EFETCH = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi"


class IntegrityCheckError(ValueError):
    pass


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def http_get(url: str, *, accept: str) -> bytes:
    request = urllib.request.Request(
        url,
        headers={"Accept": accept, "User-Agent": "MIZAN-Research-Integrity/1.0 (source metadata check)"},
    )
    with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:
        if response.status != 200:
            raise IntegrityCheckError(f"metadata service returned HTTP {response.status}")
        raw = response.read(MAX_RESPONSE_BYTES + 1)
    if len(raw) > MAX_RESPONSE_BYTES:
        raise IntegrityCheckError("metadata response exceeds configured size limit")
    return raw


def load_registered_source(registry: dict[str, Any], source_id: str) -> dict[str, Any]:
    sources = registry.get("sources")
    if not isinstance(sources, list):
        raise IntegrityCheckError("registry requires sources array")
    matches = [row for row in sources if isinstance(row, dict) and row.get("source_id") == source_id]
    if len(matches) != 1:
        raise IntegrityCheckError("source_id must resolve to exactly one registry source")
    source = matches[0]
    if source.get("source_type") != "PRIMARY_CLINICAL_STUDY":
        raise IntegrityCheckError("publication integrity check requires PRIMARY_CLINICAL_STUDY")
    doi = source.get("doi")
    pmid = source.get("pmid")
    if not isinstance(doi, str) or not re.fullmatch(r"10\.\d{4,9}/\S+", doi.strip(), re.I):
        raise IntegrityCheckError("registered source requires a canonical DOI")
    if not isinstance(pmid, (str, int)) or not re.fullmatch(r"\d{1,12}", str(pmid)):
        raise IntegrityCheckError("registered source requires a numeric PMID")
    return source


def crossref_relations(payload: bytes, expected_doi: str) -> dict[str, Any]:
    try:
        body = json.loads(payload)
        message = body["message"]
        returned_doi = str(message["DOI"]).casefold()
    except (ValueError, KeyError, TypeError) as exc:
        raise IntegrityCheckError(f"invalid Crossref response: {exc}") from exc
    if returned_doi != expected_doi.casefold():
        raise IntegrityCheckError("Crossref DOI identity mismatch")
    relation = message.get("relation") or {}
    update_to = message.get("update-to") or []
    if not isinstance(relation, dict) or not isinstance(update_to, list):
        raise IntegrityCheckError("Crossref correction/retraction metadata has an invalid shape")
    findings = []
    for relation_type, entries in relation.items():
        if not isinstance(entries, list):
            continue
        for entry in entries:
            if isinstance(entry, dict):
                findings.append({
                    "relation_type": str(relation_type),
                    "identifier": entry.get("id"),
                    "identifier_type": entry.get("id-type"),
                })
    for entry in update_to:
        if isinstance(entry, dict):
            findings.append({
                "relation_type": "update-to",
                "update_type": entry.get("type"),
                "identifier": entry.get("DOI"),
            })
    return {"returned_doi": message["DOI"], "findings": findings}


def pubmed_relations(payload: bytes, expected_pmid: str) -> dict[str, Any]:
    try:
        root = ET.fromstring(payload)
    except ET.ParseError as exc:
        raise IntegrityCheckError(f"invalid PubMed XML response: {exc}") from exc
    articles = root.findall(".//PubmedArticle")
    if len(articles) != 1:
        raise IntegrityCheckError("PubMed response must contain exactly one article")
    returned_pmid = articles[0].findtext(".//PMID")
    if returned_pmid != expected_pmid:
        raise IntegrityCheckError("PubMed PMID identity mismatch")
    findings = []
    for item in articles[0].findall(".//CommentsCorrectionsList/CommentsCorrections"):
        findings.append({
            "relation_type": item.attrib.get("RefType", "UNSPECIFIED"),
            "pmid": item.findtext("PMID"),
            "note": item.findtext("Note"),
        })
    return {"returned_pmid": returned_pmid, "findings": findings}


def check_source(registry: dict[str, Any], source_id: str) -> dict[str, Any]:
    source = load_registered_source(registry, source_id)
    doi = source["doi"].strip()
    pmid = str(source["pmid"])
    crossref_url = CROSSREF_API + urllib.parse.quote(doi, safe="/")
    pubmed_url = PUBMED_EFETCH + "?" + urllib.parse.urlencode({
        "db": "pubmed", "id": pmid, "retmode": "xml"
    })
    checked_at = dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat()
    services = {}
    errors = []
    for name, url, accept, parser, identity in (
        ("crossref", crossref_url, "application/json", crossref_relations, doi),
        ("pubmed", pubmed_url, "application/xml", pubmed_relations, pmid),
    ):
        try:
            raw = http_get(url, accept=accept)
            parsed = parser(raw, identity)
            services[name] = {
                "status": "IDENTITY_MATCHED",
                "response_sha256": sha256(raw),
                "response_bytes": len(raw),
                **parsed,
            }
        except (IntegrityCheckError, urllib.error.URLError, TimeoutError, OSError) as exc:
            errors.append(f"{name}: {exc}")
            services[name] = {"status": "UNVERIFIED", "error": str(exc)}

    findings = [
        {"registry": name, **finding}
        for name, result in services.items()
        for finding in result.get("findings", [])
    ]
    if errors:
        status = "PUBLICATION_STATUS_UNVERIFIED"
    elif findings:
        status = "CORRECTION_OR_RETRACTION_RELATION_REQUIRES_HUMAN_REVIEW"
    else:
        status = "NO_RELATION_FOUND_IN_CHECKED_REGISTRIES_NOT_PROOF_OF_NO_RETRACTION"
    return {
        "schema_id": "MIZAN-PUBLICATION-INTEGRITY-CHECK-v1",
        "schema_version": 1,
        "source_id": source_id,
        "registered_doi": doi,
        "registered_pmid": pmid,
        "checked_at_utc": checked_at,
        "status": status,
        "services": services,
        "findings": findings,
        "human_review_required": True,
        "epistemic_limits": [
            "Registry metadata is not publisher authentication or a complete guarantee that no correction/retraction exists.",
            "A metadata relation requires human interpretation; it is not automatically a reason to discard a study.",
            "Service failure or identity mismatch is UNVERIFIED, never a clean publication-status result.",
            "This check does not assess study methods, risk of bias, results, or clinical efficacy/safety.",
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--registry", required=True, type=Path)
    parser.add_argument("--source-id", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args(argv)
    try:
        registry = json.loads(args.registry.read_text(encoding="utf-8"))
        report = check_source(registry, args.source_id)
        encoded = (json.dumps(report, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("xb") as handle:
            handle.write(encoded)
        print(json.dumps({
            "status": report["status"],
            "output": str(args.output),
            "report_sha256": sha256(encoded),
        }, indent=2))
        return 0 if report["status"] != "PUBLICATION_STATUS_UNVERIFIED" else 1
    except (IntegrityCheckError, OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"publication integrity check failed: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())

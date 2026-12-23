#!/usr/bin/env python3
"""Acquire and preserve licensed primary clinical sources from Europe PMC.

Network acquisition is an explicit intake operation. All downstream source
verification and research analysis remain local/offline. This tool does not
authenticate the publisher, verify extraction fidelity, interpret outcomes,
or create clinical conclusions.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

API_ROOT = "https://www.ebi.ac.uk/europepmc/webservices/rest"
USER_AGENT = "MIZAN-Scientific-Discovery-Engine/1.0 (open-access-source-acquisition)"
MAX_METADATA_BYTES = 2 * 1024 * 1024
MAX_ARTIFACT_BYTES = 32 * 1024 * 1024
MAX_EXTRACTED_BYTES = 48 * 1024 * 1024
PMCID_RE = re.compile(r"^PMC[0-9]+$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
SCHEMA_ID = "MIZAN-CLINICAL-SOURCE-ACQUISITION-v1"
PACKET_REGISTRY_ID = "MIZAN-CLINICAL-SOURCE-PACKET-v1"

REUSE_LICENSES = {
    "https://creativecommons.org/licenses/by/4.0/": ("CC-BY-4.0", "ATTRIBUTION", ("creative commons", "attribution 4.0")),
    "https://creativecommons.org/licenses/by/3.0/": ("CC-BY-3.0", "ATTRIBUTION", ("creative commons", "attribution 3.0")),
    "https://creativecommons.org/licenses/by/2.0/": ("CC-BY-2.0", "ATTRIBUTION", ("creative commons", "attribution 2.0")),
    "https://creativecommons.org/licenses/by-sa/4.0/": ("CC-BY-SA-4.0", "ATTRIBUTION_AND_SHARE_ALIKE", ("creative commons", "attribution-sharealike 4.0")),
    "https://creativecommons.org/licenses/by-sa/3.0/": ("CC-BY-SA-3.0", "ATTRIBUTION_AND_SHARE_ALIKE", ("creative commons", "attribution-sharealike 3.0")),
    "https://creativecommons.org/publicdomain/zero/1.0/": ("CC0-1.0", "NO_ATTRIBUTION_REQUIRED_BY_LICENSE", ("cc0", "1.0")),
}




class AcquisitionError(ValueError):
    """Source acquisition failed a provenance or integrity requirement."""


class _SameHostHTTPSRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Reject unsafe redirects before urllib can issue the redirected request."""

    def __init__(self, original_host: str, *, max_redirects: int = 3) -> None:
        super().__init__()
        self.original_host = original_host.lower()
        self.max_redirects = max_redirects
        self.redirect_count = 0

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        target = urllib.parse.urlparse(newurl)
        try:
            target_port = target.port
        except ValueError as error:
            raise AcquisitionError("scholarly provider redirect has an invalid port") from error
        if (
            target.scheme != "https"
            or target.hostname is None
            or target.hostname.lower() != self.original_host
            or target.username is not None
            or target.password is not None
            or target_port not in (None, 443)
        ):
            raise AcquisitionError(
                "refusing scholarly provider redirect outside the original HTTPS host"
            )
        self.redirect_count += 1
        if self.redirect_count > self.max_redirects:
            raise AcquisitionError("scholarly provider exceeded the redirect limit")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()



def discover_sources(query: str, *, page: int = 1, page_size: int = 25) -> dict[str, Any]:
    """Search Europe PMC and return provenance-bound metadata candidates.

    This is discovery only: an Open Access flag is not a verified licence,
    metadata is not eligibility, and no clinical appraisal is inferred.
    """
    normalized_query = " ".join(str(query).split())
    if len(normalized_query) < 3 or len(normalized_query) > 512:
        raise AcquisitionError("discovery query must contain 3..=512 non-whitespace characters")
    if any(ord(char) < 32 for char in normalized_query):
        raise AcquisitionError("discovery query contains unsupported control characters")
    if not isinstance(page, int) or isinstance(page, bool) or not 1 <= page <= 1000:
        raise AcquisitionError("discovery page must be an integer from 1 to 1000")
    if not isinstance(page_size, int) or isinstance(page_size, bool) or not 1 <= page_size <= 100:
        raise AcquisitionError("discovery page_size must be an integer from 1 to 100")

    params = urllib.parse.urlencode({
        "query": normalized_query,
        "format": "json",
        "resultType": "core",
        "pageSize": str(page_size),
        "page": str(page),
    })
    endpoint = f"{API_ROOT}/search?{params}"
    raw = http_get(endpoint, accept="application/json", max_bytes=MAX_METADATA_BYTES)
    try:
        payload = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise AcquisitionError(f"Europe PMC discovery response is not valid UTF-8 JSON: {error}") from error
    if not isinstance(payload, dict):
        raise AcquisitionError("Europe PMC discovery response must be a JSON object")
    result_list = payload.get("resultList")
    if not isinstance(result_list, dict):
        raise AcquisitionError("Europe PMC discovery response requires a resultList object")
    results = result_list.get("result", [])
    if not isinstance(results, list):
        raise AcquisitionError("Europe PMC discovery resultList.result must be an array")
    if len(results) > page_size:
        raise AcquisitionError("Europe PMC returned more records than the requested page size")
    hit_count = payload.get("hitCount", 0)
    if isinstance(hit_count, bool) or not re.fullmatch(r"\d+", str(hit_count)):
        raise AcquisitionError("Europe PMC hitCount must be a non-negative integer")
    total_results = int(hit_count)
    if total_results < 0:
        raise AcquisitionError("Europe PMC hitCount must be non-negative")

    records = []
    identities = set()
    for index, row in enumerate(results, 1):
        if not isinstance(row, dict):
            raise AcquisitionError(f"Europe PMC discovery result #{index} must be an object")
        provider = str(row.get("source") or "").strip().upper()
        provider_id = str(row.get("id") or "").strip()
        if not provider or not provider_id:
            raise AcquisitionError(f"Europe PMC discovery result #{index} lacks provider identity")
        identity = (provider, provider_id)
        if identity in identities:
            raise AcquisitionError(f"Europe PMC discovery returned duplicate record identity {provider}:{provider_id}")
        identities.add(identity)

        pmcid_value = str(row.get("pmcid") or "").strip().upper()
        pmcid = pmcid_value if PMCID_RE.fullmatch(pmcid_value) else None
        doi_value = str(row.get("doi") or "").strip()
        doi = doi_value if re.fullmatch(r"10\.\d{4,9}/\S+", doi_value, re.IGNORECASE) else None
        pmid_value = str(row.get("pmid") or "").strip()
        pmid = pmid_value if re.fullmatch(r"\d{1,12}", pmid_value) else None
        open_access = str(row.get("isOpenAccess") or "").strip().upper() in {"Y", "TRUE"}
        has_open_access_full_text_candidate = bool(pmcid and open_access)
        records.append({
            "source_id": f"EUROPEPMC:{provider}:{provider_id}",
            "provider": "EUROPE_PMC",
            "provider_record_id": provider_id,
            "provider_source": provider,
            "title": " ".join(str(row.get("title") or "").split()),
            "authors": " ".join(str(row.get("authorString") or "").split()),
            "journal": " ".join(str(row.get("journalTitle") or "").split()),
            "publication_date": str(row.get("firstPublicationDate") or "").strip() or None,
            "publication_year": str(row.get("pubYear") or "").strip() or None,
            "doi": doi,
            "pmid": pmid,
            "pmcid": pmcid,
            "abstract": " ".join(str(row.get("abstractText") or "").split()),
            "canonical_url": f"https://europepmc.org/article/MED/{pmid}" if pmid else (
                f"https://europepmc.org/articles/{pmcid}" if pmcid else None
            ),
            "open_access_flag": "REPORTED_OPEN_ACCESS" if open_access else "NOT_REPORTED_OPEN_ACCESS",
            "full_text_availability": (
                "OPEN_ACCESS_FULL_TEXT_CANDIDATE" if has_open_access_full_text_candidate
                else "METADATA_ONLY_OR_FULL_TEXT_ACCESS_NOT_CONFIRMED"
            ),
            "licence_verification": "NOT_VERIFIED_JATS_LICENCE_CHECK_REQUIRED",
            "eligibility_assessment": "NOT_ASSESSED",
            "risk_of_bias_assessment": "NOT_ASSESSED",
            "clinical_interpretation": "NOT_PERFORMED",
        })

    retrieved_at = datetime.now(timezone.utc).replace(microsecond=0).isoformat()
    report = {
        "schema_id": "MIZAN-CLINICAL-SOURCE-DISCOVERY-v1",
        "schema_version": 1,
        "status": "SOURCES_DISCOVERED_METADATA_ONLY" if records else "NO_RESULTS",
        "provider": "EUROPE_PMC",
        "query": normalized_query,
        "page": page,
        "page_size": page_size,
        "total_results_reported_by_provider": total_results,
        "returned_count": len(records),
        "next_page_available": page * page_size < total_results,
        "retrieved_at_utc": retrieved_at,
        "search_endpoint": endpoint,
        "provider_response_bytes": len(raw),
        "provider_response_sha256": sha256(raw),
        "provider_response_raw_hex": raw.hex(),
        "provider_response": payload,
        "records": records,
        "epistemic_limits": [
            "Search coverage is limited to Europe PMC and does not establish that all relevant studies were found.",
            "Provider metadata and Open Access flags are discovery signals, not independent source authentication or a verified reuse licence.",
            "A source must pass the existing DOI/PMID/PMCID identity and JATS licence checks before its full text is acquired.",
            "Eligibility, study design suitability, risk of bias, effect estimates, and clinical meaning are NOT_ASSESSED by discovery.",
            "An empty result is not proof that no relevant research exists.",
        ],
    }
    canonical = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    report["report_sha256"] = sha256(canonical)
    return report


def discover_crossref_sources(query: str, *, page: int = 1, page_size: int = 25) -> dict[str, Any]:
    """Search Crossref's cross-disciplinary scholarly metadata corpus."""
    normalized_query = " ".join(str(query).split())
    if len(normalized_query) < 3 or len(normalized_query) > 512:
        raise AcquisitionError("discovery query must contain 3..=512 non-whitespace characters")
    if any(ord(char) < 32 for char in normalized_query):
        raise AcquisitionError("discovery query contains unsupported control characters")
    if not isinstance(page, int) or isinstance(page, bool) or page < 1:
        raise AcquisitionError("Crossref discovery page must be a positive integer")
    if not isinstance(page_size, int) or isinstance(page_size, bool) or not 1 <= page_size <= 100:
        raise AcquisitionError("Crossref discovery page_size must be an integer from 1 to 100")
    offset = (page - 1) * page_size
    if offset > 10_000:
        raise AcquisitionError("Crossref offset exceeds the supported 10000-record window; narrow the query")
    params = urllib.parse.urlencode({
        "query.bibliographic": normalized_query, "rows": str(page_size), "offset": str(offset),
        "select": "DOI,title,author,container-title,publisher,type,published,issued,URL,is-referenced-by-count,abstract,license,link,relation",
    })
    endpoint = f"https://api.crossref.org/works?{params}"
    raw = http_get(endpoint, accept="application/json", max_bytes=MAX_METADATA_BYTES)
    try:
        payload = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise AcquisitionError(f"Crossref discovery response is not valid UTF-8 JSON: {error}") from error
    if not isinstance(payload, dict) or not isinstance(payload.get("message"), dict):
        raise AcquisitionError("Crossref discovery response requires a message object")
    message = payload["message"]
    items, total = message.get("items"), message.get("total-results")
    if not isinstance(items, list) or len(items) > page_size:
        raise AcquisitionError("Crossref message.items must be an array within the requested page size")
    if isinstance(total, bool) or not isinstance(total, int) or total < 0:
        raise AcquisitionError("Crossref total-results must be a non-negative integer")

    records, seen = [], set()
    for index, row in enumerate(items, 1):
        if not isinstance(row, dict):
            raise AcquisitionError(f"Crossref result #{index} must be an object")
        doi = str(row.get("DOI") or "").strip()
        if not re.fullmatch(r"10\.\d{4,9}/\S+", doi, re.IGNORECASE):
            raise AcquisitionError(f"Crossref result #{index} has an invalid DOI identity")
        if doi.casefold() in seen:
            raise AcquisitionError(f"Crossref returned duplicate DOI identity: {doi}")
        seen.add(doi.casefold())
        titles, journals = row.get("title") or [], row.get("container-title") or []
        authors, licenses = row.get("author") or [], row.get("license") or []
        links, relations = row.get("link") or [], row.get("relation") or {}
        if not all(isinstance(value, list) for value in (titles, journals, authors, licenses, links)) or not isinstance(relations, dict):
            raise AcquisitionError(f"Crossref result #{index} has malformed metadata arrays")
        author_names = []
        for author in authors:
            if not isinstance(author, dict):
                raise AcquisitionError(f"Crossref result #{index} has malformed author metadata")
            name = " ".join(part for part in (str(author.get("given") or "").strip(), str(author.get("family") or "").strip()) if part)
            if name:
                author_names.append(name)
        license_rows = []
        for item in licenses:
            if not isinstance(item, dict):
                raise AcquisitionError(f"Crossref result #{index} has malformed licence metadata")
            url = str(item.get("URL") or "").strip()
            license_rows.append({"url": url if url.startswith("https://") else None,
                                 "start": item.get("start"), "delay_in_days": item.get("delay-in-days"),
                                 "content_version": item.get("content-version")})
        full_text_links = []
        for item in links:
            if not isinstance(item, dict):
                raise AcquisitionError(f"Crossref result #{index} has malformed full-text link metadata")
            url = str(item.get("URL") or "").strip()
            if url.startswith("https://"):
                full_text_links.append({"url": url, "content_type": item.get("content-type"),
                                        "content_version": item.get("content-version"),
                                        "intended_application": item.get("intended-application")})
        cited_by = row.get("is-referenced-by-count", 0)
        if isinstance(cited_by, bool) or not isinstance(cited_by, int) or cited_by < 0:
            raise AcquisitionError(f"Crossref result #{index} has an invalid citation count")
        publication = row.get("published") or row.get("issued") or {}
        date_parts = publication.get("date-parts") if isinstance(publication, dict) else None
        if date_parts is not None and not isinstance(date_parts, list):
            raise AcquisitionError(f"Crossref result #{index} has malformed publication date parts")
        records.append({
            "source_id": f"CROSSREF:DOI:{doi}", "provider": "CROSSREF", "doi": doi,
            "title": " ".join(str(value) for value in titles if isinstance(value, str)).strip(),
            "authors": author_names,
            "journal": " ".join(str(value) for value in journals if isinstance(value, str)).strip(),
            "publisher": " ".join(str(row.get("publisher") or "").split()),
            "work_type": str(row.get("type") or "").strip() or None,
            "publication_date_parts": date_parts,
            "canonical_url": "https://doi.org/" + urllib.parse.quote(doi, safe="/"),
            "abstract_raw": row.get("abstract"), "citation_count_reported_by_provider": cited_by,
            "licence_metadata": license_rows, "full_text_links": full_text_links,
            "licence_verification": "PROVIDER_METADATA_ONLY_NOT_INDEPENDENTLY_VERIFIED",
            "full_text_access": "NOT_ESTABLISHED_BY_CROSSREF_METADATA",
            "eligibility_assessment": "NOT_ASSESSED", "risk_of_bias_assessment": "NOT_ASSESSED",
            "scientific_interpretation": "NOT_PERFORMED", "provider_relations": relations,
        })
    report = {
        "schema_id": "MIZAN-SCHOLARLY-SOURCE-DISCOVERY-v1", "schema_version": 1,
        "status": "SOURCES_DISCOVERED_METADATA_ONLY" if records else "NO_RESULTS",
        "provider": "CROSSREF", "query": normalized_query, "page": page, "page_size": page_size,
        "offset": offset, "total_results_reported_by_provider": total, "returned_count": len(records),
        "next_page_available": offset + len(records) < total,
        "retrieved_at_utc": datetime.now(timezone.utc).replace(microsecond=0).isoformat(),
        "search_endpoint": endpoint, "provider_response_bytes": len(raw),
        "provider_response_sha256": sha256(raw), "provider_response_raw_hex": raw.hex(),
        "provider_response": payload, "records": records,
        "epistemic_limits": [
            "Crossref coverage depends on member-deposited metadata and is not a complete inventory of research.",
            "Bibliographic metadata, citation counts, licence deposits, and full-text links are provider-reported, not independent authentication.",
            "Crossref metadata does not grant full-text access or reuse rights; source terms must be checked independently.",
            "Eligibility, study methods, risk of bias, effect estimates, and scientific meaning are NOT_ASSESSED by discovery.",
            "Citation counts are not evidence quality, causal strength, or research truth.",
        ],
    }
    canonical = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    report["report_sha256"] = sha256(canonical)
    return report


def _local_name(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _text(node: ET.Element | None) -> str:
    if node is None:
        return ""
    return " ".join("".join(node.itertext()).split())


def http_get(url: str, *, accept: str, max_bytes: int) -> bytes:
    parsed = urllib.parse.urlparse(url)
    allowed_hosts = {"www.ebi.ac.uk", "api.crossref.org"}
    try:
        parsed_port = parsed.port
    except ValueError as error:
        raise AcquisitionError("refusing scholarly provider URL with an invalid port") from error
    if (
        parsed.scheme != "https"
        or parsed.hostname not in allowed_hosts
        or parsed.username
        or parsed.password
        or parsed_port not in (None, 443)
    ):
        raise AcquisitionError("refusing network request outside the explicit HTTPS scholarly-provider allowlist")
    request = urllib.request.Request(
        url,
        headers={"Accept": accept, "User-Agent": USER_AGENT},
        method="GET",
    )
    try:
        opener = urllib.request.build_opener(
            _SameHostHTTPSRedirectHandler(parsed.hostname, max_redirects=3)
        )
        with opener.open(request, timeout=25) as response:
            final = urllib.parse.urlparse(response.geturl())
            if final.scheme != "https" or final.hostname != parsed.hostname or final.port not in (None, 443):
                raise AcquisitionError("scholarly provider response escaped its original HTTPS origin")
            data = response.read(max_bytes + 1)
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise AcquisitionError(f"scholarly provider request failed: {error}") from error
    if len(data) > max_bytes:
        raise AcquisitionError(f"Europe PMC response exceeds {max_bytes} byte limit")
    if not data:
        raise AcquisitionError("Europe PMC returned an empty response")
    return data


def _registry_record(registry: dict, source_id: str, disease_id: str, target_id: str) -> tuple[dict, dict, dict]:
    if registry.get("registry_id") != "MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1":
        raise AcquisitionError("unsupported disease/target registry identity")
    sources = registry.get("sources")
    diseases = registry.get("diseases")
    targets = registry.get("targets")
    if not all(isinstance(rows, list) for rows in (sources, diseases, targets)):
        raise AcquisitionError("disease/target registry requires sources, diseases, and targets arrays")
    source = next((row for row in sources if row.get("source_id") == source_id), None)
    disease = next((row for row in diseases if row.get("disease_id") == disease_id), None)
    target = next((row for row in targets if row.get("target_id") == target_id), None)
    if source is None or disease is None or target is None:
        raise AcquisitionError("source, disease, or target identifier is absent from the registry")
    if source.get("source_type") != "PRIMARY_CLINICAL_STUDY":
        raise AcquisitionError("only registered PRIMARY_CLINICAL_STUDY sources can be acquired as clinical evidence")
    if target.get("disease_id") != disease_id:
        raise AcquisitionError("selected target does not belong to selected disease")
    if source_id not in disease.get("source_ids", []) or source_id not in target.get("source_ids", []):
        raise AcquisitionError("selected source must be linked to both disease and target in the registry")
    for field in ("url", "doi", "pmid", "pmcid"):
        value = source.get(field)
        if not isinstance(value, str) or not value.strip():
            raise AcquisitionError(f"registered source is missing required {field}")
    pmcid = source["pmcid"].strip().upper()
    if not PMCID_RE.fullmatch(pmcid):
        raise AcquisitionError("registered PMCID must use the canonical PMC followed by digits")
    if not source["url"].startswith("https://"):
        raise AcquisitionError("registered canonical source URL must use HTTPS")
    return source, disease, target


def _find_article_identity(root: ET.Element) -> dict[str, str]:
    identity: dict[str, str] = {}
    for node in root.iter():
        if _local_name(node.tag) != "article-id":
            continue
        kind = (node.attrib.get("pub-id-type") or "").strip().lower()
        value = _text(node).strip()
        if kind and value:
            identity[kind] = value
    return identity


def _license_metadata(root: ET.Element) -> dict[str, Any]:
    license_nodes = [node for node in root.iter() if _local_name(node.tag) == "license"]
    if not license_nodes:
        raise AcquisitionError("JATS article has no explicit licence element; rights basis cannot be established")

    verified = []
    for node in license_nodes:
        href = ""
        for key, value in node.attrib.items():
            if key.rsplit("}", 1)[-1].lower() == "href":
                href = value.strip()
                break
        canonical_url = href.rstrip("/") + "/" if href else ""
        license_text = _text(node)
        license_record = REUSE_LICENSES.get(canonical_url)
        if license_record is None:
            raise AcquisitionError(
                f"JATS licence is not on the commercial reuse allowlist (non-commercial, no-derivatives, and unknown licences are refused): {href or 'missing HTTPS licence URL'}"
            )
        license_id, obligations, required_phrases = license_record
        normalized_text = " ".join(license_text.casefold().split())
        if not all(phrase in normalized_text for phrase in required_phrases):
            raise AcquisitionError(
                f"JATS licence URL/text mismatch for {license_id}; the licence identity cannot be verified from both fields"
            )
        verified.append((license_id, obligations, canonical_url, license_text))

    identities = {(item[0], item[1], item[2]) for item in verified}
    if len(identities) != 1:
        raise AcquisitionError("JATS article contains conflicting reuse licences; rights scope is ambiguous")
    license_id, obligations, canonical_url, license_text = verified[0]
    return {
        "license_url": canonical_url,
        "license_text": license_text,
        "license_id": license_id,
        "reuse_obligations": obligations,
        "commercial_reuse_allowed": True,
        "verification_status": "LICENSE_URL_AND_JATS_TEXT_MATCHED_ALLOWLIST",
    }


def _paragraphs_with_locations(body: ET.Element) -> list[tuple[str, str]]:
    parents: dict[ET.Element, ET.Element] = {}
    for parent in body.iter():
        for child in list(parent):
            parents[child] = parent
    rows: list[tuple[str, str]] = []
    for paragraph in body.iter():
        if _local_name(paragraph.tag) != "p":
            continue
        content = _text(paragraph)
        if not content:
            continue
        path = []
        current = parents.get(paragraph)
        while current is not None and current is not body:
            if _local_name(current.tag) == "sec":
                title = next((child for child in list(current) if _local_name(child.tag) == "title"), None)
                label = _text(title) or current.attrib.get("id") or current.attrib.get("sec-type") or "Untitled section"
                path.append(label)
            current = parents.get(current)
        path.reverse()
        location = " > ".join(path) if path else "Article body"
        rows.append((location, content))
    return rows


def extract_jats_text(raw_xml: bytes) -> tuple[str, dict[str, str], dict[str, str]]:
    try:
        root = ET.fromstring(raw_xml)
    except ET.ParseError as error:
        raise AcquisitionError(f"Europe PMC response is not valid JATS/XML: {error}") from error
    if _local_name(root.tag) != "article":
        raise AcquisitionError("Europe PMC JATS root element is not article")
    identity = _find_article_identity(root)
    license_info = _license_metadata(root)
    body = next((node for node in root.iter() if _local_name(node.tag) == "body"), None)
    if body is None:
        raise AcquisitionError("JATS article has no body element")
    paragraphs = _paragraphs_with_locations(body)
    if not paragraphs:
        raise AcquisitionError("JATS article body contains no extractable paragraphs")
    chunks = [
        f"[SECTION: {location}]\n{text}"
        for location, text in paragraphs
    ]
    text = "\n\n".join(chunks) + "\n"
    if len(text.encode("utf-8")) > MAX_EXTRACTED_BYTES:
        raise AcquisitionError(f"extracted text exceeds {MAX_EXTRACTED_BYTES} byte limit")
    return text, identity, license_info


def _validate_metadata(data: dict, source: dict) -> dict:
    results = data.get("resultList", {}).get("result", [])
    if len(results) != 1:
        raise AcquisitionError(f"Europe PMC metadata lookup returned {len(results)} records; expected exactly one")
    result = results[0]
    expected = {
        "pmcid": source["pmcid"].upper(),
        "doi": source["doi"].strip().lower(),
        "pmid": source["pmid"].strip(),
    }
    for field, value in expected.items():
        actual = str(result.get(field) or "").strip()
        if field == "doi":
            actual = actual.lower()
        if actual != value:
            raise AcquisitionError(f"Europe PMC metadata {field} mismatch: expected {value!r}, received {actual!r}")
    if str(result.get("isOpenAccess") or "").upper() not in {"Y", "TRUE"}:
        raise AcquisitionError("Europe PMC metadata does not mark this record as Open Access")
    return result


def _load_excerpts(path: Path | None) -> list[dict]:
    if path is None:
        return []
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise AcquisitionError(f"cannot read excerpt-link file: {error}") from error
    if not isinstance(data, list) or not data:
        raise AcquisitionError("excerpt-link file must contain a non-empty JSON array")
    seen = set()
    result = []
    for index, item in enumerate(data, 1):
        if not isinstance(item, dict):
            raise AcquisitionError(f"excerpt #{index} must be an object")
        excerpt_id = str(item.get("excerpt_id") or "").strip()
        claim_id = str(item.get("claim_id") or "").strip()
        location = str(item.get("location") or "").strip()
        exact_text = str(item.get("exact_text") or "").strip()
        if not all((excerpt_id, claim_id, location, exact_text)):
            raise AcquisitionError(f"excerpt #{index} requires excerpt_id, claim_id, location, and exact_text")
        if excerpt_id in seen:
            raise AcquisitionError(f"duplicate excerpt_id: {excerpt_id}")
        if len(exact_text.encode("utf-8")) < 12 or len(exact_text.encode("utf-8")) > 16_384:
            raise AcquisitionError(f"excerpt #{index} exact_text must be 12..=16384 UTF-8 bytes")
        seen.add(excerpt_id)
        result.append({
            "excerpt_id": excerpt_id,
            "claim_id": claim_id,
            "location": location,
            "exact_text": exact_text,
        })
    return result


def acquire_source(
    registry: dict,
    source_id: str,
    disease_id: str,
    target_id: str,
    output_dir: Path,
    excerpts_path: Path | None = None,
    overwrite: bool = False,
) -> dict:
    source, disease, target = _registry_record(registry, source_id, disease_id, target_id)
    output_dir = output_dir.resolve()
    if output_dir.exists() and any(output_dir.iterdir()) and not overwrite:
        raise AcquisitionError("output directory is not empty; use a new directory or pass --overwrite explicitly")
    pmcid = source["pmcid"].strip().upper()

    query = urllib.parse.urlencode({"query": f"EXT_ID:{pmcid}", "format": "json", "resulttype": "core"})
    metadata_url = f"{API_ROOT}/search?{query}"
    metadata_raw = http_get(metadata_url, accept="application/json", max_bytes=MAX_METADATA_BYTES)
    try:
        metadata = json.loads(metadata_raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise AcquisitionError(f"Europe PMC metadata response is not valid UTF-8 JSON: {error}") from error
    article_metadata = _validate_metadata(metadata, source)

    xml_url = f"{API_ROOT}/{pmcid}/fullTextXML"
    raw_xml = http_get(xml_url, accept="application/xml, text/xml", max_bytes=MAX_ARTIFACT_BYTES)
    extracted_text, xml_identity, license_info = extract_jats_text(raw_xml)
    for field in ("doi", "pmid", "pmc"):
        if field in xml_identity:
            expected = {
                "doi": source["doi"].strip().lower(),
                "pmid": source["pmid"].strip(),
                "pmc": pmcid,
            }[field]
            actual = xml_identity[field].strip().lower() if field == "doi" else xml_identity[field].strip().upper() if field == "pmc" else xml_identity[field].strip()
            if actual != expected:
                raise AcquisitionError(f"JATS article {field} identity mismatch: expected {expected!r}, received {actual!r}")
    if "doi" not in xml_identity or "pmc" not in xml_identity:
        raise AcquisitionError("JATS XML must contain both DOI and PMCID article identifiers")

    excerpts = _load_excerpts(excerpts_path)
    if excerpts:
        for item in excerpts:
            if extracted_text.count(item["exact_text"]) != 1:
                raise AcquisitionError(
                    f"excerpt {item['excerpt_id']} must occur exactly once in extracted text"
                )

    acquired_at = datetime.now(timezone.utc).isoformat()
    retrieved_on = datetime.now(timezone.utc).date().isoformat()
    source_url = source["url"]
    packet = {
        "schema_version": 1,
        "registry_id": PACKET_REGISTRY_ID,
        "packet_id": f"packet-{source_id}-{disease_id}-{target_id}",
        "source_id": source_id,
        "disease_id": disease_id,
        "target_id": target_id,
        "source_url": source_url,
        "doi": source["doi"],
        "pmid": source["pmid"],
        "pmcid": pmcid,
        "retrieved_on": retrieved_on,
        "artifact_format": "PMC_JATS_XML",
        "extraction_method": "PMC_JATS_XML_EXTRACTION",
        "extractor": "MIZAN_EUROPE_PMC_JATS_EXTRACTOR",
        "extractor_version": "1.0.0",
        "rights_basis": "VERIFIED_OPEN_REUSE_LICENSE",
        "license_id": license_info["license_id"],
        "reuse_obligations": license_info["reuse_obligations"],
        "commercial_reuse_allowed": license_info["commercial_reuse_allowed"],
        "license_url": license_info["license_url"],
        "license_text": license_info["license_text"],
        "excerpts": excerpts,
    }
    if isinstance(source.get("full_text_url"), str) and source["full_text_url"].startswith("https://"):
        packet["full_text_url"] = source["full_text_url"]

    xml_sha = sha256(raw_xml)
    text_sha = sha256(extracted_text.encode("utf-8"))
    packet_raw = (json.dumps(packet, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    manifest = {
        "schema_id": SCHEMA_ID,
        "schema_version": 1,
        "status": "SOURCE_ACQUIRED_OPEN_ACCESS_LICENSE_LOCATED_TEXT_EXTRACTED_READY_FOR_AUTOMATED_ANALYSIS",
        "acquired_at_utc": acquired_at,
        "retrieved_on": retrieved_on,
        "provider": "EUROPE_PMC",
        "metadata_endpoint": metadata_url,
        "full_text_endpoint": xml_url,
        "source": {
            "source_id": source_id,
            "title": source.get("title"),
            "doi": source["doi"],
            "pmid": source["pmid"],
            "pmcid": pmcid,
            "publisher": source.get("publisher"),
            "registry_canonical_url": source_url,
            "europe_pmc_is_open_access": article_metadata.get("isOpenAccess"),
            "license_url": license_info["license_url"],
            "license_text": license_info["license_text"],
        },
        "disease_id": disease_id,
        "target_id": target_id,
        "artifact": {"path": "source.xml", "format": "PMC_JATS_XML", "bytes": len(raw_xml), "sha256": xml_sha},
        "extracted_text": {"path": "extracted.txt", "bytes": len(extracted_text.encode("utf-8")), "sha256": text_sha},
        "packet": {"path": "source-packet.json", "sha256": sha256(packet_raw), "excerpt_count": len(excerpts)},
        "source_authentication_status": "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
        "extraction_fidelity_status": "NOT_INDEPENDENTLY_VERIFIED",
        "clinical_interpretation_status": "NOT_PERFORMED",
        "reuse_rights": {
            "license_id": license_info["license_id"],
            "license_url": license_info["license_url"],
            "reuse_obligations": license_info["reuse_obligations"],
            "commercial_reuse_allowed": license_info["commercial_reuse_allowed"],
            "verification_status": license_info["verification_status"],
        },
        "notice": (
            "Europe PMC metadata and JATS identities were cross-checked against the local registry. "
            "The publisher/download chain and extraction fidelity were not independently authenticated. "
            "No clinical interpretation, evidence appraisal, or clinical recommendation was generated."
        ),
    }
    output_dir.mkdir(parents=True, exist_ok=True)
    (output_dir / "source.xml").write_bytes(raw_xml)
    (output_dir / "extracted.txt").write_text(extracted_text, encoding="utf-8")
    (output_dir / "source-packet.json").write_bytes(packet_raw)
    (output_dir / "acquisition-manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return manifest


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Acquire licensed PMC JATS full text and extract a traceable local source packet")
    parser.add_argument("--discover-query", help="search a scholarly provider by a research question; emits metadata-only candidates")
    parser.add_argument("--provider", choices=("europe-pmc", "crossref"), default="europe-pmc", help="Europe PMC for biomedical studies or Crossref for cross-disciplinary scholarly metadata")
    parser.add_argument("--page", type=int, default=1, help="Europe PMC discovery page (1..1000)")
    parser.add_argument("--page-size", type=int, default=25, help="Europe PMC discovery page size (1..100)")
    parser.add_argument("--output", type=Path, help="write a discovery report without overwriting an existing file")
    parser.add_argument("--registry", type=Path, help="local MIZAN disease/target/source registry JSON")
    parser.add_argument("--source-id")
    parser.add_argument("--disease-id")
    parser.add_argument("--target-id")
    parser.add_argument("--output-dir", type=Path)
    parser.add_argument("--excerpts-json", type=Path, help="optional exact excerpt-to-claim links; every excerpt is checked against acquired text")
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args(argv)
    if args.discover_query is not None:
        try:
            if args.provider == "europe-pmc":
                report = discover_sources(args.discover_query, page=args.page, page_size=args.page_size)
            else:
                report = discover_crossref_sources(args.discover_query, page=args.page, page_size=args.page_size)
            encoded = (json.dumps(report, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
            if args.output is not None:
                args.output.parent.mkdir(parents=True, exist_ok=True)
                with args.output.open("xb") as handle:
                    handle.write(encoded)
            print(json.dumps({"status": report["status"], "returned_count": report["returned_count"],
                              "report_sha256": report["report_sha256"],
                              "output": str(args.output) if args.output else None}, indent=2))
            return 0 if report["returned_count"] else 1
        except (OSError, AcquisitionError) as error:
            print(f"source discovery failed: {error}", file=sys.stderr)
            return 1
    missing = [name for name, value in (("--registry", args.registry), ("--source-id", args.source_id),
                ("--disease-id", args.disease_id), ("--target-id", args.target_id),
                ("--output-dir", args.output_dir)) if value is None]
    if missing:
        parser.error("source acquisition requires " + ", ".join(missing) +
                     "; use --discover-query for question-driven source discovery")
    try:
        registry = json.loads(args.registry.read_text(encoding="utf-8"))
        manifest = acquire_source(
            registry, args.source_id, args.disease_id, args.target_id,
            args.output_dir, args.excerpts_json, args.overwrite
        )
    except (OSError, json.JSONDecodeError, AcquisitionError) as error:
        print(f"source acquisition rejected: {error}", file=sys.stderr)
        return 1
    print(json.dumps({
        "status": manifest["status"],
        "source_id": manifest["source"]["source_id"],
        "pmcid": manifest["source"]["pmcid"],
        "artifact_sha256": manifest["artifact"]["sha256"],
        "extracted_text_sha256": manifest["extracted_text"]["sha256"],
        "output_dir": str(args.output_dir),
        "source_authentication_status": manifest["source_authentication_status"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

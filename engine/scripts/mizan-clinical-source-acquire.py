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


class AcquisitionError(ValueError):
    """Source acquisition failed a provenance or integrity requirement."""


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def _local_name(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def _text(node: ET.Element | None) -> str:
    if node is None:
        return ""
    return " ".join("".join(node.itertext()).split())


def http_get(url: str, *, accept: str, max_bytes: int) -> bytes:
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme != "https" or parsed.hostname != "www.ebi.ac.uk":
        raise AcquisitionError("refusing network request outside HTTPS www.ebi.ac.uk")
    request = urllib.request.Request(
        url,
        headers={"Accept": accept, "User-Agent": USER_AGENT},
        method="GET",
    )
    try:
        with urllib.request.urlopen(request, timeout=25) as response:
            final = urllib.parse.urlparse(response.geturl())
            if final.scheme != "https" or final.hostname != "www.ebi.ac.uk":
                raise AcquisitionError("Europe PMC response redirected outside its HTTPS host")
            data = response.read(max_bytes + 1)
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise AcquisitionError(f"Europe PMC request failed: {error}") from error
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


def _license_metadata(root: ET.Element) -> dict[str, str]:
    for node in root.iter():
        if _local_name(node.tag) != "license":
            continue
        href = ""
        for key, value in node.attrib.items():
            if key.rsplit("}", 1)[-1].lower() == "href":
                href = value.strip()
                break
        text = _text(node)
        if href.startswith("https://") or text:
            return {"license_url": href, "license_text": text}
    raise AcquisitionError("JATS article has no explicit licence element; rights basis cannot be established")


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
        "rights_basis": "OPEN_ACCESS_LICENSE",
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
        "status": "SOURCE_ACQUIRED_OPEN_ACCESS_LICENSE_LOCATED_TEXT_EXTRACTED_PENDING_HUMAN_REVIEW",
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
        "human_review_status": "PENDING_HUMAN_SOURCE_REVIEW",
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
    parser.add_argument("--registry", type=Path, required=True, help="local MIZAN disease/target/source registry JSON")
    parser.add_argument("--source-id", required=True)
    parser.add_argument("--disease-id", required=True)
    parser.add_argument("--target-id", required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    parser.add_argument("--excerpts-json", type=Path, help="human-prepared excerpt/claim links JSON; never auto-generated")
    parser.add_argument("--overwrite", action="store_true")
    args = parser.parse_args(argv)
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
        "human_review_status": manifest["human_review_status"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

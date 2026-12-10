#!/usr/bin/env python3
"""Provenance-preserving MIZAN source ingestion. Writes only derived chunks outside Git."""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

ENGINE_DIR = Path(__file__).resolve().parents[1]
REGISTRY = ENGINE_DIR / "corpus" / "rights_cleared_sources.json"
ALLOWED_LICENSES = {"CC0-1.0", "PUBLIC-DOMAIN", "PUBLIC-DOMAIN-MARK-1.0"}
PAGE_MARKER = re.compile(r"^@@PAGE\s+(.+?)\s*$", re.MULTILINE)
ARABIC = re.compile(r"[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff]")
MAX_CHARS = 1400
OVERLAP = 120
MODULE_BY_SCHOLAR = {
    "Muhammad ibn Musa al-Khwarizmi": "TARTEEB",
    "Ibn Sina (Avicenna)": "ISTIDLAL",
    "Ibn al-Haytham": "TAHAQQIQ",
    "Ibn Khaldun": "UMRAN",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_source(source_id: str) -> dict:
    registry = json.loads(REGISTRY.read_text(encoding="utf-8"))
    matches = [s for s in registry["sources"] if s["source_id"] == source_id]
    if len(matches) != 1:
        raise ValueError(f"source_id must match exactly one registered source: {source_id}")
    source = matches[0]
    if source.get("license") not in ALLOWED_LICENSES:
        raise ValueError("source license is not on the commercial-use allowlist; ingestion refused")
    if source.get("scholar") not in MODULE_BY_SCHOLAR:
        raise ValueError("source scholar has no approved methodology-module mapping")
    return source


def clean_transcription(body: str) -> str:
    lines = []
    for line in body.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("@") or stripped.startswith("%"):
            continue
        if ARABIC.search(stripped):
            lines.append(stripped)
    return "\n".join(lines).strip()


def parse_pages(text: str) -> tuple[list[tuple[str, str]], list[str], int]:
    matches = list(PAGE_MARKER.finditer(text))
    if not matches:
        raise ValueError("page-level provenance required: input must contain @@PAGE <folio-or-page> markers")
    pages = []
    omitted = []
    for i, match in enumerate(matches):
        label = match.group(1).strip()
        end = matches[i + 1].start() if i + 1 < len(matches) else len(text)
        body = clean_transcription(text[match.end():end])
        if not body:
            omitted.append(label)
        else:
            pages.append((label, body))
    labels = [label for label, _ in pages] + omitted
    if len(labels) != len(set(labels)):
        raise ValueError("duplicate page/folio markers are not allowed")
    if not pages:
        raise ValueError("no Arabic transcription text was found after removing page metadata and editorial notes")
    return pages, omitted, len(matches)

def split_chunks(text: str) -> list[str]:
    text = re.sub(r"[ \t]+", " ", text)
    text = re.sub(r"\n{3,}", "\n\n", text).strip()
    chunks = []
    start = 0
    while start < len(text):
        end = min(start + MAX_CHARS, len(text))
        if end < len(text):
            boundary = text.rfind(" ", start + MAX_CHARS // 2, end)
            if boundary > start:
                end = boundary
        chunk = text[start:end].strip()
        if chunk:
            chunks.append(chunk)
        if end >= len(text):
            break
        start = max(end - OVERLAP, start + 1)
    return chunks


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-id", required=True)
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--output-root", type=Path, default=ENGINE_DIR / ".mizan" / "corpus")
    parser.add_argument("--accept-unverified-ocr", action="store_true")
    args = parser.parse_args()

    source = load_source(args.source_id)
    if not args.input.exists():
        raise ValueError(f"input path does not exist: {args.input}")
    if "IMAGE_ONLY" in source.get("content_status", "") or "OCR_NOT_VALIDATED" in source.get("content_status", ""):
        if not args.accept_unverified_ocr:
            raise ValueError("this source requires --accept-unverified-ocr; OCR chunks remain quarantined from verified knowledge")

    if args.input.is_dir():
        page_files = sorted(p for p in args.input.iterdir() if p.is_file() and p.suffix.lower() in {".txt", ".md"})
        if not page_files:
            raise ValueError("input directory contains no .txt or .md page files")
        pieces = []
        raw_parts = []
        omitted_pages = []
        source_page_count = len(page_files)
        for page_file in page_files:
            page_raw = page_file.read_bytes()
            raw_parts.extend([page_file.name.encode("utf-8"), b"\0", page_raw, b"\0"])
            page_source = page_raw.decode("utf-8")
            kind_match = re.search(r"^@kind\s+(\S+)", page_source, re.MULTILINE)
            if kind_match and kind_match.group(1).lower() in {"cover", "blank", "editorial", "provenance"}:
                omitted_pages.append(page_file.stem)
                continue
            body = clean_transcription(page_source)
            if body:
                pieces.append(f"@@PAGE {page_file.stem}\n{body}".encode("utf-8"))
            else:
                omitted_pages.append(page_file.stem)
        raw = b"".join(raw_parts)
        text = b"\n".join(pieces).decode("utf-8")
    else:
        raw = args.input.read_bytes()
        text = raw.decode("utf-8")
        source_page_count = None
        omitted_pages = []
    if source.get("language") == "Arabic" and not ARABIC.search(text):
        raise ValueError("Arabic source input contains no Arabic-script transcription text")
    pages, parsed_omitted, parsed_source_page_count = parse_pages(text)
    omitted_pages.extend(parsed_omitted)
    if source_page_count is None:
        source_page_count = parsed_source_page_count
    source_digest = sha256(raw)
    evidence_type = "OCR_UNVERIFIED" if ("IMAGE_ONLY" in source.get("content_status", "") or "OCR_NOT_VALIDATED" in source.get("content_status", "")) else "TRANSCRIPTION_UNVERIFIED"
    ingested_at = datetime.now(timezone.utc).isoformat()

    output_dir = args.output_root / args.source_id / source_digest
    output_dir.mkdir(parents=True, exist_ok=True)
    chunks_path = output_dir / "chunks.jsonl"
    manifest_path = output_dir / "manifest.json"

    records = []
    for page_label, page_text in pages:
        for index, chunk_text in enumerate(split_chunks(page_text)):
            chunk_bytes = chunk_text.encode("utf-8")
            chunk_digest = sha256(chunk_bytes)
            chunk_id = sha256(f"{args.source_id}|{source_digest}|{page_label}|{index}|{chunk_digest}".encode())
            records.append({
                "chunk_id": chunk_id,
                "source_id": args.source_id,
                "scholar": source["scholar"],
                "methodology_module": MODULE_BY_SCHOLAR[source["scholar"]],
                "work": source["work_latin"],
                "domain": source["domain"],
                "language": source["language"],
                "page_or_folio": page_label,
                "chunk_index_on_page": index,
                "chunk_text": chunk_text,
                "source_sha256": source_digest,
                "chunk_sha256": chunk_digest,
                "license": source["license"],
                "source_url": source["source_url"],
                "evidence_type": evidence_type,
                "epistemic_status": "INGESTED_UNVERIFIED",
                "human_review_status": "PENDING_SCHOLAR_COLLATION",
                "eligible_as_formal_proof": False,
                "ingested_at_utc": ingested_at,
            })

    manifest = {
        "manifest_version": 1,
        "source_id": args.source_id,
        "scholar": source["scholar"],
        "methodology_module": MODULE_BY_SCHOLAR[source["scholar"]],
        "work": source["work_latin"],
        "domain": source["domain"],
        "language": source["language"],
        "source_url": source["source_url"],
        "license": source["license"],
        "source_sha256": source_digest,
        "page_count": len(pages),
        "source_page_count": source_page_count,
        "omitted_page_count": len(omitted_pages),
        "omitted_page_labels": omitted_pages,
        "chunk_count": len(records),
        "evidence_type": evidence_type,
        "epistemic_status": "INGESTED_UNVERIFIED",
        "human_review_status": "PENDING_SCHOLAR_COLLATION",
        "eligible_as_formal_proof": False,
        "ingested_at_utc": ingested_at,
        "source_copy_stored_in_git": False,
    }

    with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=output_dir, delete=False) as tmp:
        temp_chunks = Path(tmp.name)
        for record in records:
            tmp.write(json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n")
    temp_chunks.replace(chunks_path)
    temp_manifest = output_dir / ".manifest.tmp"
    temp_manifest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temp_manifest.replace(manifest_path)
    print(json.dumps({"status":"INGESTED_UNVERIFIED","manifest":str(manifest_path),
                      "chunks":str(chunks_path),"pages":len(pages),"chunks_count":len(records),
                      "source_sha256":source_digest,"evidence_type":evidence_type}))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as exc:
        print(f"MIZAN corpus ingestion refused: {exc}", file=sys.stderr)
        raise SystemExit(2)

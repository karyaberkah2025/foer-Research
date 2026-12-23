#!/usr/bin/env python3
"""Provenance-preserving MIZAN source ingestion. Writes only derived chunks outside Git."""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import subprocess
import tempfile
from datetime import datetime, timezone
from pathlib import Path

ENGINE_DIR = Path(__file__).resolve().parents[1]
REGISTRY = ENGINE_DIR / "corpus" / "rights_cleared_sources.json"
MEDICAL_REGISTRY = ENGINE_DIR / "corpus" / "islamic_medical_scholars.json"
# Public Domain Mark 1.0 is an informational mark, not a reuse licence.
ALLOWED_LICENSES = {"CC0-1.0", "PUBLIC-DOMAIN"}
PAGE_MARKER = re.compile(r"^@@PAGE\s+(.+?)\s*$", re.MULTILINE)
ARABIC = re.compile(r"[\u0600-\u06ff\u0750-\u077f\u08a0-\u08ff]")
MAX_CHARS = 1400
OVERLAP = 120
MATH_ONLY = re.compile(r"^[A-Za-z0-9٠-٩۰-۹\s.,;:+*/=(){}×÷√<>|²³−-]+$")
MATH_OPERATOR = re.compile(r"[=+*/×÷<>]|[0-9٠-٩۰-۹]\s*[-−]\s*[0-9٠-٩۰-۹]")
# These are operational routing tags for corpus indexing, not claims that a scholar
# formulated the modern MIZAN methodology module.
MODULE_BY_SCHOLAR = {
    "Muhammad ibn Musa al-Khwarizmi": "TARTEEB",
    "Ibn Sina (Avicenna)": "ISTIDLAL",
    "Abu Ali al-Husayn ibn Abd Allah Ibn Sina": "ISTIDLAL",
    "Ibn al-Haytham": "TAHAQQIQ",
    "Ibn Khaldun": "UMRAN",
    "Abu Bakr Muhammad ibn Zakariya al-Razi": "TAHAQQIQ",
    "Abu al-Qasim Khalaf ibn al-Abbas al-Zahrawi": "TAHAQQIQ",
    "Ala al-Din Ali ibn Abi al-Hazm al-Qurashi (Ibn al-Nafis)": "ISTIDLAL",
    "Abu Marwan Abd al-Malik ibn Abi al-Ala ibn Zuhr": "TAHAQQIQ",
    "Abu al-Walid Muhammad ibn Ahmad ibn Rushd": "ISTIDLAL",
    "Abu Rayhan Muhammad ibn Ahmad al-Biruni": "TARTEEB",
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_source(source_id: str) -> dict:
    matches = []
    for registry_path in (REGISTRY, MEDICAL_REGISTRY):
        if not registry_path.is_file():
            continue
        registry = json.loads(registry_path.read_text(encoding="utf-8"))
        matches.extend(s for s in registry.get("sources", []) if s.get("source_id") == source_id)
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
        if not stripped or stripped.startswith("%"):
            continue
        # @c is source text in this transcription format, not editorial metadata.
        if stripped.startswith("@c "):
            content = stripped[3:].strip()
            if content:
                lines.append(content)
            continue
        # Keep mathematical-only lines alongside Arabic prose.
        if stripped.startswith("@"):
            continue
        if ARABIC.search(stripped) or (MATH_ONLY.fullmatch(stripped) and MATH_OPERATOR.search(stripped) and re.search(r"[0-9٠-٩۰-۹]", stripped)):
            lines.append(stripped)
    return "\n".join(lines).strip()


def verify_git_source_pin(input_dir: Path, source: dict) -> dict:
    repository = source.get("repository")
    expected_commit = source.get("repository_commit")
    expected_path = source.get("content_path")
    if not repository or not expected_commit or not expected_path:
        raise ValueError("directory ingestion requires a pinned repository, commit, and content_path in the source registry")
    try:
        root_text = subprocess.check_output(
            ["git", "-C", str(input_dir), "rev-parse", "--show-toplevel"],
            text=True, stderr=subprocess.PIPE,
        ).strip()
        root = Path(root_text).resolve()
        actual_commit = subprocess.check_output(
            ["git", "-C", str(root), "rev-parse", "HEAD"],
            text=True, stderr=subprocess.PIPE,
        ).strip()
        actual_origin = subprocess.check_output(
            ["git", "-C", str(root), "remote", "get-url", "origin"],
            text=True, stderr=subprocess.PIPE,
        ).strip()
    except (OSError, subprocess.CalledProcessError) as exc:
        raise ValueError(f"cannot verify pinned source checkout: {exc}") from exc

    if actual_origin.startswith("git@github.com:"):
        actual_origin = "https://github.com/" + actual_origin.split(":", 1)[1]
    elif actual_origin.startswith("ssh://git@github.com/"):
        actual_origin = "https://github.com/" + actual_origin.split("github.com/", 1)[1]
    actual_origin = actual_origin.removesuffix(".git").rstrip("/").lower()
    expected_origin = ("https://github.com/" + repository).lower()
    if actual_origin != expected_origin:
        raise ValueError(f"source repository origin mismatch: expected {expected_origin}, found {actual_origin}")
    if actual_commit.lower() != expected_commit.lower():
        raise ValueError(f"source commit mismatch: expected {expected_commit}, found {actual_commit}")
    try:
        actual_path = input_dir.resolve().relative_to(root).as_posix()
    except ValueError as exc:
        raise ValueError("source content directory is outside the pinned repository checkout") from exc
    if actual_path != expected_path.strip("/"):
        raise ValueError(f"source content path mismatch: expected {expected_path}, found {actual_path}")
    return {
        "repository": repository,
        "repository_commit": actual_commit,
        "content_path": actual_path,
        "git_origin": actual_origin,
    }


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
    parser.add_argument("--allow-unpinned-test-input", action="store_true", help="allow a single-file fixture without a pinned Git source; test use only")
    args = parser.parse_args()

    source = load_source(args.source_id)
    if not args.input.exists():
        raise ValueError(f"input path does not exist: {args.input}")
    if "IMAGE_ONLY" in source.get("content_status", "") or "OCR_NOT_VALIDATED" in source.get("content_status", ""):
        if not args.accept_unverified_ocr:
            raise ValueError("this source requires --accept-unverified-ocr; OCR chunks remain quarantined from verified knowledge")

    source_provenance = None
    if args.input.is_dir():
        source_provenance = verify_git_source_pin(args.input, source)
        page_files = sorted(p for p in args.input.iterdir() if p.is_file() and not p.is_symlink() and p.suffix.lower() in {".txt", ".md"})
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
        if not args.allow_unpinned_test_input:
            raise ValueError("single-file inputs are unpinned fixtures; use a pinned source directory for ingestion")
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
    # The evidence type is also the explicit text-verification state. It is
    # provenance metadata, not an approval/review workflow.
    text_verification_status = evidence_type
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
                "text_verification_status": text_verification_status,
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
        "source_repository": source_provenance["repository"] if source_provenance else None,
        "source_repository_commit": source_provenance["repository_commit"] if source_provenance else None,
        "source_content_path": source_provenance["content_path"] if source_provenance else None,
        "source_git_origin": source_provenance["git_origin"] if source_provenance else None,
        "source_origin_verified": source_provenance is not None,
        "source_sha256": source_digest,
        "page_count": len(pages),
        "source_page_count": source_page_count,
        "omitted_page_count": len(omitted_pages),
        "omitted_page_labels": omitted_pages,
        "chunk_count": len(records),
        "evidence_type": evidence_type,
        "epistemic_status": "INGESTED_UNVERIFIED",
        "text_verification_status": text_verification_status,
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

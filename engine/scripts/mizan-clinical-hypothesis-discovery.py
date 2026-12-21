#!/usr/bin/env python3
"""Generate source-bound candidate research hypotheses from MIZAN's local registry.

This is a bounded, deterministic candidate-generation stage. It transforms registered
disease and target records into explicit research directions. It does not discover
unregistered targets, operationalize falsification protocols, authenticate publishers,
grade clinical evidence, or infer efficacy, safety, dosage, or treatment recommendations.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCHEMA_ID = "MIZAN-CLINICAL-REGISTRY-HYPOTHESIS-DISCOVERY-v1"
SOURCE_CLASS_MAP = (
    ("GUIDELINE", "GUIDELINE"),
    ("SYSTEMATIC_REVIEW", "SYSTEMATIC_REVIEW"),
    ("META_ANALYSIS", "META_ANALYSIS"),
    ("TRIAL", "CLINICAL_TRIAL"),
    ("REGULATORY", "REGULATORY_DOCUMENT"),
    ("PRIMARY", "PRIMARY_EXPERIMENTAL_STUDY"),
)
SAFE_ID = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$")


class DiscoveryError(ValueError):
    pass


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def canonical_digest(value: dict[str, Any]) -> str:
    body = {k: v for k, v in value.items()
            if k not in {"bridge_sha256", "bridge_generated_at_utc"}}
    raw = json.dumps(body, sort_keys=True, separators=(",", ":"),
                     ensure_ascii=False).encode("utf-8")
    return sha256(raw)


def source_class(source_type: str) -> str:
    normalized = source_type.upper()
    for marker, mapped in SOURCE_CLASS_MAP:
        if marker in normalized:
            return mapped
    return "OTHER"


def _require_list(value: Any, label: str) -> list[dict[str, Any]]:
    if not isinstance(value, list) or not all(isinstance(x, dict) for x in value):
        raise DiscoveryError(f"registry {label} must be a list of objects")
    return value


def build_dossier_input(registry_raw: bytes, disease_id: str,
                        generated_at: str | None = None) -> dict[str, Any]:
    try:
        registry = json.loads(registry_raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise DiscoveryError(f"invalid UTF-8 registry JSON: {error}") from error
    if not isinstance(registry, dict):
        raise DiscoveryError("registry root must be an object")
    if registry.get("schema_version") != 1 or registry.get("registry_id") != "MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1":
        raise DiscoveryError("unsupported disease/target registry schema")
    diseases = _require_list(registry.get("diseases"), "diseases")
    targets = _require_list(registry.get("targets"), "targets")
    sources = _require_list(registry.get("sources"), "sources")

    disease_rows = [row for row in diseases if row.get("disease_id") == disease_id]
    if len(disease_rows) != 1:
        raise DiscoveryError(f"disease_id must resolve to exactly one registry entry: {disease_id}")
    disease = disease_rows[0]
    disease_sources = disease.get("source_ids")
    if (not isinstance(disease_sources, list) or not disease_sources
            or not all(isinstance(item, str) and item.strip() for item in disease_sources)
            or len(set(disease_sources)) != len(disease_sources)):
        raise DiscoveryError("disease entry must have unique, non-empty string source_ids; refusing unsupported hypothesis generation")

    source_index: dict[str, dict[str, Any]] = {}
    for source in sources:
        source_id = source.get("source_id")
        if not isinstance(source_id, str) or not source_id or source_id in source_index:
            raise DiscoveryError("registry source IDs must be non-empty and unique")
        source_index[source_id] = source

    disease_targets = [row for row in targets if row.get("disease_id") == disease_id]
    if not disease_targets:
        raise DiscoveryError(f"no registered targets exist for disease_id: {disease_id}")

    selected_source_ids: set[str] = set()
    hypotheses: list[dict[str, Any]] = []
    for target in disease_targets:
        target_id = target.get("target_id")
        symbol = target.get("target_symbol")
        rationale = target.get("rationale")
        role = target.get("target_role")
        source_ids = target.get("source_ids")
        if not isinstance(target_id, str) or not SAFE_ID.fullmatch(target_id):
            raise DiscoveryError("target_id is missing or unsafe")
        if not all(isinstance(x, str) and x.strip() for x in (symbol, rationale, role)):
            raise DiscoveryError(f"target {target_id} is missing symbol, role, or rationale")
        if (not isinstance(source_ids, list) or not source_ids
                or not all(isinstance(item, str) and item.strip() for item in source_ids)
                or len(set(source_ids)) != len(source_ids)):
            raise DiscoveryError(f"target {target_id} must have unique, non-empty string source_ids")
        if not set(source_ids).issubset(set(disease_sources)):
            raise DiscoveryError(f"target {target_id} cites sources outside its disease entry")
        missing = [sid for sid in source_ids if sid not in source_index]
        if missing:
            raise DiscoveryError(f"target {target_id} references unknown source IDs: {missing}")
        selected_source_ids.update(source_ids)

        evidence_state = str(target.get("evidence_state", "NOT_RECORDED"))
        research_status = str(target.get("research_status", "NOT_RECORDED"))
        safety_boundary = str(target.get("safety_boundary", "No safety boundary supplied by registry"))
        statement = (
            f"For {disease.get('disease_name', disease_id)} ({disease.get('subtype', 'subtype not specified')}), "
            f"{symbol} is a candidate {role.lower().replace('_', ' ')} for further investigation "
            f"within {research_status.lower().replace('_', ' ')}. "
            f"This candidate follows the registry rationale: {rationale} "
            "It is a candidate research direction requiring independent operationalization; "
            "this registry transformation does not establish novelty, mechanism, or a measurable falsification condition."
        )
        hypotheses.append({
            "hypothesis_id": target_id,
            "statement": statement,
            "premises": [
                f"Registry target role: {role}.",
                f"Registry evidence state: {evidence_state}; this is a registry label, not an independent MIZAN appraisal.",
                f"Registry research status: {research_status}.",
                "Registry source IDs: " + ", ".join(source_ids) + ".",
                f"Registry rationale: {rationale}",
                f"Registry safety boundary: {safety_boundary}",
                "Generation method: deterministic transformation of a source-linked registry target record; novelty is not claimed.",
                "Falsification protocol: NOT_DESIGNED; no measurable outcome, comparator, or preregistered acceptance/rejection criterion is supplied by this registry transformation.",
                "Research status: CANDIDATE_HYPOTHESIS_REQUIRES_OPERATIONALIZATION; independent design and execution have not been performed.",
                "Evidence status: NOT_TESTED; no supporting, refuting, or inconclusive experiment was fabricated.",
            ],
        })

    selected_sources = []
    for source_id in sorted(selected_source_ids):
        source = source_index[source_id]
        title = str(source.get("title", "")).strip()
        publisher = str(source.get("publisher", "")).strip()
        url = str(source.get("url", "")).strip()
        if not title or not publisher or not url.startswith("https://"):
            raise DiscoveryError(f"source {source_id} lacks title, publisher, or HTTPS URL")
        published = str(source.get("published_or_updated", "publication date not recorded"))
        source_type = str(source.get("source_type", "UNCLASSIFIED"))
        selected_sources.append({
            "source_id": source_id,
            "citation": f"{title}. {publisher}. {published}.",
            "url": url,
            "license": str(source.get("license") or "NOT_STATED_IN_REGISTRY"),
            "source_class": source_class(source_type),
            "epistemic_status": (
                f"REGISTRY_RECORDED:{source_type}; publisher authenticity and source content "
                "have not been independently verified by this discovery stage."
            ),
        })

    timestamp = generated_at or datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")
    source_digest = sha256(registry_raw)
    disease_name = str(disease.get("disease_name", disease_id))
    snapshot = str(registry.get("snapshot_date", "NOT_RECORDED"))
    value: dict[str, Any] = {
        "question": (
            f"Which registered target hypotheses for {disease_name} warrant independent "
            "investigation, and what evidence is still missing?"
        ),
        "domain": ["medicine", disease_id],
        "variables": [
            {"name": "disease_subtype", "definition": str(disease.get("subtype", "NOT_SPECIFIED"))},
            {"name": "registered_target_count", "definition": str(len(disease_targets))},
        ],
        "assumptions": [
            "Candidate generation is limited to target records already present in the local disease/target registry.",
            "Registry source links are provenance pointers; this stage does not independently authenticate publishers or verify source content.",
            "Target-role and evidence-state labels are carried through as registry claims, not upgraded to MIZAN-validated facts.",
            "No falsification protocol, measurable outcome, or comparator is designed by this stage.",
            "No efficacy, safety, human dose, treatment, or experimental execution claim is generated.",
        ],
        "sources": selected_sources,
        "hypotheses": hypotheses,
        "evidence": [],
        "context": {
            "population": str(disease.get("subtype", "NOT_SPECIFIED")),
            "time_period": snapshot,
            "geography": "Registry jurisdiction is source-specific; no global or Indonesian regulatory generalization is made.",
            "causal_mechanism": str(disease.get("research_focus", "Mechanism not specified in registry")),
            "confounders": [
                "The disease/target registry is explicitly non-exhaustive.",
                "Registry entries may be preliminary and are not independent clinical evidence appraisal.",
                "No new experiment, patient-level observation, or independent replication was performed.",
                "Biomarker roles must not be conflated with therapeutic drug targets.",
            ],
            "generalization_boundary": (
                "Only the selected disease and its registered target records are covered. "
                "No inference is made about unregistered targets, patient treatment, efficacy, or safety."
            ),
        },
        "accuracy_profile": {
            "structure_or_identity": "REGISTRY_IDENTIFIERS_RECORDED_NOT_INDEPENDENTLY_AUTHENTICATED",
            "descriptors_or_calculations": "NOT_PERFORMED",
            "biological_activity": "NOT_TESTED",
            "human_dose": "NOT_PROVIDED",
            "clinical_efficacy_safety": "NOT_CLAIMED",
            "human_authority": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
            "use_boundary": "NOT_FOR_HUMAN_USE",
            "researcher_note": (
                "Source-bound candidate hypotheses only; falsification protocols are NOT_DESIGNED. "
                "No evidence items were fabricated. Independent appraisal and falsification design remain pending."
            ),
        },
        "source_package": SCHEMA_ID,
        "source_report_sha256": source_digest,
        "bridge_generated_at_utc": timestamp,
        "candidate_count": len(hypotheses),
    }
    value["bridge_sha256"] = canonical_digest(value)
    return value


def _self_test() -> None:
    sample = {
        "schema_version": 1,
        "registry_id": "MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1",
        "snapshot_date": "2026-12-01",
        "diseases": [{
            "disease_id": "test-disease", "disease_name": "Test disease",
            "subtype": "defined subgroup", "source_ids": ["src-1"],
            "research_focus": "test mechanism",
        }],
        "targets": [{
            "target_id": "test-target", "disease_id": "test-disease",
            "target_symbol": "TST1", "target_role": "BIOMARKER_NOT_DRUG_TARGET",
            "evidence_state": "PRELIMINARY", "research_status": "STRATIFICATION",
            "rationale": "test rationale", "source_ids": ["src-1"],
            "safety_boundary": "not a treatment",
        }],
        "sources": [{
            "source_id": "src-1", "title": "Test source", "publisher": "Test publisher",
            "url": "https://example.org/source", "source_type": "GOVERNMENT_CLINICAL_EVIDENCE",
        }],
    }
    raw = json.dumps(sample, sort_keys=True).encode()
    result = build_dossier_input(raw, "test-disease", "2026-12-01T00:00:00Z")
    assert len(result["hypotheses"]) == 1
    assert result["hypotheses"][0]["hypothesis_id"] == "test-target"
    assert "BIOMARKER_NOT_DRUG_TARGET" in result["hypotheses"][0]["premises"][0]
    assert result["evidence"] == []
    assert result["candidate_count"] == 1
    assert result["sources"][0]["license"] == "NOT_STATED_IN_REGISTRY"
    assert any("Falsification protocol: NOT_DESIGNED" in premise
               for premise in result["hypotheses"][0]["premises"])
    assert result["accuracy_profile"]["biological_activity"] == "NOT_TESTED"
    assert result["accuracy_profile"]["use_boundary"] == "NOT_FOR_HUMAN_USE"
    assert canonical_digest(result) == result["bridge_sha256"]
    try:
        build_dossier_input(raw, "missing-disease", "2026-12-01T00:00:00Z")
    except DiscoveryError:
        pass
    else:
        raise AssertionError("unknown disease must fail closed")
    broken = dict(sample)
    broken["targets"] = [dict(sample["targets"][0], source_ids=["missing-source"])]
    try:
        build_dossier_input(json.dumps(broken).encode(), "test-disease", "2026-12-01T00:00:00Z")
    except DiscoveryError:
        pass
    else:
        raise AssertionError("unknown source reference must fail closed")
    print("MIZAN_CLINICAL_HYPOTHESIS_DISCOVERY_SELF_TEST_PASSED")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--registry", type=Path)
    parser.add_argument("--disease-id")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        _self_test()
        return 0
    if args.registry is None or not args.disease_id or args.output is None:
        parser.error("--registry, --disease-id, and --output are required")
    try:
        raw = args.registry.read_bytes()
        result = build_dossier_input(raw, args.disease_id)
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    except (OSError, DiscoveryError) as error:
        print(f"MIZAN clinical hypothesis discovery rejected: {error}", file=sys.stderr)
        return 1
    print(json.dumps({
        "schema_id": SCHEMA_ID,
        "disease_id": args.disease_id,
        "candidate_hypothesis_count": result["candidate_count"],
        "source_count": len(result["sources"]),
        "evidence_items": 0,
        "independent_verification": "NOT_PERFORMED",
        "bridge_sha256": result["bridge_sha256"],
        "output": str(args.output),
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

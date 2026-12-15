use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "MIZAN-CLINICAL-STUDY-DATA-EXTRACTION-v1";
const VERIFIED_PACKET_STATUS: &str = "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_PENDING_HUMAN_REVIEW";

fn req<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_rows(raw: &str, context: &str) -> Result<Vec<Value>, String> {
    let parsed: Value = serde_json::from_str(raw).map_err(|e| format!("invalid {context} JSON: {e}"))?;
    if let Some(rows) = parsed.as_array() {
        if rows.is_empty() { return Err(format!("{context} array must not be empty")); }
        Ok(rows.clone())
    } else if parsed.is_object() {
        Ok(vec![parsed])
    } else {
        Err(format!("{context} must be an object or an array of objects"))
    }
}

fn source_excerpt_index(
    reports_raw: &str,
    disease_id: &str,
    target_id: &str,
    allow_synthetic: bool,
) -> Result<BTreeMap<(String, String), Value>, String> {
    let reports = parse_rows(reports_raw, "verified source reports")?;
    let mut packet_ids = BTreeSet::new();
    let mut index = BTreeMap::new();
    for report in reports {
        let packet = req(&report, "packet_id", "source report")?.to_string();
        if !packet_ids.insert(packet.clone()) { return Err(format!("duplicate source packet_id {packet}")); }
        if req(&report, "report_status", &packet)? != VERIFIED_PACKET_STATUS {
            return Err(format!("source report {packet} is not a successful primary-source packet integrity report"));
        }
        if req(&report, "source_identity_status", &packet)? != "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED" {
            return Err(format!("source report {packet} does not confirm registry identity matching"));
        }
        if req(&report, "disease_id", &packet)? != disease_id
            || req(&report, "target_id", &packet)? != target_id {
            return Err(format!("source report {packet} does not match the extraction disease_id and target_id"));
        }
        for (field, expected) in [
            ("source_authentication_status", "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN"),
            ("extraction_fidelity_status", "NOT_INDEPENDENTLY_VERIFIED"),
            ("source_location_status", "USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION"),
        ] {
            if req(&report, field, &packet)? != expected {
                return Err(format!("source report {packet} has unsupported or overstated {field}"));
            }
        }
        let source = report.get("source_reference").ok_or_else(|| format!("source report {packet} missing source_reference"))?;
        let source_id = req(source, "source_id", &packet)?.to_string();
        if req(source, "source_type", &packet)? != "PRIMARY_CLINICAL_STUDY" {
            return Err(format!("source report {packet} must identify a PRIMARY_CLINICAL_STUDY"));
        }
        let synthetic = req(&report, "rights_basis", &packet)? == "SYNTHETIC_TEST_FIXTURE"
            || req(&report, "artifact_format", &packet)? == "SYNTHETIC_FIXTURE"
            || req(&report, "extraction_method", &packet)? == "SYNTHETIC_FIXTURE";
        if synthetic && !allow_synthetic {
            return Err(format!("source report {packet} is synthetic; production data extraction rejects synthetic packets"));
        }
        if synthetic && !report.get("fixture_marker").and_then(Value::as_str).is_some_and(|s| s.starts_with("SYNTHETIC_")) {
            return Err(format!("synthetic source report {packet} requires an explicit SYNTHETIC_ fixture_marker"));
        }
        for field in ["source_artifact_sha256", "extracted_text_sha256", "packet_json_sha256"] {
            if !is_sha256(req(&report, field, &packet)?) {
                return Err(format!("source report {packet} has invalid {field}"));
            }
        }
        let excerpts = report.get("verified_excerpts").and_then(Value::as_array)
            .filter(|rows| !rows.is_empty()).ok_or_else(|| format!("source report {packet} has no verified_excerpts"))?;
        let mut local = BTreeSet::new();
        for excerpt in excerpts {
            let excerpt_id = req(excerpt, "excerpt_id", &packet)?.to_string();
            if !local.insert(excerpt_id.clone()) { return Err(format!("source report {packet} has duplicate excerpt_id {excerpt_id}")); }
            if excerpt.get("exact_occurrences").and_then(Value::as_u64) != Some(1)
                || excerpt.get("match_status").and_then(Value::as_str) != Some("EXACT_TEXT_MATCHED_ONCE") {
                return Err(format!("source report {packet} excerpt {excerpt_id} is not an exact single-occurrence match"));
            }
            if !is_sha256(req(excerpt, "exact_text_sha256", &packet)?) {
                return Err(format!("source report {packet} excerpt {excerpt_id} has invalid exact_text_sha256"));
            }
            let start = excerpt.get("byte_start").and_then(Value::as_u64).ok_or_else(|| format!("source report {packet} excerpt {excerpt_id} missing byte_start"))?;
            let end = excerpt.get("byte_end_exclusive").and_then(Value::as_u64).ok_or_else(|| format!("source report {packet} excerpt {excerpt_id} missing byte_end_exclusive"))?;
            if start >= end { return Err(format!("source report {packet} excerpt {excerpt_id} has invalid byte range")); }
            let key = (source_id.clone(), excerpt_id.clone());
            if index.insert(key, json!({"source_id":source_id,"excerpt_id":excerpt_id,"packet_id":packet,
                "source_artifact_sha256":report["source_artifact_sha256"],"exact_text_sha256":excerpt["exact_text_sha256"],
                "byte_start":start,"byte_end_exclusive":end,"synthetic_source":synthetic})).is_some() {
                return Err(format!("multiple verified packets claim the same source/excerpt identity for {source_id}"));
            }
        }
    }
    Ok(index)
}

fn validate_field_value(field: &Value, entry: &Value, context: &str) -> Result<(Value, Option<String>), String> {
    let id = req(field, "field_id", "extraction field")?;
    let data_type = req(field, "data_type", id)?;
    let value = entry.get("value").ok_or_else(|| format!("{context} requires value"))?;
    match data_type {
        "TEXT" => {
            if !value.as_str().is_some_and(|s| !s.trim().is_empty()) { return Err(format!("{context} value must be non-empty text")); }
        }
        "INTEGER" => {
            if value.as_i64().is_none() && value.as_u64().is_none() { return Err(format!("{context} value must be an integer")); }
        }
        "NUMBER" => {
            if !value.as_f64().is_some_and(f64::is_finite) { return Err(format!("{context} value must be a finite number")); }
        }
        "BOOLEAN" => {
            if !value.is_boolean() { return Err(format!("{context} value must be boolean")); }
        }
        "CATEGORICAL" => {
            let selected = value.as_str().ok_or_else(|| format!("{context} value must be a categorical string"))?;
            let allowed = field.get("allowed_values").and_then(Value::as_array)
                .filter(|rows| !rows.is_empty()).ok_or_else(|| format!("{id} categorical field requires allowed_values"))?;
            let mut seen = BTreeSet::new();
            let mut found = false;
            for item in allowed {
                let item = item.as_str().map(str::trim).filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("{id} allowed_values must be non-empty strings"))?;
                if !seen.insert(item.to_string()) { return Err(format!("{id} allowed_values contains duplicate {item}")); }
                if item == selected { found = true; }
            }
            if !found { return Err(format!("{context} value {selected} is not an allowed category")); }
        }
        _ => return Err(format!("{id} has unsupported data_type {data_type}")),
    }
    let unit_policy = req(field, "unit_policy", id)?;
    let unit = entry.get("unit").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    match unit_policy {
        "REQUIRED" if unit.is_none() => return Err(format!("{context} requires a non-empty unit")),
        "NOT_APPLICABLE" if unit.is_some() || entry.get("unit").is_some() => return Err(format!("{context} must not carry a unit")),
        "REQUIRED" | "OPTIONAL" | "NOT_APPLICABLE" => {}
        _ => return Err(format!("{id} has unsupported unit_policy {unit_policy}")),
    }
    Ok((value.clone(), unit))
}

fn validate_evidence(
    entry: &Value,
    study_sources: &BTreeSet<String>,
    study_packets: &BTreeSet<String>,
    index: &BTreeMap<(String, String), Value>,
    context: &str,
) -> Result<Vec<Value>, String> {
    let rows = entry.get("evidence").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty()).ok_or_else(|| format!("{context} requires at least one evidence citation"))?;
    let mut seen = BTreeSet::new();
    let mut output = Vec::new();
    for row in rows {
        let source_id = req(row, "source_id", context)?;
        let excerpt_id = req(row, "excerpt_id", context)?;
        if !study_sources.contains(source_id) { return Err(format!("{context} cites source {source_id} not linked to this study")); }
        let key = (source_id.to_string(), excerpt_id.to_string());
        if !seen.insert(key.clone()) { return Err(format!("{context} contains duplicate evidence citation {source_id}/{excerpt_id}")); }
        let verified = index.get(&key).ok_or_else(|| format!("{context} cites unverified source excerpt {source_id}/{excerpt_id}"))?;
        let packet_id = verified.get("packet_id").and_then(Value::as_str)
            .ok_or_else(|| format!("{context} verified excerpt is missing packet provenance"))?;
        if !study_packets.contains(packet_id) {
            return Err(format!("{context} cites excerpt {source_id}/{excerpt_id} from packet {packet_id}, which is not linked to this study"));
        }
        output.push(verified.clone());
    }
    Ok(output)
}

/// Validates dual-reviewer study data extraction and item-level source provenance.
/// It does not read source documents, infer values, or determine clinical meaning.
pub fn validate_study_data_extraction_json(
    input_raw: &str,
    reconciliation_raw: &str,
    reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw).map_err(|e| format!("invalid study data extraction JSON: {e}"))?;
    if input.get("schema_id").and_then(Value::as_str) != Some(SCHEMA)
        || input.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(format!("unsupported study data extraction schema; expected {SCHEMA} version 1"));
    }
    let review_id = req(&input, "review_id", "study data extraction")?;
    let template_id = req(&input, "template_id", "study data extraction")?;
    let disease_id = req(&input, "disease_id", "study data extraction")?;
    let target_id = req(&input, "target_id", "study data extraction")?;
    let reconciliation: Value = serde_json::from_str(reconciliation_raw)
        .map_err(|e| format!("invalid screening reconciliation report JSON: {e}"))?;
    if req(&reconciliation, "report_status", "screening reconciliation")?
        != "PRISMA_SCREENING_DECISION_RECONCILIATION_VALIDATED_HUMAN_REPORTED" {
        return Err("study data extraction requires a validated PRISMA-screening reconciliation report".into());
    }
    if req(&reconciliation, "review_id", "screening reconciliation")? != review_id {
        return Err("review_id must match screening reconciliation".into());
    }
    for key in ["review_ids_match", "aggregate_counts_match", "all_ledger_records_linked_exactly_once"] {
        if reconciliation.get("cross_checks").and_then(|v| v.get(key)).and_then(Value::as_bool) != Some(true) {
            return Err(format!("screening reconciliation cross_checks.{key} must be true"));
        }
    }
    let included_rows = reconciliation.get("record_report_links").and_then(Value::as_array)
        .ok_or("screening reconciliation record_report_links missing")?;
    let mut included = BTreeMap::<String, String>::new();
    for row in included_rows {
        if row.get("final_disposition").and_then(Value::as_str) != Some("INCLUDED") { continue; }
        let report_id = req(row, "report_id", "included screening report")?.to_string();
        let study_id = req(row, "study_id", "included screening report")?.to_string();
        if included.insert(report_id.clone(), study_id).is_some() {
            return Err(format!("screening reconciliation contains duplicate included report_id {report_id}"));
        }
    }
    if included.is_empty() { return Err("screening reconciliation has no included reports to extract".into()); }

    let source_index = source_excerpt_index(reports_raw, disease_id, target_id, allow_synthetic)?;
    let study_report_rows = input.get("study_reports").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty()).ok_or("study_reports must be a non-empty array")?;
    if study_report_rows.len() != included.len() {
        return Err(format!("study_reports must map every included report exactly once: expected {}, received {}", included.len(), study_report_rows.len()));
    }
    let mut report_sources = BTreeMap::<String, String>::new();
    let mut study_sources = BTreeMap::<String, BTreeSet<String>>::new();
    let mut study_packets = BTreeMap::<String, BTreeSet<String>>::new();
    for row in study_report_rows {
        let report_id = req(row, "report_id", "study report")?.to_string();
        let study_id = req(row, "study_id", &report_id)?;
        let source_id = req(row, "source_id", &report_id)?.to_string();
        let packet_id = req(row, "packet_id", &report_id)?;
        if included.get(&report_id).map(String::as_str) != Some(study_id) {
            return Err(format!("study report {report_id} does not match an INCLUDED report/study mapping"));
        }
        if !source_index.values().any(|packet| packet["packet_id"].as_str() == Some(packet_id)
            && packet["source_id"].as_str() == Some(source_id.as_str())) {
            return Err(format!("study report {report_id} packet_id {packet_id} is not a verified packet for source_id {source_id}"));
        }
        if report_sources.insert(report_id.clone(), source_id.clone()).is_some() {
            return Err(format!("duplicate study report_id {report_id}"));
        }
        study_sources.entry(study_id.to_string()).or_default().insert(source_id);
        study_packets.entry(study_id.to_string()).or_default().insert(packet_id.to_string());
    }
    if report_sources.len() != included.len() { return Err("one or more included reports are not mapped to a study source".into()); }
    let studies = study_sources.keys().cloned().collect::<BTreeSet<_>>();

    let fields = input.get("fields").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty()).ok_or("fields must be a non-empty extraction template array")?;
    let mut field_map = BTreeMap::<String, Value>::new();
    for field in fields {
        let id = req(field, "field_id", "extraction template field")?.to_string();
        req(field, "label", &id)?;
        let data_type = req(field, "data_type", &id)?;
        let unit_policy = req(field, "unit_policy", &id)?;
        if !["TEXT", "INTEGER", "NUMBER", "BOOLEAN", "CATEGORICAL"].contains(&data_type) {
            return Err(format!("{id} has unsupported data_type {data_type}"));
        }
        if !["REQUIRED", "OPTIONAL", "NOT_APPLICABLE"].contains(&unit_policy) {
            return Err(format!("{id} has unsupported unit_policy {unit_policy}"));
        }
        if data_type == "CATEGORICAL" {
            let values = field.get("allowed_values").and_then(Value::as_array)
                .filter(|rows| !rows.is_empty()).ok_or_else(|| format!("{id} categorical field requires allowed_values"))?;
            let mut unique = BTreeSet::new();
            for value in values {
                let value = value.as_str().map(str::trim).filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("{id} allowed_values must be non-empty strings"))?;
                if !unique.insert(value.to_string()) { return Err(format!("{id} allowed_values contains duplicate {value}")); }
            }
        } else if field.get("allowed_values").is_some() {
            return Err(format!("{id} allowed_values is only valid for CATEGORICAL fields"));
        }
        if field_map.insert(id.clone(), field.clone()).is_some() { return Err(format!("duplicate extraction field_id {id}")); }
    }

    let reviewers = input.get("reviewers").and_then(Value::as_array)
        .filter(|rows| rows.len() >= 2).ok_or("reviewers must contain at least two independent reviewer IDs")?;
    let mut reviewer_ids = BTreeSet::new();
    for reviewer in reviewers {
        let id = reviewer.as_str().map(str::trim).filter(|s| !s.is_empty())
            .ok_or("reviewer IDs must be non-empty strings")?;
        if !reviewer_ids.insert(id.to_string()) { return Err(format!("duplicate reviewer ID {id}")); }
    }

    let extraction_rows = input.get("extractions").and_then(Value::as_array)
        .ok_or("extractions must be an array")?;
    let mut extraction_map = BTreeMap::<(String, String), BTreeMap<String, Value>>::new();
    let mut normalized_extractions = Vec::new();
    for row in extraction_rows {
        let study_id = req(row, "study_id", "reviewer extraction")?.to_string();
        let reviewer_id = req(row, "reviewer_id", "reviewer extraction")?.to_string();
        if !studies.contains(&study_id) { return Err(format!("extraction references unknown or non-included study {study_id}")); }
        if !reviewer_ids.contains(&reviewer_id) { return Err(format!("extraction uses unconfigured reviewer {reviewer_id}")); }
        let key = (study_id.clone(), reviewer_id.clone());
        if extraction_map.contains_key(&key) { return Err(format!("duplicate extraction for study {study_id} reviewer {reviewer_id}")); }
        let values = row.get("values").and_then(Value::as_array).ok_or("reviewer extraction requires values array")?;
        if values.len() != field_map.len() {
            return Err(format!("study {study_id} reviewer {reviewer_id} must extract every template field exactly once"));
        }
        let sources = study_sources.get(&study_id).ok_or("study source map missing")?;
        let mut value_map = BTreeMap::new();
        let mut normalized_values = Vec::new();
        for entry in values {
            let field_id = req(entry, "field_id", "extracted field value")?.to_string();
            let field = field_map.get(&field_id).ok_or_else(|| format!("unknown extraction field_id {field_id}"))?;
            let context = format!("study {study_id} reviewer {reviewer_id} field {field_id}");
            let (value, unit) = validate_field_value(field, entry, &context)?;
            let packets = study_packets.get(&study_id).ok_or("study packet map missing")?;
            let evidence = validate_evidence(entry, sources, packets, &source_index, &context)?;
            if value_map.insert(field_id.clone(), json!({"value":value,"unit":unit,"evidence":evidence})).is_some() {
                return Err(format!("{context} is duplicated"));
            }
            normalized_values.push(json!({"field_id":field_id,"value":value,"unit":unit,"evidence":evidence}));
        }
        if value_map.len() != field_map.len() { return Err(format!("study {study_id} reviewer {reviewer_id} omitted a template field")); }
        extraction_map.insert(key, value_map);
        normalized_extractions.push(json!({"study_id":study_id,"reviewer_id":reviewer_id,"values":normalized_values}));
    }
    if extraction_map.len() != studies.len() * reviewer_ids.len() {
        return Err(format!("extractions must contain one complete independent extraction per study/reviewer pair: expected {}, received {}", studies.len() * reviewer_ids.len(), extraction_map.len()));
    }
    for study in &studies {
        for reviewer in &reviewer_ids {
            if !extraction_map.contains_key(&(study.clone(), reviewer.clone())) {
                return Err(format!("missing extraction for study {study} reviewer {reviewer}"));
            }
        }
    }

    let adjudication_rows = input.get("adjudications").and_then(Value::as_array)
        .ok_or("adjudications must be an array")?;
    let mut adjudications = BTreeMap::<(String, String), Value>::new();
    for row in adjudication_rows {
        let study = req(row, "study_id", "extraction adjudication")?.to_string();
        let field_id = req(row, "field_id", "extraction adjudication")?.to_string();
        let adjudicator = req(row, "adjudicator_id", "extraction adjudication")?;
        if !studies.contains(&study) { return Err(format!("adjudication references unknown study {study}")); }
        if reviewer_ids.contains(adjudicator) { return Err(format!("adjudicator {adjudicator} must be independent of extraction reviewers")); }
        req(row, "rationale", "extraction adjudication")?;
        req(row, "adjudicated_at", "extraction adjudication")?;
        let field = field_map.get(&field_id).ok_or_else(|| format!("adjudication references unknown field {field_id}"))?;
        let context = format!("adjudication for study {study} field {field_id}");
        let (value, unit) = validate_field_value(field, row, &context)?;
        let sources = study_sources.get(&study).ok_or("study source map missing")?;
        let packets = study_packets.get(&study).ok_or("study packet map missing")?;
        let evidence = validate_evidence(row, sources, packets, &source_index, &context)?;
        let key = (study.clone(), field_id.clone());
        if adjudications.insert(key, json!({"adjudicator_id":adjudicator,"value":value,"unit":unit,"rationale":row["rationale"],"adjudicated_at":row["adjudicated_at"],"evidence":evidence})).is_some() {
            return Err(format!("duplicate adjudication for study {study} field {field_id}"));
        }
    }

    let mut final_studies = Vec::new();
    let mut conflict_count = 0_u64;
    let mut adjudicated_count = 0_u64;
    for study in &studies {
        let mut final_fields = Vec::new();
        for field_id in field_map.keys() {
            let first_reviewer = reviewer_ids.iter().next().ok_or("configured reviewer set is empty")?;
            let first = extraction_map.get(&(study.clone(), first_reviewer.clone()))
                .and_then(|values| values.get(field_id)).ok_or("extracted field value missing")?;
            let mut reviewer_values = Vec::new();
            for reviewer in &reviewer_ids {
                let value = extraction_map.get(&(study.clone(), reviewer.clone()))
                    .and_then(|values| values.get(field_id)).ok_or("reviewer field value missing")?;
                reviewer_values.push((reviewer.clone(), value.clone()));
            }
            let disagreement = reviewer_values.iter().skip(1).any(|(_, value)| {
                value["value"] != first["value"] || value["unit"] != first["unit"]
            });
            let key = (study.clone(), field_id.clone());
            let adjudication = adjudications.get(&key);
            if disagreement {
                conflict_count += 1;
                let resolved = adjudication.ok_or_else(|| format!("study {study} field {field_id} extraction disagreement requires explicit adjudication"))?;
                adjudicated_count += 1;
                final_fields.push(json!({"field_id":field_id,"value":resolved["value"],"unit":resolved["unit"],
                    "resolution_status":"ADJUDICATED","adjudication":resolved}));
            } else {
                if adjudication.is_some() { return Err(format!("unnecessary adjudication for study {study} field {field_id} without reviewer disagreement")); }
                let mut evidence_union = BTreeMap::<(String,String), Value>::new();
                for (_, value) in &reviewer_values {
                    for citation in value["evidence"].as_array().ok_or("normalized evidence missing")? {
                        let key = (citation["source_id"].as_str().unwrap_or("").to_string(), citation["excerpt_id"].as_str().unwrap_or("").to_string());
                        evidence_union.insert(key, citation.clone());
                    }
                }
                final_fields.push(json!({"field_id":field_id,"value":first["value"],"unit":first["unit"],
                    "resolution_status":"REVIEWER_AGREEMENT","evidence":evidence_union.values().cloned().collect::<Vec<_>>()}));
            }
            let _ = reviewer_values;
        }
        let study_report_ids = report_sources.iter().filter_map(|(report, _)|
            if included.get(report).map(String::as_str) == Some(study.as_str()) { Some(report.clone()) } else { None }
        ).collect::<Vec<_>>();
        final_studies.push(json!({"study_id":study,"report_ids":study_report_ids,"fields":final_fields}));
    }
    for key in adjudications.keys() {
        if !conflict_count_key_exists(&final_studies, &key.0, &key.1) {
            return Err(format!("unnecessary adjudication for study {} field {}", key.0, key.1));
        }
    }
    Ok(json!({
        "report_status":"CLINICAL_STUDY_DATA_EXTRACTION_VALIDATED_DUAL_REVIEWER_HUMAN_REPORTED",
        "schema_id":SCHEMA,"schema_version":1,"review_id":review_id,"template_id":template_id,
        "included_study_count":studies.len(),"included_report_count":included.len(),
        "reviewer_count":reviewer_ids.len(),"extraction_count":extraction_map.len(),
        "field_count":field_map.len(),"disagreement_count":conflict_count,"adjudicated_field_count":adjudicated_count,
        "studies":final_studies,"reviewer_extractions":normalized_extractions,
        "human_authority":{"extraction_values_inferred_by_mizan":false,"source_content_interpreted_by_mizan":false,
            "adjudication_performed_by_mizan":false,"reviewer_identity_authenticated":false,"human_review_required":true},
        "limitations":[
            "Validates reviewer-entered study data, field types, units, item-level excerpt references, and explicit adjudications; it does not read source documents or infer extracted values.",
            "A verified excerpt match establishes a supplied text anchor only; MIZAN does not independently authenticate the publisher, source location, or extraction fidelity.",
            "Study/report linkage is inherited from the supplied validated PRISMA reconciliation report; the validator does not decide study eligibility.",
            "This module does not calculate risk of bias, GRADE certainty, effect estimates, or clinical recommendations."
        ]
    }))
}

fn conflict_count_key_exists(studies: &[Value], study_id: &str, field_id: &str) -> bool {
    studies.iter().any(|study| study["study_id"].as_str() == Some(study_id)
        && study["fields"].as_array().is_some_and(|fields| fields.iter().any(|field|
            field["field_id"].as_str() == Some(field_id) && field["resolution_status"] == "ADJUDICATED")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(packet: &str, source: &str, excerpt: &str) -> Value {
        let digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        json!({
            "report_status":VERIFIED_PACKET_STATUS,"packet_id":packet,
            "source_identity_status":"REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
            "disease_id":"disease-1","target_id":"target-1",
            "source_authentication_status":"NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "extraction_fidelity_status":"NOT_INDEPENDENTLY_VERIFIED",
            "source_location_status":"USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION",
            "source_reference":{"source_id":source,"source_type":"PRIMARY_CLINICAL_STUDY"},
            "source_artifact_sha256":digest,"extracted_text_sha256":digest,"packet_json_sha256":digest,
            "rights_basis":"SYNTHETIC_TEST_FIXTURE","artifact_format":"SYNTHETIC_FIXTURE",
            "extraction_method":"SYNTHETIC_FIXTURE","fixture_marker":"SYNTHETIC_CI_FIXTURE_NOT_ARTICLE_CONTENT",
            "verified_excerpts":[{"excerpt_id":excerpt,"exact_occurrences":1,"match_status":"EXACT_TEXT_MATCHED_ONCE",
                "exact_text_sha256":digest,"byte_start":0,"byte_end_exclusive":12}]
        })
    }

    fn reconciliation() -> Value {
        json!({"report_status":"PRISMA_SCREENING_DECISION_RECONCILIATION_VALIDATED_HUMAN_REPORTED",
            "review_id":"review-1","cross_checks":{"review_ids_match":true,"aggregate_counts_match":true,
            "all_ledger_records_linked_exactly_once":true},
            "record_report_links":[
                {"record_id":"record-1","report_id":"report-1","study_id":"study-1","final_disposition":"INCLUDED"},
                {"record_id":"record-2","report_id":"report-2","study_id":"study-1","final_disposition":"INCLUDED"},
                {"record_id":"record-3","final_disposition":"EXCLUDED_TITLE_ABSTRACT"}]})
    }

    fn input() -> Value {
        let mut reviewer_values = Vec::new();
        for reviewer in ["A","B"] {
            reviewer_values.push(json!({"study_id":"study-1","reviewer_id":reviewer,"values":[
                {"field_id":"design","value":"RANDOMIZED_CONTROLLED_TRIAL","evidence":[{"source_id":"source-1","excerpt_id":"excerpt-1"}]},
                {"field_id":"sample_size","value":240,"unit":"participants","evidence":[{"source_id":"source-1","excerpt_id":"excerpt-1"}]},
                {"field_id":"follow_up_months","value":12,"unit":"months","evidence":[{"source_id":"source-2","excerpt_id":"excerpt-2"}]}
            ]}));
        }
        json!({"schema_id":SCHEMA,"schema_version":1,"review_id":"review-1","template_id":"template-1",
            "disease_id":"disease-1","target_id":"target-1",
            "reviewers":["A","B"],
            "fields":[
                {"field_id":"design","label":"Study design","data_type":"CATEGORICAL","allowed_values":["RANDOMIZED_CONTROLLED_TRIAL","PROSPECTIVE_COHORT"],"unit_policy":"NOT_APPLICABLE"},
                {"field_id":"sample_size","label":"Total sample size","data_type":"INTEGER","unit_policy":"REQUIRED"},
                {"field_id":"follow_up_months","label":"Follow-up duration","data_type":"NUMBER","unit_policy":"REQUIRED"}],
            "study_reports":[{"report_id":"report-1","study_id":"study-1","source_id":"source-1","packet_id":"packet-1"},
                {"report_id":"report-2","study_id":"study-1","source_id":"source-2","packet_id":"packet-2"}],
            "extractions":reviewer_values,"adjudications":[]})
    }

    fn validate(value: &Value, allow_synthetic: bool) -> Result<Value,String> {
        let reports = json!([report("packet-1","source-1","excerpt-1"),report("packet-2","source-2","excerpt-2")]);
        validate_study_data_extraction_json(&value.to_string(),&reconciliation().to_string(),&reports.to_string(),allow_synthetic)
    }

    #[test]
    fn accepts_dual_reviewer_extraction_for_included_study_with_multiple_reports() {
        let result=validate(&input(),true).unwrap();
        assert_eq!(result["report_status"],"CLINICAL_STUDY_DATA_EXTRACTION_VALIDATED_DUAL_REVIEWER_HUMAN_REPORTED");
        assert_eq!(result["included_study_count"],1);
        assert_eq!(result["included_report_count"],2);
        assert_eq!(result["extraction_count"],2);
        assert_eq!(result["studies"][0]["report_ids"].as_array().unwrap().len(),2);
        let fields=result["studies"][0]["fields"].as_array().unwrap();
        let sample_size=fields.iter().find(|field|field["field_id"]=="sample_size").unwrap();
        assert_eq!(sample_size["resolution_status"],"REVIEWER_AGREEMENT");
        assert_eq!(result["human_authority"]["adjudication_performed_by_mizan"],false);
    }

    #[test]
    fn requires_adjudication_for_disagreeing_extracted_values() {
        let mut value=input();
        value["extractions"][1]["values"][1]["value"]=json!(260);
        assert!(validate(&value,true).unwrap_err().contains("extraction disagreement requires explicit adjudication"));
        value["adjudications"]=json!([{"study_id":"study-1","field_id":"sample_size","adjudicator_id":"C",
            "value":250,"unit":"participants","rationale":"Checked the primary report and resolved the discrepancy.",
            "adjudicated_at":"2026-12-15T00:30:00Z","evidence":[{"source_id":"source-1","excerpt_id":"excerpt-1"}]}]);
        let result=validate(&value,true).unwrap();
        assert_eq!(result["disagreement_count"],1);
        assert_eq!(result["adjudicated_field_count"],1);
        let fields=result["studies"][0]["fields"].as_array().unwrap();
        let sample_size=fields.iter().find(|field|field["field_id"]=="sample_size").unwrap();
        assert_eq!(sample_size["value"],250);
        assert_eq!(sample_size["resolution_status"],"ADJUDICATED");
    }

    #[test]
    fn rejects_unnecessary_adjudication_and_adjudicator_who_is_an_extractor() {
        let mut value=input();
        value["adjudications"]=json!([{"study_id":"study-1","field_id":"sample_size","adjudicator_id":"C",
            "value":240,"unit":"participants","rationale":"No disagreement.","adjudicated_at":"2026-12-15T00:30:00Z",
            "evidence":[{"source_id":"source-1","excerpt_id":"excerpt-1"}]}]);
        assert!(validate(&value,true).unwrap_err().contains("unnecessary adjudication"));
        value["extractions"][1]["values"][1]["value"]=json!(260);
        value["adjudications"][0]["adjudicator_id"]=json!("A");
        assert!(validate(&value,true).unwrap_err().contains("must be independent"));
    }

    #[test]
    fn rejects_non_included_report_and_mismatched_study_link() {
        let mut value=input();
        value["study_reports"][0]["report_id"]=json!("record-3");
        assert!(validate(&value,true).unwrap_err().contains("does not match an INCLUDED report/study mapping"));
        value=input();
        value["study_reports"][0]["study_id"]=json!("different-study");
        assert!(validate(&value,true).unwrap_err().contains("does not match an INCLUDED report/study mapping"));
    }

    #[test]
    fn rejects_missing_reviewer_field_and_duplicate_reviewer_extraction() {
        let mut value=input();
        value["extractions"][0]["values"].as_array_mut().unwrap().pop();
        assert!(validate(&value,true).unwrap_err().contains("must extract every template field"));
        value=input();
        let duplicate=value["extractions"][0].clone();
        value["extractions"].as_array_mut().unwrap().push(duplicate);
        assert!(validate(&value,true).unwrap_err().contains("duplicate extraction"));
    }

    #[test]
    fn rejects_wrong_value_type_unit_and_unverified_excerpt() {
        let mut value=input();
        value["extractions"][0]["values"][1]["value"]=json!("240");
        assert!(validate(&value,true).unwrap_err().contains("must be an integer"));
        value=input();
        value["extractions"][0]["values"][1].as_object_mut().unwrap().remove("unit");
        assert!(validate(&value,true).unwrap_err().contains("requires a non-empty unit"));
        value=input();
        value["extractions"][0]["values"][0]["evidence"][0]["excerpt_id"]=json!("not-verified");
        assert!(validate(&value,true).unwrap_err().contains("unverified source excerpt"));
    }

    #[test]
    fn production_rejects_synthetic_source_packets() {
        assert!(validate(&input(),false).unwrap_err().contains("production data extraction rejects synthetic"));
    }

    #[test]
    fn rejects_excerpt_from_another_packet_when_source_id_is_shared_across_studies() {
        let mut value = input();
        value["study_reports"][1]["study_id"] = json!("study-2");
        value["study_reports"][1]["packet_id"] = json!("packet-3");
        value["study_reports"][1]["source_id"] = json!("source-1");

        // Keep the original study internally valid after moving report-2 to study-2:
        // study-1 no longer owns source-2, so its reviewers must cite study-1's source.
        for reviewer in value["extractions"].as_array_mut().unwrap() {
            reviewer["values"][2]["evidence"] =
                json!([{"source_id":"source-1","excerpt_id":"excerpt-1"}]);
        }

        for reviewer in ["A", "B"] {
            let mut extraction = value["extractions"].as_array().unwrap().iter()
                .find(|row| row["reviewer_id"] == reviewer).unwrap().clone();
            extraction["study_id"] = json!("study-2");
            for field in extraction["values"].as_array_mut().unwrap() {
                field["evidence"] = json!([{"source_id":"source-1","excerpt_id":"excerpt-3"}]);
            }
            value["extractions"].as_array_mut().unwrap().push(extraction);
        }
        value["extractions"][2]["values"][0]["evidence"][0]["excerpt_id"] = json!("excerpt-1");

        let mut reconciliation = reconciliation();
        reconciliation["record_report_links"][1]["study_id"] = json!("study-2");
        let reports = json!([
            report("packet-1", "source-1", "excerpt-1"),
            report("packet-3", "source-1", "excerpt-3")
        ]);
        let error = validate_study_data_extraction_json(
            &value.to_string(), &reconciliation.to_string(), &reports.to_string(), true
        ).unwrap_err();
        assert!(error.contains("which is not linked to this study"));
    }

    #[test]
    fn rejects_report_mapped_to_the_wrong_verified_source_packet() {
        let mut value=input();
        value["study_reports"][0]["packet_id"]=json!("packet-2");
        assert!(validate(&value,true).unwrap_err().contains("is not a verified packet for source_id"));
    }

    #[test]
    fn rejects_verified_source_packet_for_a_different_disease_or_target() {
        let mut reports=json!([report("packet-1","source-1","excerpt-1"),report("packet-2","source-2","excerpt-2")]);
        reports[1]["target_id"]=json!("unrelated-target");
        assert!(validate_study_data_extraction_json(&input().to_string(),&reconciliation().to_string(),
            &reports.to_string(),true).unwrap_err().contains("does not match the extraction disease_id and target_id"));
    }

    #[test]
    fn rejects_report_study_mapping_that_is_not_complete() {
        let mut value=input();
        value["study_reports"].as_array_mut().unwrap().pop();
        assert!(validate(&value,true).unwrap_err().contains("map every included report exactly once"));
    }
}

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const INPUT_REGISTRY_ID: &str = "MIZAN-CLINICAL-EVIDENCE-APPRAISAL-INPUT-v1";

fn required_text<'a>(row: &'a Value, field: &str, record_id: &str) -> Result<&'a str, String> {
    row.get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("clinical evidence record {record_id} requires non-empty {field}"))
}

fn accepted_design(design: &str) -> bool {
    matches!(design,
        "SYSTEMATIC_REVIEW" | "META_ANALYSIS" |
        "RANDOMIZED_CONTROLLED_TRIAL" | "NON_RANDOMIZED_INTERVENTION" |
        "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" | "CASE_CONTROL" |
        "CASE_SERIES" | "CASE_REPORT" | "PRECLINICAL_ANIMAL" | "IN_VITRO" |
        "CLINICAL_GUIDELINE" | "CLINICAL_EVIDENCE_SUMMARY" |
        "REGULATORY_LABEL_SUMMARY" | "CLINICAL_TRIAL_REGISTRY"
    )
}

fn allowed_source_types(design: &str) -> &'static [&'static str] {
    match design {
        "SYSTEMATIC_REVIEW" => &["SYSTEMATIC_REVIEW"],
        "META_ANALYSIS" => &["META_ANALYSIS"],
        "RANDOMIZED_CONTROLLED_TRIAL" | "NON_RANDOMIZED_INTERVENTION" |
        "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" | "CASE_CONTROL" |
        "CASE_SERIES" | "CASE_REPORT" => &["PRIMARY_CLINICAL_STUDY"],
        "PRECLINICAL_ANIMAL" | "IN_VITRO" => &["PRIMARY_PRECLINICAL_STUDY"],
        "CLINICAL_GUIDELINE" => &["PROFESSIONAL_GUIDELINE"],
        "CLINICAL_EVIDENCE_SUMMARY" => &[
            "GOVERNMENT_CLINICAL_EVIDENCE",
            "GOVERNMENT_CLINICAL_INFORMATION",
            "SPECIALIST_RESEARCH_FOUNDATION_REVIEW",
        ],
        "REGULATORY_LABEL_SUMMARY" => &[
            "REGULATORY_LABEL",
            "REGULATORY_ANNOUNCEMENT",
            "REGULATORY_APPROVAL",
        ],
        "CLINICAL_TRIAL_REGISTRY" => &["CLINICAL_TRIAL_REGISTRY"],
        _ => &[],
    }
}

fn requires_sample_size(design: &str) -> bool {
    matches!(design,
        "RANDOMIZED_CONTROLLED_TRIAL" | "NON_RANDOMIZED_INTERVENTION" |
        "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" | "CASE_CONTROL" |
        "CASE_SERIES" | "CASE_REPORT" | "PRECLINICAL_ANIMAL" | "IN_VITRO"
    )
}

fn clinical_scope(design: &str) -> &'static str {
    match design {
        "PRECLINICAL_ANIMAL" | "IN_VITRO" => "NONCLINICAL_NOT_CLINICAL",
        "RANDOMIZED_CONTROLLED_TRIAL" | "NON_RANDOMIZED_INTERVENTION" |
        "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" | "CASE_CONTROL" |
        "CASE_SERIES" | "CASE_REPORT" => "CLINICAL_PRIMARY_STUDY_NOT_GRADED",
        "SYSTEMATIC_REVIEW" | "META_ANALYSIS" => "SECONDARY_EVIDENCE_NOT_GRADED",
        "CLINICAL_GUIDELINE" | "CLINICAL_EVIDENCE_SUMMARY" =>
            "GUIDELINE_OR_EVIDENCE_SUMMARY_NOT_GRADED",
        "REGULATORY_LABEL_SUMMARY" => "REGULATORY_RECORD_NOT_GRADED",
        "CLINICAL_TRIAL_REGISTRY" => "TRIAL_REGISTRY_RECORD_NOT_RESULTS",
        _ => "UNCLASSIFIED_NOT_GRADED",
    }
}

/// Validate an evidence-intake record against the disease/target/source registry.
/// This checks schema and provenance only; it does not read or grade the study itself.
pub fn assess_clinical_evidence_json(input_raw: &str, registry_raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|error| format!("invalid clinical evidence intake JSON: {error}"))?;
    if input.get("schema_version").and_then(Value::as_u64) != Some(1)
        || input.get("registry_id").and_then(Value::as_str) != Some(INPUT_REGISTRY_ID)
    {
        return Err(format!("unsupported clinical evidence intake identity or schema version: {INPUT_REGISTRY_ID}"));
    }

    let registry = crate::registry::filter_disease_target_registry_json(registry_raw, None)?;
    let diseases = registry.get("diseases").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing diseases".to_string())?;
    let targets = registry.get("targets").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing targets".to_string())?;
    let sources = registry.get("sources").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing sources".to_string())?;
    let records = input.get("records").and_then(Value::as_array)
        .ok_or_else(|| "clinical evidence intake field records must be an array".to_string())?;
    if records.is_empty() {
        return Err("clinical evidence intake must contain at least one record".into());
    }

    let mut record_ids = BTreeSet::new();
    let mut appraisals = Vec::with_capacity(records.len());
    for record in records {
        let record_id = required_text(record, "record_id", "UNIDENTIFIED")?;
        if !record_ids.insert(record_id.to_string()) {
            return Err(format!("duplicate clinical evidence record_id: {record_id}"));
        }
        let disease_id = required_text(record, "disease_id", record_id)?;
        let target_id = required_text(record, "target_id", record_id)?;
        let source_id = required_text(record, "source_id", record_id)?;
        let design = required_text(record, "study_design", record_id)?;

        if !accepted_design(design) {
            return Err(format!("clinical evidence record {record_id} has unsupported study_design {design}"));
        }

        let disease = diseases.iter()
            .find(|row| row.get("disease_id").and_then(Value::as_str) == Some(disease_id))
            .ok_or_else(|| format!("clinical evidence record {record_id} references unknown disease {disease_id}"))?;
        let target = targets.iter()
            .find(|row| row.get("target_id").and_then(Value::as_str) == Some(target_id))
            .ok_or_else(|| format!("clinical evidence record {record_id} references unknown target {target_id}"))?;
        if target.get("disease_id").and_then(Value::as_str) != Some(disease_id) {
            return Err(format!("clinical evidence record {record_id}: target {target_id} does not belong to disease {disease_id}"));
        }
        let source = sources.iter()
            .find(|row| row.get("source_id").and_then(Value::as_str) == Some(source_id))
            .ok_or_else(|| format!("clinical evidence record {record_id} references unknown source {source_id}"))?;

        let disease_links_source = disease.get("source_ids").and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(source_id)));
        let target_links_source = target.get("source_ids").and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(source_id)));
        if !disease_links_source || !target_links_source {
            return Err(format!("clinical evidence record {record_id}: source {source_id} must be linked to both disease {disease_id} and target {target_id}"));
        }

        let source_type = source.get("source_type").and_then(Value::as_str).unwrap_or("");
        if !allowed_source_types(design).contains(&source_type) {
            return Err(format!("clinical evidence record {record_id}: study_design {design} is incompatible with source_type {source_type}"));
        }

        for field in ["population", "comparator", "primary_endpoint", "follow_up", "jurisdiction", "limitations"] {
            required_text(record, field, record_id)?;
        }

        let outcome = required_text(record, "outcome_direction", record_id)?;
        if !["POSITIVE", "NEGATIVE", "NULL", "MIXED", "NOT_REPORTED"].contains(&outcome) {
            return Err(format!("clinical evidence record {record_id} has unsupported outcome_direction {outcome}"));
        }
        let risk_of_bias = required_text(record, "risk_of_bias", record_id)?;
        if !["LOW", "SOME_CONCERNS", "HIGH", "NOT_ASSESSED"].contains(&risk_of_bias) {
            return Err(format!("clinical evidence record {record_id} has unsupported risk_of_bias {risk_of_bias}"));
        }
        let replication = required_text(record, "replication_status", record_id)?;
        if ![
            "INDEPENDENTLY_REPLICATED",
            "NOT_INDEPENDENTLY_REPLICATED",
            "NOT_ASSESSED",
            "NOT_APPLICABLE",
        ].contains(&replication) {
            return Err(format!("clinical evidence record {record_id} has unsupported replication_status {replication}"));
        }

        match record.get("sample_size") {
            Some(value) => {
                if value.as_u64().filter(|size| *size > 0).is_none() {
                    return Err(format!("clinical evidence record {record_id} sample_size must be a positive integer"));
                }
            }
            None if requires_sample_size(design) => {
                return Err(format!("clinical evidence record {record_id} study_design {design} requires a positive sample_size"));
            }
            None => {}
        }

        if let Some(preregistered) = record.get("preregistered") {
            if preregistered.as_bool().is_none() {
                return Err(format!("clinical evidence record {record_id} preregistered must be boolean when supplied"));
            }
        }

        match (record.get("effect_estimate"), record.get("effect_measure")) {
            (Some(estimate), Some(measure)) if estimate.as_f64().is_some() => {
                if measure.as_str().map(str::trim).filter(|value| !value.is_empty()).is_none() {
                    return Err(format!("clinical evidence record {record_id} effect_measure must be non-empty when effect_estimate is supplied"));
                }
            }
            (Some(_), _) => {
                return Err(format!("clinical evidence record {record_id} effect_estimate requires a numeric value and effect_measure"));
            }
            (None, Some(_)) => {
                return Err(format!("clinical evidence record {record_id} effect_measure cannot be supplied without effect_estimate"));
            }
            (None, None) => {}
        }

        if let Some(interval) = record.get("confidence_interval") {
            let estimate = record.get("effect_estimate").and_then(Value::as_f64)
                .ok_or_else(|| format!("clinical evidence record {record_id} confidence_interval requires effect_estimate"))?;
            let lower = interval.get("lower").and_then(Value::as_f64)
                .ok_or_else(|| format!("clinical evidence record {record_id} confidence_interval requires numeric lower"))?;
            let upper = interval.get("upper").and_then(Value::as_f64)
                .ok_or_else(|| format!("clinical evidence record {record_id} confidence_interval requires numeric upper"))?;
            if lower > upper || estimate < lower || estimate > upper {
                return Err(format!("clinical evidence record {record_id} confidence_interval bounds must be ordered and contain effect_estimate"));
            }
        }

        let source_reference = json!({
            "source_id": source_id,
            "title": source.get("title"),
            "publisher": source.get("publisher"),
            "published_or_updated": source.get("published_or_updated"),
            "source_type": source_type,
            "accessed_on": source.get("accessed_on"),
            "url": source.get("url"),
        });
        appraisals.push(json!({
            "record_id": record_id,
            "disease_id": disease_id,
            "target_id": target_id,
            "source_id": source_id,
            "study_design": design,
            "intake_record": record.clone(),
            "source_reference": source_reference,
            "record_validation_status": "SCHEMA_AND_PROVENANCE_VALIDATED",
            "source_link_status": "SOURCE_LINKED_TO_TARGET_AND_DISEASE",
            "evidence_appraisal_status": "NOT_GRADED_BY_MIZAN",
            "human_review_status": "PENDING_HUMAN_APPRAISAL",
            "source_content_verified_by_mizan": false,
            "risk_of_bias_provenance": "USER_SUPPLIED_NOT_VERIFIED_BY_MIZAN",
            "replication_provenance": "USER_SUPPLIED_NOT_VERIFIED_BY_MIZAN",
            "clinical_scope_status": clinical_scope(design),
            "clinical_conclusion_inferred": false,
            "clinical_recommendation_generated": false,
        }));
    }

    let fixture_marker = match input.get("fixture_marker") {
        Some(value) => Some(value.as_str()
            .filter(|marker| !marker.trim().is_empty())
            .ok_or_else(|| "fixture_marker must be a non-empty string when supplied".to_string())?),
        None => None,
    };

    Ok(json!({
        "schema_version": 1,
        "report_status": "APPRAISAL_INTAKE_VALIDATED_PENDING_HUMAN_REVIEW",
        "assessment_scope": "SCHEMA_AND_PROVENANCE_INTAKE_ONLY_STUDY_CONTENT_NOT_APPRAISED",
        "record_count": appraisals.len(),
        "records": appraisals,
        "methodology_trace": [
            {
                "module_id": "TARTEEB",
                "status": "INPUT_SCHEMA_AND_REQUIRED_FIELDS_VALIDATED"
            },
            {
                "module_id": "ISTIDLAL",
                "status": "DISEASE_TARGET_SOURCE_LINKS_AND_DESIGN_COMPATIBILITY_VALIDATED_SOURCE_CONTENT_NOT_REVIEWED"
            },
            {
                "module_id": "TAHAQQIQ",
                "status": "BIAS_AND_REPLICATION_FIELDS_RECORDED_ONLY_INDEPENDENT_FALSIFICATION_NOT_PERFORMED"
            },
            {
                "module_id": "UMRAN",
                "status": "POPULATION_COMPARATOR_FOLLOW_UP_AND_JURISDICTION_RECORDED_CAUSAL_GENERALIZATION_REVIEW_NOT_PERFORMED"
            }
        ],
        "human_review_required": true,
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "dose_or_safety_inference_generated": false,
        "mizan_experiment_claimed": false,
        "automatic_certainty_grade": "NOT_GRADED_BY_MIZAN",
        "fixture_marker": fixture_marker,
        "fixture_marker_provenance": if fixture_marker.is_some() { "USER_SUPPLIED_NOT_VERIFIED" } else { "NOT_SUPPLIED" },
        "warning": "This output validates intake structure and registry provenance only. It does not verify source contents, appraise risk of bias, grade certainty, establish efficacy or safety, recommend care, infer doses, or represent an experiment performed by MIZAN."
    }))
}


const SOURCE_PACKET_REGISTRY_ID: &str = "MIZAN-CLINICAL-SOURCE-PACKET-v1";
const MAX_SOURCE_ARTIFACT_BYTES: usize = 100 * 1024 * 1024;
const MAX_EXTRACTED_TEXT_BYTES: usize = 25 * 1024 * 1024;
const MAX_SOURCE_EXCERPTS: usize = 100;

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes.iter().enumerate().all(|(index, byte)| {
        matches!(index, 4 | 7) || byte.is_ascii_digit()
    }) {
        return false;
    }
    let month = value[5..7].parse::<u32>().unwrap_or(0);
    let day = value[8..10].parse::<u32>().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// Verify a primary clinical-source packet entirely offline.
///
/// This proves only:
/// - packet metadata matches the registered primary-source record;
/// - SHA-256 digests are computed for the supplied original bytes and extracted text;
/// - every quoted excerpt occurs exactly once in the supplied extracted text.
///
/// It does NOT authenticate the publisher, verify a digital signature, parse a PDF,
/// or prove that extraction faithfully represents the original artifact.
pub fn verify_primary_source_packet_json(
    packet_raw: &str,
    registry_raw: &str,
    original_artifact: &[u8],
    extracted_text: &str,
) -> Result<Value, String> {
    let packet: Value = serde_json::from_str(packet_raw)
        .map_err(|error| format!("invalid clinical source packet JSON: {error}"))?;
    if packet.get("schema_version").and_then(Value::as_u64) != Some(1)
        || packet.get("registry_id").and_then(Value::as_str) != Some(SOURCE_PACKET_REGISTRY_ID)
    {
        return Err(format!("unsupported clinical source packet identity or schema version: {SOURCE_PACKET_REGISTRY_ID}"));
    }

    let packet_id = required_text(&packet, "packet_id", "PACKET")?;
    let source_id = required_text(&packet, "source_id", packet_id)?;
    let disease_id = required_text(&packet, "disease_id", packet_id)?;
    let target_id = required_text(&packet, "target_id", packet_id)?;
    let source_url = required_text(&packet, "source_url", packet_id)?;
    let packet_doi = required_text(&packet, "doi", packet_id)?;
    let packet_pmid = required_text(&packet, "pmid", packet_id)?;
    let packet_pmcid = required_text(&packet, "pmcid", packet_id)?;
    let retrieved_on = required_text(&packet, "retrieved_on", packet_id)?;
    let artifact_format = required_text(&packet, "artifact_format", packet_id)?;
    let extraction_method = required_text(&packet, "extraction_method", packet_id)?;
    let extractor = required_text(&packet, "extractor", packet_id)?;
    let extractor_version = required_text(&packet, "extractor_version", packet_id)?;
    let rights_basis = required_text(&packet, "rights_basis", packet_id)?;

    if !valid_iso_date(retrieved_on) {
        return Err(format!("clinical source packet {packet_id} retrieved_on must use YYYY-MM-DD"));
    }
    if !source_url.starts_with("https://") {
        return Err(format!("clinical source packet {packet_id} source_url must use HTTPS"));
    }
    if !["PDF", "PMC_JATS_XML", "HTML_ARCHIVE", "SYNTHETIC_FIXTURE"].contains(&artifact_format) {
        return Err(format!("clinical source packet {packet_id} has unsupported artifact_format {artifact_format}"));
    }
    if !["PDF_TEXT_EXTRACTION", "PMC_JATS_XML_EXTRACTION", "HTML_TEXT_EXTRACTION", "SYNTHETIC_FIXTURE"].contains(&extraction_method) {
        return Err(format!("clinical source packet {packet_id} has unsupported extraction_method {extraction_method}"));
    }
    if ![
        "OPEN_ACCESS_LICENSE",
        "INSTITUTIONAL_ACCESS",
        "USER_SUPPLIED_LAWFUL_COPY",
        "PUBLIC_DOMAIN",
        "SYNTHETIC_TEST_FIXTURE",
    ].contains(&rights_basis) {
        return Err(format!("clinical source packet {packet_id} has unsupported rights_basis {rights_basis}"));
    }
    let fixture_marker = packet.get("fixture_marker").and_then(Value::as_str);
    if rights_basis == "SYNTHETIC_TEST_FIXTURE"
        && !fixture_marker.map(|value| value.starts_with("SYNTHETIC_")).unwrap_or(false)
    {
        return Err(format!("clinical source packet {packet_id} requires an explicit SYNTHETIC_ fixture_marker for synthetic rights_basis"));
    }
    if artifact_format == "SYNTHETIC_FIXTURE" && rights_basis != "SYNTHETIC_TEST_FIXTURE" {
        return Err(format!("clinical source packet {packet_id} synthetic artifact format requires SYNTHETIC_TEST_FIXTURE rights_basis"));
    }
    if extraction_method == "SYNTHETIC_FIXTURE" && rights_basis != "SYNTHETIC_TEST_FIXTURE" {
        return Err(format!("clinical source packet {packet_id} synthetic extraction method requires SYNTHETIC_TEST_FIXTURE rights_basis"));
    }

    if original_artifact.is_empty() || original_artifact.len() > MAX_SOURCE_ARTIFACT_BYTES {
        return Err(format!("clinical source packet {packet_id} original artifact must be non-empty and at most {MAX_SOURCE_ARTIFACT_BYTES} bytes"));
    }
    if extracted_text.trim().is_empty() || extracted_text.len() > MAX_EXTRACTED_TEXT_BYTES {
        return Err(format!("clinical source packet {packet_id} extracted text must be non-empty and at most {MAX_EXTRACTED_TEXT_BYTES} bytes"));
    }

    let registry = crate::registry::filter_disease_target_registry_json(registry_raw, None)?;
    let diseases = registry.get("diseases").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing diseases".to_string())?;
    let targets = registry.get("targets").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing targets".to_string())?;
    let sources = registry.get("sources").and_then(Value::as_array)
        .ok_or_else(|| "validated disease registry is missing sources".to_string())?;

    let disease = diseases.iter()
        .find(|row| row.get("disease_id").and_then(Value::as_str) == Some(disease_id))
        .ok_or_else(|| format!("clinical source packet {packet_id} references unknown disease {disease_id}"))?;
    let target = targets.iter()
        .find(|row| row.get("target_id").and_then(Value::as_str) == Some(target_id))
        .ok_or_else(|| format!("clinical source packet {packet_id} references unknown target {target_id}"))?;
    if target.get("disease_id").and_then(Value::as_str) != Some(disease_id) {
        return Err(format!("clinical source packet {packet_id}: target {target_id} does not belong to disease {disease_id}"));
    }
    let source = sources.iter()
        .find(|row| row.get("source_id").and_then(Value::as_str) == Some(source_id))
        .ok_or_else(|| format!("clinical source packet {packet_id} references unknown source {source_id}"))?;

    if source.get("source_type").and_then(Value::as_str) != Some("PRIMARY_CLINICAL_STUDY") {
        return Err(format!("clinical source packet {packet_id} requires PRIMARY_CLINICAL_STUDY source type"));
    }
    let disease_links_source = disease.get("source_ids").and_then(Value::as_array)
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(source_id)));
    let target_links_source = target.get("source_ids").and_then(Value::as_array)
        .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(source_id)));
    if !disease_links_source || !target_links_source {
        return Err(format!("clinical source packet {packet_id}: source {source_id} must be linked to both disease {disease_id} and target {target_id}"));
    }

    let registered_url = source.get("url").and_then(Value::as_str).unwrap_or("");
    if source_url != registered_url {
        return Err(format!("clinical source packet {packet_id} source_url does not match the registry's canonical URL"));
    }
    for (field, packet_value) in [("doi", packet_doi), ("pmid", packet_pmid), ("pmcid", packet_pmcid)] {
        let registered = source.get(field).and_then(Value::as_str)
            .ok_or_else(|| format!("registered primary source {source_id} is missing {field}"))?;
        if packet_value != registered {
            return Err(format!("clinical source packet {packet_id} {field} does not match the registered bibliographic identifier"));
        }
    }
    if let Some(packet_full_text_url) = packet.get("full_text_url").and_then(Value::as_str) {
        let registered_full_text_url = source.get("full_text_url").and_then(Value::as_str).unwrap_or("");
        if !packet_full_text_url.starts_with("https://") || packet_full_text_url != registered_full_text_url {
            return Err(format!("clinical source packet {packet_id} full_text_url does not match the registered full-text URL"));
        }
    }

    let excerpts = packet.get("excerpts").and_then(Value::as_array)
        .ok_or_else(|| format!("clinical source packet {packet_id} excerpts must be an array"))?;
    if excerpts.is_empty() || excerpts.len() > MAX_SOURCE_EXCERPTS {
        return Err(format!("clinical source packet {packet_id} requires between 1 and {MAX_SOURCE_EXCERPTS} excerpts"));
    }

    let mut excerpt_ids = BTreeSet::new();
    let mut verified_excerpts = Vec::with_capacity(excerpts.len());
    for excerpt in excerpts {
        let excerpt_id = required_text(excerpt, "excerpt_id", packet_id)?;
        let claim_id = required_text(excerpt, "claim_id", packet_id)?;
        let location = required_text(excerpt, "location", packet_id)?;
        let exact_text = required_text(excerpt, "exact_text", packet_id)?;
        if !excerpt_ids.insert(excerpt_id.to_string()) {
            return Err(format!("clinical source packet {packet_id} has duplicate excerpt_id {excerpt_id}"));
        }
        if exact_text.len() < 12 || exact_text.len() > 16_384 {
            return Err(format!("clinical source packet {packet_id} excerpt {excerpt_id} must be 12..=16384 bytes"));
        }
        let positions = extracted_text.match_indices(exact_text).map(|(offset, _)| offset).collect::<Vec<_>>();
        if positions.len() != 1 {
            return Err(format!("clinical source packet {packet_id} excerpt {excerpt_id} must occur exactly once in extracted text; found {}", positions.len()));
        }
        let byte_start = positions[0];
        let byte_end = byte_start + exact_text.len();
        verified_excerpts.push(json!({
            "excerpt_id": excerpt_id,
            "claim_id": claim_id,
            "location": location,
            "location_provenance": "USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION",
            "exact_text_sha256": sha256_hex(exact_text.as_bytes()),
            "byte_start": byte_start,
            "byte_end_exclusive": byte_end,
            "exact_occurrences": 1,
            "match_status": "EXACT_TEXT_MATCHED_ONCE"
        }));
    }

    let source_reference = json!({
        "source_id": source_id,
        "title": source.get("title"),
        "publisher": source.get("publisher"),
        "source_type": source.get("source_type"),
        "url": registered_url,
        "full_text_url": source.get("full_text_url"),
        "doi": source.get("doi"),
        "pmid": source.get("pmid"),
        "pmcid": source.get("pmcid")
    });

    Ok(json!({
        "schema_version": 1,
        "report_status": "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_PENDING_HUMAN_REVIEW",
        "packet_id": packet_id,
        "disease_id": disease_id,
        "target_id": target_id,
        "source_reference": source_reference,
        "source_identity_status": "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
        "source_artifact_sha256": sha256_hex(original_artifact),
        "extracted_text_sha256": sha256_hex(extracted_text.as_bytes()),
        "packet_json_sha256": sha256_hex(packet_raw.as_bytes()),
        "artifact_format": artifact_format,
        "extraction_method": extraction_method,
        "extractor": extractor,
        "extractor_version": extractor_version,
        "retrieved_on": retrieved_on,
        "rights_basis": rights_basis,
        "excerpt_count": verified_excerpts.len(),
        "verified_excerpts": verified_excerpts,
        "source_authentication_status": "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
        "extraction_fidelity_status": "NOT_INDEPENDENTLY_VERIFIED",
        "source_location_status": "USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION",
        "clinical_interpretation_status": "NOT_PERFORMED",
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "human_review_required": true,
        "fixture_marker": fixture_marker,
        "warning": "MIZAN hashed the supplied original bytes and extracted text and verified exact excerpt occurrence. It did not authenticate the publisher or download chain, parse the source file, verify extraction fidelity, confirm page/section labels, assess risk of bias, grade certainty, or infer clinical conclusions."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry_value() -> Value {
        serde_json::from_str(include_str!("../corpus/disease_research_targets.json")).unwrap()
    }

    fn valid_input() -> Value {
        json!({
            "schema_version": 1,
            "registry_id": INPUT_REGISTRY_ID,
            "fixture_marker": "SYNTHETIC_UNIT_TEST_NOT_CLINICAL_EVIDENCE",
            "records": [{
                "record_id": "synthetic-guideline-intake",
                "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
                "target_id": "pdac-brca1-brca2-palb2",
                "source_id": "med-pancreas-asco",
                "study_design": "CLINICAL_GUIDELINE",
                "population": "Guideline-defined metastatic PDAC population; details require source review",
                "comparator": "NOT_REPORTED_IN_REGISTRY_METADATA",
                "primary_endpoint": "NOT_REPORTED_IN_REGISTRY_METADATA",
                "outcome_direction": "NOT_REPORTED",
                "risk_of_bias": "NOT_ASSESSED",
                "replication_status": "NOT_ASSESSED",
                "follow_up": "NOT_REPORTED_IN_REGISTRY_METADATA",
                "jurisdiction": "United States guideline source; jurisdiction and currency require human review",
                "limitations": "Synthetic unit-test record; no study results or clinical outcomes represented."
            }]
        })
    }

    fn assess(value: &Value, registry: &Value) -> Result<Value, String> {
        assess_clinical_evidence_json(&value.to_string(), &registry.to_string())
    }

    fn primary_source_packet() -> Value {
        json!({
            "schema_version": 1,
            "registry_id": SOURCE_PACKET_REGISTRY_ID,
            "packet_id": "synthetic-polo-source-packet",
            "source_id": "med-pancreas-polo-primary",
            "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
            "target_id": "pdac-brca1-brca2-palb2",
            "source_url": "https://pubmed.ncbi.nlm.nih.gov/31157963/",
            "full_text_url": "https://pmc.ncbi.nlm.nih.gov/articles/PMC6810605/",
            "doi": "10.1056/NEJMoa1903387",
            "pmid": "31157963",
            "pmcid": "PMC6810605",
            "retrieved_on": "2026-12-13",
            "artifact_format": "SYNTHETIC_FIXTURE",
            "extraction_method": "SYNTHETIC_FIXTURE",
            "extractor": "MIZAN_CI_SYNTHETIC_FIXTURE",
            "extractor_version": "1",
            "rights_basis": "SYNTHETIC_TEST_FIXTURE",
            "fixture_marker": "SYNTHETIC_CI_FIXTURE_NOT_ARTICLE_CONTENT",
            "excerpts": [{
                "excerpt_id": "synthetic-excerpt-001",
                "claim_id": "SYNTHETIC_CLAIM_NOT_CLINICAL",
                "location": "SYNTHETIC_FIXTURE_LOCATION_NOT_A_REAL_PAGE",
                "exact_text": "SYNTHETIC-ONLY unique excerpt used to test exact byte anchoring."
            }]
        })
    }

    fn source_packet_registry() -> Value {
        serde_json::from_str(include_str!("../corpus/disease_research_targets.json")).unwrap()
    }

    fn verify_packet(packet: &Value, registry: &Value, artifact: &[u8], text: &str) -> Result<Value, String> {
        verify_primary_source_packet_json(&packet.to_string(), &registry.to_string(), artifact, text)
    }

    const SYNTHETIC_ARTIFACT: &[u8] = b"MIZAN_SYNTHETIC_SOURCE_ARTIFACT_NOT_A_REAL_PAPER";
    const SYNTHETIC_EXTRACT: &str = "MIZAN SYNTHETIC SOURCE EXTRACT.\nSYNTHETIC-ONLY unique excerpt used to test exact byte anchoring.\nNo clinical data, patient outcomes, doses or medical claims are represented.\n";

    #[test]
    fn primary_source_packet_binds_bibliography_hashes_and_exact_excerpt_without_authenticity_claim() {
        let packet = primary_source_packet();
        let registry = source_packet_registry();
        let report = verify_packet(&packet, &registry, SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT).unwrap();
        assert_eq!(report["report_status"], "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_PENDING_HUMAN_REVIEW");
        assert_eq!(report["source_identity_status"], "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED");
        assert_eq!(report["source_reference"]["doi"], "10.1056/NEJMoa1903387");
        assert_eq!(report["source_reference"]["pmid"], "31157963");
        assert_eq!(report["source_reference"]["pmcid"], "PMC6810605");
        assert_eq!(report["source_artifact_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(report["extracted_text_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(report["packet_json_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(report["verified_excerpts"][0]["exact_occurrences"], 1);
        assert_eq!(report["verified_excerpts"][0]["match_status"], "EXACT_TEXT_MATCHED_ONCE");
        assert_eq!(report["source_authentication_status"], "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN");
        assert_eq!(report["extraction_fidelity_status"], "NOT_INDEPENDENTLY_VERIFIED");
        assert_eq!(report["clinical_conclusion_inferred"], false);
        assert_eq!(report["clinical_recommendation_generated"], false);
        assert_eq!(report["human_review_required"], true);
        assert_eq!(report["fixture_marker"], "SYNTHETIC_CI_FIXTURE_NOT_ARTICLE_CONTENT");
    }

    #[test]
    fn primary_source_packet_rejects_non_primary_registry_source() {
        let packet = primary_source_packet();
        let mut registry = source_packet_registry();
        let source = registry["sources"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["source_id"] == "med-pancreas-polo-primary").unwrap();
        source["source_type"] = json!("PROFESSIONAL_GUIDELINE");
        assert!(verify_packet(&packet, &registry, SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT)
            .unwrap_err().contains("requires PRIMARY_CLINICAL_STUDY"));
    }

    #[test]
    fn primary_source_packet_rejects_wrong_canonical_url_or_bibliographic_identifier() {
        let mut packet = primary_source_packet();
        packet["source_url"] = json!("https://example.org/other-paper");
        assert!(verify_packet(&packet, &source_packet_registry(), SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT)
            .unwrap_err().contains("canonical URL"));

        let mut packet = primary_source_packet();
        packet["doi"] = json!("10.0000/not-the-registered-paper");
        assert!(verify_packet(&packet, &source_packet_registry(), SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT)
            .unwrap_err().contains("doi does not match"));
    }

    #[test]
    fn primary_source_packet_rejects_missing_or_ambiguous_exact_excerpts() {
        let mut packet = primary_source_packet();
        packet["excerpts"][0]["exact_text"] = json!("This text is not in the supplied extract.");
        assert!(verify_packet(&packet, &source_packet_registry(), SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT)
            .unwrap_err().contains("found 0"));

        let packet = primary_source_packet();
        let duplicated_text = format!("{SYNTHETIC_EXTRACT}SYNTHETIC-ONLY unique excerpt used to test exact byte anchoring.\n");
        assert!(verify_packet(&packet, &source_packet_registry(), SYNTHETIC_ARTIFACT, &duplicated_text)
            .unwrap_err().contains("found 2"));
    }

    #[test]
    fn primary_source_packet_rejects_source_not_linked_to_selected_target() {
        let packet = primary_source_packet();
        let mut registry = source_packet_registry();
        let target = registry["targets"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["target_id"] == "pdac-brca1-brca2-palb2").unwrap();
        target["source_ids"] = json!(["med-pancreas-asco"]);
        assert!(verify_packet(&packet, &registry, SYNTHETIC_ARTIFACT, SYNTHETIC_EXTRACT)
            .unwrap_err().contains("source med-pancreas-polo-primary"));
    }

    #[test]
    fn primary_source_packet_rejects_empty_artifact_or_text() {
        let packet = primary_source_packet();
        let registry = source_packet_registry();
        assert!(verify_packet(&packet, &registry, b"", SYNTHETIC_EXTRACT).unwrap_err().contains("original artifact"));
        assert!(verify_packet(&packet, &registry, SYNTHETIC_ARTIFACT, "  \n ").unwrap_err().contains("extracted text"));
    }

    #[test]
    fn guideline_intake_validates_provenance_and_remains_pending_human_review() {
        let report = assess(&valid_input(), &registry_value()).unwrap();
        assert_eq!(report["report_status"], "APPRAISAL_INTAKE_VALIDATED_PENDING_HUMAN_REVIEW");
        assert_eq!(report["record_count"], 1);
        assert_eq!(report["records"][0]["source_link_status"], "SOURCE_LINKED_TO_TARGET_AND_DISEASE");
        assert_eq!(report["records"][0]["evidence_appraisal_status"], "NOT_GRADED_BY_MIZAN");
        assert_eq!(report["records"][0]["human_review_status"], "PENDING_HUMAN_APPRAISAL");
        assert_eq!(report["records"][0]["clinical_scope_status"], "GUIDELINE_OR_EVIDENCE_SUMMARY_NOT_GRADED");
        assert_eq!(report["records"][0]["source_content_verified_by_mizan"], false);
        assert!(report["records"][0]["intake_record"]["population"].as_str().unwrap().contains("Guideline-defined"));
        assert!(report["records"][0]["intake_record"]["limitations"].as_str().unwrap().contains("Synthetic unit-test record"));
        assert_eq!(report["clinical_conclusion_inferred"], false);
        assert_eq!(report["clinical_recommendation_generated"], false);
        assert_eq!(report["automatic_certainty_grade"], "NOT_GRADED_BY_MIZAN");
        assert_eq!(report["fixture_marker_provenance"], "USER_SUPPLIED_NOT_VERIFIED");
        assert_eq!(report["methodology_trace"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn rejects_target_that_belongs_to_another_disease() {
        let mut input = valid_input();
        input["records"][0]["disease_id"] = json!("adult-glioblastoma");
        assert!(assess(&input, &registry_value()).unwrap_err().contains("does not belong to disease"));
    }

    #[test]
    fn rejects_source_linked_to_disease_but_not_to_selected_target() {
        let mut input = valid_input();
        input["records"][0]["source_id"] = json!("med-pancreas-fda");
        assert!(assess(&input, &registry_value()).unwrap_err().contains("must be linked to both disease"));
    }

    #[test]
    fn rejects_study_design_that_conflicts_with_registry_source_type() {
        let mut input = valid_input();
        input["records"][0]["study_design"] = json!("RANDOMIZED_CONTROLLED_TRIAL");
        assert!(assess(&input, &registry_value()).unwrap_err().contains("incompatible with source_type"));
    }

    #[test]
    fn primary_clinical_study_requires_positive_sample_size() {
        let mut input = valid_input();
        input["records"][0]["study_design"] = json!("RANDOMIZED_CONTROLLED_TRIAL");
        let mut registry = registry_value();
        let source = registry["sources"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["source_id"] == "med-pancreas-asco").unwrap();
        source["source_type"] = json!("PRIMARY_CLINICAL_STUDY");
        assert!(assess(&input, &registry).unwrap_err().contains("requires a positive sample_size"));
        input["records"][0]["sample_size"] = json!(240);
        let report = assess(&input, &registry).unwrap();
        assert_eq!(report["records"][0]["clinical_scope_status"], "CLINICAL_PRIMARY_STUDY_NOT_GRADED");
    }

    #[test]
    fn preclinical_intake_is_explicitly_not_clinical_evidence() {
        let mut input = valid_input();
        input["records"][0]["disease_id"] = json!("adult-glioblastoma");
        input["records"][0]["target_id"] = json!("gbm-egfr-pathway");
        input["records"][0]["source_id"] = json!("med-glioblastoma-nci");
        input["records"][0]["study_design"] = json!("IN_VITRO");
        input["records"][0]["sample_size"] = json!(3);
        let mut registry = registry_value();
        let source = registry["sources"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["source_id"] == "med-glioblastoma-nci").unwrap();
        source["source_type"] = json!("PRIMARY_PRECLINICAL_STUDY");
        let report = assess(&input, &registry).unwrap();
        assert_eq!(report["records"][0]["clinical_scope_status"], "NONCLINICAL_NOT_CLINICAL");
    }

    #[test]
    fn rejects_invalid_outcome_and_inconsistent_confidence_interval() {
        let mut input = valid_input();
        input["records"][0]["outcome_direction"] = json!("CERTAIN_CURE");
        assert!(assess(&input, &registry_value()).unwrap_err().contains("unsupported outcome_direction"));

        let mut input = valid_input();
        input["records"][0]["effect_estimate"] = json!(0.8);
        input["records"][0]["effect_measure"] = json!("HAZARD_RATIO");
        input["records"][0]["confidence_interval"] = json!({"lower":0.9,"upper":1.2});
        assert!(assess(&input, &registry_value()).unwrap_err().contains("confidence_interval bounds"));
    }

    #[test]
    fn rejects_duplicate_record_ids() {
        let mut input = valid_input();
        let duplicate_record = input["records"][0].clone();
        input["records"].as_array_mut().unwrap().push(duplicate_record);
        assert!(assess(&input, &registry_value()).unwrap_err().contains("duplicate clinical evidence record_id"));
    }
}

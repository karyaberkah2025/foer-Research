use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const VERIFIED_PACKET_STATUS: &str = "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_NOT_A_CLINICAL_APPRAISAL";

#[derive(Clone, Debug)]
struct EvidenceReference {
    source_id: Option<String>,
    excerpt_id: String,
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn collect_references(
    value: &Value,
    inherited_source_id: Option<&str>,
    references: &mut Vec<EvidenceReference>,
    source_ids: &mut BTreeSet<String>,
) -> Result<(), String> {
    match value {
        Value::Object(object) => {
            let own_source_id = object.get("source_id").and_then(Value::as_str)
                .map(str::trim).filter(|value| !value.is_empty());
            if let Some(source_id) = own_source_id {
                source_ids.insert(source_id.to_string());
            }
            let current_source_id = own_source_id.or(inherited_source_id);
            for (key, child) in object {
                if key == "source_id" {
                    continue;
                }
                if key == "evidence_excerpt_ids" || key == "overall_evidence_excerpt_ids" {
                    let ids = child.as_array()
                        .ok_or_else(|| format!("{key} must be an array"))?;
                    for id in ids {
                        let excerpt_id = id.as_str().map(str::trim)
                            .filter(|value| !value.is_empty())
                            .ok_or_else(|| format!("{key} contains a non-string or empty excerpt ID"))?;
                        references.push(EvidenceReference {
                            source_id: current_source_id.map(str::to_string),
                            excerpt_id: excerpt_id.to_string(),
                        });
                    }
                } else {
                    collect_references(child, current_source_id, references, source_ids)?;
                }
            }
        }
        Value::Array(values) => {
            for child in values {
                collect_references(child, inherited_source_id, references, source_ids)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn verified_excerpt_index(
    reports_raw: &str,
    disease_id: &str,
    target_id: &str,
    allow_synthetic: bool,
) -> Result<BTreeMap<(String, String), Value>, String> {
    let parsed: Value = serde_json::from_str(reports_raw)
        .map_err(|error| format!("invalid verified source reports JSON: {error}"))?;
    let reports = if let Some(rows) = parsed.as_array() {
        rows.clone()
    } else if parsed.is_object() {
        vec![parsed]
    } else {
        return Err("verified source reports must be one report object or an array of report objects".into());
    };
    if reports.is_empty() {
        return Err("verified source reports array must not be empty when evidence references exist".into());
    }

    let mut index = BTreeMap::new();
    let mut packet_ids = BTreeSet::new();
    for report in reports {
        let context = report.get("packet_id").and_then(Value::as_str).unwrap_or("SOURCE_REPORT");
        if required_text(&report, "report_status", context)? != VERIFIED_PACKET_STATUS {
            return Err(format!("source report {context} is not a successful primary-source packet integrity report"));
        }
        let packet_id = required_text(&report, "packet_id", context)?.to_string();
        if !packet_ids.insert(packet_id.clone()) {
            return Err(format!("duplicate verified source packet_id {packet_id}"));
        }
        if required_text(&report, "source_identity_status", context)?
            != "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED" {
            return Err(format!("source report {packet_id} does not confirm registry identity matching"));
        }
        if required_text(&report, "disease_id", context)? != disease_id
            || required_text(&report, "target_id", context)? != target_id {
            return Err(format!("source report {packet_id} does not match the appraisal disease and target"));
        }
        let source = report.get("source_reference")
            .ok_or_else(|| format!("source report {packet_id} is missing source_reference"))?;
        let source_id = required_text(source, "source_id", &packet_id)?.to_string();
        if source.get("source_type").and_then(Value::as_str) != Some("PRIMARY_CLINICAL_STUDY") {
            return Err(format!("source report {packet_id} does not identify a primary clinical study"));
        }
        for (field, expected) in [
            ("source_authentication_status", "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN"),
            ("extraction_fidelity_status", "NOT_INDEPENDENTLY_VERIFIED"),
            ("source_location_status", "USER_SUPPLIED_NOT_INDEPENDENTLY_VERIFIED"),
        ] {
            if required_text(&report, field, &packet_id)? != expected {
                return Err(format!("source report {packet_id} has an unsupported or overstated {field}"));
            }
        }

        for field in ["source_artifact_sha256", "extracted_text_sha256", "packet_json_sha256"] {
            let digest = required_text(&report, field, &packet_id)?;
            if !is_sha256(digest) {
                return Err(format!("source report {packet_id} has invalid {field}"));
            }
        }

        let rights_basis = required_text(&report, "rights_basis", &packet_id)?;
        let artifact_format = required_text(&report, "artifact_format", &packet_id)?;
        let extraction_method = required_text(&report, "extraction_method", &packet_id)?;
        let is_synthetic = rights_basis == "SYNTHETIC_TEST_FIXTURE"
            || artifact_format == "SYNTHETIC_FIXTURE"
            || extraction_method == "SYNTHETIC_FIXTURE";
        if is_synthetic && !allow_synthetic {
            return Err(format!("source report {packet_id} is synthetic; production appraisal binding rejects synthetic source packets"));
        }
        if is_synthetic && !report.get("fixture_marker").and_then(Value::as_str)
            .is_some_and(|marker| marker.starts_with("SYNTHETIC_")) {
            return Err(format!("synthetic source report {packet_id} requires an explicit SYNTHETIC_ fixture_marker"));
        }

        let excerpts = report.get("verified_excerpts").and_then(Value::as_array)
            .filter(|rows| !rows.is_empty())
            .ok_or_else(|| format!("source report {packet_id} has no verified_excerpts"))?;
        let mut local_ids = BTreeSet::new();
        for excerpt in excerpts {
            let excerpt_id = required_text(excerpt, "excerpt_id", &packet_id)?.to_string();
            if !local_ids.insert(excerpt_id.clone()) {
                return Err(format!("source report {packet_id} contains duplicate excerpt_id {excerpt_id}"));
            }
            if excerpt.get("exact_occurrences").and_then(Value::as_u64) != Some(1)
                || excerpt.get("match_status").and_then(Value::as_str) != Some("EXACT_TEXT_MATCHED_ONCE") {
                return Err(format!("source report {packet_id} excerpt {excerpt_id} is not an exact single-occurrence match"));
            }
            let exact_text_sha256 = required_text(excerpt, "exact_text_sha256", &packet_id)?;
            if !is_sha256(exact_text_sha256) {
                return Err(format!("source report {packet_id} excerpt {excerpt_id} has invalid exact_text_sha256"));
            }
            let byte_start = excerpt.get("byte_start").and_then(Value::as_u64)
                .ok_or_else(|| format!("source report {packet_id} excerpt {excerpt_id} has no byte_start"))?;
            let byte_end = excerpt.get("byte_end_exclusive").and_then(Value::as_u64)
                .ok_or_else(|| format!("source report {packet_id} excerpt {excerpt_id} has no byte_end_exclusive"))?;
            if byte_start >= byte_end {
                return Err(format!("source report {packet_id} excerpt {excerpt_id} has an invalid byte range"));
            }
            let key = (source_id.clone(), excerpt_id.clone());
            if index.insert(key, json!({
                "source_id": source_id,
                "excerpt_id": excerpt_id,
                "packet_id": packet_id,
                "source_artifact_sha256": report["source_artifact_sha256"],
                "extracted_text_sha256": report["extracted_text_sha256"],
                "exact_text_sha256": exact_text_sha256,
                "byte_start": byte_start,
                "byte_end_exclusive": byte_end,
                "synthetic_source": is_synthetic
            })).is_some() {
                return Err(format!("more than one verified packet claims the same source/excerpt identity in {packet_id}"));
            }
        }
    }
    Ok(index)
}

/// Resolve every RoB 2, ROBINS-I, and GRADE excerpt reference against a verified source packet.
/// Synthetic CI packets are rejected unless allow_synthetic is explicitly enabled by a test invocation.
pub fn resolve_verified_source_excerpt_ids_json(
    assessment_raw: &str,
    verified_reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let assessment: Value = serde_json::from_str(assessment_raw)
        .map_err(|error| format!("invalid clinical assessment JSON: {error}"))?;
    let disease_id = required_text(&assessment, "disease_id", "clinical assessment")?;
    let target_id = required_text(&assessment, "target_id", "clinical assessment")?;
    let mut references = Vec::new();
    let mut assessment_source_ids = BTreeSet::new();
    collect_references(&assessment, None, &mut references, &mut assessment_source_ids)?;

    if references.is_empty() {
        return Ok(json!({
            "status": "NO_EVIDENCE_REFERENCES_TO_RESOLVE",
            "source_excerpt_ids_resolved_against_verified_text": false,
            "verification_report_authentication_status": "NOT_CRYPTOGRAPHICALLY_AUTHENTICATED_BY_BINDING_STEP",
            "reference_count": 0,
            "resolved_references": [],
            "warning": "No excerpt references were present. This binding step does not authenticate publisher identity, source-download provenance, extraction fidelity, or the verification report itself."
        }));
    }

    let index = verified_excerpt_index(
        verified_reports_raw, disease_id, target_id, allow_synthetic
    )?;
    let report_sources = index.keys().map(|(source_id, _)| source_id.clone())
        .collect::<BTreeSet<_>>();
    for source_id in &report_sources {
        if !assessment_source_ids.contains(source_id) {
            return Err(format!("verified source report contains source_id {source_id} not referenced by the assessment"));
        }
    }

    let mut resolved = Vec::with_capacity(references.len());
    for reference in references {
        let matched = if let Some(source_id) = reference.source_id.as_ref() {
            index.get(&(source_id.clone(), reference.excerpt_id.clone()))
                .cloned()
                .ok_or_else(|| format!(
                    "evidence excerpt {} is not verified for assessment source {}",
                    reference.excerpt_id, source_id
                ))?
        } else {
            let candidates = assessment_source_ids.iter()
                .filter_map(|source_id| index.get(&(source_id.clone(), reference.excerpt_id.clone())))
                .cloned()
                .collect::<Vec<_>>();
            if candidates.is_empty() {
                return Err(format!("unscoped evidence excerpt {} does not resolve against any source in the assessment", reference.excerpt_id));
            }
            if candidates.len() != 1 {
                return Err(format!("unscoped evidence excerpt {} is ambiguous across multiple assessment sources", reference.excerpt_id));
            }
            candidates[0].clone()
        };
        resolved.push(matched);
    }

    Ok(json!({
        "status": "ALL_EVIDENCE_REFERENCES_RESOLVED_TO_VERIFIED_SOURCE_EXCERPTS",
        "source_excerpt_ids_resolved_against_verified_text": true,
        "verification_report_authentication_status": "NOT_CRYPTOGRAPHICALLY_AUTHENTICATED_BY_BINDING_STEP",
        "synthetic_sources_present": index.values().any(|row| row["synthetic_source"].as_bool() == Some(true)),
        "reference_count": resolved.len(),
        "source_count": report_sources.len(),
        "resolved_references": resolved,
        "warning": "Every excerpt ID was matched to the supplied primary-source integrity report and source ID. The binding step does not cryptographically authenticate that report, the publisher, the source-download chain, extraction fidelity, or user-supplied page labels; human source review remains required."
    }))
}

/// Run the selected result-level appraisal validator and bind all evidence references to verified source packets.
/// tool must be AUTO, ROB_2, ROBINS_I, or GRADE.
pub fn validate_and_bind_appraisal_json(
    tool: &str,
    assessment_raw: &str,
    registry_raw: &str,
    verified_reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let assessment: Value = serde_json::from_str(assessment_raw)
        .map_err(|error| format!("invalid clinical assessment JSON: {error}"))?;
    let design = assessment.get("study_design").and_then(Value::as_str).unwrap_or("");
    let selected_tool = match tool {
        "AUTO" => match crate::clinical_risk_of_bias::tool_for_study_design(design) {
            Some("ROB_2") => "ROB_2",
            Some("ROBINS_I") => "ROBINS_I",
            _ => return Err(format!("no supported clinical appraisal tool for study_design={design}")),
        },
        "ROB_2" | "ROBINS_I" | "GRADE" => tool,
        _ => return Err(format!("unsupported appraisal tool {tool}; expected AUTO, ROB_2, ROBINS_I, or GRADE")),
    };

    let mut report = match selected_tool {
        "ROB_2" => crate::clinical_risk_of_bias::validate_rob2_assessment_json(assessment_raw, registry_raw)?,
        "ROBINS_I" => crate::clinical_robins_i::validate_robins_i_assessment_json(assessment_raw, registry_raw)?,
        "GRADE" => crate::clinical_grade::validate_grade_outcome_json(assessment_raw, registry_raw)?,
        _ => unreachable!(),
    };
    let binding = resolve_verified_source_excerpt_ids_json(
        assessment_raw, verified_reports_raw, allow_synthetic
    )?;
    let resolved = binding.get("source_excerpt_ids_resolved_against_verified_text")
        .and_then(Value::as_bool).unwrap_or(false);
    report["evidence_binding"] = binding;
    report["selected_appraisal_tool"] = json!(selected_tool);
    report["source_excerpt_ids_resolved_against_verified_text"] = json!(resolved);
    report["source_excerpt_binding_status"] = json!(
        if resolved {
            "ALL_REFERENCED_EXCERPTS_VERIFIED"
        } else {
            "NO_EVIDENCE_REFERENCES_PRESENT"
        }
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(source_id: &str, excerpt_id: &str, disease_id: &str, target_id: &str) -> Value {
        json!({
            "report_status": VERIFIED_PACKET_STATUS,
            "packet_id": format!("packet-{source_id}"),
            "disease_id": disease_id,
            "target_id": target_id,
            "source_reference": {"source_id": source_id, "source_type": "PRIMARY_CLINICAL_STUDY"},
            "source_identity_status": "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
            "source_authentication_status": "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "extraction_fidelity_status": "NOT_INDEPENDENTLY_VERIFIED",
            "source_location_status": "USER_SUPPLIED_NOT_INDEPENDENTLY_VERIFIED",
            "source_artifact_sha256": "a".repeat(64),
            "extracted_text_sha256": "b".repeat(64),
            "packet_json_sha256": "c".repeat(64),
            "artifact_format": "PDF",
            "extraction_method": "PDF_TEXT_EXTRACTION",
            "rights_basis": "OPEN_ACCESS_LICENSE",
            "verified_excerpts": [{
                "excerpt_id": excerpt_id,
                "exact_text_sha256": "d".repeat(64),
                "exact_occurrences": 1,
                "match_status": "EXACT_TEXT_MATCHED_ONCE",
                "byte_start": 10,
                "byte_end_exclusive": 40
            }]
        })
    }

    fn assessment(source_id: &str, excerpt_id: &str) -> String {
        json!({
            "disease_id": "disease-1",
            "target_id": "target-1",
            "source_id": source_id,
            "domains": [{
                "evidence_excerpt_ids": [excerpt_id]
            }],
            "researcher_assessment": {
                "overall_evidence_excerpt_ids": [excerpt_id]
            }
        }).to_string()
    }

    fn report_with_ids(
        source_id: &str,
        excerpt_ids: &[String],
        disease_id: &str,
        target_id: &str,
        synthetic: bool,
    ) -> Value {
        json!({
            "report_status": VERIFIED_PACKET_STATUS,
            "packet_id": format!("packet-{source_id}"),
            "disease_id": disease_id,
            "target_id": target_id,
            "source_reference": {"source_id": source_id, "source_type": "PRIMARY_CLINICAL_STUDY"},
            "source_identity_status": "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
            "source_authentication_status": "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "extraction_fidelity_status": "NOT_INDEPENDENTLY_VERIFIED",
            "source_location_status": "USER_SUPPLIED_NOT_INDEPENDENTLY_VERIFIED",
            "source_artifact_sha256": "a".repeat(64),
            "extracted_text_sha256": "b".repeat(64),
            "packet_json_sha256": "c".repeat(64),
            "artifact_format": if synthetic { "SYNTHETIC_FIXTURE" } else { "PDF" },
            "extraction_method": if synthetic { "SYNTHETIC_FIXTURE" } else { "PDF_TEXT_EXTRACTION" },
            "rights_basis": if synthetic { "SYNTHETIC_TEST_FIXTURE" } else { "OPEN_ACCESS_LICENSE" },
            "fixture_marker": if synthetic { json!("SYNTHETIC_TEST_ONLY") } else { Value::Null },
            "verified_excerpts": excerpt_ids.iter().map(|excerpt_id| json!({
                "excerpt_id": excerpt_id,
                "exact_text_sha256": "d".repeat(64),
                "exact_occurrences": 1,
                "match_status": "EXACT_TEXT_MATCHED_ONCE",
                "byte_start": 10,
                "byte_end_exclusive": 40
            })).collect::<Vec<_>>()
        })
    }

    #[test]
    fn resolves_every_reference_to_exact_verified_source_and_excerpt() {
        let input = assessment("source-1", "excerpt-1");
        let reports = json!([report("source-1", "excerpt-1", "disease-1", "target-1")]).to_string();
        let result = resolve_verified_source_excerpt_ids_json(&input, &reports, false).unwrap();
        assert_eq!(result["status"], "ALL_EVIDENCE_REFERENCES_RESOLVED_TO_VERIFIED_SOURCE_EXCERPTS");
        assert_eq!(result["reference_count"], 2);
        assert_eq!(result["resolved_references"][0]["packet_id"], "packet-source-1");
    }

    #[test]
    fn rejects_dangling_excerpt_ids() {
        let input = assessment("source-1", "missing-excerpt");
        let reports = json!([report("source-1", "real-excerpt", "disease-1", "target-1")]).to_string();
        assert!(resolve_verified_source_excerpt_ids_json(&input, &reports, false)
            .unwrap_err().contains("not verified"));
    }

    #[test]
    fn rejects_source_mismatch_and_disease_target_mismatch() {
        let input = assessment("source-1", "excerpt-1");
        let wrong_source = json!([report("source-2", "excerpt-1", "disease-1", "target-1")]).to_string();
        assert!(resolve_verified_source_excerpt_ids_json(&input, &wrong_source, false)
            .unwrap_err().contains("not referenced by the assessment"));
        let wrong_target = json!([report("source-1", "excerpt-1", "disease-1", "other-target")]).to_string();
        assert!(resolve_verified_source_excerpt_ids_json(&input, &wrong_target, false)
            .unwrap_err().contains("does not match the appraisal disease and target"));
    }

    #[test]
    fn rejects_malformed_hash_and_invalid_excerpt_byte_range() {
        let input = assessment("source-1", "excerpt-1");
        let mut bad_hash = report("source-1", "excerpt-1", "disease-1", "target-1");
        bad_hash["extracted_text_sha256"] = json!("not-a-sha256");
        assert!(resolve_verified_source_excerpt_ids_json(&input, &json!([bad_hash]).to_string(), false)
            .unwrap_err().contains("invalid extracted_text_sha256"));
        let mut bad_range = report("source-1", "excerpt-1", "disease-1", "target-1");
        bad_range["verified_excerpts"][0]["byte_end_exclusive"] = json!(10);
        assert!(resolve_verified_source_excerpt_ids_json(&input, &json!([bad_range]).to_string(), false)
            .unwrap_err().contains("invalid byte range"));
    }

    #[test]
    fn rejects_synthetic_sources_unless_explicit_test_override_is_set() {
        let input = assessment("source-1", "excerpt-1");
        let mut synthetic = report("source-1", "excerpt-1", "disease-1", "target-1");
        synthetic["rights_basis"] = json!("SYNTHETIC_TEST_FIXTURE");
        synthetic["artifact_format"] = json!("SYNTHETIC_FIXTURE");
        synthetic["extraction_method"] = json!("SYNTHETIC_FIXTURE");
        synthetic["fixture_marker"] = json!("SYNTHETIC_TEST_ONLY");
        let reports = json!([synthetic]).to_string();
        assert!(resolve_verified_source_excerpt_ids_json(&input, &reports, false)
            .unwrap_err().contains("production appraisal binding rejects synthetic"));
        assert_eq!(
            resolve_verified_source_excerpt_ids_json(&input, &reports, true).unwrap()["reference_count"],
            2
        );
    }

    #[test]
    fn rejects_unscoped_reference_ambiguity_across_sources() {
        let input = json!({
            "disease_id": "disease-1",
            "target_id": "target-1",
            "evidence_set": [
                {"source_id": "source-1", "evidence_excerpt_ids": []},
                {"source_id": "source-2", "evidence_excerpt_ids": []}
            ],
            "overall_evidence_excerpt_ids": ["shared-excerpt"]
        }).to_string();
        let reports = json!([
            report("source-1", "shared-excerpt", "disease-1", "target-1"),
            report("source-2", "shared-excerpt", "disease-1", "target-1")
        ]).to_string();
        assert!(resolve_verified_source_excerpt_ids_json(&input, &reports, false)
            .unwrap_err().contains("ambiguous across multiple assessment sources"));
    }

    #[test]
    fn integrated_auto_route_validates_robins_i_and_binds_all_reviewer_excerpts() {
        let assessment_raw = include_str!("../tests/fixtures/robins-i-synthetic-assessment.json");
        let registry_raw = include_str!("../tests/fixtures/robins-i-synthetic-registry.json");
        let assessment: Value = serde_json::from_str(assessment_raw).unwrap();
        let mut references = Vec::new();
        let mut source_ids = BTreeSet::new();
        collect_references(&assessment, None, &mut references, &mut source_ids).unwrap();
        let excerpt_ids = references.iter().map(|reference| reference.excerpt_id.clone())
            .collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        let source_id = "ci-synthetic-nonrandomized-study";
        let reports = json!([report_with_ids(
            source_id, &excerpt_ids, "ci-synthetic-disease",
            "ci-synthetic-intervention-target", true
        )]).to_string();

        let result = validate_and_bind_appraisal_json(
            "AUTO", assessment_raw, registry_raw, &reports, true
        ).unwrap();
        assert_eq!(result["selected_appraisal_tool"], "ROBINS_I");
        assert_eq!(result["source_excerpt_ids_resolved_against_verified_text"], true);
        assert_eq!(result["source_excerpt_binding_status"], "ALL_REFERENCED_EXCERPTS_VERIFIED");
        assert_eq!(result["evidence_binding"]["reference_count"], references.len());
    }

    #[test]
    fn integrated_grade_profile_resolves_evidence_and_domain_rationale_excerpts() {
        let assessment_raw = include_str!("../tests/fixtures/grade-synthetic-assessment.json");
        let registry_raw = include_str!("../corpus/disease_research_targets.json");
        let assessment: Value = serde_json::from_str(assessment_raw).unwrap();
        let mut references = Vec::new();
        let mut source_ids = BTreeSet::new();
        collect_references(&assessment, None, &mut references, &mut source_ids).unwrap();
        let excerpt_ids = references.iter().map(|reference| reference.excerpt_id.clone())
            .collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        let source_id = "med-pancreas-polo-primary";
        let reports = json!([report_with_ids(
            source_id, &excerpt_ids, "metastatic-pancreatic-ductal-adenocarcinoma",
            "pdac-brca1-brca2-palb2", true
        )]).to_string();

        let result = validate_and_bind_appraisal_json(
            "GRADE", assessment_raw, registry_raw, &reports, true
        ).unwrap();
        assert_eq!(result["selected_appraisal_tool"], "GRADE");
        assert_eq!(result["evidence_count"], 1);
        assert_eq!(result["source_excerpt_ids_resolved_against_verified_text"], true);
        assert_eq!(result["evidence_binding"]["reference_count"], references.len());
    }

    #[test]
    fn integrated_auto_route_selects_rob2_without_claiming_empty_excerpts_are_bound() {
        let assessment_raw = include_str!("../tests/fixtures/rob2-polo-pfs-assessment.json");
        let registry_raw = include_str!("../corpus/disease_research_targets.json");
        let result = validate_and_bind_appraisal_json(
            "AUTO", assessment_raw, registry_raw, "[]", false
        ).unwrap();
        assert_eq!(result["selected_appraisal_tool"], "ROB_2");
        assert_eq!(result["source_excerpt_ids_resolved_against_verified_text"], false);
        assert_eq!(result["source_excerpt_binding_status"], "NO_EVIDENCE_REFERENCES_PRESENT");
    }

    #[test]
    fn allows_empty_worksheet_but_does_not_claim_that_excerpts_were_resolved() {
        let input = json!({
            "disease_id": "disease-1",
            "target_id": "target-1",
            "source_id": "source-1",
            "domains": [{"evidence_excerpt_ids": []}]
        }).to_string();
        let result = resolve_verified_source_excerpt_ids_json(&input, "[]", false).unwrap();
        assert_eq!(result["status"], "NO_EVIDENCE_REFERENCES_TO_RESOLVE");
        assert_eq!(result["source_excerpt_ids_resolved_against_verified_text"], false);
    }
}

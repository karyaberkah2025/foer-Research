use serde_json::{json, Value};
use std::collections::BTreeSet;

const SCHEMA: &str = "MIZAN-GRADE-OUTCOME-ASSESSMENT-v1";
const DOWNGRADE_DOMAINS: &[&str] = &[
    "RISK_OF_BIAS", "INCONSISTENCY", "INDIRECTNESS", "IMPRECISION", "PUBLICATION_BIAS",
];
const UPGRADE_DOMAINS: &[&str] = &[
    "LARGE_EFFECT", "DOSE_RESPONSE", "PLAUSIBLE_RESIDUAL_CONFOUNDING",
];

fn required_text<'a>(row: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    row.get(key).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn valid_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-'
        || !bytes.iter().enumerate().all(|(i, b)| matches!(i, 4 | 7) || b.is_ascii_digit()) {
        return false;
    }
    let year = value[0..4].parse::<u32>().unwrap_or(0);
    let month = value[5..7].parse::<u32>().unwrap_or(0);
    let day = value[8..10].parse::<u32>().unwrap_or(0);
    if year == 0 || !(1..=12).contains(&month) { return false; }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month { 2 if leap => 29, 2 => 28, 4 | 6 | 9 | 11 => 30, _ => 31 };
    (1..=days).contains(&day)
}

fn valid_judgement(value: &str, allowed: &[&str], context: &str) -> Result<(), String> {
    if allowed.contains(&value) { Ok(()) } else {
        Err(format!("{context} has unsupported judgement {value}"))
    }
}

fn validate_domain_rows(
    input: &Value,
    field: &str,
    expected: &[&str],
    allowed: &[&str],
) -> Result<Vec<Value>, String> {
    let rows = input.get(field).and_then(Value::as_array)
        .ok_or_else(|| format!("GRADE assessment requires {field} array"))?;
    if rows.len() != expected.len() {
        return Err(format!("GRADE {field} requires exactly {} domains", expected.len()));
    }
    let mut seen = BTreeSet::new();
    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        let domain = required_text(row, "domain", field)?;
        if !expected.contains(&domain) || !seen.insert(domain.to_string()) {
            return Err(format!("GRADE {field} contains unknown or duplicate domain {domain}"));
        }
        let judgement = required_text(row, "judgement", domain)?;
        valid_judgement(judgement, allowed, domain)?;
        let rationale = required_text(row, "rationale", domain)?;
        let ids = row.get("evidence_excerpt_ids").and_then(Value::as_array)
            .ok_or_else(|| format!("{domain} requires evidence_excerpt_ids array"))?;
        if ids.is_empty() {
            return Err(format!("{domain} requires at least one evidence excerpt ID"));
        }
        let mut unique_ids = BTreeSet::new();
        for id in ids {
            let value = id.as_str().map(str::trim).filter(|v| !v.is_empty())
                .ok_or_else(|| format!("{domain} evidence excerpt IDs must be non-empty strings"))?;
            if !unique_ids.insert(value.to_string()) {
                return Err(format!("{domain} contains duplicate evidence excerpt ID {value}"));
            }
        }
        output.push(json!({
            "domain": domain,
            "judgement": judgement,
            "rationale": rationale,
            "evidence_excerpt_ids": ids,
        }));
    }
    output.sort_by_key(|row| row["domain"].as_str().unwrap_or("").to_string());
    Ok(output)
}

/// Validate a human-entered GRADE evidence profile for one outcome.
/// It does not pool effects or calculate certainty from domain judgements.
pub fn validate_grade_outcome_json(input_raw: &str, registry_raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|e| format!("invalid GRADE assessment JSON: {e}"))?;
    if input.get("schema_version").and_then(Value::as_u64) != Some(1)
        || input.get("registry_id").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(format!("unsupported GRADE assessment identity or schema; expected {SCHEMA}"));
    }
    let assessment_id = required_text(&input, "assessment_id", "GRADE assessment")?;
    let disease_id = required_text(&input, "disease_id", assessment_id)?;
    let target_id = required_text(&input, "target_id", assessment_id)?;
    let outcome_id = required_text(&input, "outcome_id", assessment_id)?;
    let outcome = required_text(&input, "outcome", assessment_id)?;
    let population = required_text(&input, "population", assessment_id)?;
    let comparator = required_text(&input, "comparator", assessment_id)?;
    let timepoint = required_text(&input, "timepoint_or_analysis", assessment_id)?;
    let effect_measure = required_text(&input, "effect_measure", assessment_id)?;
    let reviewer_id = required_text(&input, "reviewer_id", assessment_id)?;
    let reviewed_on = required_text(&input, "reviewed_on", assessment_id)?;
    if !valid_iso_date(reviewed_on) {
        return Err("GRADE reviewed_on must be a valid calendar date in YYYY-MM-DD format".into());
    }

    let registry: Value = serde_json::from_str(registry_raw)
        .map_err(|e| format!("invalid disease/target/source registry JSON: {e}"))?;
    let diseases = registry.get("diseases").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no diseases array".to_string())?;
    let targets = registry.get("targets").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no targets array".to_string())?;
    let sources = registry.get("sources").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no sources array".to_string())?;
    let disease = diseases.iter().find(|r| r["disease_id"].as_str() == Some(disease_id))
        .ok_or_else(|| format!("unknown disease_id {disease_id}"))?;
    let target = targets.iter().find(|r| r["target_id"].as_str() == Some(target_id))
        .ok_or_else(|| format!("unknown target_id {target_id}"))?;
    if target["disease_id"].as_str() != Some(disease_id) {
        return Err("selected target does not belong to selected disease".into());
    }

    let evidence = input.get("evidence_set").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| "GRADE requires a non-empty evidence_set for the selected outcome".to_string())?;
    let mut evidence_ids = BTreeSet::new();
    let mut result_ids = BTreeSet::new();
    let mut designs = BTreeSet::new();
    let mut evidence_reports = Vec::new();
    for row in evidence {
        let evidence_id = required_text(row, "evidence_id", assessment_id)?;
        let result_id = required_text(row, "result_id", evidence_id)?;
        let source_id = required_text(row, "source_id", evidence_id)?;
        let row_outcome_id = required_text(row, "outcome_id", evidence_id)?;
        let design = required_text(row, "study_design", evidence_id)?;
        let rob_tool = required_text(row, "risk_of_bias_tool", evidence_id)?;
        let rob_judgement = required_text(row, "risk_of_bias_judgement", evidence_id)?;
        if !evidence_ids.insert(evidence_id.to_string()) || !result_ids.insert(result_id.to_string()) {
            return Err("GRADE evidence_id and result_id values must be unique within an outcome profile".into());
        }
        if row_outcome_id != outcome_id {
            return Err(format!("evidence result {result_id} is not assigned to selected outcome_id {outcome_id}"));
        }
        let expected_tool = match design {
            "RANDOMIZED_CONTROLLED_TRIAL" => {
                valid_judgement(rob_judgement, &["LOW", "SOME_CONCERNS", "HIGH", "NOT_ASSESSED"], result_id)?;
                "ROB_2"
            }
            "NON_RANDOMIZED_INTERVENTION" | "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" => {
                valid_judgement(rob_judgement, &["LOW", "MODERATE", "SERIOUS", "CRITICAL", "NO_INFORMATION", "NOT_ASSESSED"], result_id)?;
                "ROBINS_I"
            }
            _ => return Err(format!("GRADE v1 supports RCT and intervention cohort evidence only; received {design}")),
        };
        if rob_tool != expected_tool {
            return Err(format!("result {result_id} requires risk_of_bias_tool {expected_tool} for {design}"));
        }
        designs.insert(design.to_string());
        let source = sources.iter().find(|r| r["source_id"].as_str() == Some(source_id))
            .ok_or_else(|| format!("unknown source_id {source_id}"))?;
        if source["source_type"].as_str() != Some("PRIMARY_CLINICAL_STUDY") {
            return Err(format!("GRADE evidence source {source_id} must be a registered PRIMARY_CLINICAL_STUDY"));
        }
        let linked = |row: &Value| row["source_ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(source_id)));
        if !linked(disease) || !linked(target) {
            return Err(format!("GRADE source {source_id} must be linked to both disease and target"));
        }
        let sample_size = row.get("sample_size").and_then(Value::as_u64)
            .filter(|n| *n > 0).ok_or_else(|| format!("GRADE result {result_id} requires positive sample_size"))?;
        let estimate = row.get("effect_estimate").and_then(Value::as_f64)
            .ok_or_else(|| format!("GRADE result {result_id} requires numeric effect_estimate"))?;
        let interval = row.get("confidence_interval")
            .ok_or_else(|| format!("GRADE result {result_id} requires confidence_interval"))?;
        let lower = interval.get("lower").and_then(Value::as_f64)
            .ok_or_else(|| format!("GRADE result {result_id} requires numeric confidence_interval.lower"))?;
        let upper = interval.get("upper").and_then(Value::as_f64)
            .ok_or_else(|| format!("GRADE result {result_id} requires numeric confidence_interval.upper"))?;
        if lower > upper || estimate < lower || estimate > upper {
            return Err(format!("GRADE result {result_id} confidence interval must be ordered and contain the estimate"));
        }
        let excerpt_ids = row.get("evidence_excerpt_ids").and_then(Value::as_array)
            .filter(|ids| !ids.is_empty()).ok_or_else(|| format!("GRADE result {result_id} requires evidence_excerpt_ids"))?;
        if excerpt_ids.iter().any(|id| id.as_str().map(str::trim).filter(|s| !s.is_empty()).is_none()) {
            return Err(format!("GRADE result {result_id} has invalid evidence excerpt IDs"));
        }
        evidence_reports.push(json!({
            "evidence_id": evidence_id,
            "result_id": result_id,
            "source_id": source_id,
            "study_design": design,
            "risk_of_bias_tool": rob_tool,
            "risk_of_bias_judgement": rob_judgement,
            "sample_size": sample_size,
            "effect_estimate": estimate,
            "effect_measure": effect_measure,
            "confidence_interval": {"lower": lower, "upper": upper},
            "evidence_excerpt_ids": excerpt_ids,
            "source_link_status": "SOURCE_LINKED_TO_DISEASE_AND_TARGET",
            "risk_of_bias_judgement_provenance": "REVIEWER_SUPPLIED_NOT_RECOMPUTED_OR_AUTHENTICATED"
        }));
    }

    let starting_certainty = if designs.iter().all(|d| d == "RANDOMIZED_CONTROLLED_TRIAL") {
        "HIGH"
    } else if designs.iter().all(|d| ["NON_RANDOMIZED_INTERVENTION", "PROSPECTIVE_COHORT", "RETROSPECTIVE_COHORT"].contains(&d.as_str())) {
        "LOW"
    } else {
        "MIXED_DESIGN_SET_REQUIRES_STRATIFIED_REVIEW"
    };
    if starting_certainty.starts_with("MIXED_") {
        return Err("GRADE v1 requires a homogeneous RCT or intervention-cohort evidence set; stratify mixed designs before assessment".into());
    }

    let downgrade_domains = validate_domain_rows(
        &input, "downgrade_domains", DOWNGRADE_DOMAINS,
        &["NOT_SERIOUS", "SERIOUS", "VERY_SERIOUS", "NOT_ASSESSED"],
    )?;
    let upgrade_domains = validate_domain_rows(
        &input, "upgrade_domains", UPGRADE_DOMAINS,
        &["NOT_APPLICABLE", "POSSIBLE", "STRONG", "NOT_ASSESSED"],
    )?;
    let final_certainty = required_text(&input, "final_certainty", assessment_id)?;
    valid_judgement(final_certainty, &["HIGH", "MODERATE", "LOW", "VERY_LOW"], assessment_id)?;
    let overall_rationale = required_text(&input, "overall_rationale", assessment_id)?;
    let overall_evidence = input.get("overall_evidence_excerpt_ids").and_then(Value::as_array)
        .filter(|ids| !ids.is_empty()).ok_or_else(|| "GRADE requires overall_evidence_excerpt_ids".to_string())?;
    if overall_evidence.iter().any(|id| id.as_str().map(str::trim).filter(|s| !s.is_empty()).is_none()) {
        return Err("GRADE overall evidence excerpt IDs must be non-empty strings".into());
    }
    let fixture_marker = input.get("fixture_marker").and_then(Value::as_str);
    Ok(json!({
        "report_status": "GRADE_OUTCOME_PROFILE_VALIDATED_REVIEWER_ENTERED_NOT_ALGORITHM_DERIVED",
        "assessment_scope": "OUTCOME_LEVEL_EVIDENCE_PROFILE_AND_REVIEWER_JUDGEMENT_CAPTURE",
        "assessment_id": assessment_id,
        "disease_id": disease_id,
        "target_id": target_id,
        "outcome_id": outcome_id,
        "outcome": outcome,
        "population": population,
        "comparator": comparator,
        "timepoint_or_analysis": timepoint,
        "effect_measure": effect_measure,
        "evidence_count": evidence_reports.len(),
        "study_design_set": designs,
        "starting_certainty": starting_certainty,
        "starting_certainty_basis": "GRADE_DEFAULT_BY_STUDY_DESIGN_ONLY",
        "evidence_set": evidence_reports,
        "downgrade_domains": downgrade_domains,
        "upgrade_domains": upgrade_domains,
        "final_certainty": final_certainty,
        "final_certainty_provenance": "HUMAN_REVIEWER_ENTERED_NOT_CALCULATED_BY_MIZAN",
        "overall_rationale": overall_rationale,
        "overall_evidence_excerpt_ids": overall_evidence,
        "reviewer": {"reviewer_id": reviewer_id, "reviewed_on": reviewed_on, "identity_authenticated": false},
        "effect_pooling_status": "NOT_PERFORMED",
        "meta_analysis_status": "NOT_IMPLEMENTED",
        "risk_of_bias_recalculated": false,
        "domain_judgements_algorithmically_aggregated": false,
        "source_excerpt_ids_resolved_against_verified_text": false,
        "fixture_marker": fixture_marker,
        "human_review_required": true,
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "warning": "This is an outcome-level evidence-profile and reviewer-input validator. It does not perform meta-analysis, calculate domain judgements, authenticate reviewers, resolve excerpt IDs against verified source text, or issue clinical recommendations."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn fixture() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/grade-synthetic-assessment.json")).unwrap()
    }
    fn registry() -> String {
        include_str!("../corpus/disease_research_targets.json").to_string()
    }
    fn validate(value: &Value) -> Result<Value, String> {
        validate_grade_outcome_json(&value.to_string(), &registry())
    }

    #[test]
    fn accepts_one_outcome_profile_with_explicit_human_judgements() {
        let report = validate(&fixture()).unwrap();
        assert_eq!(report["starting_certainty"], "HIGH");
        assert_eq!(report["final_certainty"], "MODERATE");
        assert_eq!(report["evidence_count"], 1);
        assert_eq!(report["effect_pooling_status"], "NOT_PERFORMED");
        assert_eq!(report["final_certainty_provenance"], "HUMAN_REVIEWER_ENTERED_NOT_CALCULATED_BY_MIZAN");
    }

    #[test]
    fn rejects_result_assigned_to_a_different_outcome() {
        let mut input = fixture();
        input["evidence_set"][0]["outcome_id"] = json!("overall-survival");
        assert!(validate(&input).unwrap_err().contains("not assigned to selected outcome_id"));
    }

    #[test]
    fn rejects_wrong_risk_of_bias_tool_for_design() {
        let mut input = fixture();
        input["evidence_set"][0]["risk_of_bias_tool"] = json!("ROBINS_I");
        assert!(validate(&input).unwrap_err().contains("requires risk_of_bias_tool ROB_2"));
    }

    #[test]
    fn rejects_unregistered_or_unlinked_source() {
        let mut input = fixture();
        input["evidence_set"][0]["source_id"] = json!("unknown-source");
        assert!(validate(&input).unwrap_err().contains("unknown source_id"));
    }

    #[test]
    fn rejects_missing_domain_rationale() {
        let mut input = fixture();
        input["downgrade_domains"][0]["rationale"] = json!("");
        assert!(validate(&input).unwrap_err().contains("requires non-empty rationale"));
    }

    #[test]
    fn rejects_duplicate_domain() {
        let mut input = fixture();
        let first_domain = input["downgrade_domains"][0]["domain"].clone();
        input["downgrade_domains"][1]["domain"] = first_domain;
        assert!(validate(&input).unwrap_err().contains("unknown or duplicate domain"));
    }

    #[test]
    fn rejects_mixed_design_set_until_stratified() {
        let mut input = fixture();
        let mut second = input["evidence_set"][0].clone();
        second["evidence_id"] = json!("synthetic-observational");
        second["result_id"] = json!("synthetic-observational-result");
        second["study_design"] = json!("PROSPECTIVE_COHORT");
        second["risk_of_bias_tool"] = json!("ROBINS_I");
        second["risk_of_bias_judgement"] = json!("MODERATE");
        input["evidence_set"].as_array_mut().unwrap().push(second);
        assert!(validate(&input).unwrap_err().contains("stratify mixed designs"));
    }

    #[test]
    fn rejects_impossible_review_date() {
        let mut input = fixture();
        input["reviewed_on"] = json!("2026-02-30");
        assert!(validate(&input).unwrap_err().contains("valid calendar date"));
    }

    #[test]
    fn rejects_invalid_confidence_interval() {
        let mut input = fixture();
        input["evidence_set"][0]["confidence_interval"]["lower"] = json!(1.2);
        assert!(validate(&input).unwrap_err().contains("confidence interval must be ordered"));
    }
}

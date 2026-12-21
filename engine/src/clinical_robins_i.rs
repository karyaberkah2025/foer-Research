use serde_json::{json, Value};
use std::collections::BTreeSet;

const SCHEMA: &str = "MIZAN-ROBINS-I-ASSESSMENT-v1";
const ALLOWED_JUDGEMENTS: &[&str] = &["LOW", "MODERATE", "SERIOUS", "CRITICAL", "NO_INFORMATION"];

#[derive(Clone, Copy)]
struct Domain {
    id: &'static str,
    name: &'static str,
}

const DOMAINS: &[Domain] = &[
    Domain { id: "D1", name: "Bias due to confounding" },
    Domain { id: "D2", name: "Bias in selection of participants into the study" },
    Domain { id: "D3", name: "Bias in classification of interventions" },
    Domain { id: "D4", name: "Bias due to deviations from intended interventions" },
    Domain { id: "D5", name: "Bias due to missing data" },
    Domain { id: "D6", name: "Bias in measurement of outcomes" },
    Domain { id: "D7", name: "Bias in selection of the reported result" },
];

fn required_text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("ROBINS-I assessment requires non-empty {key}"))
}

fn valid_iso_date(value: &str) -> bool {
    value.len() == 10
        && value.as_bytes()[4] == b'-'
        && value.as_bytes()[7] == b'-'
        && value.bytes().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
}

fn validate_evidence_ids(value: &Value, field: &str) -> Result<(), String> {
    let ids = value.get(field).and_then(Value::as_array)
        .ok_or_else(|| format!("{field} must be an array of evidence excerpt IDs"))?;
    if ids.is_empty() || ids.iter().any(|id| id.as_str().map(str::trim).unwrap_or("").is_empty()) {
        return Err(format!("{field} must contain at least one non-empty evidence excerpt ID"));
    }
    let mut seen = BTreeSet::new();
    if ids.iter().any(|id| !seen.insert(id.as_str().unwrap_or("").to_string())) {
        return Err(format!("{field} must not contain duplicate evidence excerpt IDs"));
    }
    Ok(())
}

/// Validates a result-specific, researcher-supplied ROBINS-I record.
/// This deliberately does not infer signalling answers or calculate official ROBINS-I judgements.
pub fn validate_robins_i_assessment_json(input_raw: &str, registry_raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|e| format!("invalid ROBINS-I assessment JSON: {e}"))?;
    if input.get("schema_version").and_then(Value::as_u64) != Some(1)
        || input.get("registry_id").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(format!("unsupported ROBINS-I worksheet identity or schema; expected {SCHEMA}"));
    }

    let assessment_id = required_text(&input, "assessment_id")?;
    let source_id = required_text(&input, "source_id")?;
    let disease_id = required_text(&input, "disease_id")?;
    let target_id = required_text(&input, "target_id")?;
    let design = required_text(&input, "study_design")?;
    if !["NON_RANDOMIZED_INTERVENTION", "PROSPECTIVE_COHORT", "RETROSPECTIVE_COHORT"].contains(&design) {
        return Err(format!("ROBINS-I v1 accepts non-randomized intervention cohort designs only; received {design}"));
    }
    if required_text(&input, "tool")? != "ROBINS_I" {
        return Err("tool must be ROBINS_I".into());
    }
    let result_id = required_text(&input, "result_id")?;
    let outcome = required_text(&input, "outcome")?;
    let timepoint = required_text(&input, "timepoint_or_analysis")?;
    let intervention = required_text(&input, "intervention")?;
    let comparator = required_text(&input, "comparator")?;

    let registry: Value = serde_json::from_str(registry_raw)
        .map_err(|e| format!("invalid disease/target/source registry JSON: {e}"))?;
    let diseases = registry.get("diseases").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no diseases array".to_string())?;
    let targets = registry.get("targets").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no targets array".to_string())?;
    let sources = registry.get("sources").and_then(Value::as_array)
        .ok_or_else(|| "disease registry has no sources array".to_string())?;
    let disease = diseases.iter().find(|v| v["disease_id"].as_str() == Some(disease_id))
        .ok_or_else(|| format!("unknown disease_id {disease_id}"))?;
    let target = targets.iter().find(|v| v["target_id"].as_str() == Some(target_id))
        .ok_or_else(|| format!("unknown target_id {target_id}"))?;
    if target["disease_id"].as_str() != Some(disease_id) {
        return Err("selected target does not belong to selected disease".into());
    }
    let source = sources.iter().find(|v| v["source_id"].as_str() == Some(source_id))
        .ok_or_else(|| format!("unknown source_id {source_id}"))?;
    if source["source_type"].as_str() != Some("PRIMARY_CLINICAL_STUDY") {
        return Err("ROBINS-I requires a registered PRIMARY_CLINICAL_STUDY source".into());
    }
    let linked = |row: &Value| row["source_ids"].as_array()
        .is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(source_id)));
    if !linked(disease) || !linked(target) {
        return Err("primary source must be linked to both disease and target".into());
    }

    let domains = input.get("domains").and_then(Value::as_array)
        .ok_or_else(|| "ROBINS-I assessment requires domains array".to_string())?;
    if domains.len() != DOMAINS.len() {
        return Err("ROBINS-I requires exactly seven mandatory domain assessments".into());
    }
    let mut seen = BTreeSet::new();
    let mut domain_reports = Vec::with_capacity(DOMAINS.len());
    for expected in DOMAINS {
        let domain = domains.iter().find(|v| v["domain_id"].as_str() == Some(expected.id))
            .ok_or_else(|| format!("missing mandatory ROBINS-I domain {}", expected.id))?;
        if !seen.insert(expected.id) {
            return Err(format!("duplicate ROBINS-I domain {}", expected.id));
        }
        let judgement = required_text(domain, "judgement")?;
        if !ALLOWED_JUDGEMENTS.contains(&judgement) {
            return Err(format!("unsupported judgement {judgement} for domain {}", expected.id));
        }
        let justification = required_text(domain, "justification")?;
        validate_evidence_ids(domain, "evidence_excerpt_ids")?;
        domain_reports.push(json!({
            "domain_id": expected.id,
            "domain_name": expected.name,
            "judgement": judgement,
            "justification": justification,
            "evidence_excerpt_ids": domain["evidence_excerpt_ids"],
            "judgement_origin": "RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED"
        }));
    }

    let review = input.get("researcher_assessment")
        .ok_or_else(|| "ROBINS-I requires researcher_assessment metadata".to_string())?;
    let researcher_reference = required_text(review, "researcher_reference")?;
    let assessed_on = required_text(review, "assessed_on")?;
    if !valid_iso_date(assessed_on) {
        return Err("assessed_on must use YYYY-MM-DD format".into());
    }
    let overall = required_text(review, "overall_judgement")?;
    if !ALLOWED_JUDGEMENTS.contains(&overall) {
        return Err(format!("unsupported overall ROBINS-I judgement {overall}"));
    }
    let overall_justification = required_text(review, "overall_justification")?;
    validate_evidence_ids(review, "overall_evidence_excerpt_ids")?;

    Ok(json!({
        "schema_version": 1,
        "assessment_id": assessment_id,
        "tool": "ROBINS_I",
        "tool_version": "2016_SEVEN_DOMAIN_FRAMEWORK_REVIEWER_INPUT_V1",
        "assessment_scope": "SEVEN_DOMAIN_RESEARCHER_SUPPLIED_JUDGEMENT_CAPTURE_ONLY_NO_OFFICIAL_SIGNALLING_QUESTION_BANK_OR_ALGORITHM",
        "report_status": "ROBINS_I_RESEARCHER_INPUT_RECORDED_NOT_AUTHENTICATED_NOT_ALGORITHM_DERIVED",
        "study_design": design,
        "source_id": source_id,
        "source_reference": {
            "title": source["title"],
            "url": source["url"],
            "doi": source["doi"],
            "pmid": source["pmid"],
            "pmcid": source["pmcid"]
        },
        "result_id": result_id,
        "outcome": outcome,
        "timepoint_or_analysis": timepoint,
        "intervention": intervention,
        "comparator": comparator,
        "domain_count": domain_reports.len(),
        "domains": domain_reports,
        "researcher_assessment": {
            "researcher_reference": researcher_reference,
            "researcher_referenceentity_status": "NOT_AUTHENTICATED_BY_MIZAN",
            "assessed_on": assessed_on,
            "overall_judgement": overall,
            "overall_justification": overall_justification,
            "overall_evidence_excerpt_ids": review["overall_evidence_excerpt_ids"],
            "judgement_origin": "RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED"
        },
        "overall_judgement": overall,
        "overall_judgement_status": "RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED",
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "warning": "MIZAN records researcher-supplied ROBINS-I domain and overall judgements. It does not independently validate researcher-supplied judgements, resolve excerpt IDs against verified source text, infer signalling responses, or calculate judgements with an official ROBINS-I algorithm. This report does not establish intervention efficacy or safety."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn registry() -> String {
        json!({
            "schema_version": 1,
            "diseases": [{
                "disease_id": "ci-synthetic-disease",
                "source_ids": ["ci-synthetic-nonrandomized-study"]
            }],
            "targets": [{
                "target_id": "ci-synthetic-intervention-target",
                "disease_id": "ci-synthetic-disease",
                "source_ids": ["ci-synthetic-nonrandomized-study"]
            }],
            "sources": [{
                "source_id": "ci-synthetic-nonrandomized-study",
                "source_type": "PRIMARY_CLINICAL_STUDY",
                "title": "Synthetic non-randomized intervention study for CI schema validation",
                "url": "https://example.invalid/synthetic-study",
                "doi": null,
                "pmid": null,
                "pmcid": null
            }]
        }).to_string()
    }

    fn assessment() -> Value {
        let domains = DOMAINS.iter().map(|d| json!({
            "domain_id": d.id,
            "judgement": "MODERATE",
            "justification": "Synthetic researcher-supplied rationale for schema validation only.",
            "evidence_excerpt_ids": [format!("synthetic-{}-excerpt", d.id)]
        })).collect::<Vec<_>>();
        json!({
            "schema_version": 1,
            "registry_id": SCHEMA,
            "assessment_id": "ci-synthetic-robins-i-result",
            "source_id": "ci-synthetic-nonrandomized-study",
            "disease_id": "ci-synthetic-disease",
            "target_id": "ci-synthetic-intervention-target",
            "study_design": "RETROSPECTIVE_COHORT",
            "tool": "ROBINS_I",
            "result_id": "CI-SYNTHETIC-RESULT-1",
            "outcome": "Synthetic outcome",
            "timepoint_or_analysis": "Synthetic follow-up analysis",
            "intervention": "Synthetic intervention",
            "comparator": "Synthetic usual-care comparator",
            "domains": domains,
            "researcher_assessment": {
                "researcher_reference": "ci-synthetic-reviewer",
                "assessed_on": "2026-12-14",
                "overall_judgement": "MODERATE",
                "overall_justification": "Synthetic overall rationale for schema validation only.",
                "overall_evidence_excerpt_ids": ["synthetic-overall-excerpt"]
            }
        })
    }

    #[test]
    fn validates_seven_domain_researcher_assessment_without_algorithm_claim() {
        let report = validate_robins_i_assessment_json(&assessment().to_string(), &registry()).unwrap();
        assert_eq!(report["report_status"], "ROBINS_I_RESEARCHER_INPUT_RECORDED_NOT_AUTHENTICATED_NOT_ALGORITHM_DERIVED");
        assert_eq!(report["domain_count"], 7);
        assert_eq!(report["assessment_scope"], "SEVEN_DOMAIN_RESEARCHER_SUPPLIED_JUDGEMENT_CAPTURE_ONLY_NO_OFFICIAL_SIGNALLING_QUESTION_BANK_OR_ALGORITHM");
        assert_eq!(report["domains"][0]["judgement"], "MODERATE");
        assert_eq!(report["overall_judgement"], "MODERATE");
        assert_eq!(report["researcher_assessment"]["researcher_referenceentity_status"], "NOT_AUTHENTICATED_BY_MIZAN");
        assert_eq!(report["clinical_conclusion_inferred"], false);
    }

    #[test]
    fn rejects_randomized_trial_and_incomplete_or_unsupported_assessments() {
        let registry = registry();
        let mut input = assessment();
        input["study_design"] = json!("RANDOMIZED_CONTROLLED_TRIAL");
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("non-randomized"));

        let mut input = assessment();
        input["domains"].as_array_mut().unwrap().pop();
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("exactly seven"));

        let mut input = assessment();
        input["domains"][0]["judgement"] = json!("VERY_LOW");
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("unsupported judgement"));

        let mut input = assessment();
        input["researcher_assessment"]["assessed_on"] = json!("14-12-2026");
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("YYYY-MM-DD"));
    }

    #[test]
    fn rejects_unregistered_sources_and_missing_evidence_references() {
        let registry = registry();
        let mut input = assessment();
        input["source_id"] = json!("unknown-source");
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("unknown source_id"));

        let mut input = assessment();
        input["domains"][0]["evidence_excerpt_ids"] = json!([]);
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("at least one"));

        let mut input = assessment();
        input["domains"][0]["evidence_excerpt_ids"] = json!(["duplicate", "duplicate"]);
        assert!(validate_robins_i_assessment_json(&input.to_string(), &registry).unwrap_err().contains("duplicate"));
    }
}

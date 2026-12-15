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
    let final_certainty = input.get("final_certainty").and_then(Value::as_str)
        .map(str::trim).filter(|value| !value.is_empty());
    if let Some(value) = final_certainty {
        valid_judgement(value, &["HIGH", "MODERATE", "LOW", "VERY_LOW"], assessment_id)?;
    }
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
        "final_certainty": final_certainty.unwrap_or("NOT_PROVIDED"),
        "final_certainty_provenance": if final_certainty.is_some() {
            "HUMAN_REVIEWER_ENTERED_NOT_CALCULATED_BY_MIZAN"
        } else {
            "NOT_SUPPLIED_FOR_THIS_VALIDATION"
        },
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


/// Derive an outcome-level certainty rating from explicit reviewer-entered GRADE domain decisions.
/// This is deterministic aggregation under the MIZAN v1 policy; it does not infer domain judgements.
pub fn derive_grade_certainty_from_validated_profile_json(
    input_raw: &str,
    validated_profile: &Value,
) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|error| format!("invalid GRADE derivation input JSON: {error}"))?;

    let design_rows = validated_profile.get("study_design_set").and_then(Value::as_array)
        .ok_or_else(|| "validated GRADE profile is missing study_design_set".to_string())?;
    let designs = design_rows.iter().filter_map(Value::as_str).collect::<BTreeSet<_>>();
    if designs.is_empty() || designs.len() != design_rows.len() {
        return Err("GRADE derivation requires a non-empty, valid study_design_set".into());
    }
    let randomized = designs.len() == 1 && designs.contains("RANDOMIZED_CONTROLLED_TRIAL");
    let observational = designs.iter().all(|design| matches!(
        *design,
        "NON_RANDOMIZED_INTERVENTION" | "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT"
    ));
    if !randomized && !observational {
        return Err("GRADE v1 derivation requires a homogeneous RCT or intervention-cohort evidence set".into());
    }

    let evidence_set = input.get("evidence_set").and_then(Value::as_array)
        .ok_or_else(|| "GRADE derivation requires evidence_set array".to_string())?;
    for row in evidence_set {
        let result_id = required_text(row, "result_id", "GRADE evidence_set")?;
        let judgement = required_text(row, "risk_of_bias_judgement", result_id)?;
        if judgement == "NOT_ASSESSED" || judgement == "NO_INFORMATION" {
            return Err(format!("GRADE derivation requires an assessed risk-of-bias judgement for result {result_id}"));
        }
    }

    let downgrade_rows = input.get("downgrade_domains").and_then(Value::as_array)
        .ok_or_else(|| "GRADE derivation requires downgrade_domains array".to_string())?;
    if downgrade_rows.len() != DOWNGRADE_DOMAINS.len() {
        return Err("GRADE derivation requires all five downgrade domains".into());
    }
    let mut downgrade_total_raw = 0u8;
    let mut downgrade_contributions = Vec::with_capacity(DOWNGRADE_DOMAINS.len());
    for domain_name in DOWNGRADE_DOMAINS {
        let row = downgrade_rows.iter()
            .find(|row| row["domain"].as_str() == Some(domain_name))
            .ok_or_else(|| format!("GRADE derivation is missing downgrade domain {domain_name}"))?;
        let judgement = required_text(row, "judgement", domain_name)?;
        let levels = match judgement {
            "NOT_SERIOUS" => 0,
            "SERIOUS" => 1,
            "VERY_SERIOUS" => 2,
            "NOT_ASSESSED" => return Err(format!("GRADE derivation cannot proceed: {domain_name} is NOT_ASSESSED")),
            other => return Err(format!("unsupported GRADE downgrade judgement {other} for {domain_name}")),
        };
        downgrade_total_raw = downgrade_total_raw.saturating_add(levels);
        downgrade_contributions.push(json!({
            "domain": domain_name,
            "judgement": judgement,
            "certainty_levels_deducted": levels,
            "rationale": row["rationale"],
            "evidence_excerpt_ids": row["evidence_excerpt_ids"]
        }));
    }
    // GRADE has four certainty categories; repeated concerns cannot lower the rating below VERY_LOW.
    let downgrade_levels_applied = downgrade_total_raw.min(3);

    let upgrade_rows = input.get("upgrade_domains").and_then(Value::as_array)
        .ok_or_else(|| "GRADE derivation requires upgrade_domains array".to_string())?;
    if upgrade_rows.len() != UPGRADE_DOMAINS.len() {
        return Err("GRADE derivation requires all three upgrade domains".into());
    }
    let mut upgrade_total_raw = 0u8;
    let mut upgrade_contributions = Vec::with_capacity(UPGRADE_DOMAINS.len());
    for domain_name in UPGRADE_DOMAINS {
        let row = upgrade_rows.iter()
            .find(|row| row["domain"].as_str() == Some(domain_name))
            .ok_or_else(|| format!("GRADE derivation is missing upgrade domain {domain_name}"))?;
        let judgement = required_text(row, "judgement", domain_name)?;
        let declared_levels = match row.get("upgrade_levels") {
            None => 0,
            Some(value) => value.as_u64().ok_or_else(|| {
                format!("{domain_name} upgrade_levels must be a non-negative integer")
            })?,
        };
        let levels = match judgement {
            "NOT_APPLICABLE" => {
                if declared_levels != 0 {
                    return Err(format!("{domain_name} is NOT_APPLICABLE and must not declare upgrade_levels"));
                }
                0u8
            }
            "NOT_ASSESSED" => return Err(format!("GRADE derivation cannot proceed: {domain_name} is NOT_ASSESSED")),
            "POSSIBLE" => {
                if declared_levels != 1 {
                    return Err(format!("{domain_name} with POSSIBLE judgement requires upgrade_levels=1"));
                }
                1u8
            }
            "STRONG" => {
                let maximum = if *domain_name == "LARGE_EFFECT" { 2 } else { 1 };
                if declared_levels == 0 || declared_levels > maximum {
                    return Err(format!("{domain_name} with STRONG judgement requires upgrade_levels between 1 and {maximum}"));
                }
                declared_levels as u8
            }
            other => return Err(format!("unsupported GRADE upgrade judgement {other} for {domain_name}")),
        };
        if randomized && levels > 0 {
            return Err(format!("GRADE v1 does not apply observational upgrade criteria to RCT evidence; {domain_name} must be NOT_APPLICABLE"));
        }
        upgrade_total_raw = upgrade_total_raw.saturating_add(levels);
        upgrade_contributions.push(json!({
            "domain": domain_name,
            "judgement": judgement,
            "certainty_levels_added": levels,
            "rationale": row["rationale"],
            "evidence_excerpt_ids": row["evidence_excerpt_ids"]
        }));
    }
    // Conservative v1 policy: do not offset any downgrade concern with upgrade criteria.
    if downgrade_levels_applied > 0 && upgrade_total_raw > 0 {
        return Err("GRADE v1 does not combine upgrades with any downgrade concern; resolve the downgrade assessment first".into());
    }
    if randomized && upgrade_total_raw > 0 {
        return Err("GRADE v1 upgrade criteria are restricted to observational evidence".into());
    }
    let upgrade_levels_applied = upgrade_total_raw.min(2);

    let starting_certainty = if randomized { "HIGH" } else { "LOW" };
    let starting_rank: i8 = if randomized { 3 } else { 1 };
    let derived_rank = (starting_rank - downgrade_levels_applied as i8 + upgrade_levels_applied as i8).clamp(0, 3);
    let derived_certainty = match derived_rank {
        3 => "HIGH",
        2 => "MODERATE",
        1 => "LOW",
        _ => "VERY_LOW",
    };

    Ok(json!({
        "report_status": "GRADE_CERTAINTY_DERIVED_PROVISIONAL_REQUIRES_HUMAN_CONFIRMATION",
        "schema": "MIZAN-GRADE-CERTAINTY-DERIVATION-v1",
        "assessment_id": validated_profile["assessment_id"],
        "disease_id": validated_profile["disease_id"],
        "target_id": validated_profile["target_id"],
        "outcome_id": validated_profile["outcome_id"],
        "outcome": validated_profile["outcome"],
        "study_design_set": design_rows,
        "starting_certainty": starting_certainty,
        "starting_certainty_basis": if randomized {
            "STANDARD_GRADE_RANDOMIZED_TRIAL_BASELINE_HIGH"
        } else {
            "STANDARD_GRADE_OBSERVATIONAL_BASELINE_LOW"
        },
        "downgrade_domains": downgrade_contributions,
        "downgrade_levels_raw": downgrade_total_raw,
        "downgrade_levels_applied": downgrade_levels_applied,
        "upgrade_domains": upgrade_contributions,
        "upgrade_levels_raw": upgrade_total_raw,
        "upgrade_levels_applied": upgrade_levels_applied,
        "derived_certainty": derived_certainty,
        "derived_certainty_rank": derived_rank,
        "derivation_policy": "MIZAN_GRADE_REVIEWER_RATING_AGGREGATION_v1",
        "aggregation_rules": {
            "serious_downgrade": 1,
            "very_serious_downgrade": 2,
            "maximum_total_downgrade": 3,
            "observational_upgrade_only": true,
            "large_effect_maximum_upgrade": 2,
            "dose_response_maximum_upgrade": 1,
            "plausible_residual_confounding_maximum_upgrade": 1,
            "maximum_total_upgrade": 2,
            "upgrade_blocked_when_any_downgrade_is_applied": true,
            "unassessed_domains_block_derivation": true
        },
        "legacy_reviewer_final_certainty_ignored": input["final_certainty"],
        "final_certainty_provenance": "MIZAN_POLICY_ARITHMETIC_FROM_REVIEWER_ASSIGNED_DOMAIN_LEVELS_NOT_AUTOMATIC_CLINICAL_JUDGEMENT",
        "reviewer_domain_judgements_algorithmically_inferred": false,
        "risk_of_bias_recalculated": false,
        "human_review_required": true,
        "human_confirmation_required_before_acceptance": true,
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "warning": "This provisional certainty is a deterministic aggregation of explicit reviewer-assigned GRADE domain levels under the documented MIZAN v1 policy. MIZAN does not infer clinical domain judgements, authenticate reviewers, or replace expert GRADE deliberation. A human review group must confirm the final rating."
    }))
}

/// Production entry point: validate GRADE input, bind all excerpt references to verified source packets,
/// then derive the provisional certainty rating. Synthetic packets are rejected by default.
pub fn derive_grade_certainty_json(
    assessment_raw: &str,
    registry_raw: &str,
    verified_reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let validated = crate::clinical_evidence_binding::validate_and_bind_appraisal_json(
        "GRADE", assessment_raw, registry_raw, verified_reports_raw, allow_synthetic
    )?;
    if validated.get("source_excerpt_ids_resolved_against_verified_text").and_then(Value::as_bool) != Some(true) {
        return Err("GRADE certainty derivation requires every evidence excerpt to resolve against verified source packets".into());
    }
    let mut report = derive_grade_certainty_from_validated_profile_json(assessment_raw, &validated)?;
    report["evidence_binding"] = validated["evidence_binding"].clone();
    report["source_excerpt_ids_resolved_against_verified_text"] = json!(true);
    report["source_excerpt_binding_status"] = json!("ALL_REFERENCED_EXCERPTS_VERIFIED");
    Ok(report)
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

    fn derivation_fixture() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/grade-certainty-synthetic-assessment.json")).unwrap()
    }

    fn run_derivation(input: &Value) -> Result<Value, String> {
        let registry = registry();
        let validated = validate_grade_outcome_json(&input.to_string(), &registry)?;
        derive_grade_certainty_from_validated_profile_json(&input.to_string(), &validated)
    }

    #[test]
    fn derives_without_legacy_final_certainty_field() {
        let mut input = derivation_fixture();
        input.as_object_mut().unwrap().remove("final_certainty");
        let report = run_derivation(&input).unwrap();
        assert_eq!(report["derived_certainty"], "HIGH");
        assert_eq!(report["legacy_reviewer_final_certainty_ignored"], Value::Null);
    }

    #[test]
    fn derives_high_for_fully_assessed_rct_without_downgrade_concerns() {
        let input = derivation_fixture();
        let report = run_derivation(&input).unwrap();
        assert_eq!(report["starting_certainty"], "HIGH");
        assert_eq!(report["derived_certainty"], "HIGH");
        assert_eq!(report["downgrade_levels_applied"], 0);
        assert_eq!(report["upgrade_levels_applied"], 0);
        assert_eq!(report["legacy_reviewer_final_certainty_ignored"], "VERY_LOW");
        assert_eq!(report["human_confirmation_required_before_acceptance"], true);
        assert_eq!(report["clinical_recommendation_generated"], false);
    }

    #[test]
    fn derives_one_and_two_level_downgrades_from_explicit_seriousness() {
        let mut input = derivation_fixture();
        input["downgrade_domains"][0]["judgement"] = json!("SERIOUS");
        let one = run_derivation(&input).unwrap();
        assert_eq!(one["derived_certainty"], "MODERATE");
        assert_eq!(one["downgrade_levels_applied"], 1);

        input["downgrade_domains"][0]["judgement"] = json!("VERY_SERIOUS");
        let two = run_derivation(&input).unwrap();
        assert_eq!(two["derived_certainty"], "LOW");
        assert_eq!(two["downgrade_levels_applied"], 2);
    }

    #[test]
    fn caps_cumulative_downgrading_at_very_low() {
        let mut input = derivation_fixture();
        for row in input["downgrade_domains"].as_array_mut().unwrap() {
            row["judgement"] = json!("VERY_SERIOUS");
        }
        let report = run_derivation(&input).unwrap();
        assert_eq!(report["downgrade_levels_raw"], 10);
        assert_eq!(report["downgrade_levels_applied"], 3);
        assert_eq!(report["derived_certainty"], "VERY_LOW");
    }

    #[test]
    fn derives_observational_baseline_and_caps_upgrading_at_two_levels() {
        let mut input = derivation_fixture();
        input["evidence_set"][0]["study_design"] = json!("PROSPECTIVE_COHORT");
        input["evidence_set"][0]["risk_of_bias_tool"] = json!("ROBINS_I");
        input["evidence_set"][0]["risk_of_bias_judgement"] = json!("LOW");
        input["upgrade_domains"][0]["judgement"] = json!("STRONG");
        input["upgrade_domains"][0]["upgrade_levels"] = json!(2);
        input["upgrade_domains"][1]["judgement"] = json!("POSSIBLE");
        input["upgrade_domains"][1]["upgrade_levels"] = json!(1);
        let report = run_derivation(&input).unwrap();
        assert_eq!(report["starting_certainty"], "LOW");
        assert_eq!(report["upgrade_levels_raw"], 3);
        assert_eq!(report["upgrade_levels_applied"], 2);
        assert_eq!(report["derived_certainty"], "HIGH");
    }

    #[test]
    fn rejects_any_unassessed_downgrade_or_upgrade_domain() {
        let mut input = derivation_fixture();
        input["downgrade_domains"][2]["judgement"] = json!("NOT_ASSESSED");
        assert!(run_derivation(&input).unwrap_err().contains("NOT_ASSESSED"));

        let mut input = derivation_fixture();
        input["upgrade_domains"][1]["judgement"] = json!("NOT_ASSESSED");
        assert!(run_derivation(&input).unwrap_err().contains("NOT_ASSESSED"));
    }

    #[test]
    fn rejects_non_integer_upgrade_levels_even_when_domain_is_not_applicable() {
        let mut input = derivation_fixture();
        input["upgrade_domains"][0]["upgrade_levels"] = json!(-1);
        assert!(run_derivation(&input).unwrap_err().contains("must be a non-negative integer"));

        let mut input = derivation_fixture();
        input["upgrade_domains"][0]["upgrade_levels"] = json!("0");
        assert!(run_derivation(&input).unwrap_err().contains("must be a non-negative integer"));
    }

    #[test]
    fn rejects_upgrade_without_explicit_level_and_invalid_level_mapping() {
        let mut input = derivation_fixture();
        input["upgrade_domains"][0]["judgement"] = json!("POSSIBLE");
        assert!(run_derivation(&input).unwrap_err().contains("requires upgrade_levels=1"));

        let mut input = derivation_fixture();
        input["upgrade_domains"][1]["judgement"] = json!("STRONG");
        input["upgrade_domains"][1]["upgrade_levels"] = json!(2);
        assert!(run_derivation(&input).unwrap_err().contains("requires upgrade_levels between 1 and 1"));
    }

    #[test]
    fn rejects_observational_upgrades_for_rcts_and_rejects_offsetting_downgrades() {
        let mut input = derivation_fixture();
        input["upgrade_domains"][0]["judgement"] = json!("STRONG");
        input["upgrade_domains"][0]["upgrade_levels"] = json!(2);
        assert!(run_derivation(&input).unwrap_err().contains("does not apply observational upgrade criteria"));

        let mut input = derivation_fixture();
        input["evidence_set"][0]["study_design"] = json!("PROSPECTIVE_COHORT");
        input["evidence_set"][0]["risk_of_bias_tool"] = json!("ROBINS_I");
        input["downgrade_domains"][0]["judgement"] = json!("SERIOUS");
        input["upgrade_domains"][0]["judgement"] = json!("POSSIBLE");
        input["upgrade_domains"][0]["upgrade_levels"] = json!(1);
        assert!(run_derivation(&input).unwrap_err().contains("does not combine upgrades"));
    }

    #[test]
    fn rejects_unassessed_study_level_risk_of_bias() {
        let mut input = derivation_fixture();
        input["evidence_set"][0]["risk_of_bias_judgement"] = json!("NOT_ASSESSED");
        assert!(run_derivation(&input).unwrap_err().contains("requires an assessed risk-of-bias judgement"));
    }

    #[test]
    fn production_derivation_binds_source_excerpts_before_returning_certainty() {
        let input = derivation_fixture();
        let registry_raw = registry();
        let packet_raw = include_str!("../tests/fixtures/clinical-source-packet.json");
        let packet: Value = serde_json::from_str(packet_raw).unwrap();
        let verified = crate::clinical_evidence::verify_primary_source_packet_json(
            &packet.to_string(),
            &registry_raw,
            include_bytes!("../tests/fixtures/clinical-source-artifact.fixture"),
            include_str!("../tests/fixtures/clinical-source-extract.txt"),
        ).unwrap();
        let reports_raw = json!([verified]).to_string();
        assert!(derive_grade_certainty_json(
            &input.to_string(), &registry_raw, &reports_raw, false
        ).unwrap_err().contains("synthetic"));
        let report = derive_grade_certainty_json(
            &input.to_string(), &registry_raw, &reports_raw, true
        ).unwrap();
        assert_eq!(report["derived_certainty"], "HIGH");
        assert_eq!(report["source_excerpt_ids_resolved_against_verified_text"], true);
        assert_eq!(report["source_excerpt_binding_status"], "ALL_REFERENCED_EXCERPTS_VERIFIED");

        let mut invalid = input;
        invalid["downgrade_domains"][0]["source_id"] = json!("med-pancreas-polo-primary");
        invalid["downgrade_domains"][0]["evidence_excerpt_ids"] = json!(["not-in-packet"]);
        assert!(derive_grade_certainty_json(
            &invalid.to_string(), &registry_raw, &reports_raw, true
        ).unwrap_err().contains("not verified"));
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

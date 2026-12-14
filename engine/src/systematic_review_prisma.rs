use serde_json::{json, Value};
use std::collections::BTreeSet;

const SCHEMA: &str = "MIZAN-SYSTEMATIC-REVIEW-PRISMA-2020-v1";

fn text_field<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn count_field(value: &Value, key: &str, context: &str) -> Result<u64, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{context} requires non-negative integer {key}"))
}

fn named_counts(
    value: &Value,
    key: &str,
    context: &str,
) -> Result<(u64, Vec<Value>), String> {
    let rows = value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{context} requires {key} array"))?;
    let mut names = BTreeSet::new();
    let mut total = 0_u64;
    let mut normalized = Vec::new();

    for row in rows {
        let name = text_field(row, "name", key)?;
        if !names.insert(name.to_lowercase()) {
            return Err(format!("{context} contains duplicate {key} name: {name}"));
        }
        let count = count_field(row, "records_identified", name)?;
        total = total
            .checked_add(count)
            .ok_or_else(|| format!("{context} {key} count overflow"))?;
        normalized.push(json!({
            "name": name,
            "records_identified": count
        }));
    }

    Ok((total, normalized))
}

fn exclusion_reasons(
    value: &Value,
    context: &str,
) -> Result<(u64, Vec<Value>), String> {
    let rows = value
        .get("reports_excluded")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{context} requires reports_excluded array"))?;
    let mut seen = BTreeSet::new();
    let mut total = 0_u64;
    let mut normalized = Vec::new();

    for row in rows {
        let reason = text_field(row, "reason", context)?;
        if !seen.insert(reason.to_lowercase()) {
            return Err(format!("{context} contains duplicate exclusion reason: {reason}"));
        }
        let count = count_field(row, "count", &reason)?;
        if count == 0 {
            return Err(format!(
                "{context} exclusion reason {reason} must be greater than zero"
            ));
        }
        total = total
            .checked_add(count)
            .ok_or_else(|| format!("{context} exclusion count overflow"))?;
        normalized.push(json!({
            "reason": reason,
            "count": count
        }));
    }

    Ok((total, normalized))
}

fn included_reports(
    value: &Value,
    context: &str,
) -> Result<(Vec<Value>, BTreeSet<String>, BTreeSet<String>), String> {
    let rows = value
        .get("included_reports")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{context} requires included_reports array"))?;
    let mut report_ids = BTreeSet::new();
    let mut study_ids = BTreeSet::new();
    let mut normalized = Vec::new();

    for row in rows {
        let report_id = text_field(row, "report_id", context)?;
        let study_id = text_field(row, "study_id", report_id)?;
        if !report_ids.insert(report_id.to_string()) {
            return Err(format!("{context} contains duplicate report_id {report_id}"));
        }
        study_ids.insert(study_id.to_string());
        normalized.push(json!({
            "report_id": report_id,
            "study_id": study_id
        }));
    }

    Ok((normalized, report_ids, study_ids))
}

fn validate_eligibility_path(
    value: &Value,
    context: &str,
    identified: u64,
    sought: u64,
) -> Result<Value, String> {
    if sought > identified {
        return Err(format!(
            "{context} reports sought exceed records identified"
        ));
    }

    let not_retrieved = count_field(value, "reports_not_retrieved", context)?;
    if not_retrieved > sought {
        return Err(format!(
            "{context} reports not retrieved exceed reports sought"
        ));
    }

    let assessed = sought - not_retrieved;
    let (excluded_count, reasons) = exclusion_reasons(value, context)?;
    let (included, _, _) = included_reports(value, context)?;
    let included_count = included.len() as u64;

    if excluded_count.checked_add(included_count) != Some(assessed) {
        return Err(format!(
            "{context} eligibility counts do not balance: assessed={assessed},              excluded={excluded_count}, included_reports={included_count}"
        ));
    }

    Ok(json!({
        "records_identified": identified,
        "reports_sought_for_retrieval": sought,
        "records_not_pursued_before_retrieval": identified - sought,
        "reports_not_retrieved": not_retrieved,
        "reports_assessed_for_eligibility": assessed,
        "reports_excluded": {
            "count": excluded_count,
            "reasons": reasons
        },
        "reports_included": included_count,
        "included_reports": included
    }))
}

/// Validates researcher-entered PRISMA 2020 flow counts; it does not conduct a review.
pub fn validate_prisma_2020_flow_json(raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(raw)
        .map_err(|error| format!("invalid systematic review flow JSON: {error}"))?;

    if input["schema_id"].as_str() != Some(SCHEMA)
        || input["schema_version"].as_u64() != Some(1)
    {
        return Err(format!(
            "unsupported systematic review schema; expected {SCHEMA} version 1"
        ));
    }

    let review_id = text_field(&input, "review_id", "systematic review")?;
    let review_title = text_field(&input, "review_title", review_id)?;
    let protocol = input
        .get("protocol_registration")
        .ok_or_else(|| "protocol_registration is required".to_string())?;

    match text_field(protocol, "status", "protocol_registration")? {
        "REGISTERED" => {
            text_field(protocol, "identifier", "registered protocol")?;
        }
        "NOT_REGISTERED" | "NOT_APPLICABLE" => {
            text_field(protocol, "rationale", "protocol_registration")?;
        }
        _ => {
            return Err(
                "protocol status must be REGISTERED, NOT_REGISTERED, or NOT_APPLICABLE".into(),
            );
        }
    }

    let screening = input
        .get("screening_process")
        .ok_or_else(|| "screening_process is required".to_string())?;
    let title_reviewers = screening["title_abstract_reviewers"]
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| "title_abstract_reviewers required".to_string())?;
    let full_text_reviewers = screening["full_text_reviewers"]
        .as_array()
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| "full_text_reviewers required".to_string())?;

    for (label, reviewers) in [
        ("title_abstract_reviewers", title_reviewers),
        ("full_text_reviewers", full_text_reviewers),
    ] {
        let mut seen = BTreeSet::new();
        for reviewer in reviewers {
            let id = reviewer
                .as_str()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| "reviewer IDs must be non-empty strings".to_string())?;
            if !seen.insert(id.to_lowercase()) {
                return Err(format!("duplicate reviewer ID in {label}: {id}"));
            }
        }
    }

    let independent_screening = screening["independent_screening"]
        .as_bool()
        .ok_or_else(|| "independent_screening must be boolean".to_string())?;
    let conflict_resolution =
        text_field(screening, "conflict_resolution", "screening_process")?;
    let tools = screening["automation_tools"]
        .as_array()
        .ok_or_else(|| "automation_tools array is required".to_string())?;
    let mut seen_tools = BTreeSet::new();
    let mut automation_tools = Vec::new();

    for tool in tools {
        let name = tool
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| "automation tools must be non-empty strings".to_string())?;
        if !seen_tools.insert(name.to_lowercase()) {
            return Err(format!("duplicate automation tool {name}"));
        }
        automation_tools.push(name.to_string());
    }

    let database_path = input
        .get("databases_registers")
        .ok_or_else(|| "databases_registers is required".to_string())?;
    let (database_count, databases) =
        named_counts(database_path, "databases", "databases_registers")?;
    if databases.is_empty() {
        return Err("at least one database search source is required".into());
    }
    let (register_count, registers) =
        named_counts(database_path, "registers", "databases_registers")?;
    let identified = database_count
        .checked_add(register_count)
        .ok_or_else(|| "identified record count overflow".to_string())?;

    let duplicates = count_field(
        database_path,
        "duplicate_records_removed",
        "databases_registers",
    )?;
    let automation_before = count_field(
        database_path,
        "automation_ineligible_before_screening",
        "databases_registers",
    )?;
    let other_before = count_field(
        database_path,
        "other_records_removed_before_screening",
        "databases_registers",
    )?;
    let removed = duplicates
        .checked_add(automation_before)
        .and_then(|count| count.checked_add(other_before))
        .ok_or_else(|| "pre-screening removal count overflow".to_string())?;

    if removed > identified {
        return Err("pre-screening removals exceed records identified".into());
    }
    let screened = identified - removed;

    let human_excluded = count_field(
        database_path,
        "records_excluded_by_human",
        "databases_registers",
    )?;
    let automation_excluded = count_field(
        database_path,
        "records_excluded_by_automation",
        "databases_registers",
    )?;
    let screened_excluded = human_excluded
        .checked_add(automation_excluded)
        .ok_or_else(|| "screening exclusion count overflow".to_string())?;

    if screened_excluded > screened {
        return Err("title/abstract screening exclusions exceed records screened".into());
    }
    if (automation_before > 0 || automation_excluded > 0) && automation_tools.is_empty() {
        return Err("automation exclusions require at least one named automation tool".into());
    }

    let reports_sought = screened - screened_excluded;
    let database_eligibility = validate_eligibility_path(
        database_path,
        "databases_registers",
        identified,
        reports_sought,
    )?;

    let other_path = input
        .get("other_methods")
        .ok_or_else(|| {
            "other_methods is required; use empty arrays and zero counts when not applicable"
                .to_string()
        })?;
    let (other_identified, other_sources) =
        named_counts(other_path, "sources", "other_methods")?;
    let other_sought = count_field(
        other_path,
        "reports_sought_for_retrieval",
        "other_methods",
    )?;
    let other_eligibility = validate_eligibility_path(
        other_path,
        "other_methods",
        other_identified,
        other_sought,
    )?;

    let mut all_report_ids = BTreeSet::new();
    let mut all_study_ids = BTreeSet::new();
    for path in [&database_eligibility, &other_eligibility] {
        for report in path["included_reports"].as_array().unwrap() {
            let report_id = report["report_id"].as_str().unwrap();
            let study_id = report["study_id"].as_str().unwrap();
            if !all_report_ids.insert(report_id.to_string()) {
                return Err(format!(
                    "included report_id {report_id} occurs in multiple pathways"
                ));
            }
            all_study_ids.insert(study_id.to_string());
        }
    }

    Ok(json!({
        "report_status": "PRISMA_2020_FLOW_COUNTS_VALIDATED_HUMAN_REPORTED",
        "review_id": review_id,
        "review_title": review_title,
        "protocol_registration": protocol,
        "screening_process": {
            "title_abstract_reviewers": title_reviewers,
            "full_text_reviewers": full_text_reviewers,
            "independent_screening": independent_screening,
            "conflict_resolution": conflict_resolution,
            "automation_tools": automation_tools
        },
        "identification_via_databases_and_registers": {
            "databases": databases,
            "registers": registers,
            "records_identified": identified,
            "records_removed_before_screening": {
                "duplicates": duplicates,
                "automation_ineligible": automation_before,
                "other_reasons": other_before,
                "total": removed
            },
            "records_screened": screened,
            "records_excluded": {
                "human": human_excluded,
                "automation": automation_excluded,
                "total": screened_excluded
            },
            "reports_sought_for_retrieval": reports_sought,
            "reports_not_retrieved": database_eligibility["reports_not_retrieved"],
            "reports_assessed_for_eligibility": database_eligibility["reports_assessed_for_eligibility"],
            "reports_excluded": database_eligibility["reports_excluded"],
            "reports_included": database_eligibility["reports_included"],
            "included_reports": database_eligibility["included_reports"]
        },
        "identification_via_other_methods": {
            "sources": other_sources,
            "records_identified": other_identified,
            "reports_sought_for_retrieval": other_sought,
            "records_not_pursued_before_retrieval": other_eligibility["records_not_pursued_before_retrieval"],
            "reports_not_retrieved": other_eligibility["reports_not_retrieved"],
            "reports_assessed_for_eligibility": other_eligibility["reports_assessed_for_eligibility"],
            "reports_excluded": other_eligibility["reports_excluded"],
            "reports_included": other_eligibility["reports_included"],
            "included_reports": other_eligibility["included_reports"]
        },
        "included": {
            "new_studies_included": all_study_ids.len(),
            "reports_of_included_studies": all_report_ids.len(),
            "study_ids": all_study_ids,
            "report_ids": all_report_ids
        },
        "human_authority": {
            "selection_decisions_authenticated": false,
            "eligibility_decisions_inferred_by_mizan": false,
            "scientific_conclusion_generated": false,
            "human_review_required": true
        },
        "limitations": [
            "Validates researcher-entered flow counts and report-to-study identifiers; it does not search, deduplicate, screen, retrieve, or determine eligibility.",
            "Count validation does not establish search completeness, appropriate eligibility criteria, or trustworthiness of included studies.",
            "Distinct study counts derive from study_id values attached to included reports; reviewers must resolve report-to-study relationships.",
            "Bounded PRISMA 2020 flow accounting, not a full PRISMA checklist or compliance certification."
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
            "schema_id": SCHEMA,
            "schema_version": 1,
            "review_id": "review-001",
            "review_title": "Example systematic review",
            "protocol_registration": {
                "status": "REGISTERED",
                "identifier": "PROSPERO-CRD42026000001"
            },
            "screening_process": {
                "title_abstract_reviewers": ["R1", "R2"],
                "full_text_reviewers": ["R1", "R2"],
                "independent_screening": true,
                "conflict_resolution": "Third reviewer resolves disagreements.",
                "automation_tools": ["deduplication software"]
            },
            "databases_registers": {
                "databases": [{"name": "Database A", "records_identified": 120}],
                "registers": [{"name": "Trial Register", "records_identified": 10}],
                "duplicate_records_removed": 20,
                "automation_ineligible_before_screening": 5,
                "other_records_removed_before_screening": 5,
                "records_excluded_by_human": 60,
                "records_excluded_by_automation": 5,
                "reports_not_retrieved": 5,
                "reports_excluded": [
                    {"reason": "Ineligible population", "count": 10},
                    {"reason": "Ineligible design", "count": 15}
                ],
                "included_reports": [
                    {"report_id": "db-r1", "study_id": "study-A"},
                    {"report_id": "db-r2", "study_id": "study-A"},
                    {"report_id": "db-r3", "study_id": "study-A"},
                    {"report_id": "db-r4", "study_id": "study-B"},
                    {"report_id": "db-r5", "study_id": "study-C"}
                ]
            },
            "other_methods": {
                "sources": [{"name": "Citation searching", "records_identified": 8}],
                "reports_sought_for_retrieval": 6,
                "reports_not_retrieved": 1,
                "reports_excluded": [{"reason": "Not an eligible study", "count": 3}],
                "included_reports": [
                    {"report_id": "other-r1", "study_id": "study-A"},
                    {"report_id": "other-r2", "study_id": "study-D"}
                ]
            }
        })
    }

    #[test]
    fn validates_balanced_flow_and_distinguishes_reports_from_studies() {
        let report = validate_prisma_2020_flow_json(&fixture().to_string()).unwrap();
        assert_eq!(
            report["report_status"],
            "PRISMA_2020_FLOW_COUNTS_VALIDATED_HUMAN_REPORTED"
        );
        assert_eq!(
            report["identification_via_databases_and_registers"]["records_identified"],
            130
        );
        assert_eq!(
            report["identification_via_databases_and_registers"]["records_screened"],
            100
        );
        assert_eq!(
            report["identification_via_databases_and_registers"]["reports_assessed_for_eligibility"],
            30
        );
        assert_eq!(
            report["identification_via_other_methods"]["reports_assessed_for_eligibility"],
            5
        );
        assert_eq!(report["included"]["new_studies_included"], 4);
        assert_eq!(report["included"]["reports_of_included_studies"], 7);
        assert_eq!(
            report["human_authority"]["selection_decisions_authenticated"],
            false
        );
    }

    #[test]
    fn rejects_unbalanced_screening_and_full_text_counts() {
        let mut input = fixture();
        input["databases_registers"]["records_excluded_by_human"] = json!(99);
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("exceed records screened"));

        let mut input = fixture();
        input["databases_registers"]["reports_excluded"][0]["count"] = json!(11);
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("eligibility counts do not balance"));
    }

    #[test]
    fn rejects_duplicate_ids_reasons_and_unnamed_automation() {
        let mut input = fixture();
        input["other_methods"]["included_reports"][0]["report_id"] = json!("db-r1");
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("occurs in multiple pathways"));

        let mut input = fixture();
        input["databases_registers"]["reports_excluded"][0]["reason"] =
            json!("Ineligible design");
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("duplicate exclusion reason"));

        let mut input = fixture();
        input["screening_process"]["automation_tools"] = json!([]);
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("require at least one named automation tool"));
    }

    #[test]
    fn supports_empty_optional_register_and_other_methods_paths() {
        let mut input = fixture();
        input["databases_registers"]["registers"] = json!([]);
        // Keep the database-only identification total at 130 so the downstream
        // screening and eligibility counts remain balanced after removing the register.
        input["databases_registers"]["databases"][0]["records_identified"] = json!(130);
        input["other_methods"] = json!({
            "sources": [],
            "reports_sought_for_retrieval": 0,
            "reports_not_retrieved": 0,
            "reports_excluded": [],
            "included_reports": []
        });
        let report = validate_prisma_2020_flow_json(&input.to_string()).unwrap();
        assert_eq!(
            report["identification_via_other_methods"]["records_identified"],
            0
        );
        assert_eq!(report["included"]["new_studies_included"], 3);
    }

    #[test]
    fn rejects_duplicate_sources_and_missing_protocol_rationale() {
        let mut input = fixture();
        input["databases_registers"]["databases"] = json!([
            {"name": "PubMed", "records_identified": 10},
            {"name": "pubmed", "records_identified": 2}
        ]);
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("duplicate databases name"));

        let mut input = fixture();
        input["protocol_registration"] = json!({"status": "NOT_REGISTERED"});
        assert!(validate_prisma_2020_flow_json(&input.to_string())
            .unwrap_err()
            .contains("requires non-empty rationale"));
    }
}

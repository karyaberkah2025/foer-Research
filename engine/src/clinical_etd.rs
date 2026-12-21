use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "MIZAN-CLINICAL-ETD-DECISION-v1";
const CRITERIA: &[(&str, &[&str])] = &[
    ("PROBLEM_PRIORITY", &["YES", "PROBABLY_YES", "UNCERTAIN", "PROBABLY_NO", "NO", "VARIES"]),
    ("DESIRABLE_EFFECTS", &["LARGE", "MODERATE", "SMALL", "TRIVIAL", "UNCERTAIN"]),
    ("CERTAINTY_OF_EFFECTS", &["HIGH", "MODERATE", "LOW", "VERY_LOW"]),
    ("UNDESIRABLE_EFFECTS", &["LARGE", "MODERATE", "SMALL", "TRIVIAL", "UNCERTAIN"]),
    ("VALUES", &["IMPORTANT_VARIABILITY", "PROBABLY_IMPORTANT_VARIABILITY", "PROBABLY_LITTLE_VARIABILITY", "LITTLE_VARIABILITY", "UNCERTAIN"]),
    ("BALANCE_OF_EFFECTS", &["FAVORS_INTERVENTION", "PROBABLY_FAVORS_INTERVENTION", "CLOSE_BALANCE", "PROBABLY_FAVORS_COMPARATOR", "FAVORS_COMPARATOR", "UNCERTAIN"]),
    ("COST_EFFECTIVENESS", &["FAVORS_INTERVENTION", "PROBABLY_FAVORS_INTERVENTION", "UNCERTAIN", "PROBABLY_FAVORS_COMPARATOR", "FAVORS_COMPARATOR", "NOT_APPLICABLE"]),
    ("RESOURCES", &["SUBSTANTIAL_INCREASE", "MODERATE_INCREASE", "NEGLIGIBLE_DIFFERENCE", "MODERATE_SAVINGS", "SUBSTANTIAL_SAVINGS", "UNCERTAIN"]),
    ("CERTAINTY_OF_RESOURCE_USE", &["HIGH", "MODERATE", "LOW", "VERY_LOW", "NOT_ASSESSED", "NOT_APPLICABLE"]),
    ("EQUITY", &["IMPROVE", "PROBABLY_IMPROVE", "NO_MEANINGFUL_CHANGE", "PROBABLY_WORSEN", "WORSEN", "UNCERTAIN"]),
    ("ACCEPTABILITY", &["ACCEPTABLE", "PROBABLY_ACCEPTABLE", "UNCERTAIN", "PROBABLY_UNACCEPTABLE", "UNACCEPTABLE"]),
    ("FEASIBILITY", &["FEASIBLE", "PROBABLY_FEASIBLE", "UNCERTAIN", "PROBABLY_NOT_FEASIBLE", "NOT_FEASIBLE"]),
];

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn valid_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-'
        || !bytes.iter().enumerate().all(|(index, byte)| matches!(index, 4 | 7) || byte.is_ascii_digit()) {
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

fn validate_criterion(row: &Value, expected: &str) -> Result<Value, String> {
    let criterion = required_text(row, "criterion", expected)?;
    if criterion != expected {
        return Err(format!("unexpected EtD criterion {criterion}; expected {expected}"));
    }
    let judgement = required_text(row, "judgement", expected)?;
    let allowed = CRITERIA.iter().find(|(name, _)| *name == expected)
        .map(|(_, values)| *values)
        .ok_or_else(|| format!("unknown EtD criterion {expected}"))?;
    if !allowed.contains(&judgement) {
        return Err(format!("unsupported judgement {judgement} for EtD criterion {expected}"));
    }
    let basis = required_text(row, "evidence_basis", expected)?;
    let rationale = required_text(row, "rationale", expected)?;
    let assessor_rows = row.get("assessed_by_member_ids").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| format!("{expected} requires assessed_by_member_ids array"))?;
    let mut assessor_ids = BTreeSet::new();
    let mut validated_assessors = Vec::with_capacity(assessor_rows.len());
    for assessor in assessor_rows {
        let assessor_id = assessor.as_str().map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| format!("{expected} assessed_by_member_ids must contain non-empty strings"))?;
        if !assessor_ids.insert(assessor_id.to_string()) {
            return Err(format!("{expected} contains duplicate assessor {assessor_id}"));
        }
        validated_assessors.push(assessor_id);
    }
    let evidence_items = row.get("evidence_items").and_then(Value::as_array)
        .ok_or_else(|| format!("{expected} requires evidence_items array"))?;
    if expected == "CERTAINTY_OF_EFFECTS" {
        if basis != "GRADE_OUTCOME_PROFILE" || !evidence_items.is_empty() {
            return Err("CERTAINTY_OF_EFFECTS must use evidence_basis=GRADE_OUTCOME_PROFILE and an empty evidence_items array".into());
        }
        return Ok(json!({
            "criterion": expected,
            "judgement": judgement,
            "evidence_basis": basis,
            "rationale": rationale,
            "evidence_items": [],
            "assessed_by_member_ids": validated_assessors,
            "verified_excerpt_support_claimed": false,
            "certainty_source": "GRADE_OUTCOME_PROFILE_HUMAN_CONFIRMED_CERTAINTY"
        }));
    }
    if basis == "GRADE_OUTCOME_PROFILE" {
        return Err(format!("GRADE_OUTCOME_PROFILE evidence_basis is reserved for CERTAINTY_OF_EFFECTS, not {expected}"));
    }
    let supported = match basis {
        "SUPPORTED_BY_VERIFIED_EXCERPTS" => {
            if evidence_items.is_empty() {
                return Err(format!("{expected} claims verified evidence but has no evidence_items"));
            }
            for (index, evidence) in evidence_items.iter().enumerate() {
                required_text(evidence, "source_id", &format!("{expected} evidence item {index}"))?;
                let ids = evidence.get("evidence_excerpt_ids").and_then(Value::as_array)
                    .filter(|rows| !rows.is_empty())
                    .ok_or_else(|| format!("{expected} evidence item {index} requires evidence_excerpt_ids"))?;
                if ids.iter().any(|id| id.as_str().map(str::trim).filter(|s| !s.is_empty()).is_none()) {
                    return Err(format!("{expected} contains an empty or invalid evidence excerpt ID"));
                }
            }
            true
        }
        "NO_DIRECT_EVIDENCE" | "EXPERT_PANEL_JUDGEMENT_ONLY" | "NOT_APPLICABLE" => {
            if !evidence_items.is_empty() {
                return Err(format!("{expected} with evidence_basis={basis} must not contain evidence_items"));
            }
            false
        }
        other => return Err(format!("unsupported evidence_basis {other} for EtD criterion {expected}")),
    };
    Ok(json!({
        "criterion": expected,
        "judgement": judgement,
        "evidence_basis": basis,
        "rationale": rationale,
        "evidence_items": evidence_items,
        "assessed_by_member_ids": validated_assessors,
        "verified_excerpt_support_claimed": supported
    }))
}

fn collect_source_ids(value: &Value, ids: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) => {
            if let Some(source_id) = object.get("source_id").and_then(Value::as_str)
                .map(str::trim).filter(|text| !text.is_empty()) {
                ids.insert(source_id.to_string());
            }
            for child in object.values() { collect_source_ids(child, ids); }
        }
        Value::Array(rows) => for row in rows { collect_source_ids(row, ids); },
        _ => {}
    }
}

fn filter_reports_to_decision_sources(
    decision: &Value,
    workspace_assessment: &Value,
    verified_reports_raw: &str,
) -> Result<String, String> {
    let workspace_sources = workspace_assessment.get("evidence_set").and_then(Value::as_array)
        .ok_or_else(|| "GRADE workspace assessment requires evidence_set".to_string())?
        .iter()
        .map(|row| required_text(row, "source_id", "GRADE evidence_set").map(str::to_string))
        .collect::<Result<BTreeSet<_>, _>>()?;
    let mut decision_sources = BTreeSet::new();
    collect_source_ids(decision, &mut decision_sources);
    if let Some(unlinked) = decision_sources.iter().find(|source| !workspace_sources.contains(*source)) {
        return Err(format!("EtD evidence source {unlinked} is not part of the bound GRADE workspace evidence set"));
    }

    let parsed: Value = serde_json::from_str(verified_reports_raw)
        .map_err(|error| format!("invalid verified source reports JSON: {error}"))?;
    let reports = if let Some(rows) = parsed.as_array() {
        rows.clone()
    } else if parsed.is_object() {
        vec![parsed]
    } else {
        return Err("verified source reports must be an object or array".into());
    };
    let selected = reports.into_iter().filter(|report| {
        report.get("source_reference")
            .and_then(|source| source.get("source_id"))
            .and_then(Value::as_str)
            .is_some_and(|source_id| decision_sources.contains(source_id))
    }).collect::<Vec<_>>();
    Ok(Value::Array(selected).to_string())
}

fn validate_panel(panel: &Value, recommendation: &Value) -> Result<Value, String> {
    let chair_id = required_text(panel, "chair_member_id", "EtD panel")?;
    let method = required_text(panel, "decision_method", "EtD panel")?;
    if !["CONSENSUS", "VOTE"].contains(&method) {
        return Err(format!("unsupported EtD decision_method {method}"));
    }
    let approval_threshold = required_text(panel, "approval_threshold", "EtD panel")?;
    let threshold_declared_on = required_text(panel, "approval_threshold_declared_on", "EtD panel")?;
    if !valid_date(threshold_declared_on) {
        return Err("EtD panel approval_threshold_declared_on must be a valid YYYY-MM-DD calendar date".into());
    }
    let recommendation_recorded_on = required_text(recommendation, "recorded_on", "EtD recommendation")?;
    if !valid_date(recommendation_recorded_on) {
        return Err("EtD recommendation.recorded_on must be a valid YYYY-MM-DD calendar date".into());
    }
    if threshold_declared_on > recommendation_recorded_on {
        return Err("EtD approval threshold must be declared no later than the recommendation date".into());
    }
    match method {
        "CONSENSUS" if approval_threshold != "UNANIMOUS" => {
            return Err("CONSENSUS decision_method requires approval_threshold=UNANIMOUS".into());
        }
        "VOTE" if !["SIMPLE_MAJORITY", "TWO_THIRDS", "THREE_QUARTERS"].contains(&approval_threshold) => {
            return Err(format!("unsupported VOTE approval_threshold {approval_threshold}"));
        }
        _ => {}
    }
    let quorum = panel.get("quorum_required").and_then(Value::as_u64)
        .filter(|value| *value >= 2)
        .ok_or_else(|| "EtD panel quorum_required must be an integer of at least two".to_string())?;
    let members = panel.get("members").and_then(Value::as_array)
        .filter(|rows| rows.len() >= 2 && rows.len() <= 100)
        .ok_or_else(|| "EtD panel requires between two and 100 members".to_string())?;
    if quorum as usize > members.len() {
        return Err("EtD panel quorum_required cannot exceed the configured member count".into());
    }

    let mut ids = BTreeSet::new();
    let mut by_id = BTreeMap::new();
    let mut for_votes = 0u64;
    let mut against_votes = 0u64;
    let mut abstentions = 0u64;
    let mut recusals = 0u64;
    let mut absences = 0u64;

    for member in members {
        let member_id = required_text(member, "member_id", "EtD panel member")?;
        let role = required_text(member, "role", member_id)?;
        if !ids.insert(member_id.to_string()) {
            return Err(format!("duplicate EtD panel member_id {member_id}"));
        }
        let attendance = required_text(member, "attendance", member_id)?;
        let conflict = required_text(member, "conflict_status", member_id)?;
        let management = required_text(member, "conflict_management", member_id)?;
        let details = member.get("conflict_details").and_then(Value::as_str).unwrap_or("").trim();
        let vote = required_text(member, "vote", member_id)?;

        match conflict {
            "NONE_DECLARED" => {
                if management != "NOT_REQUIRED" || !details.is_empty() || vote == "RECUSED" {
                    return Err(format!("panel member {member_id} has recusal/conflict-management data without a declared conflict"));
                }
            }
            "DECLARED" => {
                if details.is_empty() {
                    return Err(format!("panel member {member_id} declared a conflict but supplied no conflict_details"));
                }
                if !["DISCLOSED_AND_MANAGED", "RECUSED_FROM_VOTE", "RECUSED_FROM_DELIBERATION"].contains(&management) {
                    return Err(format!("panel member {member_id} has invalid conflict_management"));
                }
                if attendance == "PRESENT" && management.starts_with("RECUSED") && vote != "RECUSED" {
                    return Err(format!("present panel member {member_id} must have vote=RECUSED under {management}"));
                }
                if vote == "RECUSED" && !management.starts_with("RECUSED") {
                    return Err(format!("panel member {member_id} cannot vote RECUSED under conflict_management={management}"));
                }
            }
            other => return Err(format!("panel member {member_id} has unsupported conflict_status {other}")),
        }

        match attendance {
            "PRESENT" => {
                if vote == "ABSENT" {
                    return Err(format!("present panel member {member_id} cannot have vote=ABSENT"));
                }
            }
            "ABSENT" => {
                if vote != "ABSENT" {
                    return Err(format!("absent panel member {member_id} must have vote=ABSENT"));
                }
                absences += 1;
            }
            other => return Err(format!("panel member {member_id} has unsupported attendance {other}")),
        }

        match vote {
            "FOR_INTERVENTION" => for_votes += 1,
            "AGAINST_INTERVENTION" => against_votes += 1,
            "ABSTAIN" => abstentions += 1,
            "RECUSED" => recusals += 1,
            "ABSENT" => {}
            other => return Err(format!("panel member {member_id} has unsupported vote {other}")),
        }
        by_id.insert(member_id.to_string(), json!({
            "member_id": member_id,
            "role": role,
            "attendance": attendance,
            "conflict_status": conflict,
            "conflict_details": if details.is_empty() { Value::Null } else { json!(details) },
            "conflict_management": management,
            "vote": vote
        }));
    }

    if !by_id.contains_key(chair_id) {
        return Err(format!("EtD chair_member_id {chair_id} is not a configured panel member"));
    }
    let chair = by_id.get(chair_id).expect("validated chair");
    if chair["attendance"] != "PRESENT" || chair["vote"] == "RECUSED" {
        return Err("EtD panel chair must be present and not recused".into());
    }

    let participating_votes = for_votes + against_votes + abstentions;
    let directional_votes = for_votes + against_votes;
    let (for_meets_threshold, against_meets_threshold) = match approval_threshold {
        "UNANIMOUS" => (
            for_votes > 0 && for_votes == directional_votes,
            against_votes > 0 && against_votes == directional_votes
        ),
        "SIMPLE_MAJORITY" => (for_votes * 2 > directional_votes, against_votes * 2 > directional_votes),
        "TWO_THIRDS" => (for_votes * 3 >= directional_votes * 2, against_votes * 3 >= directional_votes * 2),
        "THREE_QUARTERS" => (for_votes * 4 >= directional_votes * 3, against_votes * 4 >= directional_votes * 3),
        _ => unreachable!("approval_threshold was validated"),
    };
    let computed_direction = if participating_votes < quorum || directional_votes == 0 {
        "NO_RECOMMENDATION"
    } else {
        match method {
            "CONSENSUS" if for_meets_threshold && against_votes == 0 && abstentions == 0 => "FOR_INTERVENTION",
            "CONSENSUS" if against_meets_threshold && for_votes == 0 && abstentions == 0 => "AGAINST_INTERVENTION",
            "VOTE" if for_meets_threshold => "FOR_INTERVENTION",
            "VOTE" if against_meets_threshold => "AGAINST_INTERVENTION",
            _ => "NO_RECOMMENDATION",
        }
    };

    let direction = required_text(recommendation, "direction", "EtD recommendation")?;
    if direction != computed_direction {
        return Err(format!(
            "recorded recommendation direction {direction} conflicts with panel tally/quorum result {computed_direction}"
        ));
    }
    let strength = required_text(recommendation, "strength", "EtD recommendation")?;
    if direction == "NO_RECOMMENDATION" {
        if strength != "NOT_APPLICABLE" {
            return Err("NO_RECOMMENDATION requires strength=NOT_APPLICABLE".into());
        }
    } else if !["STRONG", "CONDITIONAL"].contains(&strength) {
        return Err("a FOR/AGAINST intervention recommendation requires strength=STRONG or CONDITIONAL".into());
    }

    let dissenting_views = panel.get("dissenting_views").and_then(Value::as_array)
        .ok_or_else(|| "EtD panel requires dissenting_views array (which may be empty)".to_string())?;
    let mut dissent_ids = BTreeSet::new();
    let mut validated_dissent = Vec::with_capacity(dissenting_views.len());
    for dissent in dissenting_views {
        let member_id = required_text(dissent, "member_id", "EtD dissenting view")?;
        if !ids.contains(member_id) || !dissent_ids.insert(member_id.to_string()) {
            return Err(format!("EtD dissenting view references an unknown or duplicate member_id {member_id}"));
        }
        let member_vote = by_id[member_id]["vote"].as_str().unwrap_or("");
        match direction {
            "FOR_INTERVENTION" if member_vote != "AGAINST_INTERVENTION" => {
                return Err(format!("dissenting view from {member_id} does not represent a vote against the recorded FOR recommendation"));
            }
            "AGAINST_INTERVENTION" if member_vote != "FOR_INTERVENTION" => {
                return Err(format!("dissenting view from {member_id} does not represent a vote against the recorded AGAINST recommendation"));
            }
            "NO_RECOMMENDATION" if !["FOR_INTERVENTION", "AGAINST_INTERVENTION"].contains(&member_vote) => {
                return Err(format!("dissenting view from {member_id} must represent a directional vote"));
            }
            _ => {}
        }
        let summary = required_text(dissent, "summary", member_id)?;
        let rationale = required_text(dissent, "rationale", member_id)?;
        validated_dissent.push(json!({
            "member_id": member_id,
            "summary": summary,
            "rationale": rationale
        }));
    }

    let required_dissenters = match direction {
        "FOR_INTERVENTION" => members.iter()
            .filter(|member| member["vote"] == "AGAINST_INTERVENTION")
            .filter_map(|member| member["member_id"].as_str())
            .collect::<BTreeSet<_>>(),
        "AGAINST_INTERVENTION" => members.iter()
            .filter(|member| member["vote"] == "FOR_INTERVENTION")
            .filter_map(|member| member["member_id"].as_str())
            .collect::<BTreeSet<_>>(),
        "NO_RECOMMENDATION" if for_votes > 0 && against_votes > 0 => members.iter()
            .filter(|member| ["FOR_INTERVENTION", "AGAINST_INTERVENTION"].contains(&member["vote"].as_str().unwrap_or("")))
            .filter_map(|member| member["member_id"].as_str())
            .collect::<BTreeSet<_>>(),
        _ => BTreeSet::new(),
    };
    if let Some(missing) = required_dissenters.iter().find(|member_id| !dissent_ids.contains(**member_id)) {
        return Err(format!("EtD panel must record a dissenting view for every opposing panel member; missing {missing}"));
    }
    if direction == "NO_RECOMMENDATION" && required_dissenters.is_empty() && !dissent_ids.is_empty() {
        return Err("EtD panel must not label a directional vote as dissent when no opposing direction exists".into());
    }

    Ok(json!({
        "chair_member_id": chair_id,
        "decision_method": method,
        "approval_threshold": approval_threshold,
        "approval_threshold_declared_on": threshold_declared_on,
        "quorum_required": quorum,
        "panel_member_count": members.len(),
        "vote_counts": {
            "for_intervention": for_votes,
            "against_intervention": against_votes,
            "abstentions": abstentions,
            "recusals": recusals,
            "absences": absences,
            "participating_votes_for_quorum": participating_votes
        },
        "quorum_status": if participating_votes >= quorum { "QUORUM_MET" } else { "QUORUM_NOT_MET" },
        "decision_status": match computed_direction {
            "NO_RECOMMENDATION" if participating_votes < quorum => "NO_QUORUM_NO_RECOMMENDATION",
            "NO_RECOMMENDATION" if method == "VOTE" => "PREDEFINED_APPROVAL_THRESHOLD_NOT_MET",
            "NO_RECOMMENDATION" => "NO_CONSENSUS_NO_RECOMMENDATION",
            _ if for_votes > 0 && against_votes > 0 => "APPROVAL_THRESHOLD_MET_WITH_RECORDED_DISSENT",
            _ => "APPROVAL_THRESHOLD_MET_WITHOUT_OPPOSING_VOTES"
        },
        "recommendation": {
            "direction": direction,
            "strength": strength,
            "statement": required_text(recommendation, "statement", "EtD recommendation")?,
            "population": required_text(recommendation, "population", "EtD recommendation")?,
            "intervention": required_text(recommendation, "intervention", "EtD recommendation")?,
            "comparator": required_text(recommendation, "comparator", "EtD recommendation")?,
            "setting": required_text(recommendation, "setting", "EtD recommendation")?,
            "rationale": required_text(recommendation, "rationale", "EtD recommendation")?,
            "recorded_on": required_text(recommendation, "recorded_on", "EtD recommendation")?,
            "origin": "HUMAN_PANEL_ENTERED"
        },
        "panel_members": members.iter().map(|member| {
            let member_id = member["member_id"].as_str().unwrap_or("");
            by_id.get(member_id).cloned().unwrap_or(Value::Null)
        }).collect::<Vec<_>>(),
        "dissenting_views": validated_dissent,
        "panel_identity_status": "NOT_AUTHENTICATED_BY_MIZAN"
    }))
}

/// Validate an Evidence-to-Decision record against an independently validated MIZAN clinical workspace.
/// This command records and checks human panel decisions; it never infers a clinical recommendation.
pub fn validate_clinical_etd_json(
    decision_raw: &str,
    workspace_raw: &str,
    registry_raw: &str,
    verified_reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let decision: Value = serde_json::from_str(decision_raw)
        .map_err(|error| format!("invalid clinical EtD decision JSON: {error}"))?;
    if decision.get("schema_version").and_then(Value::as_u64) != Some(1)
        || decision.get("registry_id").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(format!("unsupported clinical EtD decision identity or schema; expected {SCHEMA}"));
    }

    let decision_id = required_text(&decision, "decision_id", "clinical EtD")?;
    let workspace_id = required_text(&decision, "workspace_id", decision_id)?;
    let disease_id = required_text(&decision, "disease_id", decision_id)?;
    let target_id = required_text(&decision, "target_id", decision_id)?;
    let perspective = required_text(&decision, "perspective", decision_id)?;
    if !["PATIENT", "CLINICAL", "HEALTH_SYSTEM", "PUBLIC_HEALTH", "POLICY", "SOCIETAL"].contains(&perspective) {
        return Err(format!("unsupported EtD perspective {perspective}"));
    }
    let setting = required_text(&decision, "setting", decision_id)?;
    let intervention = required_text(&decision, "intervention", decision_id)?;

    let workspace_input: Value = serde_json::from_str(workspace_raw)
        .map_err(|error| format!("invalid clinical research workspace JSON: {error}"))?;
    let supplied_workspace_id = required_text(&workspace_input, "workspace_id", "clinical research workspace")?;
    if supplied_workspace_id != workspace_id {
        return Err(format!("EtD workspace_id {workspace_id} does not match supplied workspace {supplied_workspace_id}"));
    }
    let assessment = workspace_input.get("assessment")
        .ok_or_else(|| "EtD workspace must contain a GRADE assessment".to_string())?;
    for (field, expected) in [
        ("disease_id", disease_id),
        ("target_id", target_id),
    ] {
        if assessment.get(field).and_then(Value::as_str) != Some(expected) {
            return Err(format!("EtD {field} does not match the bound GRADE workspace"));
        }
    }
    for field in ["population", "comparator", "outcome", "timepoint_or_analysis"] {
        let supplied = required_text(&decision, field, decision_id)?;
        let workspace_value = required_text(assessment, field, "GRADE workspace assessment")?;
        if supplied != workspace_value {
            return Err(format!("EtD {field} does not match the bound GRADE workspace assessment"));
        }
    }
    let outcome_id = required_text(&decision, "outcome_id", decision_id)?;
    if assessment.get("outcome_id").and_then(Value::as_str) != Some(outcome_id) {
        return Err("EtD outcome_id does not match the bound GRADE workspace assessment".into());
    }
    let outcome_importance = required_text(&decision, "outcome_importance", decision_id)?;
    if !["CRITICAL", "IMPORTANT", "NOT_IMPORTANT"].contains(&outcome_importance) {
        return Err(format!("unsupported outcome_importance {outcome_importance}"));
    }

    let workspace_report = crate::clinical_research_workspace::build_clinical_research_workspace_json(
        workspace_raw, registry_raw, verified_reports_raw, allow_synthetic
    )?;
    if workspace_report.get("report_status").and_then(Value::as_str)
        != Some("CLINICAL_RESEARCH_WORKSPACE_VALIDATED_WITH_SYNTHESIS") {
        return Err("EtD requires a successful validated clinical research workspace".into());
    }

    let assessment_raw = serde_json::to_string(assessment)
        .map_err(|error| format!("cannot serialize GRADE workspace assessment: {error}"))?;
    let grade_derivation = crate::clinical_grade::derive_grade_certainty_json(
        &assessment_raw, registry_raw, verified_reports_raw, allow_synthetic
    )?;
    let derived_certainty = required_text(&grade_derivation, "derived_certainty", "GRADE certainty derivation")?;
    let confirmation = decision.get("certainty_confirmation")
        .ok_or_else(|| "EtD requires certainty_confirmation by a human review group".to_string())?;
    let declared_derived = required_text(confirmation, "derived_certainty", "certainty_confirmation")?;
    if declared_derived != derived_certainty {
        return Err(format!("EtD declared derived_certainty {declared_derived} differs from the recomputed GRADE value {derived_certainty}"));
    }
    let confirmed_certainty = required_text(confirmation, "confirmed_certainty", "certainty_confirmation")?;
    if !["HIGH", "MODERATE", "LOW", "VERY_LOW"].contains(&confirmed_certainty) {
        return Err(format!("unsupported human-confirmed GRADE certainty {confirmed_certainty}"));
    }
    let legacy_reviewer_certainty = assessment.get("final_certainty").and_then(Value::as_str)
        .map(str::trim).filter(|value| !value.is_empty()).unwrap_or("NOT_PROVIDED");
    let legacy_certainty_matches_confirmation = if legacy_reviewer_certainty == "NOT_PROVIDED" {
        Value::Null
    } else {
        json!(legacy_reviewer_certainty == confirmed_certainty)
    };
    let confirmation_reviewer = required_text(confirmation, "reviewer_id", "certainty_confirmation")?;
    let confirmation_date = required_text(confirmation, "reviewed_on", "certainty_confirmation")?;
    if !valid_date(confirmation_date) {
        return Err("certainty_confirmation.reviewed_on must be a valid YYYY-MM-DD calendar date".into());
    }
    let confirmation_rationale = required_text(confirmation, "rationale", "certainty_confirmation")?;
    let override_rationale = confirmation.get("override_rationale").and_then(Value::as_str).unwrap_or("").trim();
    let override_items = confirmation.get("override_evidence_items").and_then(Value::as_array)
        .ok_or_else(|| "certainty_confirmation requires override_evidence_items array".to_string())?;
    let certainty_overridden = confirmed_certainty != derived_certainty;
    if certainty_overridden && (override_rationale.is_empty() || override_items.is_empty()) {
        return Err("a human certainty override requires override_rationale and bound override_evidence_items".into());
    }
    if certainty_overridden {
        for (index, evidence) in override_items.iter().enumerate() {
            required_text(evidence, "source_id", &format!("certainty override evidence item {index}"))?;
            let ids = evidence.get("evidence_excerpt_ids").and_then(Value::as_array)
                .filter(|rows| !rows.is_empty())
                .ok_or_else(|| format!("certainty override evidence item {index} requires evidence_excerpt_ids"))?;
            if ids.iter().any(|id| id.as_str().map(str::trim).filter(|text| !text.is_empty()).is_none()) {
                return Err(format!("certainty override evidence item {index} contains an invalid excerpt ID"));
            }
        }
    }
    if !certainty_overridden && (!override_rationale.is_empty() || !override_items.is_empty()) {
        return Err("override rationale/evidence must be empty when human-confirmed certainty matches the derived value".into());
    }

    let criteria_rows = decision.get("criteria").and_then(Value::as_array)
        .ok_or_else(|| "EtD requires criteria array".to_string())?;
    if criteria_rows.len() != CRITERIA.len() {
        return Err(format!("EtD requires exactly {} mandatory criteria", CRITERIA.len()));
    }
    let mut criterion_map = BTreeMap::new();
    let mut supported_count = 0usize;
    let mut supported_effect_count = 0usize;
    for (name, _) in CRITERIA {
        let row = criteria_rows.iter()
            .find(|row| row["criterion"].as_str() == Some(name))
            .ok_or_else(|| format!("EtD is missing mandatory criterion {name}"))?;
        let validated = validate_criterion(row, name)?;
        if *name == "CERTAINTY_OF_EFFECTS"
            && validated["judgement"].as_str() != Some(confirmed_certainty) {
            return Err(format!(
                "EtD CERTAINTY_OF_EFFECTS judgement {} must match human-confirmed GRADE certainty {confirmed_certainty}",
                validated["judgement"].as_str().unwrap_or("UNSPECIFIED")
            ));
        }
        if validated["verified_excerpt_support_claimed"] == true {
            supported_count += 1;
            if ["DESIRABLE_EFFECTS", "UNDESIRABLE_EFFECTS"].contains(name) {
                supported_effect_count += 1;
            }
        }
        criterion_map.insert(name.to_string(), validated);
    }
    if criterion_map.len() != CRITERIA.len() {
        return Err("EtD criteria contain duplicate or missing criterion identifiers".into());
    }
    let recommendation = decision.get("recommendation")
        .ok_or_else(|| "EtD requires an explicit human-panel recommendation record".to_string())?;
    for (field, expected) in [
        ("population", required_text(&decision, "population", decision_id)?),
        ("intervention", intervention),
        ("comparator", required_text(&decision, "comparator", decision_id)?),
        ("setting", setting),
    ] {
        if required_text(recommendation, field, "EtD recommendation")? != expected {
            return Err(format!("EtD recommendation.{field} does not match the decision question"));
        }
    }
    let panel = decision.get("panel")
        .ok_or_else(|| "EtD requires panel membership, votes, and conflict-of-interest records".to_string())?;
    let panel_report = validate_panel(panel, recommendation)?;
    let panel_members_by_id = panel_report["panel_members"].as_array()
        .ok_or_else(|| "validated EtD panel is missing panel_members".to_string())?
        .iter()
        .filter_map(|member| member["member_id"].as_str().map(|id| (id.to_string(), member)))
        .collect::<BTreeMap<_, _>>();
    for (criterion, validated) in &criterion_map {
        let assessors = validated["assessed_by_member_ids"].as_array()
            .ok_or_else(|| format!("EtD criterion {criterion} is missing assessor attribution"))?;
        for assessor in assessors {
            let assessor_id = assessor.as_str().unwrap_or("");
            let member = panel_members_by_id.get(assessor_id)
                .ok_or_else(|| format!("EtD criterion {criterion} assessor {assessor_id} is not a configured panel member"))?;
            if member["attendance"] != "PRESENT" {
                return Err(format!("EtD criterion {criterion} assessor {assessor_id} was not present for panel deliberation"));
            }
            if member["conflict_management"] == "RECUSED_FROM_DELIBERATION" {
                return Err(format!("EtD criterion {criterion} assessor {assessor_id} was recused from deliberation"));
            }
        }
    }
    let confirmer_is_present_panel_member = panel_report["panel_members"].as_array()
        .is_some_and(|members| members.iter().any(|member| {
            member["member_id"].as_str() == Some(confirmation_reviewer)
                && member["attendance"].as_str() == Some("PRESENT")
                && member["vote"].as_str() != Some("RECUSED")
        }));
    if !confirmer_is_present_panel_member {
        return Err(format!("certainty reviewer {confirmation_reviewer} must be a present, non-recused EtD panel member"));
    }
    let direction = required_text(recommendation, "direction", "EtD recommendation")?;
    if direction != "NO_RECOMMENDATION" && supported_effect_count == 0 {
        return Err("a FOR/AGAINST recommendation requires verified excerpt support for desirable or undesirable effects".into());
    }
    let recommendation_date = required_text(recommendation, "recorded_on", "EtD recommendation")?;
    if !valid_date(recommendation_date) {
        return Err("EtD recommendation.recorded_on must be a valid YYYY-MM-DD calendar date".into());
    }
    let threshold_date = required_text(panel, "approval_threshold_declared_on", "EtD panel")?;
    if threshold_date > confirmation_date {
        return Err("EtD approval threshold must be declared no later than the GRADE certainty confirmation date".into());
    }
    if confirmation_date > recommendation_date {
        return Err("EtD GRADE certainty confirmation must be dated no later than the recommendation date".into());
    }

    let filtered_reports = filter_reports_to_decision_sources(
        &decision, assessment, verified_reports_raw
    )?;
    let evidence_binding = crate::clinical_evidence_binding::resolve_verified_source_excerpt_ids_json(
        decision_raw, &filtered_reports, allow_synthetic
    )?;
    let reference_resolved = evidence_binding.get("source_excerpt_ids_resolved_against_verified_text")
        .and_then(Value::as_bool).unwrap_or(false);
    if supported_count > 0 && !reference_resolved {
        return Err("EtD claims verified evidence but no excerpt references were resolved".into());
    }

    let question_summary = format!(
        "For {}, should {} rather than {} be used in {}?",
        required_text(assessment, "population", "GRADE workspace assessment")?,
        intervention,
        required_text(assessment, "comparator", "GRADE workspace assessment")?,
        setting
    );
    let recommendation_summary = if direction == "NO_RECOMMENDATION" {
        format!("The human panel recorded no recommendation for outcome {}. Panel rationale: {}",
            outcome_id,
            required_text(recommendation, "rationale", "EtD recommendation")?
        )
    } else {
        format!(
            "The human panel recorded a {} recommendation: {}",
            required_text(recommendation, "strength", "EtD recommendation")?.to_ascii_lowercase(),
            required_text(recommendation, "statement", "EtD recommendation")?
        )
    };

    Ok(json!({
        "schema_version": 1,
        "schema": SCHEMA,
        "decision_id": decision_id,
        "workspace_id": workspace_id,
        "assessment_id": grade_derivation["assessment_id"],
        "disease_id": disease_id,
        "target_id": target_id,
        "outcome_id": outcome_id,
        "outcome_importance": outcome_importance,
        "question": {
            "population": assessment["population"],
            "intervention": intervention,
            "comparator": assessment["comparator"],
            "outcome": assessment["outcome"],
            "timepoint_or_analysis": assessment["timepoint_or_analysis"],
            "setting": setting,
            "perspective": perspective
        },
        "researcher_question_summary": question_summary,
        "grade_certainty": {
            "starting_certainty": grade_derivation["starting_certainty"],
            "derived_certainty": derived_certainty,
            "human_confirmed_certainty": confirmed_certainty,
            "legacy_reviewer_final_certainty": legacy_reviewer_certainty,
            "legacy_reviewer_final_certainty_matches_human_confirmation": legacy_certainty_matches_confirmation,
            "legacy_reviewer_final_certainty_used_in_derivation": false,
            "human_certainty_override": certainty_overridden,
            "confirmation": {
                "reviewer_id": confirmation_reviewer,
                "reviewer_identity_status": "NOT_AUTHENTICATED_BY_MIZAN",
                "reviewed_on": confirmation_date,
                "rationale": confirmation_rationale,
                "override_rationale": if override_rationale.is_empty() { Value::Null } else { json!(override_rationale) },
                "override_evidence_items": override_items
            },
            "derivation_policy": grade_derivation["derivation_policy"],
            "human_confirmation_required": false,
            "provenance": "GRADE_DERIVED_PROVISIONAL_THEN_HUMAN_CONFIRMED"
        },
        "criteria": CRITERIA.iter().map(|(name, _)| criterion_map.get(*name).cloned().unwrap()).collect::<Vec<_>>(),
        "criteria_with_verified_excerpt_support": supported_count,
        "evidence_binding": evidence_binding,
        "panel": panel_report,
        "researcher_recommendation_summary": recommendation_summary,
        "recommendation_origin": "HUMAN_PANEL_ENTERED",
        "recommendation_automatically_inferred_by_mizan": false,
        "clinical_recommendation_generated_by_mizan": false,
        "treatment_or_experiment_execution_authorized": false,
        "panel_identity_status": "NOT_AUTHENTICATED_BY_MIZAN",
        "execution_boundary": "EVIDENCE_TO_DECISION_RESEARCH_ANALYSIS_ONLY_NO_CLINICAL_ADOPTION_OR_PATIENT_ACTION",
        "source_authentication_status": workspace_report["provenance_boundary"]["source_report_authentication"],
        "extraction_fidelity_status": workspace_report["provenance_boundary"]["extraction_fidelity"],
        "report_status": "ETD_HUMAN_PANEL_DECISION_VALIDATED_PENDING_EXTERNAL_ADOPTION",
        "interpretation_limits": [
            "The panel entered the recommendation; MIZAN validates completeness, evidence links, date fields, conflict disclosures, quorum, and vote consistency only.",
            "GRADE certainty is recomputed provisionally from the bound outcome profile and then explicitly confirmed or overridden by a named human reviewer; reviewer identity is not authenticated.",
            "EtD criterion judgements remain human-entered. MIZAN does not infer benefit-harm balance, values, costs, equity, acceptability, feasibility, or recommendation strength.",
            "This v1 binds EtD evidence references to the supplied primary-clinical-study packet format and evaluates one outcome per workspace.",
            "Source packet verification does not independently authenticate the publisher or prove extraction fidelity; human source review remains required.",
            "No treatment, guideline adoption, laboratory work, animal study, or human experiment is executed or authorized."
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn registry() -> String {
        include_str!("../corpus/disease_research_targets.json").to_string()
    }

    fn workspace() -> Value {
        let assessment: Value = serde_json::from_str(
            include_str!("../tests/fixtures/grade-certainty-synthetic-assessment.json")
        ).unwrap();
        json!({
            "schema_version": 1,
            "workspace_id": "workspace-etd-synthetic",
            "assessment": assessment,
            "meta_analysis": {
                "effect_measure": "HAZARD_RATIO",
                "studies": [{
                    "study_id": "POLO-phase-III",
                    "result_id": "POLO-DCO1-PFS-BICR",
                    "source_id": "med-pancreas-polo-primary",
                    "effect_estimate": 0.53,
                    "standard_error": 0.216,
                    "sample_size": 154
                }]
            },
            "translation_plan": {
                "target_id": "pdac-brca1-brca2-palb2",
                "stage_records": []
            }
        })
    }

    fn verified_reports() -> String {
        json!([{
            "report_status": "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_NOT_A_CLINICAL_DECISION",
            "packet_id": "synthetic-polo-packet",
            "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
            "target_id": "pdac-brca1-brca2-palb2",
            "source_reference": {
                "source_id": "med-pancreas-polo-primary",
                "source_type": "PRIMARY_CLINICAL_STUDY"
            },
            "source_identity_status": "REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
            "source_authentication_status": "NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "extraction_fidelity_status": "NOT_INDEPENDENTLY_VERIFIED",
            "source_location_status": "USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION",
            "source_artifact_sha256": "a".repeat(64),
            "extracted_text_sha256": "b".repeat(64),
            "packet_json_sha256": "c".repeat(64),
            "artifact_format": "SYNTHETIC_FIXTURE",
            "extraction_method": "SYNTHETIC_FIXTURE",
            "rights_basis": "SYNTHETIC_TEST_FIXTURE",
            "fixture_marker": "SYNTHETIC_ETD_TEST_ONLY",
            "verified_excerpts": [{
                "excerpt_id": "synthetic-excerpt-001",
                "exact_text_sha256": "d".repeat(64),
                "exact_occurrences": 1,
                "match_status": "EXACT_TEXT_MATCHED_ONCE",
                "byte_start": 10,
                "byte_end_exclusive": 40
            }]
        }]).to_string()
    }

    fn decision() -> Value {
        let criteria = CRITERIA.iter().map(|(name, _)| {
            let judgement = match *name {
                "PROBLEM_PRIORITY" => "YES",
                "DESIRABLE_EFFECTS" => "MODERATE",
                "CERTAINTY_OF_EFFECTS" => "HIGH",
                "UNDESIRABLE_EFFECTS" => "SMALL",
                "VALUES" => "LITTLE_VARIABILITY",
                "BALANCE_OF_EFFECTS" => "PROBABLY_FAVORS_INTERVENTION",
                "COST_EFFECTIVENESS" => "UNCERTAIN",
                "RESOURCES" => "MODERATE_INCREASE",
                "CERTAINTY_OF_RESOURCE_USE" => "LOW",
                "EQUITY" => "PROBABLY_IMPROVE",
                "ACCEPTABILITY" => "PROBABLY_ACCEPTABLE",
                "FEASIBILITY" => "PROBABLY_FEASIBLE",
                _ => unreachable!()
            };
            json!({
                "criterion": name,
                "judgement": judgement,
                "evidence_basis": if *name == "CERTAINTY_OF_EFFECTS" {
                    "GRADE_OUTCOME_PROFILE"
                } else if *name == "COST_EFFECTIVENESS" {
                    "NO_DIRECT_EVIDENCE"
                } else if *name == "CERTAINTY_OF_RESOURCE_USE" {
                    "EXPERT_PANEL_JUDGEMENT_ONLY"
                } else {
                    "SUPPORTED_BY_VERIFIED_EXCERPTS"
                },
                "rationale": format!("Synthetic reviewer rationale for {name}."),
                "assessed_by_member_ids": ["clinician-1", "patient-1", "economist-1"],
                "evidence_items": if ["CERTAINTY_OF_EFFECTS", "COST_EFFECTIVENESS", "CERTAINTY_OF_RESOURCE_USE"].contains(name) {
                    vec![]
                } else {
                    vec![json!({
                        "source_id": "med-pancreas-polo-primary",
                        "evidence_excerpt_ids": ["synthetic-excerpt-001"]
                    })]
                }
            })
        }).collect::<Vec<_>>();
        json!({
            "schema_version": 1,
            "registry_id": SCHEMA,
            "decision_id": "etd-polo-pfs-synthetic",
            "workspace_id": "workspace-etd-synthetic",
            "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
            "target_id": "pdac-brca1-brca2-palb2",
            "perspective": "CLINICAL",
            "setting": "Synthetic specialist oncology service",
            "population": "Adults with metastatic pancreatic adenocarcinoma and germline BRCA1/2 mutation who had not progressed during first-line platinum-based chemotherapy",
            "intervention": "Synthetic intervention under review",
            "comparator": "Placebo plus maintenance standard care",
            "outcome_id": "progression-free-survival",
            "outcome": "Progression-free survival assessed by blinded independent central review",
            "timepoint_or_analysis": "POLO primary PFS analysis; data cut-off 2019-01-15",
            "outcome_importance": "CRITICAL",
            "certainty_confirmation": {
                "derived_certainty": "HIGH",
                "confirmed_certainty": "HIGH",
                "reviewer_id": "clinician-1",
                "reviewed_on": "2026-12-15",
                "rationale": "Synthetic test confirms the provisional certainty output.",
                "override_evidence_items": []
            },
            "criteria": criteria,
            "panel": {
                "chair_member_id": "clinician-1",
                "decision_method": "VOTE",
                "approval_threshold": "SIMPLE_MAJORITY",
                "approval_threshold_declared_on": "2026-12-14",
                "quorum_required": 2,
                "members": [
                    {
                        "member_id": "clinician-1",
                        "role": "CLINICIAN",
                        "attendance": "PRESENT",
                        "conflict_status": "NONE_DECLARED",
                        "conflict_details": "",
                        "conflict_management": "NOT_REQUIRED",
                        "vote": "FOR_INTERVENTION"
                    },
                    {
                        "member_id": "patient-1",
                        "role": "PATIENT_REPRESENTATIVE",
                        "attendance": "PRESENT",
                        "conflict_status": "NONE_DECLARED",
                        "conflict_details": "",
                        "conflict_management": "NOT_REQUIRED",
                        "vote": "FOR_INTERVENTION"
                    },
                    {
                        "member_id": "economist-1",
                        "role": "HEALTH_ECONOMIST",
                        "attendance": "PRESENT",
                        "conflict_status": "DECLARED",
                        "conflict_details": "Synthetic declared interest for conflict management test.",
                        "conflict_management": "DISCLOSED_AND_MANAGED",
                        "vote": "AGAINST_INTERVENTION"
                    }
                ],
                "dissenting_views": [{
                    "member_id": "economist-1",
                    "summary": "Synthetic dissent on resource opportunity cost.",
                    "rationale": "Synthetic test rationale for recording dissent."
                }]
            },
            "recommendation": {
                "direction": "FOR_INTERVENTION",
                "strength": "CONDITIONAL",
                "statement": "Synthetic human-panel recommendation statement.",
                "population": "Adults with metastatic pancreatic adenocarcinoma and germline BRCA1/2 mutation who had not progressed during first-line platinum-based chemotherapy",
                "intervention": "Synthetic intervention under review",
                "comparator": "Placebo plus maintenance standard care",
                "setting": "Synthetic specialist oncology service",
                "rationale": "Synthetic test only; this is not a clinical recommendation.",
                "recorded_on": "2026-12-15"
            },
            "fixture_marker": "SYNTHETIC_CI_FIXTURE_NOT_CLINICAL_ASSESSMENT"
        })
    }

    fn validate(value: &Value, workspace_value: &Value, allow_synthetic: bool) -> Result<Value, String> {
        validate_clinical_etd_json(
            &value.to_string(),
            &workspace_value.to_string(),
            &registry(),
            &verified_reports(),
            allow_synthetic,
        )
    }

    #[test]
    fn validates_evidence_to_decision_with_human_recorded_panel_recommendation() {
        let report = validate(&decision(), &workspace(), true).unwrap();
        assert_eq!(report["report_status"], "ETD_HUMAN_PANEL_DECISION_VALIDATED_PENDING_EXTERNAL_ADOPTION");
        assert_eq!(report["grade_certainty"]["derived_certainty"], "HIGH");
        assert_eq!(report["grade_certainty"]["human_confirmed_certainty"], "HIGH");
        assert_eq!(report["grade_certainty"]["legacy_reviewer_final_certainty"], "VERY_LOW");
        assert_eq!(report["grade_certainty"]["legacy_reviewer_final_certainty_matches_human_confirmation"], false);
        assert_eq!(report["grade_certainty"]["legacy_reviewer_final_certainty_used_in_derivation"], false);
        assert_eq!(report["panel"]["vote_counts"]["for_intervention"], 2);
        assert_eq!(report["panel"]["vote_counts"]["against_intervention"], 1);
        assert_eq!(report["panel"]["quorum_status"], "QUORUM_MET");
        assert_eq!(report["panel"]["decision_status"], "APPROVAL_THRESHOLD_MET_WITH_RECORDED_DISSENT");
        assert_eq!(report["recommendation_automatically_inferred_by_mizan"], false);
        assert_eq!(report["clinical_recommendation_generated_by_mizan"], false);
        assert_eq!(report["treatment_or_experiment_execution_authorized"], false);
        assert_eq!(report["evidence_binding"]["source_excerpt_ids_resolved_against_verified_text"], true);
    }

    #[test]
    fn rejects_workspace_and_outcome_cross_binding_mismatches() {
        let mut input = decision();
        input["workspace_id"] = json!("different-workspace");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("does not match supplied workspace"));

        let mut input = decision();
        input["outcome_id"] = json!("overall-survival");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("does not match the bound GRADE workspace assessment"));
    }

    #[test]
    fn rejects_missing_criteria_and_unbound_evidence() {
        let mut input = decision();
        input["criteria"].as_array_mut().unwrap().pop();
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("exactly 12 mandatory criteria"));

        let mut input = decision();
        input["criteria"][0]["evidence_items"][0]["evidence_excerpt_ids"] = json!(["not-verified"]);
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("not verified"));
    }

    #[test]
    fn requires_explicit_basis_when_criterion_has_no_direct_evidence() {
        let mut input = decision();
        input["criteria"][9]["evidence_basis"] = json!("NO_DIRECT_EVIDENCE");
        input["criteria"][9]["evidence_items"] = json!([]);
        input["criteria"][9]["rationale"] = json!("No direct equity data were available in this synthetic evidence set.");
        let report = validate(&input, &workspace(), true).unwrap();
        assert_eq!(report["criteria_with_verified_excerpt_support"], 8);

        input["criteria"][9]["evidence_basis"] = json!("SUPPORTED_BY_VERIFIED_EXCERPTS");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("claims verified evidence but has no evidence_items"));
    }

    #[test]
    fn requires_certainty_of_effects_criterion_to_match_human_confirmed_grade_value() {
        let mut input = decision();
        let row = input["criteria"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["criterion"] == "CERTAINTY_OF_EFFECTS").unwrap();
        row["judgement"] = json!("MODERATE");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must match human-confirmed GRADE certainty HIGH"));

        let mut input = decision();
        let row = input["criteria"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["criterion"] == "CERTAINTY_OF_EFFECTS").unwrap();
        row["evidence_basis"] = json!("SUPPORTED_BY_VERIFIED_EXCERPTS");
        row["evidence_items"] = json!([{
            "source_id": "med-pancreas-polo-primary",
            "evidence_excerpt_ids": ["synthetic-excerpt-001"]
        }]);
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("GRADE_OUTCOME_PROFILE and an empty evidence_items array"));
    }

    #[test]
    fn requires_documented_human_override_when_confirmed_certainty_differs() {
        let mut input = decision();
        input["certainty_confirmation"]["confirmed_certainty"] = json!("MODERATE");
        let certainty_row = input["criteria"].as_array_mut().unwrap().iter_mut()
            .find(|row| row["criterion"] == "CERTAINTY_OF_EFFECTS").unwrap();
        certainty_row["judgement"] = json!("MODERATE");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("requires override_rationale"));

        input["certainty_confirmation"]["override_rationale"] = json!("The panel has additional independent evidence not captured in the workspace.");
        input["certainty_confirmation"]["override_evidence_items"] = json!([{
            "source_id": "med-pancreas-polo-primary",
            "evidence_excerpt_ids": ["synthetic-excerpt-001"]
        }]);
        let report = validate(&input, &workspace(), true).unwrap();
        assert_eq!(report["grade_certainty"]["human_certainty_override"], true);
        assert_eq!(report["grade_certainty"]["human_confirmed_certainty"], "MODERATE");
    }

    #[test]
    fn rejects_recommendation_direction_that_disagrees_with_vote_or_quorum() {
        let mut input = decision();
        input["recommendation"]["direction"] = json!("AGAINST_INTERVENTION");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("conflicts with panel tally"));

        let mut input = decision();
        input["panel"]["quorum_required"] = json!(3);
        input["panel"]["members"][1]["attendance"] = json!("ABSENT");
        input["panel"]["members"][1]["vote"] = json!("ABSENT");
        input["panel"]["members"][2]["attendance"] = json!("ABSENT");
        input["panel"]["members"][2]["vote"] = json!("ABSENT");
        input["panel"]["dissenting_views"] = json!([]);
        for criterion in input["criteria"].as_array_mut().unwrap() {
            criterion["assessed_by_member_ids"] = json!(["clinician-1"]);
        }
        input["recommendation"]["direction"] = json!("NO_RECOMMENDATION");
        input["recommendation"]["strength"] = json!("NOT_APPLICABLE");
        let report = validate(&input, &workspace(), true).unwrap();
        assert_eq!(report["panel"]["quorum_status"], "QUORUM_NOT_MET");
        assert_eq!(report["panel"]["decision_status"], "NO_QUORUM_NO_RECOMMENDATION");
    }

    #[test]
    fn enforces_predeclared_supermajority_and_unanimous_consensus_thresholds() {
        let mut input = decision();
        input["panel"]["approval_threshold"] = json!("THREE_QUARTERS");
        input["recommendation"]["direction"] = json!("NO_RECOMMENDATION");
        input["recommendation"]["strength"] = json!("NOT_APPLICABLE");
        input["recommendation"]["statement"] = json!("The panel did not reach its predeclared approval threshold.");
        input["panel"]["dissenting_views"] = json!([
            {"member_id":"clinician-1","summary":"Synthetic vote in favour not meeting threshold.","rationale":"Recorded because no recommendation was adopted."},
            {"member_id":"patient-1","summary":"Synthetic vote in favour not meeting threshold.","rationale":"Recorded because no recommendation was adopted."},
            {"member_id":"economist-1","summary":"Synthetic vote against the intervention.","rationale":"Recorded because no recommendation was adopted."}
        ]);
        let report = validate(&input, &workspace(), true).unwrap();
        assert_eq!(report["panel"]["approval_threshold"], "THREE_QUARTERS");
        assert_eq!(report["panel"]["decision_status"], "PREDEFINED_APPROVAL_THRESHOLD_NOT_MET");

        let mut two_thirds = decision();
        two_thirds["panel"]["approval_threshold"] = json!("TWO_THIRDS");
        let boundary = validate(&two_thirds, &workspace(), true).unwrap();
        assert_eq!(boundary["panel"]["decision_status"], "APPROVAL_THRESHOLD_MET_WITH_RECORDED_DISSENT");
        assert_eq!(boundary["panel"]["vote_counts"]["for_intervention"], 2);
        assert_eq!(boundary["panel"]["vote_counts"]["against_intervention"], 1);

        let mut tied = decision();
        tied["panel"]["members"][1]["vote"] = json!("AGAINST_INTERVENTION");
        tied["panel"]["members"][2]["vote"] = json!("ABSTAIN");
        tied["panel"]["dissenting_views"] = json!([
            {"member_id":"clinician-1","summary":"Synthetic vote in favour in a tied ballot.","rationale":"Recorded as a directional position."},
            {"member_id":"patient-1","summary":"Synthetic vote against in a tied ballot.","rationale":"Recorded as a directional position."}
        ]);
        tied["recommendation"]["direction"] = json!("NO_RECOMMENDATION");
        tied["recommendation"]["strength"] = json!("NOT_APPLICABLE");
        tied["recommendation"]["statement"] = json!("The panel ballot was tied; no recommendation was adopted.");
        let tied_report = validate(&tied, &workspace(), true).unwrap();
        assert_eq!(tied_report["panel"]["decision_status"], "PREDEFINED_APPROVAL_THRESHOLD_NOT_MET");

        let mut consensus = decision();
        consensus["panel"]["decision_method"] = json!("CONSENSUS");
        consensus["panel"]["approval_threshold"] = json!("UNANIMOUS");
        consensus["panel"]["members"][2]["vote"] = json!("FOR_INTERVENTION");
        consensus["panel"]["dissenting_views"] = json!([]);
        let unanimous = validate(&consensus, &workspace(), true).unwrap();
        assert_eq!(unanimous["panel"]["decision_status"], "APPROVAL_THRESHOLD_MET_WITHOUT_OPPOSING_VOTES");

        consensus["panel"]["approval_threshold"] = json!("SIMPLE_MAJORITY");
        assert!(validate(&consensus, &workspace(), true).unwrap_err()
            .contains("CONSENSUS decision_method requires approval_threshold=UNANIMOUS"));
    }

    #[test]
    fn requires_threshold_and_grade_confirmation_to_precede_recommendation() {
        let mut input = decision();
        input["certainty_confirmation"]["reviewed_on"] = json!("2026-12-14");
        input["panel"]["approval_threshold_declared_on"] = json!("2026-12-15");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("approval threshold must be declared no later than the GRADE certainty confirmation date"));

        let mut input = decision();
        input["certainty_confirmation"]["reviewed_on"] = json!("2026-12-16");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("GRADE certainty confirmation must be dated no later than the recommendation date"));
    }

    #[test]
    fn requires_panel_approval_threshold_to_be_declared_by_recommendation_date() {
        let mut input = decision();
        input["panel"]["approval_threshold_declared_on"] = json!("2026-12-16");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must be declared no later than the recommendation date"));

        let mut input = decision();
        input["panel"]["approval_threshold_declared_on"] = json!("2026-02-30");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must be a valid YYYY-MM-DD calendar date"));
    }

    #[test]
    fn requires_conflict_disclosure_and_recusal_consistency() {
        let mut input = decision();
        input["panel"]["members"][2]["conflict_details"] = json!("");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("no conflict_details"));

        let mut input = decision();
        input["panel"]["members"][2]["conflict_management"] = json!("RECUSED_FROM_VOTE");
        assert!(validate(&input, &workspace(), true).unwrap_err().contains("must have vote=RECUSED"));
    }

    #[test]
    fn requires_named_panel_assessors_for_every_etd_criterion() {
        let mut input = decision();
        input["criteria"][0].as_object_mut().unwrap().remove("assessed_by_member_ids");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("requires assessed_by_member_ids array"));

        let mut input = decision();
        input["criteria"][0]["assessed_by_member_ids"] = json!(["unknown-reviewer"]);
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("is not a configured panel member"));
    }

    #[test]
    fn rejects_absent_or_recused_from_deliberation_criterion_assessors() {
        let mut absent = decision();
        absent["panel"]["members"][1]["attendance"] = json!("ABSENT");
        absent["panel"]["members"][1]["vote"] = json!("ABSENT");
        absent["panel"]["members"][2]["vote"] = json!("FOR_INTERVENTION");
        absent["panel"]["dissenting_views"] = json!([]);
        assert!(validate(&absent, &workspace(), true).unwrap_err()
            .contains("was not present for panel deliberation"));

        let mut recused = decision();
        recused["panel"]["members"][2]["conflict_management"] = json!("RECUSED_FROM_DELIBERATION");
        recused["panel"]["members"][2]["vote"] = json!("RECUSED");
        recused["panel"]["dissenting_views"] = json!([]);
        assert!(validate(&recused, &workspace(), true).unwrap_err()
            .contains("was recused from deliberation"));
    }

    #[test]
    fn rejects_etd_evidence_source_outside_the_workspace_evidence_set() {
        let mut input = decision();
        input["criteria"][0]["evidence_items"][0]["source_id"] = json!("med-pancreas-asco");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("is not part of the bound GRADE workspace evidence set"));
    }

    #[test]
    fn requires_grade_certainty_confirmer_to_be_present_and_non_recused_panel_member() {
        let mut input = decision();
        input["certainty_confirmation"]["reviewer_id"] = json!("external-reviewer");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must be a present, non-recused EtD panel member"));

        let mut input = decision();
        input["certainty_confirmation"]["reviewer_id"] = json!("economist-1");
        input["panel"]["members"][2]["conflict_management"] = json!("RECUSED_FROM_VOTE");
        input["panel"]["members"][2]["vote"] = json!("RECUSED");
        input["panel"]["members"][1]["vote"] = json!("FOR_INTERVENTION");
        input["panel"]["dissenting_views"] = json!([]);
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must be a present, non-recused EtD panel member"));
    }

    #[test]
    fn requires_complete_dissent_trace_for_each_opposing_vote() {
        let mut input = decision();
        input["panel"]["members"][1]["vote"] = json!("AGAINST_INTERVENTION");
        input["recommendation"]["direction"] = json!("AGAINST_INTERVENTION");
        input["recommendation"]["statement"] = json!("Synthetic recommendation against the intervention.");
        input["panel"]["dissenting_views"] = json!([]);
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("must record a dissenting view for every opposing panel member"));
    }

    #[test]
    fn rejects_recommendation_question_cross_binding_mismatches() {
        let mut input = decision();
        input["recommendation"]["population"] = json!("A different population");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("recommendation.population does not match the decision question"));
    }

    #[test]
    fn rejects_recused_votes_without_a_declared_conflict_and_unbound_override_items() {
        let mut input = decision();
        input["panel"]["members"][1]["vote"] = json!("RECUSED");
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("without a declared conflict"));

        let mut input = decision();
        input["certainty_confirmation"]["confirmed_certainty"] = json!("MODERATE");
        input["certainty_confirmation"]["override_rationale"] = json!("The panel used additional independent evidence.");
        input["certainty_confirmation"]["override_evidence_items"] = json!([{"source_id":"med-pancreas-polo-primary"}]);
        assert!(validate(&input, &workspace(), true).unwrap_err()
            .contains("requires evidence_excerpt_ids"));
    }

    #[test]
    fn rejects_synthetic_source_reports_in_production_mode() {
        let input = decision();
        assert!(validate(&input, &workspace(), false).unwrap_err().contains("synthetic"));
    }
}

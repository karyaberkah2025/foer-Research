use serde_json::{json, Value};
use std::collections::BTreeSet;

const ROB2_SCHEMA: &str = "MIZAN-ROB2-ASSESSMENT-v1";
const RESPONSE_VALUES: &[&str] = &["Y", "PY", "PN", "N", "NI", "NA"];

#[derive(Clone, Copy)]
struct Question { id: &'static str, prompt: &'static str }

#[derive(Clone, Copy)]
struct Domain { id: &'static str, name: &'static str, questions: &'static [Question] }

const DOMAINS: &[Domain] = &[
    Domain { id: "D1", name: "Bias arising from the randomization process", questions: &[
        Question { id: "1.1", prompt: "Was the allocation sequence random?" },
        Question { id: "1.2", prompt: "Was the allocation sequence concealed until participants were enrolled and assigned?" },
        Question { id: "1.3", prompt: "Did baseline differences between intervention groups suggest a problem with the randomization process?" },
    ]},
    Domain { id: "D2", name: "Bias due to deviations from intended interventions", questions: &[
        Question { id: "2.1", prompt: "Were participants aware of their assigned intervention during the trial?" },
        Question { id: "2.2", prompt: "Were carers and people delivering the interventions aware of participants' assigned intervention?" },
        Question { id: "2.3", prompt: "If Y/PY/NI to 2.1 or 2.2: did deviations from intended intervention arise because of the trial context?" },
        Question { id: "2.4", prompt: "If Y/PY to 2.3: were these deviations likely to affect the outcome?" },
        Question { id: "2.5", prompt: "If Y/PY/NI to 2.4: were these deviations from intended intervention balanced between groups?" },
        Question { id: "2.6", prompt: "Was an appropriate analysis used to estimate the effect of intervention?" },
        Question { id: "2.7", prompt: "If N/PN/NI to 2.6: was there potential for a substantial impact on the result from failure to analyse participants in their randomized groups?" },
    ]},
    Domain { id: "D3", name: "Bias due to missing outcome data", questions: &[
        Question { id: "3.1", prompt: "Were data for this outcome available for all, or nearly all, randomized participants?" },
        Question { id: "3.2", prompt: "If N/PN/NI to 3.1: is there evidence that the result was not biased by missing outcome data?" },
        Question { id: "3.3", prompt: "If N/PN to 3.2: could missingness in the outcome depend on its true value?" },
        Question { id: "3.4", prompt: "If Y/PY/NI to 3.3: is it likely that missingness in the outcome depended on its true value?" },
    ]},
    Domain { id: "D4", name: "Bias in measurement of the outcome", questions: &[
        Question { id: "4.1", prompt: "Was the method of measuring the outcome inappropriate?" },
        Question { id: "4.2", prompt: "Could measurement or ascertainment of the outcome have differed between intervention groups?" },
        Question { id: "4.3", prompt: "Were outcome assessors aware of the intervention received by study participants?" },
        Question { id: "4.4", prompt: "Could assessment of the outcome have been influenced by knowledge of intervention received?" },
        Question { id: "4.5", prompt: "Is it likely that assessment of the outcome was influenced by knowledge of intervention received?" },
    ]},
    Domain { id: "D5", name: "Bias in selection of the reported result", questions: &[
        Question { id: "5.1", prompt: "Were the data analysed in accordance with a pre-specified analysis plan finalized before unblinded outcome data were available?" },
        Question { id: "5.2", prompt: "Is the numerical result likely to have been selected from multiple eligible outcome measurements or analyses?" },
        Question { id: "5.3", prompt: "Is the numerical result likely to have been selected from multiple eligible analyses of the data?" },
    ]},
];

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|s| !s.is_empty()).ok_or_else(|| format!("RoB 2 assessment requires non-empty {key}"))
}

/// Route randomized trials to RoB 2 and non-randomized intervention cohorts to ROBINS-I.
pub fn tool_for_study_design(design: &str) -> Option<&'static str> {
    match design {
        "RANDOMIZED_CONTROLLED_TRIAL" => Some("ROB_2"),
        "NON_RANDOMIZED_INTERVENTION" | "PROSPECTIVE_COHORT" | "RETROSPECTIVE_COHORT" => Some("ROBINS_I"),
        _ => None,
    }
}

/// Validate a result-level RoB 2 worksheet. This does not calculate RoB 2 judgements.
pub fn validate_rob2_assessment_json(input_raw: &str, registry_raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|e| format!("invalid RoB 2 assessment JSON: {e}"))?;
    if input.get("schema_version").and_then(Value::as_u64) != Some(1)
        || input.get("registry_id").and_then(Value::as_str) != Some(ROB2_SCHEMA) {
        return Err(format!("unsupported RoB 2 worksheet identity or schema; expected {ROB2_SCHEMA}"));
    }
    let assessment_id = text(&input, "assessment_id")?;
    let source_id = text(&input, "source_id")?;
    let disease_id = text(&input, "disease_id")?;
    let target_id = text(&input, "target_id")?;
    let design = text(&input, "study_design")?;
    let selected_tool = text(&input, "tool")?;
    if tool_for_study_design(design) != Some("ROB_2") || selected_tool != "ROB_2" {
        return Err(format!("RoB 2 is only routed to RANDOMIZED_CONTROLLED_TRIAL; received study_design={design}, tool={selected_tool}"));
    }
    if text(&input, "trial_design")? != "INDIVIDUALLY_RANDOMIZED_PARALLEL_GROUPS" {
        return Err("this RoB 2 worksheet version supports individually randomized parallel-group trials only".into());
    }
    text(&input, "result_id")?;
    text(&input, "outcome")?;
    text(&input, "timepoint_or_analysis")?;
    let effect = text(&input, "effect_of_interest")?;
    if effect != "ASSIGNMENT_TO_INTERVENTION" {
        return Err("this RoB 2 implementation currently supports the effect of assignment to intervention only; adherence-effect signalling logic is not implemented".into());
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
    let source = sources.iter().find(|r| r["source_id"].as_str() == Some(source_id))
        .ok_or_else(|| format!("unknown source_id {source_id}"))?;
    if source["source_type"].as_str() != Some("PRIMARY_CLINICAL_STUDY") {
        return Err("RoB 2 requires a registered PRIMARY_CLINICAL_STUDY source".into());
    }
    let linked = |row: &Value| row["source_ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v.as_str() == Some(source_id)));
    if !linked(disease) || !linked(target) {
        return Err("primary source must be linked to both disease and target".into());
    }
    let domains = input.get("domains").and_then(Value::as_array)
        .ok_or_else(|| "RoB 2 assessment requires domains array".to_string())?;
    if domains.len() != DOMAINS.len() { return Err("RoB 2 requires exactly five mandatory domains".into()); }
    let mut seen_domains = BTreeSet::new();
    let mut total_questions = 0usize;
    let mut answered_questions = 0usize;
    let mut domain_reports = Vec::new();
    for expected in DOMAINS {
        let domain = domains.iter().find(|d| d["domain_id"].as_str() == Some(expected.id))
            .ok_or_else(|| format!("missing mandatory RoB 2 domain {}", expected.id))?;
        if !seen_domains.insert(expected.id) { return Err(format!("duplicate RoB 2 domain {}", expected.id)); }
        let questions = domain.get("signalling_questions").and_then(Value::as_array)
            .ok_or_else(|| format!("domain {} requires signalling_questions array", expected.id))?;
        if questions.len() != expected.questions.len() {
            return Err(format!("domain {} requires exactly {} signalling questions", expected.id, expected.questions.len()));
        }
        let mut seen_questions = BTreeSet::new();
        for expected_question in expected.questions {
            let question = questions.iter().find(|q| q["question_id"].as_str() == Some(expected_question.id))
                .ok_or_else(|| format!("domain {} missing signalling question {}", expected.id, expected_question.id))?;
            if !seen_questions.insert(expected_question.id) { return Err(format!("duplicate signalling question {}", expected_question.id)); }
            let response = text(question, "response")?;
            if !RESPONSE_VALUES.contains(&response) && response != "NOT_ANSWERED" {
                return Err(format!("question {} has unsupported response {response}", expected_question.id));
            }
            let rationale = question.get("justification").and_then(Value::as_str).unwrap_or("").trim();
            let evidence = question.get("evidence_excerpt_ids").and_then(Value::as_array)
                .ok_or_else(|| format!("question {} requires evidence_excerpt_ids array", expected_question.id))?;
            if response != "NOT_ANSWERED" {
                answered_questions += 1;
                if rationale.is_empty() { return Err(format!("answered question {} requires written justification", expected_question.id)); }
                if response != "NI" && response != "NA" && evidence.is_empty() {
                    return Err(format!("answered question {} requires at least one source excerpt reference", expected_question.id));
                }
            }
            total_questions += 1;
        }
    }
    let researcher_assessment = if let Some(review) = input.get("researcher_assessment").filter(|v| !v.is_null()) {
        if answered_questions != total_questions {
            return Err("a researcher-supplied RoB 2 assessment requires every signalling question answered (NI/NA permitted)".into());
        }
        let researcher_reference = text(review, "researcher_reference")?;
        let assessed_on = text(review, "assessed_on")?;
        if assessed_on.len() != 10 || assessed_on.as_bytes()[4] != b'-' || assessed_on.as_bytes()[7] != b'-'
            || !assessed_on.bytes().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit()) {
            return Err("assessed_on must use YYYY-MM-DD format".into());
        }
        let items = review.get("domain_judgements").and_then(Value::as_array)
            .ok_or_else(|| "researcher_assessment requires domain_judgements array".to_string())?;
        if items.len() != DOMAINS.len() { return Err("researcher_assessment requires exactly five domain judgements".into()); }
        let allowed = ["LOW_RISK", "SOME_CONCERNS", "HIGH_RISK"];
        let mut judgements = Vec::new();
        for expected in DOMAINS {
            let item = items.iter().find(|v| v["domain_id"].as_str() == Some(expected.id))
                .ok_or_else(|| format!("missing researcher judgement for {}", expected.id))?;
            let judgement = text(item, "judgement")?;
            if !allowed.contains(&judgement) { return Err(format!("unsupported researcher judgement {judgement}")); }
            let justification = text(item, "justification")?;
            let evidence = item.get("evidence_excerpt_ids").and_then(Value::as_array)
                .ok_or_else(|| format!("{} requires evidence_excerpt_ids", expected.id))?;
            if evidence.is_empty() || evidence.iter().any(|v| v.as_str().map(str::trim).unwrap_or("").is_empty()) {
                return Err(format!("{} requires non-empty evidence excerpt IDs", expected.id));
            }
            judgements.push(json!({"domain_id":expected.id,"judgement":judgement,"justification":justification,"evidence_excerpt_ids":evidence}));
        }
        let overall = text(review, "overall_judgement")?;
        if !allowed.contains(&overall) { return Err(format!("unsupported overall judgement {overall}")); }
        let overall_justification = text(review, "overall_justification")?;
        let overall_evidence = review.get("overall_evidence_excerpt_ids").and_then(Value::as_array)
            .ok_or_else(|| "researcher_assessment requires overall_evidence_excerpt_ids".to_string())?;
        if overall_evidence.is_empty() || overall_evidence.iter().any(|v| v.as_str().map(str::trim).unwrap_or("").is_empty()) {
            return Err("overall judgement requires non-empty evidence excerpt IDs".into());
        }
        Some(json!({"researcher_reference":researcher_reference,"assessed_on":assessed_on,"domain_judgements":judgements,
            "overall_judgement":overall,"overall_justification":overall_justification,
            "overall_evidence_excerpt_ids":overall_evidence,"judgement_origin":"RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED","researcher_referenceentity_status":"NOT_INDEPENDENTLY_VERIFIED_BY_MIZAN"}))
    } else { None };
    let domain_judgement_map = researcher_assessment.as_ref()
        .and_then(|v| v["domain_judgements"].as_array())
        .map(|items| items.iter().map(|v| (v["domain_id"].as_str().unwrap_or("").to_string(),v.clone())).collect::<std::collections::BTreeMap<_,_>>());
    for expected in DOMAINS {
        let domain = domains.iter().find(|d| d["domain_id"].as_str() == Some(expected.id)).expect("validated domain");
        let questions = domain["signalling_questions"].as_array().expect("validated signalling questions");
        domain_reports.push(json!({
            "domain_id": expected.id,
            "domain_name": expected.name,
            "question_count": expected.questions.len(),
            "signalling_questions": expected.questions.iter().map(|spec| {
                let answer = questions.iter().find(|q| q["question_id"].as_str() == Some(spec.id)).expect("validated signalling question");
                json!({"question_id":spec.id,"prompt":spec.prompt,"response":answer["response"],
                    "justification":answer["justification"],"evidence_excerpt_ids":answer["evidence_excerpt_ids"]})
            }).collect::<Vec<_>>(),
            "judgement": domain_judgement_map.as_ref().and_then(|m| m.get(expected.id)).map(|v| v["judgement"].clone()).unwrap_or(json!("NOT_CALCULATED")),
            "judgement_status": if domain_judgement_map.is_some() { "RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED" } else { "OFFICIAL_ALGORITHM_NOT_IMPLEMENTED" }
        }));
    }
    Ok(json!({
        "schema_version": 1,
        "assessment_id": assessment_id,
        "tool": "ROB_2",
        "tool_version": "2019_INDIVIDUALLY_RANDOMIZED_PARALLEL_GROUPS",
        "report_status": if researcher_assessment.is_some() { "ROB2_RESEARCHER_INPUT_RECORDED_NOT_ALGORITHM_DERIVED" } else if answered_questions == 0 { "ROB2_WORKSHEET_VALIDATED_NOT_ASSESSED" } else { "ROB2_INPUT_VALIDATED_SIGNALLING_RESPONSES_RECORDED_NOT_ASSESSED" },
        "study_design": design,
        "source_id": source_id,
        "source_reference": {
            "title": source["title"],
            "url": source["url"],
            "doi": source["doi"],
            "pmid": source["pmid"],
            "pmcid": source["pmcid"]
        },
        "result_id": input["result_id"],
        "outcome": input["outcome"],
        "timepoint_or_analysis": input["timepoint_or_analysis"],
        "effect_of_interest": effect,
        "domain_count": domain_reports.len(),
        "signalling_question_count": total_questions,
        "answered_question_count": answered_questions,
        "domains": domain_reports,
        "researcher_assessment": researcher_assessment.clone(),
        "overall_judgement": researcher_assessment.as_ref().map(|v| v["overall_judgement"].clone()).unwrap_or(json!("NOT_CALCULATED")),
        "overall_judgement_status": if domain_judgement_map.is_some() { "RESEARCHER_SUPPLIED_NOT_ALGORITHM_DERIVED" } else { "OFFICIAL_ROB2_ALGORITHM_NOT_IMPLEMENTED" },
        "clinical_conclusion_inferred": false,
        "clinical_recommendation_generated": false,
        "warning": "MIZAN records researcher-supplied judgements but does not authenticate researcher identity, resolve excerpt IDs against verified source text, infer signalling answers, or calculate judgements with the official RoB 2 algorithm. This report does not establish efficacy or safety."
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn registry() -> String {
        include_str!("../corpus/disease_research_targets.json").to_string()
    }

    fn worksheet() -> Value {
        let domains = DOMAINS.iter().map(|d| json!({
            "domain_id": d.id,
            "signalling_questions": d.questions.iter().map(|q| json!({
                "question_id": q.id,
                "response": "NOT_ANSWERED",
                "justification": "",
                "evidence_excerpt_ids": []
            })).collect::<Vec<_>>()
        })).collect::<Vec<_>>();
        json!({
            "schema_version": 1,
            "registry_id": ROB2_SCHEMA,
            "assessment_id": "polo-primary-pfs-bicr-2019",
            "source_id": "med-pancreas-polo-primary",
            "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
            "target_id": "pdac-brca1-brca2-palb2",
            "study_design": "RANDOMIZED_CONTROLLED_TRIAL",
            "trial_design": "INDIVIDUALLY_RANDOMIZED_PARALLEL_GROUPS",
            "tool": "ROB_2",
            "result_id": "POLO-DCO1-PFS-BICR",
            "outcome": "Progression-free survival assessed by blinded independent central review",
            "timepoint_or_analysis": "Primary PFS analysis; data cutoff 2019-01-15",
            "effect_of_interest": "ASSIGNMENT_TO_INTERVENTION",
            "domains": domains
        })
    }

    #[test]
    fn routes_designs_to_tool_without_claiming_unimplemented_assessments() {
        assert_eq!(tool_for_study_design("RANDOMIZED_CONTROLLED_TRIAL"), Some("ROB_2"));
        assert_eq!(tool_for_study_design("NON_RANDOMIZED_INTERVENTION"), Some("ROBINS_I"));
        assert_eq!(tool_for_study_design("PROSPECTIVE_COHORT"), Some("ROBINS_I"));
        assert_eq!(tool_for_study_design("RETROSPECTIVE_COHORT"), Some("ROBINS_I"));
        assert_eq!(tool_for_study_design("CASE_REPORT"), None);
    }

    #[test]
    fn validates_result_specific_polo_rct_worksheet_without_fabricating_judgements() {
        let report = validate_rob2_assessment_json(&worksheet().to_string(), &registry()).unwrap();
        assert_eq!(report["report_status"], "ROB2_WORKSHEET_VALIDATED_NOT_ASSESSED");
        assert_eq!(report["domain_count"], 5);
        assert_eq!(report["signalling_question_count"], DOMAINS.iter().map(|domain| domain.questions.len()).sum::<usize>());
        assert_eq!(report["answered_question_count"], 0);
        assert_eq!(report["overall_judgement"], "NOT_CALCULATED");
    }

    #[test]
    fn rejects_non_rct_design_and_missing_signalling_question() {
        let mut wrong_design = worksheet();
        wrong_design["study_design"] = json!("NON_RANDOMIZED_INTERVENTION");
        assert!(validate_rob2_assessment_json(&wrong_design.to_string(), &registry()).unwrap_err().contains("only routed"));
        let mut missing = worksheet();
        missing["domains"][0]["signalling_questions"].as_array_mut().unwrap().pop();
        assert!(validate_rob2_assessment_json(&missing.to_string(), &registry()).unwrap_err().contains("requires exactly"));
    }

    #[test]
    fn records_researcher_supplied_domain_judgements_without_claiming_algorithmic_scoring() {
        let mut input = worksheet();
        for domain in input["domains"].as_array_mut().unwrap() {
            for question in domain["signalling_questions"].as_array_mut().unwrap() {
                question["response"] = json!("Y");
                question["justification"] = json!("Synthetic schema-test rationale.");
                question["evidence_excerpt_ids"] = json!(["synthetic-excerpt-1"]);
            }
        }
        let domain_judgements = DOMAINS.iter().map(|d| json!({
            "domain_id":d.id,"judgement":"SOME_CONCERNS",
            "justification":"Synthetic judgement for schema testing only.",
            "evidence_excerpt_ids":["synthetic-excerpt-1"]
        })).collect::<Vec<_>>();
        input["researcher_assessment"] = json!({
            "researcher_reference":"ci-synthetic-researcher","assessed_on":"2026-12-13",
            "domain_judgements":domain_judgements,"overall_judgement":"SOME_CONCERNS",
            "overall_justification":"Synthetic overall judgement only.",
            "overall_evidence_excerpt_ids":["synthetic-excerpt-1"]
        });
        let report = validate_rob2_assessment_json(&input.to_string(), &registry()).unwrap();
        assert_eq!(report["report_status"], "ROB2_RESEARCHER_INPUT_RECORDED_NOT_ALGORITHM_DERIVED");
        assert_eq!(report["answered_question_count"], 22);
        assert_eq!(report["domains"][0]["judgement"], "SOME_CONCERNS");
        assert_eq!(report["overall_judgement"], "SOME_CONCERNS");
        assert_eq!(report["clinical_conclusion_inferred"], false);
        assert_eq!(report["researcher_assessment"]["researcher_referenceentity_status"], "NOT_INDEPENDENTLY_VERIFIED_BY_MIZAN");
        let mut invalid_date = input.clone();
        invalid_date["researcher_assessment"]["assessed_on"] = json!("13-12-2026");
        assert!(validate_rob2_assessment_json(&invalid_date.to_string(), &registry()).unwrap_err().contains("YYYY-MM-DD"));
    }

    #[test]
    fn answered_signalling_question_requires_justification_and_source_anchor() {
        let mut input = worksheet();
        input["domains"][0]["signalling_questions"][0]["response"] = json!("Y");
        input["domains"][0]["signalling_questions"][0]["justification"] = json!("Synthetic test justification.");
        assert!(validate_rob2_assessment_json(&input.to_string(), &registry()).unwrap_err().contains("source excerpt reference"));
        input["domains"][0]["signalling_questions"][0]["evidence_excerpt_ids"] = json!(["excerpt-1"]);
        let report = validate_rob2_assessment_json(&input.to_string(), &registry()).unwrap();
        assert_eq!(report["answered_question_count"], 1);
        assert_eq!(report["report_status"], "ROB2_INPUT_VALIDATED_SIGNALLING_RESPONSES_RECORDED_NOT_ASSESSED");
    }
}

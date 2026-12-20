//! Evidence-grounded, offline assay triage for literature-reported drug candidates.
//!
//! This module performs deterministic unit normalization, exact-IC50 ranking,
//! and mutant-vs-wild-type selectivity calculations. It does not predict activity,
//! generate molecules, establish clinical efficacy, or infer safety.

use crate::research::{
    DrugDevelopmentPlan, DrugFormulation, EvidenceOutcome, FormulationComponent,
    ResearchContext, ResearchDossier, ResearchDossierInput, ResearchEvidence,
    ResearchHypothesis, ResearchSource, ResearchVariable, SafetyEvidenceRecord,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA_ID: &str = "MIZAN-DRUG-DISCOVERY-ASSAY-TRIAGE-v1";
const MUTANT_TARGET: &str = "EGFR_L858R_T790M";
const WILDTYPE_TARGET: &str = "EGFR_WT";
const DOSSIER_STUDY_ID: &str = "kothayer-2023-egfr-l858r-t790m-table-2";

#[derive(Debug, Clone)]
struct ParsedMeasurement {
    relation: String,
    value: f64,
    unit: String,
    normalized_um: f64,
    reported_plus_minus: Option<f64>,
    source_locator: String,
}

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn positive_number(value: &Value, context: &str) -> Result<f64, String> {
    let parsed = value
        .as_f64()
        .ok_or_else(|| format!("{context} must be numeric"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("{context} must be finite and greater than zero"));
    }
    Ok(parsed)
}

fn normalize_to_micromolar(value: f64, unit: &str) -> Result<f64, String> {
    let normalized = match unit {
        "M" => value * 1_000_000.0,
        "mM" => value * 1_000.0,
        "uM" | "µM" | "μM" => value,
        "nM" => value / 1_000.0,
        _ => return Err(format!("unsupported concentration unit {unit}; expected M, mM, uM, or nM")),
    };
    if !normalized.is_finite() || normalized <= 0.0 {
        return Err(format!("concentration {value} {unit} cannot be normalized safely"));
    }
    Ok(normalized)
}

fn parse_measurements(input: &Value, study_id: &str) -> Result<BTreeMap<(String, String), ParsedMeasurement>, String> {
    if required_text(&input["study"], "study_id", "study")? != study_id {
        return Err("measurement provenance study_id does not match the declared study".into());
    }
    let candidates = input
        .get("candidates")
        .and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .ok_or("drug-discovery input requires a non-empty candidates array")?;

    let mut candidate_classes = BTreeMap::<String, String>::new();
    for candidate in candidates {
        let candidate_id = required_text(candidate, "candidate_id", "candidate")?.to_string();
        required_text(candidate, "candidate_name", &candidate_id)?;
        let class = required_text(candidate, "candidate_class", &candidate_id)?;
        if !["SYNTHESIZED_ANALOG", "REFERENCE_COMPARATOR"].contains(&class) {
            return Err(format!("candidate {candidate_id} has unsupported candidate_class {class}"));
        }
        if candidate_classes.insert(candidate_id.clone(), class.to_string()).is_some() {
            return Err(format!("duplicate candidate_id {candidate_id}"));
        }
    }

    let rows = input
        .get("measurements")
        .and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .ok_or("drug-discovery input requires a non-empty measurements array")?;

    let mut measurement_ids = BTreeSet::new();
    let mut measurements = BTreeMap::new();
    for row in rows {
        let measurement_id = required_text(row, "measurement_id", "measurement")?.to_string();
        if !measurement_ids.insert(measurement_id.clone()) {
            return Err(format!("duplicate measurement_id {measurement_id}"));
        }
        let candidate_id = required_text(row, "candidate_id", &measurement_id)?.to_string();
        if !candidate_classes.contains_key(&candidate_id) {
            return Err(format!("measurement {measurement_id} references unknown candidate {candidate_id}"));
        }
        let target_context = required_text(row, "target_context", &measurement_id)?.to_string();
        if ![MUTANT_TARGET, WILDTYPE_TARGET].contains(&target_context.as_str()) {
            return Err(format!("measurement {measurement_id} has unsupported target_context {target_context}"));
        }
        if required_text(row, "endpoint", &measurement_id)? != "IC50" {
            return Err(format!("measurement {measurement_id} is not an IC50 endpoint"));
        }
        let relation = required_text(row, "relation", &measurement_id)?;
        if !["=", ">", "<"].contains(&relation) {
            return Err(format!("measurement {measurement_id} has unsupported relation {relation}"));
        }
        let value = positive_number(
            row.get("value").ok_or_else(|| format!("measurement {measurement_id} is missing value"))?,
            &format!("{measurement_id}.value"),
        )?;
        let unit = required_text(row, "unit", &measurement_id)?.to_string();
        let normalized_um = normalize_to_micromolar(value, &unit)?;
        let source_id = required_text(row, "source_id", &measurement_id)?;
        if source_id != required_text(&input["study"], "source_id", "study")? {
            return Err(format!("measurement {measurement_id} is not linked to the declared study source"));
        }
        let source_locator = required_text(row, "source_locator", &measurement_id)?.to_string();
        if source_locator != required_text(&input["study"], "source_locator", "study")? {
            return Err(format!("measurement {measurement_id} source_locator differs from the study source locator"));
        }
        let reported_plus_minus = match row.get("reported_plus_minus") {
            Some(raw) => {
                let parsed = raw.as_f64().ok_or_else(|| format!("{measurement_id}.reported_plus_minus must be numeric"))?;
                if !parsed.is_finite() || parsed < 0.0 {
                    return Err(format!("{measurement_id}.reported_plus_minus must be finite and non-negative"));
                }
                Some(parsed)
            }
            None => None,
        };
        let key = (candidate_id.clone(), target_context.clone());
        let parsed = ParsedMeasurement {
            relation: relation.to_string(),
            value,
            unit,
            normalized_um,
            reported_plus_minus,
            source_locator,
        };
        if measurements.insert(key.clone(), parsed).is_some() {
            return Err(format!("duplicate measurement for candidate {} and target {}", key.0, key.1));
        }
    }

    for candidate_id in candidate_classes.keys() {
        for target in [MUTANT_TARGET, WILDTYPE_TARGET] {
            if !measurements.contains_key(&(candidate_id.clone(), target.to_string())) {
                return Err(format!("candidate {candidate_id} is missing its {target} IC50 measurement"));
            }
        }
    }
    Ok(measurements)
}

fn measurement_json(measurement: &ParsedMeasurement) -> Value {
    json!({
        "endpoint": "IC50",
        "relation": measurement.relation,
        "value": measurement.value,
        "unit": measurement.unit,
        "normalized_value_uM": measurement.normalized_um,
        "reported_plus_minus": measurement.reported_plus_minus,
        "reported_plus_minus_interpretation": "SOURCE_REPORTED; SEM_OR_SD_NOT_INFERRED",
        "source_locator": measurement.source_locator
    })
}

fn selectivity_index(wild_type: &ParsedMeasurement, mutant: &ParsedMeasurement) -> Value {
    if mutant.relation != "=" {
        return json!({
            "status": "NOT_COMPUTABLE_MUTANT_IC50_CENSORED",
            "formula": "IC50_WILDTYPE / IC50_MUTANT"
        });
    }
    let ratio = wild_type.normalized_um / mutant.normalized_um;
    if !ratio.is_finite() {
        return json!({"status":"NOT_COMPUTABLE_NUMERIC_RANGE"});
    }
    let (status, relation) = match wild_type.relation.as_str() {
        "=" => ("EXACT", "="),
        ">" => ("LOWER_BOUND", ">"),
        "<" => ("UPPER_BOUND", "<"),
        _ => ("NOT_COMPUTABLE", "?"),
    };
    json!({
        "status": status,
        "relation": relation,
        "value": ratio,
        "formula": "IC50_WILDTYPE / IC50_MUTANT",
        "numeric_basis": "RATIO_OF_REPORTED_CENTRAL_IC50_VALUES",
        "uncertainty_propagation": "NOT_COMPUTED",
        "statistical_confidence_bound": "NOT_ESTABLISHED"
    })
}

pub fn prioritize_assay_candidates_json(input_raw: &str) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|error| format!("invalid drug-discovery assay JSON: {error}"))?;
    if input.get("schema_id").and_then(Value::as_str) != Some(SCHEMA_ID)
        || input.get("schema_version").and_then(Value::as_u64) != Some(1)
    {
        return Err(format!("unsupported drug-discovery input; expected {SCHEMA_ID} version 1"));
    }

    let study = input.get("study").ok_or("drug-discovery input requires study metadata")?;
    let study_id = required_text(study, "study_id", "study")?;
    required_text(study, "title", "study")?;
    required_text(study, "authors", "study")?;
    let doi = required_text(study, "doi", "study")?;
    if !doi.starts_with("10.") {
        return Err("study doi must begin with 10.".into());
    }
    let source_url = required_text(study, "source_url", "study")?;
    if !source_url.starts_with("https://") {
        return Err("study source_url must use HTTPS".into());
    }
    required_text(study, "publisher_url", "study")?;
    required_text(study, "source_locator", "study")?;
    required_text(study, "license", "study")?;
    let transcription_status = required_text(study, "transcription_status", "study")?;
    if transcription_status != "SOURCE_TABLE_TRANSCRIBED_REQUIRES_INDEPENDENT_REVIEW" {
        return Err("study transcription_status must preserve the independent-review boundary".into());
    }

    let target = input.get("target").ok_or("drug-discovery input requires target metadata")?;
    if required_text(target, "target_id", "target")? != MUTANT_TARGET
        || required_text(target, "comparator_target_id", "target")? != WILDTYPE_TARGET
    {
        return Err("v1 target contract requires EGFR L858R/T790M and EGFR wild-type comparator".into());
    }
    required_text(target, "gene_symbol", "target")?;
    required_text(target, "variant", "target")?;
    required_text(target, "organism", "target")?;
    required_text(target, "assay_context", "target")?;
    required_text(target, "disease_context", "target")?;

    let measurements = parse_measurements(&input, study_id)?;
    let mut candidate_rows = Vec::<(String, String, Option<f64>, Value)>::new();

    for candidate in input["candidates"].as_array().expect("validated candidates array") {
        let candidate_id = required_text(candidate, "candidate_id", "candidate")?.to_string();
        let mutant = measurements.get(&(candidate_id.clone(), MUTANT_TARGET.to_string()))
            .ok_or_else(|| format!("candidate {candidate_id} is missing mutant measurement"))?;
        let wild_type = measurements.get(&(candidate_id.clone(), WILDTYPE_TARGET.to_string()))
            .ok_or_else(|| format!("candidate {candidate_id} is missing wild-type measurement"))?;
        let exact_mutant = mutant.relation == "=";
        let pic50 = if exact_mutant {
            Some(-(mutant.normalized_um * 1e-6).log10())
        } else {
            None
        };
        let candidate_result = json!({
            "candidate_id": candidate_id,
            "candidate_name": required_text(candidate, "candidate_name", &candidate_id)?,
            "candidate_class": required_text(candidate, "candidate_class", &candidate_id)?,
            "structural_description": candidate.get("structural_description").and_then(Value::as_str).unwrap_or("NOT_PROVIDED"),
            "machine_readable_smiles": candidate.get("machine_readable_smiles").cloned().unwrap_or(Value::Null),
            "identity_note": candidate.get("identity_note").and_then(Value::as_str).unwrap_or(""),
            "mutant_ic50": measurement_json(mutant),
            "wild_type_ic50": measurement_json(wild_type),
            "mutant_pIC50": pic50,
            "selectivity_index": selectivity_index(wild_type, mutant),
            "mutant_activity_status": if exact_mutant { "EXACT_MEASURED_IC50" } else { "CENSORED_IC50_NO_EXACT_POTENCY_RANK" },
            "translational_stage": "IN_VITRO_EVIDENCE_ONLY",
            "human_use_status": "NOT_FOR_HUMAN_USE"
        });
        candidate_rows.push((
            candidate_id,
            required_text(candidate, "candidate_class", "candidate")?.to_string(),
            if exact_mutant { Some(mutant.normalized_um) } else { None },
            candidate_result
        ));
    }

    let mut overall_order = candidate_rows.iter()
        .filter_map(|(id, _, value, _)| value.map(|potency| (id.clone(), potency)))
        .collect::<Vec<_>>();
    overall_order.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
    let overall_ranks = overall_order.iter().enumerate()
        .map(|(index, (id, _))| (id.clone(), index + 1))
        .collect::<BTreeMap<_, _>>();

    let mut novel_order = candidate_rows.iter()
        .filter(|(_, class, value, _)| class == "SYNTHESIZED_ANALOG" && value.is_some())
        .map(|(id, _, value, _)| (id.clone(), value.expect("filtered exact potency")))
        .collect::<Vec<_>>();
    novel_order.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
    let novel_ranks = novel_order.iter().enumerate()
        .map(|(index, (id, _))| (id.clone(), index + 1))
        .collect::<BTreeMap<_, _>>();

    candidate_rows.sort_by(|a, b| match (a.2, b.2) {
        (Some(left), Some(right)) => left.partial_cmp(&right).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.0.cmp(&b.0),
    });

    let mut candidate_results = Vec::with_capacity(candidate_rows.len());
    for (id, _, _, mut value) in candidate_rows {
        value["overall_mutant_potency_rank"] = overall_ranks.get(&id).map(|rank| json!(rank)).unwrap_or(Value::Null);
        value["synthesized_analog_rank"] = novel_ranks.get(&id).map(|rank| json!(rank)).unwrap_or(Value::Null);
        candidate_results.push(value);
    }

    let top_novel_id = novel_order.first().map(|item| item.0.as_str())
        .ok_or("no synthesized analogue has an exact mutant IC50 to rank")?;
    let top_novel = candidate_results.iter()
        .find(|row| row["candidate_id"].as_str() == Some(top_novel_id))
        .ok_or("ranked synthesized lead disappeared from candidate output")?;
    let osimertinib = candidate_results.iter()
        .find(|row| row["candidate_id"].as_str() == Some("osimertinib"))
        .ok_or("dataset requires osimertinib reference comparator")?;
    let top_mutant_um = top_novel["mutant_ic50"]["normalized_value_uM"].as_f64()
        .ok_or("top lead mutant IC50 is not numeric")?;
    let osimertinib_um = osimertinib["mutant_ic50"]["normalized_value_uM"].as_f64()
        .ok_or("osimertinib mutant IC50 is not numeric")?;
    let fold_higher_ic50_than_osimertinib = top_mutant_um / osimertinib_um;

    let ranked_candidate_ids_overall = overall_order.iter().map(|item| item.0.clone()).collect::<Vec<_>>();
    let ranked_synthesized_analog_ids = novel_order.iter().map(|item| item.0.clone()).collect::<Vec<_>>();
    let dataset_sha256 = format!("{:x}", Sha256::digest(input_raw.as_bytes()));

    Ok(json!({
        "schema_id": "MIZAN-DRUG-DISCOVERY-ASSAY-TRIAGE-REPORT-v1",
        "report_status": "ASSAY_BASED_CANDIDATE_TRIAGE_REPRODUCED",
        "study": study,
        "study_id": study_id,
        "dataset_sha256": dataset_sha256,
        "target": target,
        "candidate_count": candidate_results.len(),
        "ranked_candidate_ids_overall": ranked_candidate_ids_overall,
        "ranked_synthesized_analog_ids": ranked_synthesized_analog_ids,
        "candidate_results": candidate_results,
        "selection_method": {
            "primary_rank_metric": "LOWER_EXACT_MUTANT_IC50_IS_BETTER",
            "potency_rank_basis": "REPORTED_CENTRAL_IC50_VALUES",
            "potency_rank_uncertainty": "NOT_PROPAGATED",
            "mutant_pic50_formula": "-log10(IC50 in molar)",
            "selectivity_index_formula": "IC50_WILDTYPE / IC50_EGFR_L858R_T790M",
            "selectivity_index_basis": "RATIO_OF_REPORTED_CENTRAL_IC50_VALUES; UNCERTAINTY_NOT_PROPAGATED",
            "statistical_confidence_bound": "NOT_ESTABLISHED",
            "unit_normalization": "M, mM, uM/µM/μM, and nM normalized to uM before comparison",
            "censored_measurements": "Values reported with > or < are retained as bounds and excluded from exact potency ranking.",
            "cross_study_pooling": false,
            "weighted_or_predicted_score": false
        },
        "summary": {
            "top_synthesized_analogue": top_novel_id,
            "top_synthesized_mutant_ic50_uM": top_mutant_um,
            "top_synthesized_mutant_pIC50": top_novel["mutant_pIC50"],
            "top_synthesized_selectivity_index": top_novel["selectivity_index"],
            "reference_osimertinib_mutant_ic50_uM": osimertinib_um,
            "top_synthesized_ic50_fold_higher_than_osimertinib": fold_higher_ic50_than_osimertinib,
            "interpretation": "The selected synthesized analogue has the lowest exact mutant IC50 among the new analogues in this study. It is less potent than the osimertinib reference on the mutant assay. Its wild-type selectivity ratio is a lower bound on reported central point estimates only; measurement uncertainty is not propagated and this is not a statistical confidence bound."
        },
        "human_review_status": "PENDING_HUMAN_REVIEW",
        "independent_transcription_review": "REQUIRED",
        "clinical_efficacy": "NOT_ESTABLISHED",
        "clinical_safety": "NOT_ESTABLISHED",
        "patient_benefit": "NOT_ESTABLISHED",
        "wet_lab_execution_by_mizan": false,
        "new_molecule_generated_by_mizan": false,
        "limitations": [
            "This run reproduces and ranks measurements transcribed from one published primary study; MIZAN did not originate these compounds or perform the experiments.",
            "The source transcription must be independently checked against the article table and source material before the result is accepted as research knowledge.",
            "Potency ranks and selectivity ratios use reported central IC50 values only; measurement uncertainty is not propagated into ranking or ratios, and no statistical confidence bound is established.",
            "A biochemical mutant-selectivity result is not proof of cellular efficacy, tumour penetration, pharmacokinetics, toxicity, clinical benefit, or safety.",
            "This EGFR L858R/T790M model is not interchangeable with EGFRvIII or the adult glioblastoma target in the current MIZAN disease registry.",
            "The output is a reproducible lead-triage result, not a calibrated accuracy benchmark or a validated drug-discovery predictor."
        ]
    }))
}

pub fn build_research_dossier(report: &Value) -> Result<ResearchDossier, String> {
    let study = report.get("study").ok_or("triage report is missing study metadata")?;
    let study_id = required_text(report, "study_id", "triage report")?.to_string();
    if study_id != DOSSIER_STUDY_ID {
        return Err(format!("v1 research dossier template is pinned to study {DOSSIER_STUDY_ID}; received {study_id}"));
    }
    if required_text(&report["summary"], "top_synthesized_analogue", "triage summary")? != "6a" {
        return Err("v1 research dossier template requires compound 6a to be the top synthesized analogue".into());
    }
    let rows = report.get("candidate_results").and_then(Value::as_array)
        .ok_or("triage report is missing candidate_results")?;
    let six_a = rows.iter().find(|row| row["candidate_id"].as_str() == Some("6a"))
        .ok_or("triage report is missing compound 6a")?;
    let osimertinib = rows.iter().find(|row| row["candidate_id"].as_str() == Some("osimertinib"))
        .ok_or("triage report is missing osimertinib comparator")?;
    let mutant_ic50 = six_a["mutant_ic50"]["normalized_value_uM"].as_f64()
        .ok_or("compound 6a mutant IC50 is missing")?;
    let wild_type = six_a["wild_type_ic50"]["relation"].as_str()
        .ok_or("compound 6a wild-type relation is missing")?;
    let wild_type_threshold = six_a["wild_type_ic50"]["normalized_value_uM"].as_f64()
        .ok_or("compound 6a wild-type IC50 threshold is missing")?;
    let selectivity = six_a["selectivity_index"]["value"].as_f64()
        .ok_or("compound 6a selectivity index is missing")?;
    let osimertinib_ic50 = osimertinib["mutant_ic50"]["normalized_value_uM"].as_f64()
        .ok_or("osimertinib mutant IC50 is missing")?;

    let source = ResearchSource {
        source_id: required_text(study, "source_id", "study")?.to_string(),
        citation: format!(
            "{}. {}. {}. DOI: {}. Source locator: {}.",
            required_text(study, "authors", "study")?,
            required_text(study, "title", "study")?,
            required_text(study, "publication", "study")?,
            required_text(study, "doi", "study")?,
            required_text(study, "source_locator", "study")?
        ),
        url: required_text(study, "source_url", "study")?.to_string(),
        license: required_text(study, "license", "study")?.to_string(),
        source_class: "PRIMARY_EXPERIMENTAL_STUDY".into(),
        epistemic_status: "PUBLISHED_IN_VITRO_TABLE_TRANSCRIBED_REQUIRES_INDEPENDENT_REVIEW".into(),
        witness_id: None,
        page_or_folio: Some(required_text(study, "source_locator", "study")?.to_string()),
        text_verification_status: None,
        iiif_manifest_url: None,
    };

    let input = ResearchDossierInput {
        question: format!(
            "What does the published in-vitro EGFR L858R/T790M assay evidence establish about compound 6a's mutant potency and wild-type selectivity relative to osimertinib?"
        ),
        domain: vec!["oncology".into(), "medicinal_chemistry".into(), "pharmacology".into()],
        variables: vec![
            ResearchVariable {
                name: "compound_6a_mutant_ic50".into(),
                definition: format!("{mutant_ic50} uM, exact reported IC50 on EGFR L858R/T790M"),
                unit: Some("uM".into()),
            },
            ResearchVariable {
                name: "compound_6a_wild_type_ic50".into(),
                definition: format!("{wild_type}{wild_type_threshold} uM, source-reported wild-type IC50 bound"),
                unit: Some("uM".into()),
            },
            ResearchVariable {
                name: "compound_6a_selectivity_index".into(),
                definition: format!("{wild_type}{selectivity} lower-bound ratio, IC50 wild-type divided by mutant"),
                unit: None,
            },
            ResearchVariable {
                name: "osimertinib_mutant_ic50".into(),
                definition: format!("{osimertinib_ic50} uM, exact reference IC50 on EGFR L858R/T790M"),
                unit: Some("uM".into()),
            },
        ],
        assumptions: vec![
            "The input table values are transcribed from the cited primary study and must be independently checked before acceptance.".into(),
            "Only measurements from the same Table 2 are compared; no cross-study pooling is performed.".into(),
            "The computed selectivity index is a biochemical assay ratio, not a clinical safety margin.".into(),
            "The study's EGFR L858R/T790M model is not assumed to represent EGFRvIII glioblastoma.".into(),
        ],
        sources: vec![source],
        hypotheses: vec![
            ResearchHypothesis {
                hypothesis_id: "H-6A-MUTANT-POTENCY".into(),
                statement: "Among the newly synthesized analogues in this study, compound 6a has the lowest exact IC50 against EGFR L858R/T790M.".into(),
                premises: vec!["Only exact mutant IC50 values are eligible for numeric ranking.".into()],
            },
            ResearchHypothesis {
                hypothesis_id: "H-6A-MUTANT-SELECTIVITY".into(),
                statement: "Compound 6a shows greater measured inhibition selectivity for EGFR L858R/T790M than for wild-type EGFR.".into(),
                premises: vec!["The wild-type value is reported as a right-censored lower bound.".into()],
            },
            ResearchHypothesis {
                hypothesis_id: "H-6A-OUTRANKS-OSIMERTINIB".into(),
                statement: "Compound 6a is more potent than osimertinib against EGFR L858R/T790M in the reported assay.".into(),
                premises: vec!["Lower exact IC50 indicates greater potency within the same assay context.".into()],
            },
            ResearchHypothesis {
                hypothesis_id: "H-6A-CLINICAL-BENEFIT".into(),
                statement: "These in-vitro data establish clinical efficacy or safety for compound 6a in patients.".into(),
                premises: vec!["Clinical efficacy and safety require separate evidence not present in this assay table.".into()],
            },
        ],
        evidence: vec![
            ResearchEvidence {
                evidence_id: "E-6A-LOWEST-NOVEL-IC50".into(),
                hypothesis_id: "H-6A-MUTANT-POTENCY".into(),
                description: format!("MIZAN's deterministic re-ranking of the transcribed Table 2 values identifies compound 6a at {mutant_ic50} uM as the lowest exact mutant IC50 among synthesized analogues."),
                method: "SOURCE_TABLE_REPRODUCTION".into(),
                outcome: EvidenceOutcome::Supports,
                source_id: Some(required_text(study, "source_id", "study")?.to_string()),
                source_chunk_id: None,
                source_page_or_folio: Some(required_text(study, "source_locator", "study")?.to_string()),
                source_chunk_sha256: None,
            },
            ResearchEvidence {
                evidence_id: "E-6A-WILDTYPE-SELECTIVITY".into(),
                hypothesis_id: "H-6A-MUTANT-SELECTIVITY".into(),
                description: format!("The source reports wild-type IC50 {wild_type}{wild_type_threshold} uM and mutant IC50 {mutant_ic50} uM; the computed selectivity ratio is therefore {wild_type}{selectivity}."),
                method: "PAIRED_MUTANT_WILDTYPE_ASSAY_COMPARISON".into(),
                outcome: EvidenceOutcome::Supports,
                source_id: Some(required_text(study, "source_id", "study")?.to_string()),
                source_chunk_id: None,
                source_page_or_folio: Some(required_text(study, "source_locator", "study")?.to_string()),
                source_chunk_sha256: None,
            },
            ResearchEvidence {
                evidence_id: "E-6A-VS-OSIMERTINIB".into(),
                hypothesis_id: "H-6A-OUTRANKS-OSIMERTINIB".into(),
                description: format!("Compound 6a has mutant IC50 {mutant_ic50} uM while the osimertinib comparator has {osimertinib_ic50} uM; the measured compound 6a IC50 is higher, so it is less potent in this assay."),
                method: "ADVERSARIAL_TEST".into(),
                outcome: EvidenceOutcome::Refutes,
                source_id: Some(required_text(study, "source_id", "study")?.to_string()),
                source_chunk_id: None,
                source_page_or_folio: Some(required_text(study, "source_locator", "study")?.to_string()),
                source_chunk_sha256: None,
            },
            ResearchEvidence {
                evidence_id: "E-6A-CLINICAL-STATUS".into(),
                hypothesis_id: "H-6A-CLINICAL-BENEFIT".into(),
                description: "The cited evidence is an in-vitro enzyme inhibition table; it contains no patient efficacy, clinical safety, or regulatory approval result for compound 6a.".into(),
                method: "EVIDENCE_SCOPE_AND_GAP_CHECK".into(),
                outcome: EvidenceOutcome::Inconclusive,
                source_id: Some(required_text(study, "source_id", "study")?.to_string()),
                source_chunk_id: None,
                source_page_or_folio: Some(required_text(study, "source_locator", "study")?.to_string()),
                source_chunk_sha256: None,
            },
        ],
        context: ResearchContext {
            population: "Recombinant human EGFR L858R/T790M and wild-type EGFR in an in-vitro inhibition assay.".into(),
            time_period: "Published in 2023; source data are Table 2.".into(),
            geography: "Primary study affiliations in Egypt and the United States.".into(),
            causal_mechanism: "Inhibition of mutant EGFR kinase activity, measured using IC50; no human tumour target engagement is inferred.".into(),
            confounders: vec![
                "Assay conditions and reagent lots.".into(),
                "Source-table transcription requires independent review.".into(),
                "Biochemical activity may not translate to cell activity, tumour penetration, pharmacokinetics, or safety.".into(),
                "The mutant model is not interchangeable with EGFRvIII or other EGFR alterations.".into(),
            ],
            generalization_boundary: "An in-vitro mutant-EGFR lead triage only; not proof of efficacy or safety in animals or patients, and not a glioblastoma treatment claim.".into(),
        },
        drug_development: Some(DrugDevelopmentPlan {
            target_disease: "EGFR L858R/T790M mutant resistance biology (published study context; not linked to a MIZAN disease-registry indication)".into(),
            unmet_medical_need: "Research leads with mutant-selective EGFR inhibition may warrant further validation and optimization; no clinical benefit is established.".into(),
            candidate_id: "6a".into(),
            candidate_name: "Published quinazolinone-phenylurea analogue 6a".into(),
            candidate_identity_status: "LITERATURE_REPORTED_SYNTHESIZED_COMPOUND".into(),
            development_stage: "IN_VITRO".into(),
            human_use_status: "NOT_FOR_HUMAN_USE".into(),
            formulation: DrugFormulation {
                dosage_form: "NOT_FORMULATED_RESEARCH_COMPOUND".into(),
                route: "NOT_ESTABLISHED".into(),
                formulation_status: "NOT_FORMULATED".into(),
                components: vec![FormulationComponent {
                    component_name: "Compound 6a".into(),
                    role: "ACTIVE_INGREDIENT".into(),
                    amount_value: None,
                    amount_unit: None,
                    amount_basis: "NOT_ESTABLISHED".into(),
                    source_id: None,
                }],
                quality_attributes: vec![],
            },
            dose_evidence: vec![],
            safety_evidence: vec![SafetyEvidenceRecord {
                population_or_model: "NOT_ASSESSED".into(),
                safety_endpoint: "Human safety".into(),
                finding: "No human safety evidence is included in the cited Table 2.".into(),
                evidence_status: "NOT_ASSESSED".into(),
                source_id: None,
            }],
        }),
        accuracy_profile: None,
        source_package: None,
        source_report_sha256: None,
        bridge_sha256: None,
        bridge_generated_at_utc: None,
        candidate_count: None,
    };

    let dossier = ResearchDossier::build(input)?;
    if dossier.human_review_status != "PENDING_HUMAN_REVIEW" {
        return Err("drug-discovery dossier must remain PENDING_HUMAN_REVIEW".into());
    }
    Ok(dossier)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> &'static str {
        include_str!("../examples/research/egfr-l858r-t790m-assay-triage.json")
    }

    #[test]
    fn published_table_reproduces_6a_as_top_synthesized_analogue() {
        let report = prioritize_assay_candidates_json(fixture()).unwrap();
        assert_eq!(report["report_status"], "ASSAY_BASED_CANDIDATE_TRIAGE_REPRODUCED");
        assert_eq!(report["summary"]["top_synthesized_analogue"], "6a");
        assert_eq!(report["summary"]["top_synthesized_mutant_ic50_uM"], 0.46);
        assert_eq!(report["selection_method"]["potency_rank_basis"], "REPORTED_CENTRAL_IC50_VALUES");
        assert_eq!(report["selection_method"]["potency_rank_uncertainty"], "NOT_PROPAGATED");
        assert_eq!(report["candidate_results"][0]["candidate_id"], "osimertinib");
        let six_a = report["candidate_results"].as_array().unwrap().iter()
            .find(|row| row["candidate_id"] == "6a").unwrap();
        assert_eq!(six_a["synthesized_analog_rank"], 1);
        assert_eq!(six_a["mutant_activity_status"], "EXACT_MEASURED_IC50");
    }

    #[test]
    fn mixed_units_and_censored_values_are_handled_without_false_precision() {
        let report = prioritize_assay_candidates_json(fixture()).unwrap();
        let rows = report["candidate_results"].as_array().unwrap();
        let six_a = rows.iter().find(|row| row["candidate_id"] == "6a").unwrap();
        let osimertinib = rows.iter().find(|row| row["candidate_id"] == "osimertinib").unwrap();
        let afatinib = rows.iter().find(|row| row["candidate_id"] == "afatinib").unwrap();
        let inactive = rows.iter().find(|row| row["candidate_id"] == "6b").unwrap();
        assert!((six_a["selectivity_index"]["value"].as_f64().unwrap() - (100.0 / 0.46)).abs() < 1e-9);
        assert_eq!(six_a["selectivity_index"]["status"], "LOWER_BOUND");
        assert_eq!(six_a["selectivity_index"]["uncertainty_propagation"], "NOT_COMPUTED");
        assert_eq!(six_a["selectivity_index"]["statistical_confidence_bound"], "NOT_ESTABLISHED");
        assert!((osimertinib["mutant_ic50"]["normalized_value_uM"].as_f64().unwrap() - 0.00783).abs() < 1e-12);
        assert!((osimertinib["selectivity_index"]["value"].as_f64().unwrap() - 8.429118774).abs() < 0.01);
        assert!((afatinib["selectivity_index"]["value"].as_f64().unwrap() - 0.110778443).abs() < 0.001);
        assert!(inactive["mutant_pIC50"].is_null());
        assert!(inactive["overall_mutant_potency_rank"].is_null());
    }

    #[test]
    fn rejects_wrong_wild_type_comparator_identifier() {
        let mut input: Value = serde_json::from_str(fixture()).unwrap();
        input["target"]["comparator_target_id"] = json!("EGFR_WILDTYPE");
        assert!(prioritize_assay_candidates_json(&input.to_string())
            .unwrap_err().contains("v1 target contract requires EGFR L858R/T790M and EGFR wild-type comparator"));
    }

    #[test]
    fn rejects_duplicate_candidate_target_measurements() {
        let mut input: Value = serde_json::from_str(fixture()).unwrap();
        let duplicate = input["measurements"][0].clone();
        input["measurements"].as_array_mut().unwrap().push(duplicate);
        assert!(prioritize_assay_candidates_json(&input.to_string())
            .unwrap_err().contains("duplicate measurement_id"));
    }

    #[test]
    fn rejects_measurements_that_are_not_bound_to_the_declared_source() {
        let mut input: Value = serde_json::from_str(fixture()).unwrap();
        input["measurements"][0]["source_id"] = json!("unrelated-source");
        assert!(prioritize_assay_candidates_json(&input.to_string())
            .unwrap_err().contains("not linked to the declared study source"));
    }

    #[test]
    fn rejects_dossier_template_when_study_identity_differs() {
        let mut report = prioritize_assay_candidates_json(fixture()).unwrap();
        report["study_id"] = json!("unrelated-study");
        assert!(build_research_dossier(&report).unwrap_err().contains("template is pinned to study"));
    }

    #[test]
    fn research_dossier_records_support_refutation_without_an_exploration_gate() {
        let report = prioritize_assay_candidates_json(fixture()).unwrap();
        let dossier = build_research_dossier(&report).unwrap();
        assert_eq!(dossier.human_review_status, "PENDING_HUMAN_REVIEW");
        assert_eq!(dossier.human_disposition_status, "PENDING_OPTIONAL_HUMAN_DISPOSITION");
        assert!(!dossier.exploration_authorization_required);
        assert!(dossier.high_consequence_action_authorization_required);
        assert_eq!(dossier.drug_development.as_ref().unwrap().development_stage, "IN_VITRO");
        assert_eq!(dossier.drug_development.as_ref().unwrap().human_use_status, "NOT_FOR_HUMAN_USE");
        assert!(dossier.analysis.hypothesis_assessments.iter()
            .any(|item| item.disposition == "REFUTING_EVIDENCE_RECORDED"));
        assert_eq!(dossier.analysis.methodology_trace.len(), 4);
    }
}

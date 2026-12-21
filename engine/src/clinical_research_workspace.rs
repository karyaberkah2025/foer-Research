use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const TRANSLATIONAL_STAGES: &[&str] = &[
    "TARGET_VALIDATION",
    "ASSAY_QUALIFICATION",
    "SCREENING_AND_HIT_CONFIRMATION",
    "IN_VITRO_EFFICACY_AND_SELECTIVITY",
    "ADME_PK_PD",
    "ANIMAL_PRECLINICAL",
    "GLP_TOXICOLOGY_AND_SAFETY_PHARMACOLOGY",
    "FORMULATION_AND_CMC",
    "INDEPENDENT_REPLICATION",
    "CLINICAL_TRIAL_AUTHORIZATION",
    "HUMAN_CLINICAL_TRIALS",
    "REGULATORY_REVIEW",
    "POST_MARKET_PHARMACOVIGILANCE",
];

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn string_set(value: &Value, key: &str, context: &str) -> Result<BTreeSet<String>, String> {
    let rows = value.get(key).and_then(Value::as_array)
        .ok_or_else(|| format!("{context} requires {key} array"))?;
    let mut result = BTreeSet::new();
    for row in rows {
        let item = row.as_str().map(str::trim).filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{context}.{key} contains an empty or non-string value"))?;
        if !result.insert(item.to_string()) {
            return Err(format!("{context}.{key} contains duplicate value {item}"));
        }
    }
    Ok(result)
}


/// Refit the DerSimonian-Laird model after omitting each study in turn.
/// This is an influence diagnostic, not a substitute for protocol-defined sensitivity analyses.
fn leave_one_out_sensitivity(
    parsed: &[(String, String, String, f64, f64, u64)],
) -> Result<Value, String> {
    if parsed.len() < 3 {
        return Ok(json!({
            "status": "NOT_COMPUTED_FEWER_THAN_THREE_STUDIES",
            "method": "DER_SIMONIAN_LAIRD_LEAVE_ONE_STUDY_OUT",
            "results": []
        }));
    }
    let mut results = Vec::with_capacity(parsed.len());
    for omitted in 0..parsed.len() {
        let subset = parsed.iter().enumerate()
            .filter(|(index, _)| *index != omitted)
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        let weights = subset.iter().map(|row| 1.0 / row.4.powi(2)).collect::<Vec<_>>();
        let sum_w: f64 = weights.iter().sum();
        if !sum_w.is_finite() || sum_w <= 0.0 {
            return Err("leave-one-out fixed-effect weights are not finite and positive".into());
        }
        let fixed_mean = subset.iter().zip(&weights)
            .map(|(row, weight)| row.3 * weight).sum::<f64>() / sum_w;
        let q = subset.iter().zip(&weights)
            .map(|(row, weight)| weight * (row.3 - fixed_mean).powi(2)).sum::<f64>();
        let df = subset.len().saturating_sub(1);
        let sum_w_squared: f64 = weights.iter().map(|weight| weight.powi(2)).sum();
        let c = sum_w - sum_w_squared / sum_w;
        let tau_squared = if df > 0 && c > 0.0 {
            ((q - df as f64) / c).max(0.0)
        } else { 0.0 };
        let random_weights = subset.iter()
            .map(|row| 1.0 / (row.4.powi(2) + tau_squared)).collect::<Vec<_>>();
        let random_sum: f64 = random_weights.iter().sum();
        if !random_sum.is_finite() || random_sum <= 0.0 || !tau_squared.is_finite() {
            return Err("leave-one-out random-effects weights are not finite and positive".into());
        }
        let pooled = subset.iter().zip(&random_weights)
            .map(|(row, weight)| row.3 * weight).sum::<f64>() / random_sum;
        let standard_error = (1.0 / random_sum).sqrt();
        let lower = pooled - 1.96 * standard_error;
        let upper = pooled + 1.96 * standard_error;
        if !pooled.is_finite() || !standard_error.is_finite() || !lower.is_finite() || !upper.is_finite() {
            return Err("leave-one-out analysis produced a non-finite result".into());
        }
        results.push(json!({
            "omitted_study_id": parsed[omitted].0,
            "remaining_study_count": subset.len(),
            "pooled_effect_on_analysis_scale": pooled,
            "standard_error": standard_error,
            "confidence_interval_95_on_analysis_scale": {"lower": lower, "upper": upper},
            "tau_squared": tau_squared
        }));
    }
    Ok(json!({
        "status": "LEAVE_ONE_OUT_INFLUENCE_ANALYSIS_COMPUTED",
        "method": "DER_SIMONIAN_LAIRD_REFITTED_AFTER_EACH_SINGLE_STUDY_OMISSION",
        "results": results,
        "interpretation": "Compare each refitted estimate with the primary estimate; this diagnostic does not identify the cause of influence or replace pre-specified sensitivity analyses."
    }))
}

fn registry_counts(registry: &Value) -> Result<Value, String> {
    let diseases = registry.get("diseases").and_then(Value::as_array)
        .ok_or_else(|| "disease registry requires diseases array".to_string())?;
    let targets = registry.get("targets").and_then(Value::as_array)
        .ok_or_else(|| "disease registry requires targets array".to_string())?;
    let sources = registry.get("sources").and_then(Value::as_array)
        .ok_or_else(|| "disease registry requires sources array".to_string())?;

    let mut disease_ids = BTreeSet::new();
    let mut target_ids = BTreeSet::new();
    let mut source_ids = BTreeSet::new();
    for source in sources {
        let id = required_text(source, "source_id", "registry source")?;
        let url = required_text(source, "url", id)?;
        if !url.starts_with("https://") {
            return Err(format!("registry source {id} must use HTTPS"));
        }
        if !source_ids.insert(id.to_string()) {
            return Err(format!("duplicate registry source_id {id}"));
        }
    }
    for disease in diseases {
        let id = required_text(disease, "disease_id", "registry disease")?;
        if !disease_ids.insert(id.to_string()) {
            return Err(format!("duplicate registry disease_id {id}"));
        }
        let disease_sources = string_set(disease, "source_ids", id)?;
        if disease_sources.is_empty() {
            return Err(format!("disease {id} must cite at least one registered source"));
        }
        for source_id in disease_sources {
            if !source_ids.contains(&source_id) {
                return Err(format!("disease {id} references unknown source {source_id}"));
            }
        }
    }
    for target in targets {
        let id = required_text(target, "target_id", "registry target")?;
        let disease_id = required_text(target, "disease_id", id)?;
        if !target_ids.insert(id.to_string()) {
            return Err(format!("duplicate registry target_id {id}"));
        }
        if !disease_ids.contains(disease_id) {
            return Err(format!("target {id} references unknown disease {disease_id}"));
        }
        let target_sources = string_set(target, "source_ids", id)?;
        if target_sources.is_empty() {
            return Err(format!("target {id} must cite at least one registered source"));
        }
        for source_id in target_sources {
            if !source_ids.contains(&source_id) {
                return Err(format!("target {id} references unknown source {source_id}"));
            }
        }
    }
    Ok(json!({
        "status": "REGISTRY_REFERENTIAL_INTEGRITY_VALID",
        "disease_count": diseases.len(),
        "target_count": targets.len(),
        "source_count": sources.len(),
        "disease_target_source_links_checked": true
    }))
}

fn validate_registry_extension(base: &Value, extension: &Value) -> Result<Value, String> {
    let mut merged = base.clone();
    for field in ["diseases", "targets", "sources"] {
        let additions = extension.get(field).and_then(Value::as_array)
            .ok_or_else(|| format!("registry_extension requires {field} array"))?;
        let current = merged.get_mut(field).and_then(Value::as_array_mut)
            .ok_or_else(|| format!("base registry requires {field} array"))?;
        current.extend(additions.iter().cloned());
    }
    let counts = registry_counts(&merged)?;
    let base_diseases = base["diseases"].as_array().map(Vec::len).unwrap_or(0);
    let merged_diseases = merged["diseases"].as_array().map(Vec::len).unwrap_or(0);
    let base_targets = base["targets"].as_array().map(Vec::len).unwrap_or(0);
    let merged_targets = merged["targets"].as_array().map(Vec::len).unwrap_or(0);
    let base_sources = base["sources"].as_array().map(Vec::len).unwrap_or(0);
    let merged_sources = merged["sources"].as_array().map(Vec::len).unwrap_or(0);

    let new_diseases = &merged["diseases"].as_array().unwrap()[base_diseases..];
    for disease in new_diseases {
        let id = required_text(disease, "disease_id", "registry extension disease")?;
        for field in ["disease_name", "subtype", "unmet_need", "known_care_summary", "research_focus"] {
            required_text(disease, field, id)?;
        }
        if required_text(disease, "source_validation_status", id)? != "SOURCE_CLAIMS_NOT_INDEPENDENTLY_AUTHENTICATED" {
            return Err("new disease entries must explicitly disclose SOURCE_CLAIMS_NOT_INDEPENDENTLY_AUTHENTICATED until source authenticity is independently established".into());
        }
    }
    let new_targets = &merged["targets"].as_array().unwrap()[base_targets..];
    for target in new_targets {
        let id = required_text(target, "target_id", "registry extension target")?;
        for field in ["target_symbol", "target_role", "evidence_state", "research_status", "rationale", "safety_boundary"] {
            required_text(target, field, id)?;
        }
    }
    let new_sources = &merged["sources"].as_array().unwrap()[base_sources..];
    for source in new_sources {
        let id = required_text(source, "source_id", "registry extension source")?;
        for field in ["title", "publisher", "source_type", "accessed_on"] {
            required_text(source, field, id)?;
        }
    }
    Ok(json!({
        "status": "REGISTRY_EXTENSION_STRUCTURALLY_VALID_SOURCE_AUTHENTICITY_UNKNOWN",
        "persisted_to_canonical_registry": false,
        "base_counts": {
            "diseases": base_diseases, "targets": base_targets, "sources": base_sources
        },
        "proposed_counts": {
            "diseases": merged_diseases, "targets": merged_targets, "sources": merged_sources
        },
        "new_disease_count": merged_diseases - base_diseases,
        "new_target_count": merged_targets - base_targets,
        "new_source_count": merged_sources - base_sources,
        "integrity": counts,
        "warning": "Structural validity does not authenticate publishers, establish clinical truth, or approve a disease/target claim. The canonical registry is not modified."
    }))
}


fn meta_analysis(input: &Value, grade_assessment: &Value) -> Result<Value, String> {
    let analysis = input.get("meta_analysis")
        .ok_or_else(|| "workspace requires meta_analysis object".to_string())?;
    let effect_measure = required_text(analysis, "effect_measure", "meta_analysis")?;
    let supported = ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO", "MEAN_DIFFERENCE", "STANDARDIZED_MEAN_DIFFERENCE"];
    if !supported.contains(&effect_measure) {
        return Err(format!("unsupported effect_measure {effect_measure}; use RISK_RATIO, ODDS_RATIO, HAZARD_RATIO, MEAN_DIFFERENCE, or STANDARDIZED_MEAN_DIFFERENCE"));
    }
    let grade_measure = required_text(grade_assessment, "effect_measure", "GRADE assessment")?.to_ascii_lowercase();
    let expected_grade_measure = match effect_measure {
        "RISK_RATIO" => "risk ratio",
        "ODDS_RATIO" => "odds ratio",
        "HAZARD_RATIO" => "hazard ratio",
        "MEAN_DIFFERENCE" => "mean difference",
        "STANDARDIZED_MEAN_DIFFERENCE" => "standardized mean difference",
        _ => unreachable!(),
    };
    if grade_measure != expected_grade_measure {
        return Err(format!("meta-analysis effect_measure {effect_measure} does not match GRADE effect_measure {}", required_text(grade_assessment, "effect_measure", "GRADE assessment")?));
    }
    let rows = analysis.get("studies").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty())
        .ok_or_else(|| "meta_analysis requires a non-empty studies array".to_string())?;
    let grade_rows = grade_assessment.get("evidence_set").and_then(Value::as_array)
        .ok_or_else(|| "GRADE assessment requires evidence_set array".to_string())?;
    if rows.len() != grade_rows.len() {
        return Err("meta-analysis study count must equal the validated GRADE evidence_set count".into());
    }
    if rows.len() > 5000 {
        return Err("meta-analysis currently supports at most 5000 study results per outcome".into());
    }

    let mut grade_by_result = BTreeMap::new();
    for row in grade_rows {
        let result_id = required_text(row, "result_id", "GRADE evidence_set")?;
        if grade_by_result.insert(result_id.to_string(), row).is_some() {
            return Err(format!("duplicate GRADE result_id {result_id}"));
        }
    }

    let mut seen = BTreeSet::new();
    let mut study_ids = BTreeSet::new();
    let mut study_source_ids = BTreeSet::new();
    let mut parsed = Vec::new();
    for row in rows {
        let study_id = required_text(row, "study_id", "meta-analysis study")?;
        let result_id = required_text(row, "result_id", study_id)?;
        let source_id = required_text(row, "source_id", study_id)?;
        if !study_ids.insert(study_id.to_string()) {
            return Err(format!("duplicate meta-analysis study_id {study_id}; one result per study is required for this outcome"));
        }
        if !study_source_ids.insert(source_id.to_string()) {
            return Err(format!("duplicate meta-analysis source_id {source_id}; a primary-study source may only contribute once to this outcome"));
        }
        if !seen.insert(result_id.to_string()) {
            return Err(format!("duplicate meta-analysis result_id {result_id}"));
        }
        let grade = grade_by_result.get(result_id)
            .ok_or_else(|| format!("meta-analysis result {result_id} is absent from GRADE evidence_set"))?;
        if required_text(grade, "source_id", result_id)? != source_id {
            return Err(format!("meta-analysis source_id for {result_id} differs from GRADE evidence_set"));
        }
        let estimate = row.get("effect_estimate").and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("meta-analysis study {study_id} requires finite effect_estimate"))?;
        let grade_estimate = grade.get("effect_estimate").and_then(Value::as_f64)
            .ok_or_else(|| format!("GRADE result {result_id} requires numeric effect_estimate"))?;
        if (estimate - grade_estimate).abs() > 1e-10 {
            return Err(format!("meta-analysis effect_estimate for {result_id} differs from the validated GRADE record"));
        }
        let grade_sample_size = grade.get("sample_size").and_then(Value::as_u64)
            .ok_or_else(|| format!("GRADE result {result_id} requires positive sample_size"))?;
        if ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO"].contains(&effect_measure) {
            let interval = grade.get("confidence_interval").ok_or_else(|| format!("GRADE result {result_id} requires confidence_interval"))?;
            let lower = interval["lower"].as_f64().unwrap_or(f64::NAN);
            let upper = interval["upper"].as_f64().unwrap_or(f64::NAN);
            if lower <= 0.0 || upper <= 0.0 {
                return Err(format!("GRADE ratio confidence interval for {result_id} must be strictly positive"));
            }
        }
        let se = row.get("standard_error").and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 1e-12 && *v <= 1e12)
            .ok_or_else(|| format!("meta-analysis study {study_id} requires positive finite standard_error"))?;
        let sample_size = row.get("sample_size").and_then(Value::as_u64)
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("meta-analysis study {study_id} requires positive sample_size"))?;
        if sample_size != grade_sample_size {
            return Err(format!("meta-analysis sample_size for {result_id} differs from the validated GRADE record"));
        }
        let row_measure = row.get("effect_measure").and_then(Value::as_str).unwrap_or(effect_measure);
        if row_measure != effect_measure {
            return Err(format!("meta-analysis study {study_id} uses {row_measure}, expected {effect_measure}"));
        }
        if ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO"].contains(&effect_measure) && estimate <= 0.0 {
            return Err(format!("meta-analysis study {study_id} ratio estimate must be positive"));
        }
        let analysis_estimate = if ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO"].contains(&effect_measure) { estimate.ln() } else { estimate };
        parsed.push((study_id.to_string(), result_id.to_string(), source_id.to_string(), analysis_estimate, se, sample_size));
    }
    if seen.len() != grade_by_result.len() {
        return Err("one or more GRADE evidence results are missing from meta_analysis.studies".into());
    }
    let subgroup_report = crate::clinical_meta_analysis_extensions::subgroup_analysis(
        analysis, &parsed, effect_measure
    )?;
    let meta_regression_report = crate::clinical_meta_analysis_extensions::meta_regression(
        analysis, &parsed, effect_measure
    )?;
    let publication_bias_report = crate::clinical_meta_analysis_extensions::publication_bias_assessment(
        rows, &parsed, effect_measure
    );
    if parsed.len() == 1 {
        let row = &parsed[0];
        let lower = row.3 - 1.96 * row.4;
        let upper = row.3 + 1.96 * row.4;
        let ratio_scale = ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO"].contains(&effect_measure);
        let display_effect = if ratio_scale {
            if lower < -700.0 || upper > 700.0 {
                return Err("single-study ratio confidence interval exceeds safe exponentiation range".into());
            }
            json!({
                "estimate": row.3.exp(),
                "confidence_interval_95": {"lower": lower.exp(), "upper": upper.exp()},
                "scale": "RATIO_SCALE"
            })
        } else {
            json!({
                "estimate": row.3,
                "confidence_interval_95": {"lower": lower, "upper": upper},
                "scale": "ORIGINAL_EFFECT_SCALE"
            })
        };
        return Ok(json!({
            "status": "SINGLE_STUDY_NO_POOLING",
            "method": "NOT_APPLICABLE_SINGLE_STUDY",
            "effect_measure": effect_measure,
            "study_count": 1,
            "single_study_result": {
                "study_id": row.0,
                "result_id": row.1,
                "source_id": row.2,
                "effect_estimate_on_analysis_scale": row.3,
                "standard_error_on_analysis_scale": row.4,
                "sample_size": row.5,
                "display_effect": display_effect
            },
            "heterogeneity": {"status": "NOT_ESTIMABLE_FROM_ONE_STUDY"},
            "prediction_interval_95": {
                "status": "NOT_ESTIMABLE_FROM_ONE_STUDY",
                "reason": "Between-study variance cannot be estimated from one study."
            },
            "prediction_interval_95_display_scale": null,
            "subgroup_analysis": subgroup_report,
            "meta_regression": meta_regression_report,
            "publication_bias": publication_bias_report,
            "sensitivity_analysis": {
                "status": "NOT_COMPUTED_FEWER_THAN_THREE_STUDIES",
                "method": "DER_SIMONIAN_LAIRD_LEAVE_ONE_STUDY_OUT",
                "results": []
            },
            "certainty_interpretation": "NOT_AUTOMATICALLY_UPDATED; GRADE judgement remains researcher-supplied",
            "limitations": [
                "One study is not a meta-analysis and no pooled estimate has been computed.",
                "The normal 1.96 confidence interval is a descriptive interval on the declared analysis scale.",
                "Clinical comparability, importance, and certainty require human assessment."
            ]
        }));
    }

    let fixed_weights = parsed.iter().map(|row| 1.0 / row.4.powi(2)).collect::<Vec<_>>();
    let fixed_sum: f64 = fixed_weights.iter().sum();
    if !fixed_sum.is_finite() || fixed_sum <= 0.0 {
        return Err("meta-analysis inverse-variance weights are not finite and positive".into());
    }
    let fixed_mean: f64 = parsed.iter().zip(&fixed_weights).map(|(row, weight)| row.3 * weight).sum::<f64>() / fixed_sum;
    let q: f64 = parsed.iter().zip(&fixed_weights).map(|(row, weight)| weight * (row.3 - fixed_mean).powi(2)).sum();
    let df = parsed.len().saturating_sub(1);
    let weight_square_sum: f64 = fixed_weights.iter().map(|w| w.powi(2)).sum();
    let c = fixed_sum - weight_square_sum / fixed_sum;
    let tau_squared = if df > 0 && c > 0.0 { ((q - df as f64) / c).max(0.0) } else { 0.0 };
    let random_weights = parsed.iter().map(|row| 1.0 / (row.4.powi(2) + tau_squared)).collect::<Vec<_>>();
    let random_sum: f64 = random_weights.iter().sum();
    if !random_sum.is_finite() || random_sum <= 0.0 || !tau_squared.is_finite() {
        return Err("meta-analysis random-effects weights or tau-squared are not finite and positive".into());
    }
    let pooled = parsed.iter().zip(&random_weights).map(|(row, weight)| row.3 * weight).sum::<f64>() / random_sum;
    let standard_error = (1.0 / random_sum).sqrt();
    // Modified Hartung-Knapp uses the random-effects weighted residual
    // statistic, bounded below by 1 to avoid an artificially narrower interval.
    let q_random = parsed.iter().zip(&random_weights)
        .map(|(row, weight)| weight * (row.3 - pooled).powi(2)).sum::<f64>();
    let hk_scale = if df > 0 { (q_random / df as f64).max(1.0) } else { f64::NAN };
    let hk_standard_error = (hk_scale / random_sum).sqrt();
    let hk_critical_value = crate::clinical_meta_analysis_extensions::student_t_critical_975(df);
    let lower = pooled - hk_critical_value * hk_standard_error;
    let upper = pooled + hk_critical_value * hk_standard_error;
    if !pooled.is_finite() || !standard_error.is_finite() || !hk_scale.is_finite()
        || !hk_standard_error.is_finite() || !hk_critical_value.is_finite()
        || !lower.is_finite() || !upper.is_finite() {
        return Err("meta-analysis produced a non-finite pooled estimate or Hartung-Knapp interval; inspect effect estimates and standard errors".into());
    }
    let i_squared = if q > 0.0 && df > 0 { (100.0 * ((q - df as f64) / q)).max(0.0) } else { 0.0 };
    let sensitivity_analysis = leave_one_out_sensitivity(&parsed)?;
    let (prediction_interval, prediction_interval_display) =
        crate::clinical_meta_analysis_extensions::prediction_interval_95(
            parsed.len(), pooled, tau_squared, hk_standard_error, effect_measure
        )?;
    let ratio_scale = ["RISK_RATIO", "ODDS_RATIO", "HAZARD_RATIO"].contains(&effect_measure);
    if ratio_scale && (lower < -700.0 || upper > 700.0) {
        return Err("pooled ratio confidence interval exceeds safe exponentiation range".into());
    }
    let transformed = if ratio_scale {
        json!({
            "pooled_ratio": pooled.exp(),
            "confidence_interval_95": {"lower": lower.exp(), "upper": upper.exp()},
            "scale": "RATIO_SCALE"
        })
    } else {
        json!({
            "pooled_estimate": pooled,
            "confidence_interval_95": {"lower": lower, "upper": upper},
            "scale": "ORIGINAL_EFFECT_SCALE"
        })
    };

    Ok(json!({
        "status": "RANDOM_EFFECTS_META_ANALYSIS_COMPUTED",
        "method": "DER_SIMONIAN_LAIRD_RANDOM_EFFECTS_INVERSE_VARIANCE_WITH_MODIFIED_HARTUNG_KNAPP_CI",
        "effect_measure": effect_measure,
        "study_count": parsed.len(),
        "pooled_effect_on_analysis_scale": pooled,
        "standard_error": standard_error,
        "confidence_interval_method": "MODIFIED_HARTUNG_KNAPP_STUDENT_T_95_PERCENT",
        "hartung_knapp": {
            "degrees_of_freedom": df,
            "residual_scale_q_over_df": if df > 0 { q_random / df as f64 } else { 0.0 },
            "variance_scale_applied": hk_scale,
            "standard_error": hk_standard_error,
            "critical_value": hk_critical_value,
            "residual_q_random_effects": q_random,
            "small_sample_adjustment": "MAX_ONE_RANDOM_EFFECTS_RESIDUAL_SCALE"
        },
        "confidence_interval_95_on_analysis_scale": {"lower": lower, "upper": upper},
        "display_effect": transformed,
        "prediction_interval_95": prediction_interval,
        "prediction_interval_95_display_scale": prediction_interval_display,
        "subgroup_analysis": subgroup_report,
        "meta_regression": meta_regression_report,
        "publication_bias": publication_bias_report,
        "sensitivity_analysis": sensitivity_analysis,
        "heterogeneity": {
            "cochran_q": q,
            "degrees_of_freedom": df,
            "i_squared_percent": i_squared,
            "tau_squared": tau_squared
        },
        "study_trace": parsed.iter().enumerate().map(|(index, row)| {
            let source_row = &rows[index];
            json!({
                "study_id": row.0, "result_id": row.1, "source_id": row.2,
                "effect_estimate_on_analysis_scale": row.3,
                "effect_estimate_input_scale": if ratio_scale { row.3.exp() } else { row.3 },
                "standard_error_on_analysis_scale": row.4, "sample_size": row.5,
                "subgroup_assignments": source_row.get("subgroups").cloned().unwrap_or(Value::Null),
                "moderator_values": source_row.get("moderators").cloned().unwrap_or(Value::Null),
                "group_sizes": source_row.get("group_sizes").cloned().unwrap_or(Value::Null),
                "binary_data": source_row.get("binary_data").cloned().unwrap_or(Value::Null),
                "survival_data": source_row.get("survival_data").cloned().unwrap_or(Value::Null)
            })
        }).collect::<Vec<_>>(),
        "certainty_interpretation": "NOT_AUTOMATICALLY_UPDATED; GRADE judgement remains reviewer-entered",
        "limitations": [
            "Requires comparable populations, interventions, comparators, outcomes, timepoints, and effect scales; this engine checks declared scale and result linkage but cannot establish clinical comparability.",
            "Uses DerSimonian-Laird random-effects inverse-variance estimation with a modified Hartung-Knapp Student-t confidence interval; the variance scale is bounded below by one.",
            "Prediction intervals use the modified Hartung-Knapp Student-t method and are withheld below five studies; normality of underlying study effects and uncertainty in tau-squared still require cautious interpretation.",
            "Subgroup analysis and meta-regression are optional, protocol-pre-specified, study-level observational analyses; they cannot establish individual-level effect modification or causality and never change GRADE certainty.",
            "Small-study effects tests require at least ten studies, sufficient precision spread, and effect-specific input data; asymmetry is not proof of publication bias and non-significance does not exclude missing evidence. Registry searches and ROB-ME remain necessary.",
            "A pooled estimate is not proof of causality, clinical importance, safety, or treatment recommendation."
        ]
    }))
}

fn translational_pipeline(plan: &Value, registry: &Value) -> Result<Value, String> {
    let target_id = required_text(plan, "target_id", "translation_plan")?;
    let targets = registry["targets"].as_array().ok_or("registry targets array missing")?;
    if !targets.iter().any(|row| row["target_id"].as_str() == Some(target_id)) {
        return Err(format!("translation_plan references unknown target_id {target_id}"));
    }
    let records = plan.get("stage_records").and_then(Value::as_array)
        .ok_or_else(|| "translation_plan requires stage_records array".to_string())?;
    let mut by_stage = BTreeMap::new();
    for row in records {
        let stage = required_text(row, "stage", "translation stage record")?;
        if !TRANSLATIONAL_STAGES.contains(&stage) {
            return Err(format!("unsupported translational stage {stage}"));
        }
        if by_stage.insert(stage.to_string(), row).is_some() {
            return Err(format!("duplicate translational stage record {stage}"));
        }
        let status = required_text(row, "status", stage)?;
        if !["NOT_STARTED", "EVIDENCE_RECORDED", "COMPUTATIONALLY_READY", "BLOCKED", "UNKNOWN"].contains(&status) {
            return Err(format!("stage {stage} has unsupported status {status}"));
        }
        if status == "COMPUTATIONALLY_READY" {
            let evidence = row.get("evidence_ids").and_then(Value::as_array)
                .filter(|ids| !ids.is_empty())
                .ok_or_else(|| format!("computationally ready stage {stage} requires evidence_ids"))?;
            if evidence.iter().any(|id| id.as_str().map(str::trim).filter(|s| !s.is_empty()).is_none()) {
                return Err(format!("computationally ready stage {stage} has invalid evidence_ids"));
            }
        }
    }
    let mut next_research_stage = None;
    let mut prior_ready = true;
    let mut ready_stage_count = 0usize;
    for stage in TRANSLATIONAL_STAGES {
        let status = by_stage.get(*stage).and_then(|row| row["status"].as_str()).unwrap_or("NOT_STARTED");
        if status == "COMPUTATIONALLY_READY" {
            if !prior_ready {
                return Err(format!("stage {stage} cannot be marked computationally ready before preceding stages are ready"));
            }
            ready_stage_count += 1;
        } else {
            if next_research_stage.is_none() && prior_ready && status != "BLOCKED" && status != "UNKNOWN" {
                next_research_stage = Some(*stage);
            }
            prior_ready = false;
        }
    }
    Ok(json!({
        "status": "TRANSLATIONAL_RESEARCH_PLAN_VALIDATED",
        "target_id": target_id,
        "stage_count": TRANSLATIONAL_STAGES.len(),
        "computationally_ready_stage_count": ready_stage_count,
        "next_research_stage": next_research_stage,
        "stages": TRANSLATIONAL_STAGES.iter().map(|stage| {
            let row = by_stage.get(*stage);
            json!({
                "stage": stage,
                "status": row.and_then(|v| v["status"].as_str()).unwrap_or("NOT_STARTED"),
                "evidence_ids": row.and_then(|v| v["evidence_ids"].as_array()).cloned().unwrap_or_default()
            })
        }).collect::<Vec<_>>(),
        "execution_performed": false,
        "wet_lab_or_animal_work_claimed": false,
        "execution_boundary": "RESEARCH_PLANNING_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION"
    }))
}

/// Build a researcher-facing workspace from existing clinical appraisal modules, verified source reports,
/// reproducible meta-analysis inputs, and a non-executing translational research plan.
pub fn build_clinical_research_workspace_json(
    input_raw: &str,
    registry_raw: &str,
    verified_reports_raw: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let input: Value = serde_json::from_str(input_raw)
        .map_err(|error| format!("invalid clinical research workspace JSON: {error}"))?;
    if input.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err("clinical research workspace requires schema_version=1".into());
    }
    let workspace_id = required_text(&input, "workspace_id", "clinical research workspace")?;
    let registry: Value = serde_json::from_str(registry_raw)
        .map_err(|error| format!("invalid disease registry JSON: {error}"))?;
    let registry_report = registry_counts(&registry)?;
    let assessment = input.get("assessment")
        .ok_or_else(|| "workspace requires assessment object".to_string())?;
    let assessment_raw = serde_json::to_string(assessment)
        .map_err(|error| format!("cannot serialize embedded assessment: {error}"))?;
    let assessment_report = crate::clinical_evidence_binding::validate_and_bind_appraisal_json(
        "GRADE", &assessment_raw, registry_raw, verified_reports_raw, allow_synthetic
    )?;
    if assessment_report["source_excerpt_ids_resolved_against_verified_text"] != true {
        return Err("workspace requires every GRADE evidence excerpt to resolve against supplied source integrity reports".into());
    }
    let mut risk_of_bias_reports = Vec::new();
    if let Some(rows) = input.get("risk_of_bias_assessments") {
        let rows = rows.as_array().ok_or("risk_of_bias_assessments must be an array")?;
        let grade_rows = assessment.get("evidence_set").and_then(Value::as_array)
            .ok_or("GRADE assessment requires evidence_set array")?;
        let mut seen_result_ids = BTreeSet::new();
        for (index, row) in rows.iter().enumerate() {
            let raw = serde_json::to_string(row)
                .map_err(|error| format!("cannot serialize risk-of-bias assessment {index}: {error}"))?;
            let report = crate::clinical_evidence_binding::validate_and_bind_appraisal_json(
                "AUTO", &raw, registry_raw, verified_reports_raw, allow_synthetic
            )?;
            if report["source_excerpt_ids_resolved_against_verified_text"] != true {
                return Err(format!("risk-of-bias assessment {index} contains excerpts that are not bound to supplied source reports"));
            }
            let result_id = required_text(&report, "result_id", &format!("risk-of-bias report {index}"))?;
            let source_id = required_text(&report, "source_id", &format!("risk-of-bias report {index}"))?;
            if !seen_result_ids.insert(result_id.to_string()) {
                return Err(format!("duplicate risk-of-bias assessment for result_id {result_id}"));
            }
            let grade_row = grade_rows.iter().find(|candidate| candidate["result_id"].as_str() == Some(result_id))
                .ok_or_else(|| format!("risk-of-bias result {result_id} is not present in the GRADE evidence_set"))?;
            if grade_row["source_id"].as_str() != Some(source_id) {
                return Err(format!("risk-of-bias source_id for {result_id} differs from the GRADE evidence_set"));
            }
            if grade_row["risk_of_bias_tool"].as_str() != report["selected_appraisal_tool"].as_str() {
                return Err(format!("risk-of-bias tool for {result_id} differs from the GRADE evidence_set"));
            }
            let judgement = report["overall_judgement"].as_str()
                .ok_or_else(|| format!("risk-of-bias report for {result_id} has no overall judgement"))?;
            if judgement == "NOT_CALCULATED" {
                return Err(format!("risk-of-bias result {result_id} has no supplied overall judgement"));
            }
            if grade_row["risk_of_bias_judgement"].as_str() != Some(judgement) {
                return Err(format!("risk-of-bias judgement for {result_id} differs from the GRADE evidence_set"));
            }
            risk_of_bias_reports.push(report);
        }
    }
    let synthesis = meta_analysis(&input, assessment)?;
    let translation = translational_pipeline(
        input.get("translation_plan").ok_or("workspace requires translation_plan")?,
        &registry
    )?;
    let extension_report = match input.get("registry_extension") {
        Some(extension) => Some(validate_registry_extension(&registry, extension)?),
        None => None,
    };
    let grade_final_certainty = assessment.get("final_certainty")
        .and_then(Value::as_str).unwrap_or("UNSPECIFIED");
    let display_effect = synthesis.get("display_effect").cloned()
        .unwrap_or_else(|| synthesis["single_study_result"]["display_effect"].clone());
    let synthesis_description = if synthesis["status"] == "SINGLE_STUDY_NO_POOLING" {
        "one study (no pooling)".to_string()
    } else {
        format!("a random-effects meta-analysis of {} studies", synthesis["study_count"].as_u64().unwrap_or(0))
    };
    let prediction_status = synthesis["prediction_interval_95"]["status"].as_str().unwrap_or("UNKNOWN");
    let prediction_summary = match prediction_status {
        "HARTUNG_KNAPP_STUDENT_T_PREDICTION_INTERVAL_REPORTED" => "HKSJ Student-t prediction interval computed",
        "NOT_ESTIMABLE_FROM_ONE_STUDY" => "prediction interval not estimable from one study",
        "NOT_REPORTED_FEWER_THAN_FIVE_STUDIES" => "prediction interval withheld below five studies",
        _ => "prediction interval status is not reported by the selected estimator"
    };
    let subgroup_status = synthesis["subgroup_analysis"]["status"].as_str().unwrap_or("UNKNOWN");
    let subgroup_summary = match subgroup_status {
        "PRE_SPECIFIED_SUBGROUP_ANALYSIS_COMPUTED" => "pre-specified subgroup analysis computed",
        "NOT_REQUESTED" => "subgroup analysis not requested",
        "NOT_COMPUTED_GROUP_BELOW_PRE_SPECIFIED_MINIMUM" => "subgroup analysis withheld because a group is below its minimum",
        _ => "subgroup analysis status is unknown"
    };
    let regression_status = synthesis["meta_regression"]["status"].as_str().unwrap_or("UNKNOWN");
    let regression_summary = match regression_status {
        "RANDOM_EFFECTS_META_REGRESSION_COMPUTED" => "pre-specified meta-regression computed",
        "NOT_REQUESTED" => "meta-regression not requested",
        "NOT_COMPUTED_INSUFFICIENT_STUDIES_PER_PARAMETER" => "meta-regression withheld for insufficient studies per parameter",
        _ => "meta-regression status is unknown"
    };
    let bias_status = synthesis["publication_bias"]["tests"]["status"].as_str().unwrap_or("UNKNOWN");
    let bias_summary = match bias_status {
        "SMALL_STUDY_EFFECTS_ASSESSMENT_COMPLETED" => "small-study effects diagnostics computed, not a publication-bias verdict",
        "SMALL_STUDY_EFFECTS_PARTIALLY_ASSESSED" => "small-study effects assessment is partial because one or more effect-specific tests lack required study data",
        "SMALL_STUDY_EFFECTS_EFFECT_SPECIFIC_TESTS_NOT_ESTIMABLE" => "effect-specific small-study effects tests could not be estimated from the supplied data",
        "NOT_COMPUTED_FEWER_THAN_TEN_STUDIES" => "small-study effects tests withheld below ten studies",
        "NOT_APPLICABLE_SIMILAR_STUDY_PRECISION" => "small-study effects tests withheld because study precision is too similar",
        _ => "small-study effects assessment status is unknown"
    };
    let synthesis_summary = format!(
        "Diagnostics: {prediction_summary}; {subgroup_summary}; {regression_summary}; {bias_summary}. These diagnostics do not change GRADE certainty."
    );
    let narrative = format!(
        "Workspace {workspace_id} contains a GRADE outcome profile with researcher-supplied certainty {grade_final_certainty}, {synthesis_description}, and a translational research plan for target {}. {synthesis_summary} Quantitative estimates are not clinical recommendations; this software does not perform physical interventions.",
        translation["target_id"].as_str().unwrap_or("UNKNOWN")
    );
    let researcher_report = json!({
        "title": "MIZAN Clinical Research Workspace Report",
        "executive_summary": narrative,
        "evidence_integrity": {
            "binding_status": assessment_report["source_excerpt_binding_status"],
            "excerpt_reference_count": assessment_report["evidence_binding"]["reference_count"],
            "source_report_authentication": "NOT_CRYPTOGRAPHICALLY_AUTHENTICATED",
            "source_authenticity_independently_established": false
        },
        "critical_appraisal": {
            "grade_final_certainty": grade_final_certainty,
            "certainty_provenance": "RESEARCHER_SUPPLIED_NOT_COMPUTED_BY_WORKSPACE",
            "risk_of_bias_assessment_count": risk_of_bias_reports.len(),
            "risk_of_bias_judgements_computed_by_workspace": false
        },
        "quantitative_synthesis": {
            "method": synthesis["method"],
            "effect_measure": synthesis["effect_measure"],
            "study_count": synthesis["study_count"],
            "display_effect": display_effect,
            "heterogeneity": synthesis["heterogeneity"],
            "prediction_interval_95": synthesis["prediction_interval_95"],
            "prediction_interval_95_display_scale": synthesis["prediction_interval_95_display_scale"],
            "sensitivity_analysis": synthesis["sensitivity_analysis"],
            "subgroup_analysis": synthesis["subgroup_analysis"],
            "meta_regression": synthesis["meta_regression"],
            "publication_bias": synthesis["publication_bias"],
            "researcher_readable_diagnostics_summary": synthesis_summary,
            "interpretation": "Statistical pooling and influence diagnostics only; this workspace does not derive clinical comparability or importance from pooled estimates. Subgroup and meta-regression results are study-level observational associations; small-study effects tests do not diagnose publication bias."
        },
        "translational_research": {
            "target_id": translation["target_id"],
            "next_eligible_stage": translation["next_eligible_stage"],
            "execution_performed": false,
            "execution_performed": false
        },
        "registry_coverage": registry_report
    });
    Ok(json!({
        "schema_version": 1,
        "workspace_id": workspace_id,
        "report_status": "CLINICAL_RESEARCH_WORKSPACE_VALIDATED_WITH_SYNTHESIS",
        "researcher_summary": narrative,
        "researcher_report": researcher_report,
        "registry_integrity": registry_report,
        "appraisal": assessment_report,
        "risk_of_bias_appraisals": risk_of_bias_reports,
        "meta_analysis": synthesis,
        "translation_pipeline": translation,
        "registry_extension_preview": extension_report,
        "clinical_recommendation_generated": false,
        "execution_boundary": "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION",
        "provenance_boundary": {
            "source_report_authentication": "NOT_CRYPTOGRAPHICALLY_AUTHENTICATED_BY_WORKSPACE",
            "publisher_and_download_chain": "NOT_INDEPENDENTLY_AUTHENTICATED",
            "extraction_fidelity": "NOT_INDEPENDENTLY_VERIFIED",
            "excerpt_binding": "RESOLVED_AGAINST_SUPPLIED_SOURCE_INTEGRITY_REPORTS",
            "synthetic_source_override_used": allow_synthetic
        },
        "interpretation_limits": [
            "Existing RoB 2, ROBINS-I, and GRADE validators validate structured appraisal inputs; the workspace does not represent supplied judgements as independently derived by MIZAN.",
            "GRADE certainty is preserved as supplied input and is not recomputed from the pooled estimate.",
            "Registry extensions remain non-canonical until source authenticity and source claims are independently substantiated.",
            "No wet-lab, animal, or human experiment is executed by this command."
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_simonian_laird_meta_analysis_matches_hand_calculated_two_study_case() {
        let grade = json!({"effect_measure":"Mean difference","evidence_set":[
            {"result_id":"r1","source_id":"s1","effect_estimate":2.0,"sample_size":100},
            {"result_id":"r2","source_id":"s2","effect_estimate":4.0,"sample_size":100}
        ]});
        let input = json!({"meta_analysis":{
            "effect_measure":"MEAN_DIFFERENCE",
            "studies":[
                {"study_id":"study-1","result_id":"r1","source_id":"s1","effect_estimate":2.0,"standard_error":1.0,"sample_size":100},
                {"study_id":"study-2","result_id":"r2","source_id":"s2","effect_estimate":4.0,"standard_error":1.0,"sample_size":100}
            ]
        }});
        let result = meta_analysis(&input, &grade).unwrap();
        assert_eq!(result["status"], "RANDOM_EFFECTS_META_ANALYSIS_COMPUTED");
        assert!((result["pooled_effect_on_analysis_scale"].as_f64().unwrap() - 3.0).abs() < 1e-10);
        assert!((result["heterogeneity"]["cochran_q"].as_f64().unwrap() - 2.0).abs() < 1e-10);
        assert!((result["heterogeneity"]["i_squared_percent"].as_f64().unwrap() - 50.0).abs() < 1e-10);
        assert_eq!(result["heterogeneity"]["tau_squared"], 1.0);
    }

    #[test]
    fn meta_analysis_rejects_incompatible_effect_scales_and_dangling_results() {
        let grade = json!({"effect_measure":"Mean difference","evidence_set":[{"result_id":"r1","source_id":"s1","effect_estimate":0.2,"sample_size":40}]});
        let incompatible = json!({"meta_analysis":{"effect_measure":"MEAN_DIFFERENCE","studies":[
            {"study_id":"study-1","result_id":"r1","source_id":"s1","effect_measure":"HAZARD_RATIO","effect_estimate":0.2,"standard_error":0.1,"sample_size":40}
        ]}});
        assert!(meta_analysis(&incompatible, &grade).unwrap_err().contains("uses HAZARD_RATIO, expected MEAN_DIFFERENCE"));
        let dangling = json!({"meta_analysis":{"effect_measure":"MEAN_DIFFERENCE","studies":[
            {"study_id":"study-1","result_id":"missing","source_id":"s1","effect_estimate":0.2,"standard_error":0.1,"sample_size":40}
        ]}});
        assert!(meta_analysis(&dangling, &grade).unwrap_err().contains("absent from GRADE"));
    }

    #[test]
    fn random_effects_confidence_interval_uses_modified_hartung_knapp_small_sample_t() {
        let grade = json!({"effect_measure":"Mean difference","evidence_set":[
            {"result_id":"r1","source_id":"s1","effect_estimate":2.0,"sample_size":100},
            {"result_id":"r2","source_id":"s2","effect_estimate":4.0,"sample_size":100}
        ]});
        let input = json!({"meta_analysis":{"effect_measure":"MEAN_DIFFERENCE","studies":[
            {"study_id":"study-1","result_id":"r1","source_id":"s1","effect_estimate":2.0,"standard_error":1.0,"sample_size":100},
            {"study_id":"study-2","result_id":"r2","source_id":"s2","effect_estimate":4.0,"standard_error":1.0,"sample_size":100}
        ]}});
        let report = meta_analysis(&input, &grade).unwrap();
        assert_eq!(report["confidence_interval_method"], "MODIFIED_HARTUNG_KNAPP_STUDENT_T_95_PERCENT");
        assert_eq!(report["hartung_knapp"]["degrees_of_freedom"], 1);
        assert!((report["hartung_knapp"]["critical_value"].as_f64().unwrap() - 12.7062047361747).abs() < 1e-7);
        let lower = report["confidence_interval_95_on_analysis_scale"]["lower"].as_f64().unwrap();
        let upper = report["confidence_interval_95_on_analysis_scale"]["upper"].as_f64().unwrap();
        assert!(lower < 3.0 && upper > 3.0);
        assert!(upper - lower > 2.0 * 1.96 * report["standard_error"].as_f64().unwrap());
    }

    #[test]
    fn hartung_knapp_critical_values_are_exact_and_monotone_above_table() {
        assert!((crate::clinical_meta_analysis_extensions::student_t_critical_975(1) - 12.706204736).abs() < 1e-6);
        assert!((crate::clinical_meta_analysis_extensions::student_t_critical_975(30) - 2.042272456).abs() < 1e-6);
        assert!((crate::clinical_meta_analysis_extensions::student_t_critical_975(31) - 2.039513446).abs() < 1e-6);
        assert!(crate::clinical_meta_analysis_extensions::student_t_critical_975(0).is_nan());
    }

    #[test]
    fn meta_analysis_reports_hksj_prediction_interval_only_at_five_studies() {
        let mut evidence = Vec::new();
        let mut studies = Vec::new();
        for index in 0..5 {
            let id = format!("r{index}");
            let source = format!("src{index}");
            let estimate = (index + 1) as f64;
            evidence.push(json!({
                "result_id": id,
                "source_id": source,
                "effect_estimate": estimate,
                "sample_size": 100,
                "confidence_interval": {"lower": estimate - 1.0, "upper": estimate + 1.0}
            }));
            studies.push(json!({
                "study_id": format!("study{index}"),
                "result_id": id,
                "source_id": source,
                "effect_estimate": estimate,
                "standard_error": 0.5,
                "sample_size": 100
            }));
        }
        let grade = json!({"effect_measure":"Mean difference","evidence_set":evidence});
        let input = json!({"meta_analysis":{
            "effect_measure":"MEAN_DIFFERENCE",
            "studies":studies
        }});
        let report = meta_analysis(&input, &grade).unwrap();
        assert_eq!(report["prediction_interval_95"]["status"], "HARTUNG_KNAPP_STUDENT_T_PREDICTION_INTERVAL_REPORTED");
        assert_eq!(report["prediction_interval_95"]["method"], "RANDOM_EFFECTS_HKSJ_T_K_MINUS_1");
        assert_eq!(report["prediction_interval_95"]["degrees_of_freedom"], 4);
        assert_eq!(report["sensitivity_analysis"]["results"].as_array().unwrap().len(), 5);
        let mut four = input.clone();
        four["meta_analysis"]["studies"].as_array_mut().unwrap().pop();
        let mut four_grade = grade.clone();
        four_grade["evidence_set"].as_array_mut().unwrap().pop();
        let four_report = meta_analysis(&four, &four_grade).unwrap();
        assert_eq!(four_report["prediction_interval_95"]["status"], "NOT_REPORTED_FEWER_THAN_FIVE_STUDIES");
    }

    #[test]
    fn workspace_meta_analysis_integrates_subgroups_and_meta_regression() {
        let mut evidence=Vec::new();
        let mut studies=Vec::new();
        for index in 0..20 {
            let id=format!("r{index}");
            let source=format!("src{index}");
            let estimate=1.0+0.2*index as f64;
            let standard_error=0.15+0.02*index as f64;
            evidence.push(json!({
                "result_id":id,"source_id":source,
                "effect_estimate":estimate,"sample_size":100
            }));
            studies.push(json!({
                "study_id":format!("study{index}"),
                "result_id":id,"source_id":source,
                "effect_estimate":estimate,"standard_error":standard_error,
                "sample_size":100,
                "subgroups":{"stage":if index<10{"EARLY"}else{"LATE"}},
                "moderators":{"mean_age":index as f64}
            }));
        }
        let grade=json!({"effect_measure":"Mean difference","evidence_set":evidence});
        let input=json!({"meta_analysis":{
            "effect_measure":"MEAN_DIFFERENCE",
            "studies":studies,
            "subgroup_analysis":{
                "pre_specified":true,"protocol_reference":"PROTOCOL-SECTION-4.2",
                "variable":"stage","minimum_studies_per_group":2
            },
            "meta_regression":{
                "pre_specified":true,"protocol_reference":"PROTOCOL-SECTION-5",
                "moderators":[{"name":"mean_age","type":"CONTINUOUS","unit":"years"}]
            }
        }});
        let report=meta_analysis(&input,&grade).unwrap();
        assert_eq!(report["subgroup_analysis"]["status"],"PRE_SPECIFIED_SUBGROUP_ANALYSIS_COMPUTED");
        assert_eq!(report["subgroup_analysis"]["groups"].as_array().unwrap().len(),2);
        assert!(report["subgroup_analysis"]["between_subgroup_test"]["p_value"].as_f64().is_some());
        assert_eq!(report["meta_regression"]["status"],"RANDOM_EFFECTS_META_REGRESSION_COMPUTED");
        assert_eq!(report["meta_regression"]["protocol_reference"],"PROTOCOL-SECTION-5");
        assert_eq!(report["publication_bias"]["tests"]["study_count"],20);
        assert_eq!(report["study_trace"][0]["subgroup_assignments"]["stage"],"EARLY");
        assert_eq!(report["study_trace"][0]["moderator_values"]["mean_age"],0.0);
        assert_eq!(report["certainty_interpretation"],"NOT_AUTOMATICALLY_UPDATED; GRADE judgement remains reviewer-entered");
    }

    #[test]
    fn leave_one_out_refits_each_study_and_withholds_small_samples() {
        let rows = vec![
            ("s1".to_string(), "r1".to_string(), "src1".to_string(), 1.0, 0.5, 100u64),
            ("s2".to_string(), "r2".to_string(), "src2".to_string(), 2.0, 0.5, 100),
            ("s3".to_string(), "r3".to_string(), "src3".to_string(), 8.0, 0.5, 100),
        ];
        let report = leave_one_out_sensitivity(&rows).unwrap();
        assert_eq!(report["status"], "LEAVE_ONE_OUT_INFLUENCE_ANALYSIS_COMPUTED");
        assert_eq!(report["results"].as_array().unwrap().len(), 3);
        assert_eq!(report["results"][0]["omitted_study_id"], "s1");
        assert_eq!(report["results"][2]["remaining_study_count"], 2);
        let small = leave_one_out_sensitivity(&rows[..2]).unwrap();
        assert_eq!(small["status"], "NOT_COMPUTED_FEWER_THAN_THREE_STUDIES");
        assert!(small["results"].as_array().unwrap().is_empty());
    }

    #[test]
    fn registry_extension_is_preview_only_and_requires_human_review_status() {
        let base = json!({
            "diseases":[{"disease_id":"d1","source_ids":["s1"]}],
            "targets":[{"target_id":"t1","disease_id":"d1","source_ids":["s1"]}],
            "sources":[{"source_id":"s1","url":"https://example.org/source"}]
        });
        let extension = json!({
            "diseases":[{
                "disease_id":"d2","disease_name":"Disease two","subtype":"Defined subtype",
                "unmet_need":"Research gap","known_care_summary":"Source-bounded care summary",
                "research_focus":"Research focus","source_ids":["s2"],
                "review_status":"PENDING_HUMAN_SOURCE_REVIEW"
            }],
            "targets":[{
                "target_id":"t2","disease_id":"d2","target_symbol":"GENE2",
                "target_role":"RESEARCH_TARGET","evidence_state":"UNVALIDATED_RESEARCH_HYPOTHESIS",
                "research_status":"REQUIRES_REVIEW","rationale":"Source-bounded rationale",
                "source_ids":["s2"],"safety_boundary":"No treatment claim"
            }],
            "sources":[{
                "source_id":"s2","title":"Source two","url":"https://example.org/new-source",
                "publisher":"Example publisher","source_type":"GOVERNMENT_CLINICAL_EVIDENCE",
                "accessed_on":"2026-12-14"
            }]
        });
        let result = validate_registry_extension(&base, &extension).unwrap();
        assert_eq!(result["status"], "REGISTRY_EXTENSION_STRUCTURALLY_VALID_PENDING_HUMAN_REVIEW");
        assert_eq!(result["new_disease_count"], 1);
        assert_eq!(result["persisted_to_canonical_registry"], false);
        let mut unsafe_extension = extension.clone();
        unsafe_extension["diseases"][0]["review_status"] = json!("SOURCE_BACKED_INITIAL_REGISTRY_ENTRY");
        assert!(validate_registry_extension(&base, &unsafe_extension).unwrap_err().contains("PENDING_HUMAN_SOURCE_REVIEW"));
    }

    #[test]
    fn translational_pipeline_blocks_skipped_stages_and_requires_evidence_for_authorization() {
        let registry = json!({"targets":[{"target_id":"t1"}]});
        let skipped = json!({"target_id":"t1","stage_records":[
            {"stage":"ASSAY_QUALIFICATION","status":"AUTHORIZED","decision_actor":"reviewer","decision_rationale":"reviewed","evidence_ids":["ev1"]}
        ]});
        assert!(translational_pipeline(&skipped, &registry).unwrap_err().contains("before all preceding stages"));
        let missing_evidence = json!({"target_id":"t1","stage_records":[
            {"stage":"TARGET_VALIDATION","status":"AUTHORIZED","decision_actor":"reviewer","decision_rationale":"reviewed","evidence_ids":[]}
        ]});
        assert!(translational_pipeline(&missing_evidence, &registry).unwrap_err().contains("requires evidence_ids"));
    }

    #[test]
    fn translational_pipeline_returns_first_eligible_stage_without_executing() {
        let registry = json!({"targets":[{"target_id":"t1"}]});
        let plan = json!({"target_id":"t1","stage_records":[
            {"stage":"TARGET_VALIDATION","status":"AUTHORIZED","decision_actor":"human-reviewer","decision_rationale":"target evidence reviewed","evidence_ids":["ev1"]}
        ]});
        let result = translational_pipeline(&plan, &registry).unwrap();
        assert_eq!(result["next_eligible_stage"], "ASSAY_QUALIFICATION");
        assert_eq!(result["execution_performed"], false);
        assert_eq!(result["human_authority_required_before_execution"], true);
    }

    #[test]
    fn end_to_end_workspace_binds_grade_synthesis_and_human_gated_translation() {
        let registry_raw = include_str!("../corpus/disease_research_targets.json");
        let assessment: Value = serde_json::from_str(include_str!("../tests/fixtures/grade-synthetic-assessment.json")).unwrap();
        let mut excerpt_ids = BTreeSet::new();
        fn collect(value: &Value, ids: &mut BTreeSet<String>) {
            match value {
                Value::Object(map) => {
                    for (key, child) in map {
                        if key == "evidence_excerpt_ids" || key == "overall_evidence_excerpt_ids" {
                            if let Some(rows) = child.as_array() {
                                for row in rows {
                                    if let Some(id) = row.as_str() { ids.insert(id.to_string()); }
                                }
                            }
                        }
                        collect(child, ids);
                    }
                }
                Value::Array(rows) => for row in rows { collect(row, ids); },
                _ => {}
            }
        }
        collect(&assessment, &mut excerpt_ids);
        let report = json!({
            "report_status": "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_PENDING_HUMAN_REVIEW",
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
            "fixture_marker": "SYNTHETIC_WORKSPACE_TEST_ONLY",
            "verified_excerpts": excerpt_ids.iter().map(|id| json!({
                "excerpt_id": id,
                "exact_text_sha256": "d".repeat(64),
                "exact_occurrences": 1,
                "match_status": "EXACT_TEXT_MATCHED_ONCE",
                "byte_start": 10,
                "byte_end_exclusive": 40
            })).collect::<Vec<_>>()
        });
        let input = json!({
            "schema_version": 1,
            "workspace_id": "workspace-polo-synthetic-test",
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
        });
        let report_raw = json!([report]).to_string();
        let output = build_clinical_research_workspace_json(
            &input.to_string(), registry_raw, &report_raw, true
        ).unwrap();
        assert_eq!(output["report_status"], "CLINICAL_RESEARCH_WORKSPACE_VALIDATED_WITH_SYNTHESIS");
        assert_eq!(output["appraisal"]["selected_appraisal_tool"], "GRADE");
        assert_eq!(output["meta_analysis"]["study_count"], 1);
        assert_eq!(output["meta_analysis"]["status"], "SINGLE_STUDY_NO_POOLING");
        assert_eq!(output["meta_analysis"]["prediction_interval_95"]["status"], "NOT_ESTIMABLE_FROM_ONE_STUDY");
        assert_eq!(output["meta_analysis"]["subgroup_analysis"]["status"], "NOT_REQUESTED");
        assert_eq!(output["meta_analysis"]["meta_regression"]["status"], "NOT_REQUESTED");
        assert_eq!(output["meta_analysis"]["publication_bias"]["tests"]["status"], "NOT_COMPUTED_FEWER_THAN_TEN_STUDIES");
        assert_eq!(output["meta_analysis"]["sensitivity_analysis"]["status"], "NOT_COMPUTED_FEWER_THAN_THREE_STUDIES");
        assert_eq!(output["appraisal"]["final_certainty"], "MODERATE");
        assert_eq!(output["translation_pipeline"]["next_eligible_stage"], "TARGET_VALIDATION");
        assert_eq!(output["clinical_recommendation_generated"], false);
        assert_eq!(output["treatment_or_experiment_execution_authorized"], false);
        assert_eq!(output["provenance_boundary"]["synthetic_source_override_used"], true);
        assert!(output["researcher_summary"].as_str().unwrap().contains("one study (no pooling)"));
        assert!(output["researcher_summary"].as_str().unwrap().contains("not clinical recommendations"));
        assert!(output["researcher_summary"].as_str().unwrap().contains("prediction interval not estimable from one study"));
        assert!(output["researcher_summary"].as_str().unwrap().contains("small-study effects tests withheld below ten studies"));
        assert_eq!(output["researcher_report"]["quantitative_synthesis"]["study_count"], 1);
        assert!(output["researcher_report"]["quantitative_synthesis"]["human_readable_diagnostics_summary"].as_str().unwrap().contains("subgroup analysis not requested"));
        assert_eq!(output["researcher_report"]["quantitative_synthesis"]["subgroup_analysis"]["status"], "NOT_REQUESTED");
        assert_eq!(output["researcher_report"]["quantitative_synthesis"]["meta_regression"]["status"], "NOT_REQUESTED");
        assert_eq!(output["researcher_report"]["quantitative_synthesis"]["publication_bias"]["tests"]["status"], "NOT_COMPUTED_FEWER_THAN_TEN_STUDIES");
        assert_eq!(output["researcher_report"]["translational_research"]["execution_performed"], false);
        assert!(build_clinical_research_workspace_json(
            &input.to_string(), registry_raw, &report_raw, false
        ).is_err());
    }

    #[test]
    fn current_disease_registry_passes_source_and_target_link_integrity() {
        let registry: Value = serde_json::from_str(include_str!("../corpus/disease_research_targets.json")).unwrap();
        let result = registry_counts(&registry).unwrap();
        assert_eq!(result["status"], "REGISTRY_REFERENTIAL_INTEGRITY_VALID");
        assert_eq!(result["disease_count"], 15);
        assert_eq!(result["target_count"], 21);
        assert_eq!(result["source_count"], 19);
    }
}

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type ParsedStudy = (String, String, String, f64, f64, u64);
const MIN_ASYMMETRY_STUDIES: usize = 10;

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn is_ratio(effect_measure: &str) -> bool {
    matches!(effect_measure, "RISK_RATIO" | "ODDS_RATIO" | "HAZARD_RATIO")
}

fn ln_gamma(z: f64) -> f64 {
    const C: [f64; 8] = [
        676.520_368_121_885_1, -1_259.139_216_722_402_8,
        771.323_428_777_653_1, -176.615_029_162_140_6,
        12.507_343_278_686_905, -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6, 1.505_632_735_149_311_6e-7,
    ];
    if z < 0.5 {
        return std::f64::consts::PI.ln()
            - (std::f64::consts::PI * z).sin().ln() - ln_gamma(1.0 - z);
    }
    let shifted = z - 1.0;
    let mut x = 0.999_999_999_999_809_9_f64;
    for (index, coefficient) in C.iter().enumerate() {
        x += coefficient / (shifted + index as f64 + 1.0);
    }
    let t = shifted + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln()
        + (shifted + 0.5) * t.ln() - t + x.ln()
}

fn beta_fraction(a: f64, b: f64, x: f64) -> f64 {
    const MAX_ITER: usize = 300;
    const EPS: f64 = 3.0e-14;
    const FLOOR: f64 = 1.0e-300;
    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < FLOOR { d = FLOOR; }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=MAX_ITER {
        let mf = m as f64;
        let m2 = 2.0 * mf;
        let mut aa = mf * (b - mf) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < FLOOR { d = FLOOR; }
        c = 1.0 + aa / c;
        if c.abs() < FLOOR { c = FLOOR; }
        d = 1.0 / d;
        h *= d * c;
        aa = -(a + mf) * (qab + mf) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < FLOOR { d = FLOOR; }
        c = 1.0 + aa / c;
        if c.abs() < FLOOR { c = FLOOR; }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() < EPS { break; }
    }
    h
}

fn regularized_beta(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0.0 { return 0.0; }
    if x >= 1.0 { return 1.0; }
    let log_bt = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b)
        + a * x.ln() + b * (1.0 - x).ln();
    let bt = log_bt.exp();
    let value = if x < (a + 1.0) / (a + b + 2.0) {
        bt * beta_fraction(a, b, x) / a
    } else {
        1.0 - bt * beta_fraction(b, a, 1.0 - x) / b
    };
    value.clamp(0.0, 1.0)
}

fn regularized_gamma_q(a: f64, x: f64) -> f64 {
    const MAX_ITER: usize = 400;
    const EPS: f64 = 2.0e-14;
    const FLOOR: f64 = 1.0e-300;
    if a <= 0.0 || x < 0.0 || !a.is_finite() || !x.is_finite() { return f64::NAN; }
    if x == 0.0 { return 1.0; }
    let factor = (-x + a * x.ln() - ln_gamma(a)).exp();
    if x < a + 1.0 {
        let mut ap = a;
        let mut term = 1.0 / a;
        let mut sum = term;
        for _ in 0..MAX_ITER {
            ap += 1.0;
            term *= x / ap;
            sum += term;
            if term.abs() <= sum.abs() * EPS { break; }
        }
        return (1.0 - sum * factor).clamp(0.0, 1.0);
    }
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / FLOOR;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..=MAX_ITER {
        let fi = i as f64;
        let an = -fi * (fi - a);
        b += 2.0;
        d = an * d + b;
        if d.abs() < FLOOR { d = FLOOR; }
        c = b + an / c;
        if c.abs() < FLOOR { c = FLOOR; }
        d = 1.0 / d;
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() < EPS { break; }
    }
    (factor * h).clamp(0.0, 1.0)
}

fn student_t_two_sided_p(t: f64, df: usize) -> f64 {
    if df == 0 || !t.is_finite() { return f64::NAN; }
    let df = df as f64;
    regularized_beta(df / (df + t * t), df / 2.0, 0.5)
}

pub(crate) fn student_t_critical_975(df: usize) -> f64 {
    if df == 0 { return f64::NAN; }
    let mut low = 0.0;
    let mut high = 1.0;
    while student_t_two_sided_p(high, df) > 0.05 && high < 1.0e12 {
        high *= 2.0;
    }
    for _ in 0..100 {
        let mid = (low + high) / 2.0;
        if student_t_two_sided_p(mid, df) > 0.05 { low = mid; } else { high = mid; }
    }
    (low + high) / 2.0
}

fn chi_square_upper_tail(statistic: f64, df: usize) -> f64 {
    if df == 0 || statistic < 0.0 || !statistic.is_finite() { return f64::NAN; }
    regularized_gamma_q(df as f64 / 2.0, statistic / 2.0)
}

fn f_upper_tail(statistic: f64, numerator_df: usize, denominator_df: usize) -> f64 {
    if numerator_df == 0 || denominator_df == 0 || statistic < 0.0 || !statistic.is_finite() {
        return f64::NAN;
    }
    let x = denominator_df as f64
        / (denominator_df as f64 + numerator_df as f64 * statistic);
    regularized_beta(x, denominator_df as f64 / 2.0, numerator_df as f64 / 2.0)
}

pub(crate) fn prediction_interval_95(
    study_count: usize,
    pooled: f64,
    tau_squared: f64,
    hartung_knapp_se: f64,
    effect_measure: &str,
) -> Result<(Value, Value), String> {
    if study_count == 1 {
        return Ok((json!({
            "status": "NOT_ESTIMABLE_FROM_ONE_STUDY",
            "reason": "Between-study variance cannot be estimated from one study."
        }), Value::Null));
    }
    if study_count < 5 {
        return Ok((json!({
            "status": "NOT_REPORTED_FEWER_THAN_FIVE_STUDIES",
            "study_count": study_count,
            "minimum_studies_for_prediction_interval": 5,
            "reason": "Prediction intervals can be misleading when few studies inform the between-study variance."
        }), Value::Null));
    }
    if !pooled.is_finite() || !tau_squared.is_finite() || tau_squared < 0.0
        || !hartung_knapp_se.is_finite() || hartung_knapp_se <= 0.0 {
        return Err("prediction interval requires finite pooled effect, non-negative tau-squared, and positive finite modified Hartung-Knapp standard error".into());
    }
    // Cochrane Handbook 6.5.1 (October 2026): with HKSJ confidence intervals,
    // the prediction interval uses t_(k-1) and SE_HKSJ, not a normal multiplier.
    let df = study_count - 1;
    let critical = student_t_critical_975(df);
    let prediction_se = (tau_squared + hartung_knapp_se.powi(2)).sqrt();
    let lower = pooled - critical * prediction_se;
    let upper = pooled + critical * prediction_se;
    if !critical.is_finite() || !prediction_se.is_finite() || !lower.is_finite() || !upper.is_finite() {
        return Err("prediction interval produced a non-finite value".into());
    }
    let (display_lower, display_upper, scale) = if is_ratio(effect_measure) {
        if lower < -700.0 || upper > 700.0 {
            return Err("prediction interval exceeds safe ratio exponentiation range".into());
        }
        (lower.exp(), upper.exp(), "RATIO_SCALE")
    } else {
        (lower, upper, "ORIGINAL_EFFECT_SCALE")
    };
    Ok((
        json!({
            "status": "HARTUNG_KNAPP_STUDENT_T_PREDICTION_INTERVAL_REPORTED",
            "method": "RANDOM_EFFECTS_HKSJ_T_K_MINUS_1",
            "degrees_of_freedom": df,
            "critical_value": critical,
            "lower_on_analysis_scale": lower,
            "upper_on_analysis_scale": upper,
            "prediction_standard_error": prediction_se,
            "tau_squared": tau_squared,
            "hartung_knapp_standard_error": hartung_knapp_se,
            "study_count_threshold": 5,
            "reference": "Cochrane Handbook v6.5.1 Technical Supplement to Chapter 10, updated October 2026"
        }),
        json!({"lower": display_lower, "upper": display_upper, "scale": scale}),
    ))
}

struct MatrixFit {
    beta: Vec<f64>,
    covariance: Vec<Vec<f64>>,
    residual_q: f64,
    inverse_xtwx: Vec<Vec<f64>>,
}

fn invert_matrix(matrix: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = matrix.len();
    if n == 0 || matrix.iter().any(|row| row.len() != n) { return None; }
    let scale = matrix.iter().flatten().map(|value| value.abs()).fold(0.0_f64, f64::max);
    if !scale.is_finite() || scale == 0.0 { return None; }
    let mut augmented = vec![vec![0.0; 2 * n]; n];
    for i in 0..n {
        for j in 0..n { augmented[i][j] = matrix[i][j]; }
        augmented[i][n + i] = 1.0;
    }
    for column in 0..n {
        let pivot = (column..n).max_by(|a, b| {
            augmented[*a][column].abs().total_cmp(&augmented[*b][column].abs())
        })?;
        if augmented[pivot][column].abs() <= 1.0e-12 * scale { return None; }
        augmented.swap(column, pivot);
        let divisor = augmented[column][column];
        for j in 0..(2 * n) { augmented[column][j] /= divisor; }
        for row in 0..n {
            if row == column { continue; }
            let factor = augmented[row][column];
            for j in 0..(2 * n) {
                augmented[row][j] -= factor * augmented[column][j];
            }
        }
    }
    let inverse = augmented.iter().map(|row| row[n..].to_vec()).collect::<Vec<_>>();
    if inverse.iter().flatten().all(|value| value.is_finite()) { Some(inverse) } else { None }
}

fn weighted_fit(x: &[Vec<f64>], y: &[f64], weights: &[f64], scale: f64) -> Result<MatrixFit, String> {
    if x.is_empty() || x.len() != y.len() || y.len() != weights.len() {
        return Err("weighted regression dimensions do not agree".into());
    }
    let p = x[0].len();
    if p == 0 || x.iter().any(|row| row.len() != p) {
        return Err("weighted regression design matrix is empty or ragged".into());
    }
    let mut xtwx = vec![vec![0.0; p]; p];
    let mut xtwy = vec![0.0; p];
    for i in 0..x.len() {
        if !weights[i].is_finite() || weights[i] <= 0.0 || !y[i].is_finite() {
            return Err("weighted regression requires finite outcomes and positive finite weights".into());
        }
        for a in 0..p {
            xtwy[a] += x[i][a] * weights[i] * y[i];
            for b in 0..p { xtwx[a][b] += x[i][a] * weights[i] * x[i][b]; }
        }
    }
    let inverse = invert_matrix(&xtwx)
        .ok_or_else(|| "weighted regression design is singular or numerically unstable".to_string())?;
    let beta = (0..p).map(|i| {
        (0..p).map(|j| inverse[i][j] * xtwy[j]).sum::<f64>()
    }).collect::<Vec<_>>();
    let residual_q = (0..x.len()).map(|i| {
        let fitted = (0..p).map(|j| x[i][j] * beta[j]).sum::<f64>();
        weights[i] * (y[i] - fitted).powi(2)
    }).sum::<f64>();
    let covariance: Vec<Vec<f64>> = inverse.iter()
        .map(|row| row.iter().map(|v| v * scale).collect())
        .collect();
    if beta.iter().any(|v| !v.is_finite()) || !residual_q.is_finite()
        || covariance.iter().flatten().any(|v| !v.is_finite()) {
        return Err("weighted regression produced non-finite estimates".into());
    }
    Ok(MatrixFit { beta, covariance, residual_q, inverse_xtwx: inverse })
}

#[derive(Clone)]
struct GroupFit {
    label: String,
    count: usize,
    estimate: f64,
    se: f64,
    hk_se: Option<f64>,
    interaction_se: f64,
    lower: f64,
    upper: f64,
    tau_squared: f64,
    confidence_interval_method: String,
}

fn random_effects_group(label: &str, rows: &[&ParsedStudy]) -> Result<GroupFit, String> {
    if rows.is_empty() { return Err("subgroup must contain at least one study".into()); }
    if rows.len() == 1 {
        let row = rows[0];
        let lower = row.3 - 1.96 * row.4;
        let upper = row.3 + 1.96 * row.4;
        if !lower.is_finite() || !upper.is_finite() {
            return Err("single-study subgroup interval is non-finite".into());
        }
        return Ok(GroupFit {
            label: label.to_string(), count: 1, estimate: row.3,
            se: row.4, hk_se: None, interaction_se: row.4, lower, upper, tau_squared: 0.0,
            confidence_interval_method: "WALD_SINGLE_STUDY".into()
        });
    }
    let fixed_w = rows.iter().map(|row| 1.0 / row.4.powi(2)).collect::<Vec<_>>();
    let sum_w = fixed_w.iter().sum::<f64>();
    if !sum_w.is_finite() || sum_w <= 0.0 { return Err("subgroup fixed-effect weights are invalid".into()); }
    let fixed_mean = rows.iter().zip(&fixed_w)
        .map(|(row, w)| row.3 * w).sum::<f64>() / sum_w;
    let q = rows.iter().zip(&fixed_w)
        .map(|(row, w)| w * (row.3 - fixed_mean).powi(2)).sum::<f64>();
    let df = rows.len() - 1;
    let c = sum_w - fixed_w.iter().map(|w| w.powi(2)).sum::<f64>() / sum_w;
    let tau_squared = if c > 0.0 { ((q - df as f64) / c).max(0.0) } else { 0.0 };
    let random_w = rows.iter().map(|row| 1.0 / (row.4.powi(2) + tau_squared)).collect::<Vec<_>>();
    let random_sum = random_w.iter().sum::<f64>();
    if !random_sum.is_finite() || random_sum <= 0.0 || !tau_squared.is_finite() {
        return Err("subgroup random-effects weights are invalid".into());
    }
    let estimate = rows.iter().zip(&random_w)
        .map(|(row, w)| row.3 * w).sum::<f64>() / random_sum;
    let se = (1.0 / random_sum).sqrt();
    let q_random = rows.iter().zip(&random_w)
        .map(|(row, w)| w * (row.3 - estimate).powi(2)).sum::<f64>();
    let hk_scale = (q_random / df as f64).max(1.0);
    let hk_se = (hk_scale / random_sum).sqrt();
    let critical = student_t_critical_975(df);
    let lower = estimate - critical * hk_se;
    let upper = estimate + critical * hk_se;
    if !estimate.is_finite() || !se.is_finite() || !hk_se.is_finite()
        || !lower.is_finite() || !upper.is_finite() {
        return Err("subgroup pooled estimate is non-finite".into());
    }
    Ok(GroupFit {
        label: label.to_string(), count: rows.len(), estimate, se, hk_se: Some(hk_se),
        interaction_se: hk_se, lower, upper, tau_squared,
        confidence_interval_method: "MODIFIED_HARTUNG_KNAPP_STUDENT_T".into()
    })
}

pub(crate) fn subgroup_analysis(
    analysis: &Value,
    parsed: &[ParsedStudy],
    effect_measure: &str,
) -> Result<Value, String> {
    let Some(config) = analysis.get("subgroup_analysis") else {
        return Ok(json!({"status":"NOT_REQUESTED","groups":[],"between_subgroup_test":null}));
    };
    if config.get("pre_specified").and_then(Value::as_bool) != Some(true) {
        return Err("subgroup_analysis requires pre_specified=true".into());
    }
    let protocol = required_text(config, "protocol_reference", "subgroup_analysis")?;
    let variable = required_text(config, "variable", "subgroup_analysis")?;
    let minimum = match config.get("minimum_studies_per_group") {
        None => 2usize,
        Some(value) => value.as_u64()
            .ok_or_else(|| "minimum_studies_per_group must be an unsigned integer".to_string())? as usize,
    };
    if minimum < 1 || minimum > 1000 {
        return Err("minimum_studies_per_group must be between 1 and 1000".into());
    }
    let studies = analysis.get("studies").and_then(Value::as_array)
        .ok_or_else(|| "subgroup_analysis requires studies array".to_string())?;
    if studies.len() != parsed.len() { return Err("subgroup rows do not match validated study rows".into()); }
    let mut groups: BTreeMap<String, Vec<&ParsedStudy>> = BTreeMap::new();
    for (study, parsed_row) in studies.iter().zip(parsed) {
        let group = study.get("subgroups").and_then(|v| v.get(variable))
            .and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty())
            .ok_or_else(|| format!("study {} requires subgroups.{variable}", parsed_row.0))?;
        groups.entry(group.to_string()).or_default().push(parsed_row);
    }
    if groups.len() < 2 { return Err("subgroup analysis requires at least two distinct groups".into()); }
    let too_small = groups.iter().filter(|(_, rows)| rows.len() < minimum)
        .map(|(label, rows)| json!({"group":label,"study_count":rows.len(),"minimum":minimum})).collect::<Vec<_>>();
    if !too_small.is_empty() {
        return Ok(json!({
            "status":"NOT_COMPUTED_GROUP_BELOW_PRE_SPECIFIED_MINIMUM",
            "protocol_reference":protocol,
            "variable":variable,
            "groups_with_insufficient_studies":too_small,
            "between_subgroup_test":null,
            "human_review_required":true
        }));
    }
    let mut fits = Vec::new();
    for (label, rows) in &groups { fits.push(random_effects_group(label, rows)?); }
    // Cochrane's Q-interaction compares subgroup summary effects, weighted by
    // the inverse variance of each subgroup summary; HKSJ SE is used here.
    let weights = fits.iter().map(|fit| 1.0 / fit.interaction_se.powi(2)).collect::<Vec<_>>();
    let sum_w = weights.iter().sum::<f64>();
    let overall = fits.iter().zip(&weights).map(|(fit, w)| fit.estimate * w).sum::<f64>() / sum_w;
    let q_interaction = fits.iter().zip(&weights)
        .map(|(fit, w)| w * (fit.estimate - overall).powi(2)).sum::<f64>();
    let df = fits.len() - 1;
    let p_value = chi_square_upper_tail(q_interaction, df);
    let i_squared = if q_interaction > 0.0 {
        (100.0 * (q_interaction - df as f64) / q_interaction).max(0.0)
    } else { 0.0 };
    if !q_interaction.is_finite() || !p_value.is_finite() {
        return Err("subgroup interaction test produced a non-finite result".into());
    }
    let groups_report = fits.iter().map(|fit| {
        let display = if is_ratio(effect_measure) {
            if fit.lower < -700.0 || fit.upper > 700.0 {
                return Err("subgroup ratio interval exceeds safe exponentiation range".to_string());
            }
            json!({"estimate":fit.estimate.exp(),"confidence_interval_95":{"lower":fit.lower.exp(),"upper":fit.upper.exp()},"scale":"RATIO_SCALE"})
        } else {
            json!({"estimate":fit.estimate,"confidence_interval_95":{"lower":fit.lower,"upper":fit.upper},"scale":"ORIGINAL_EFFECT_SCALE"})
        };
        Ok(json!({
            "group":fit.label,"study_count":fit.count,
            "pooled_effect_on_analysis_scale":fit.estimate,
            "standard_error":fit.se,
            "modified_hartung_knapp_standard_error":fit.hk_se,
            "standard_error_used_for_interaction_test":fit.interaction_se,
            "confidence_interval_95_on_analysis_scale":{"lower":fit.lower,"upper":fit.upper},
            "confidence_interval_method":fit.confidence_interval_method,
            "subgroup_status":if fit.count==1{"SINGLE_STUDY_NO_POOLING"}else{"RANDOM_EFFECTS_SUBGROUP_META_ANALYSIS"},
            "display_effect":display,"tau_squared":fit.tau_squared
        }))
    }).collect::<Result<Vec<_>,String>>()?;
    Ok(json!({
        "status":"PRE_SPECIFIED_SUBGROUP_ANALYSIS_COMPUTED",
        "protocol_reference":protocol,"variable":variable,
        "minimum_studies_per_group":minimum,
        "groups":groups_report,
        "between_subgroup_test":{
            "method":"COCHRAN_Q_INTERACTION_ACROSS_SUBGROUP_SUMMARIES",
            "statistic":q_interaction,"degrees_of_freedom":df,
            "p_value":p_value,"i_squared_percent":i_squared
        },
        "interpretation":"The interaction test compares subgroup effects directly. Separate within-group significance tests do not establish an interaction. Study-level subgroup comparisons are observational and can be confounded.",
        "human_review_required":true,"grade_certainty_changed":false
    }))
}

pub(crate) fn meta_regression(analysis: &Value, parsed: &[ParsedStudy], effect_measure: &str) -> Result<Value,String> {
    let Some(config) = analysis.get("meta_regression") else {
        return Ok(json!({"status":"NOT_REQUESTED","coefficients":[],"overall_moderator_test":null}));
    };
    if config.get("pre_specified").and_then(Value::as_bool) != Some(true) {
        return Err("meta_regression requires pre_specified=true".into());
    }
    let protocol = required_text(config, "protocol_reference", "meta_regression")?;
    let moderators = config.get("moderators").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty()).ok_or("meta_regression requires moderators array")?;
    if moderators.len() > 3 { return Err("meta_regression supports at most three pre-specified moderator characteristics".into()); }
    let min_per_parameter = match config.get("minimum_studies_per_parameter") {
        None => 10usize,
        Some(value) => value.as_u64()
            .ok_or_else(|| "minimum_studies_per_parameter must be an unsigned integer".to_string())? as usize,
    };
    if min_per_parameter < 10 || min_per_parameter > 100 {
        return Err("minimum_studies_per_parameter must be between 10 and 100".into());
    }
    let studies = analysis.get("studies").and_then(Value::as_array)
        .ok_or_else(|| "meta_regression requires studies array".to_string())?;
    if studies.len() != parsed.len() { return Err("meta-regression rows do not match validated studies".into()); }
    let mut columns: Vec<(String,Vec<f64>)> = vec![("intercept".into(),vec![1.0;parsed.len()])];
    let mut coding = Vec::new();
    let mut names = BTreeSet::new();
    for moderator in moderators {
        let name = required_text(moderator,"name","meta_regression moderator")?;
        let kind = required_text(moderator,"type",name)?;
        if !names.insert(name.to_string()) { return Err(format!("duplicate meta-regression moderator {name}")); }
        let raw = studies.iter().zip(parsed).map(|(study,row)| {
            study.get("moderators").and_then(|v|v.get(name)).cloned()
                .ok_or_else(||format!("study {} requires moderators.{name}",row.0))
        }).collect::<Result<Vec<_>,_>>()?;
        match kind {
            "CONTINUOUS" => {
                let values=raw.iter().map(|v|v.as_f64().filter(|n|n.is_finite())
                    .ok_or_else(||format!("continuous moderator {name} requires finite numbers")))
                    .collect::<Result<Vec<_>,_>>()?;
                let center=values.iter().sum::<f64>()/values.len() as f64;
                columns.push((format!("{name} (per input unit; centered)"),values.iter().map(|v|v-center).collect()));
                coding.push(json!({"name":name,"type":"CONTINUOUS","center_value":center,"unit":moderator.get("unit").and_then(Value::as_str).unwrap_or("UNSPECIFIED")}));
            }
            "CATEGORICAL" => {
                let values=raw.iter().map(|v|v.as_str().map(str::trim).filter(|s|!s.is_empty()).map(str::to_string)
                    .ok_or_else(||format!("categorical moderator {name} requires non-empty strings")))
                    .collect::<Result<Vec<_>,_>>()?;
                let levels=values.iter().cloned().collect::<BTreeSet<_>>();
                if levels.len()<2 || levels.len()>8 { return Err(format!("categorical moderator {name} needs 2-8 observed levels")); }
                let reference=levels.iter().next().cloned().unwrap();
                for level in levels.iter().filter(|level| **level != reference) {
                    columns.push((format!("{name}={level} vs {reference}"),values.iter().map(|v|if v==level{1.0}else{0.0}).collect()));
                }
                coding.push(json!({"name":name,"type":"CATEGORICAL","reference_level":reference,"observed_levels":levels.into_iter().collect::<Vec<_>>()}));
            }
            _=>return Err(format!("moderator {name} type must be CONTINUOUS or CATEGORICAL"))
        }
    }
    let predictor_count=columns.len()-1;
    if predictor_count>6 { return Err("meta_regression expands to more than six moderator parameters".into()); }
    let p=columns.len();
    let minimum_required=min_per_parameter*predictor_count.max(1);
    if parsed.len()<minimum_required || parsed.len()<=p {
        return Ok(json!({
            "status":"NOT_COMPUTED_INSUFFICIENT_STUDIES_PER_PARAMETER",
            "study_count":parsed.len(),"predictor_parameter_count":predictor_count,
            "minimum_studies_per_parameter":min_per_parameter,
            "minimum_required_studies":minimum_required,
            "moderator_coding":coding,"coefficients":[],"overall_moderator_test":null
        }));
    }
    let x=(0..parsed.len()).map(|i|columns.iter().map(|col|col.1[i]).collect::<Vec<_>>()).collect::<Vec<_>>();
    let y=parsed.iter().map(|row|row.3).collect::<Vec<_>>();
    let fixed_weights=parsed.iter().map(|row|1.0/row.4.powi(2)).collect::<Vec<_>>();
    let fixed_fit=weighted_fit(&x,&y,&fixed_weights,1.0)?;
    let residual_df=parsed.len()-p;
    // Generalized DerSimonian-Laird method-of-moments estimator for a
    // meta-regression: (Q_E - residual df) / [tr(W)-tr((X'WX)^-1 X'W^2X)].
    let mut xtw2x=vec![vec![0.0;p];p];
    for i in 0..parsed.len() {
        for a in 0..p { for b in 0..p {
            xtw2x[a][b]+=x[i][a]*x[i][b]*fixed_weights[i].powi(2);
        }}
    }
    let trace_product=(0..p).map(|a|(0..p).map(|b|fixed_fit.inverse_xtwx[a][b]*xtw2x[b][a]).sum::<f64>()).sum::<f64>();
    let c=fixed_weights.iter().sum::<f64>()-trace_product;
    let tau_squared=if c>0.0{((fixed_fit.residual_q-residual_df as f64)/c).max(0.0)}else{0.0};
    if !tau_squared.is_finite(){return Err("meta-regression tau-squared is non-finite".into());}
    let random_weights=parsed.iter().map(|row|1.0/(row.4.powi(2)+tau_squared)).collect::<Vec<_>>();
    let preliminary=weighted_fit(&x,&y,&random_weights,1.0)?;
    let hk_scale=(preliminary.residual_q/residual_df as f64).max(1.0);
    let fit=weighted_fit(&x,&y,&random_weights,hk_scale)?;
    let critical=student_t_critical_975(residual_df);
    let ratio=is_ratio(effect_measure);
    let mut coefficient_reports=Vec::new();
    for i in 0..p {
        let variance=fit.covariance[i][i];
        if !variance.is_finite()||variance<=0.0{return Err("meta-regression coefficient variance is invalid".into());}
        let se=variance.sqrt();
        let t=fit.beta[i]/se;
        let p_value=student_t_two_sided_p(t,residual_df);
        let lower=fit.beta[i]-critical*se;
        let upper=fit.beta[i]+critical*se;
        let display=if ratio{
            if lower < -700.0 || upper > 700.0{return Err("meta-regression ratio interval exceeds exponentiation range".into());}
            json!({"coefficient_ratio":fit.beta[i].exp(),"confidence_interval_95":{"lower":lower.exp(),"upper":upper.exp()},"scale":"RATIO_OF_RATIOS"})
        }else{json!({"coefficient":fit.beta[i],"confidence_interval_95":{"lower":lower,"upper":upper},"scale":"ORIGINAL_EFFECT_SCALE"})};
        coefficient_reports.push(json!({
            "term":columns[i].0,"coefficient_on_analysis_scale":fit.beta[i],
            "standard_error_modified_hartung_knapp":se,"degrees_of_freedom":residual_df,
            "t_statistic":t,"p_value_two_sided":p_value,
            "confidence_interval_95_on_analysis_scale":{"lower":lower,"upper":upper},
            "display_effect":display
        }));
    }
    let slope_cov=(1..p).map(|i|(1..p).map(|j|fit.covariance[i][j]).collect::<Vec<_>>()).collect::<Vec<_>>();
    let slope_inverse=invert_matrix(&slope_cov).ok_or("meta-regression moderator covariance is singular")?;
    let quadratic=(0..predictor_count).map(|i|(0..predictor_count)
        .map(|j|fit.beta[i+1]*slope_inverse[i][j]*fit.beta[j+1]).sum::<f64>()).sum::<f64>();
    let f_stat=quadratic/predictor_count as f64;
    let overall_p=f_upper_tail(f_stat,predictor_count,residual_df);
    if !f_stat.is_finite()||!overall_p.is_finite(){return Err("meta-regression omnibus moderator test is non-finite".into());}
    Ok(json!({
        "status":"RANDOM_EFFECTS_META_REGRESSION_COMPUTED",
        "method":"GENERALIZED_DER_SIMONIAN_LAIRD_RANDOM_EFFECTS_WLS_WITH_MODIFIED_KNAPP_HARTUNG_INFERENCE",
        "study_count":parsed.len(),"effect_measure":effect_measure,
        "tau_squared":tau_squared,"moderator_coding":coding,
        "coefficients":coefficient_reports,
        "residual_heterogeneity":{"q_residual":fit.residual_q,"degrees_of_freedom":residual_df,"modified_hartung_knapp_scale":hk_scale},
        "overall_moderator_test":{"method":"MODIFIED_KNAPP_HARTUNG_OMNIBUS_F_TEST","statistic":f_stat,"numerator_degrees_of_freedom":predictor_count,"denominator_degrees_of_freedom":residual_df,"p_value":overall_p},
        "protocol_reference":protocol,"pre_specified":true,
        "interpretation":"Study-level moderator associations are observational and vulnerable to ecological bias, confounding, model misspecification, and sparse-data instability. They do not establish individual-level effect modification or causality.",
        "human_review_required":true,"grade_certainty_changed":false
    }))
}

fn weighted_line(x:&[f64],y:&[f64],w:&[f64])->Result<(f64,f64,f64,f64,usize),String>{
    if x.len()!=y.len()||x.len()!=w.len()||x.len()<3{return Err("regression test requires at least three aligned studies".into());}
    let sw=w.iter().sum::<f64>();
    if !sw.is_finite()||sw<=0.0{return Err("regression test weights are invalid".into());}
    let mx=x.iter().zip(w).map(|(v,wt)|v*wt).sum::<f64>()/sw;
    let my=y.iter().zip(w).map(|(v,wt)|v*wt).sum::<f64>()/sw;
    let sxx=x.iter().zip(w).map(|(v,wt)|wt*(v-mx).powi(2)).sum::<f64>();
    if !sxx.is_finite()||sxx<=1e-14{return Err("regression test predictor has no usable variation".into());}
    let sxy=x.iter().zip(y).zip(w).map(|((a,b),wt)|wt*(a-mx)*(b-my)).sum::<f64>();
    let slope=sxy/sxx;
    let intercept=my-slope*mx;
    let rss=x.iter().zip(y).zip(w).map(|((a,b),wt)|wt*(b-intercept-slope*a).powi(2)).sum::<f64>();
    let df=x.len()-2;
    let phi=rss/df as f64;
    let slope_se=(phi/sxx).sqrt();
    let t=slope/slope_se;
    let p=student_t_two_sided_p(t,df);
    if !p.is_finite()||!slope_se.is_finite(){return Err("regression test yielded invalid inference".into());}
    Ok((slope,slope_se,t,p,df))
}

fn begg_tau_b(parsed:&[ParsedStudy])->Value{
    let n=parsed.len();
    if n<3{return json!({"status":"NOT_ESTIMABLE_FEWER_THAN_THREE_STUDIES"});}
    let weights=parsed.iter().map(|row|1.0/row.4.powi(2)).collect::<Vec<_>>();
    let weight_sum=weights.iter().sum::<f64>();
    if !weight_sum.is_finite()||weight_sum<=0.0{
        return json!({"status":"NOT_ESTIMABLE_INVALID_INVERSE_VARIANCE_WEIGHTS"});
    }
    let fixed_effect=parsed.iter().zip(&weights)
        .map(|(row,w)|row.3*w).sum::<f64>()/weight_sum;
    let mut standardized=Vec::with_capacity(n);
    let mut variances=Vec::with_capacity(n);
    for (row,weight) in parsed.iter().zip(&weights){
        let variance_star=row.4.powi(2)-1.0/weight_sum;
        if !variance_star.is_finite()||variance_star<=0.0{
            return json!({"status":"NOT_ESTIMABLE_STANDARDIZED_EFFECT_VARIANCE","study_id":row.0});
        }
        standardized.push((row.3-fixed_effect)/variance_star.sqrt());
        variances.push(row.4.powi(2));
    }
    let mut concordant: f64 = 0.0;
    let mut discordant: f64 = 0.0;
    let mut tie_x: f64 = 0.0;
    let mut tie_y: f64 = 0.0;
    let mut tx=BTreeMap::<u64,usize>::new();let mut ty=BTreeMap::<u64,usize>::new();
    for value in &standardized{*tx.entry(value.to_bits()).or_default()+=1;}
    for value in &variances{*ty.entry(value.to_bits()).or_default()+=1;}
    for i in 0..n{for j in (i+1)..n{
        let sx=(standardized[i]-standardized[j]).signum();
        let sy=(variances[i]-variances[j]).signum();
        if sx==0.0&&sy==0.0{continue;}
        if sx==0.0{tie_x+=1.0;}else if sy==0.0{tie_y+=1.0;}
        else if sx==sy{concordant+=1.0;}else{discordant+=1.0;}
    }}
    let pairs=concordant+discordant;
    let denominator=((pairs+tie_x)*(pairs+tie_y)).sqrt();
    if !denominator.is_finite()||denominator<=0.0{
        return json!({"status":"NOT_ESTIMABLE_ALL_TIED"});
    }
    let tau=(concordant-discordant)/denominator;
    let tie_sums=|values:&[f64]|{
        let mut counts=BTreeMap::<u64,usize>::new();
        for value in values{*counts.entry(value.to_bits()).or_default()+=1;}
        let mut s1=0.0;let mut s2=0.0;let mut s3=0.0;
        for count in counts.values(){let t=*count as f64;if t>1.0{
            s1+=t*(t-1.0)*(2.0*t+5.0);s2+=t*(t-1.0)*(t-2.0);s3+=t*(t-1.0);
        }}
        (s1,s2,s3)
    };
    let (x1,x2,x3)=tie_sums(&standardized);
    let (y1,y2,y3)=tie_sums(&variances);
    let nf=n as f64;
    let variance=(nf*(nf-1.0)*(2.0*nf+5.0)-x1-y1)/18.0
        +(x2*y2)/(9.0*nf*(nf-1.0)*(nf-2.0))
        +(x3*y3)/(2.0*nf*(nf-1.0));
    if !variance.is_finite()||variance<=0.0{
        return json!({"status":"NOT_ESTIMABLE_ZERO_VARIANCE"});
    }
    let s=concordant-discordant;
    let corrected=if s.abs()>1.0{s.signum()*(s.abs()-1.0)}else{0.0};
    let z=corrected/variance.sqrt();
    let p=chi_square_upper_tail(z*z,1);
    json!({
        "status":"COMPUTED",
        "method":"BEGG_MAZUMDAR_STANDARDIZED_EFFECT_VS_VARIANCE_KENDALL_TAU_B",
        "fixed_effect_center":fixed_effect,
        "kendall_tau_b":tau,
        "s_statistic":s,
        "z_continuity_corrected":z,
        "p_value_two_sided":p,
        "method_note":"Supplementary rank-correlation diagnostic; standardized effects are correlated with within-study variances and do not constitute a publication-bias verdict."
    })
}

fn binary_score_inputs(study:&Value,effect_measure:&str)->Option<(f64,f64,f64,f64)>{
    let data=study.get("binary_data")?;
    let a=data.get("treatment_events")?.as_f64()?;
    let n1=data.get("treatment_total")?.as_f64()?;
    let c=data.get("control_events")?.as_f64()?;
    let n2=data.get("control_total")?.as_f64()?;
    if ![a,n1,c,n2].iter().all(|v|v.is_finite() && v.fract()==0.0)||n1<=1.0||n2<=1.0||a<0.0||c<0.0||a>n1||c>n2{return None;}
    let b=n1-a;let d=n2-c;let n=n1+n2;
    let (z,v)=if effect_measure=="ODDS_RATIO"{
        ((a-(a+c)*n1/n)/n, n1*n2*(a+c)*(b+d)/(n*n*(n-1.0)))
    }else{
        (((a*n-(a+c)*n1)/(b+d).max(1e-12)), n1*n2*(a+c)/(n*(b+d).max(1e-12)))
    };
    if !z.is_finite()||!v.is_finite()||v<=0.0{None}else{Some((z,v,n1+n2,a+c))}
}

fn harbord_test(studies:&[Value],parsed:&[ParsedStudy],effect_measure:&str)->Value{
    let mut x=Vec::new();let mut y=Vec::new();let mut w=Vec::new();
    for (study,row) in studies.iter().zip(parsed){
        let Some((z,v,total,_))=binary_score_inputs(study,effect_measure) else {
            return json!({"status":"NOT_ESTIMABLE_MISSING_OR_INVALID_BINARY_COUNTS","required_fields":["binary_data.treatment_events","binary_data.treatment_total","binary_data.control_events","binary_data.control_total"]});
        };
        if (total - row.5 as f64).abs() > 1e-9 {
            return json!({"status":"NOT_ESTIMABLE_BINARY_TOTAL_DOES_NOT_MATCH_VALIDATED_SAMPLE_SIZE","study_id":row.0,"declared_sample_size":row.5,"binary_total":total});
        }
        // Traditional Harbord regression: Z/V on 1/sqrt(V), weighted by V.
        x.push(1.0/v.sqrt());y.push(z/v);w.push(v);
    }
    match weighted_line(&x,&y,&w){
        Ok((slope,se,t,p,df))=>json!({"status":"COMPUTED","method":"HARBORD_SCORE_REGRESSION","slope":slope,"standard_error":se,"t_statistic":t,"degrees_of_freedom":df,"p_value_two_sided":p}),
        Err(error)=>json!({"status":"NOT_ESTIMABLE","reason":error})
    }
}

fn peters_test(studies:&[Value],parsed:&[ParsedStudy])->Value{
    let mut x=Vec::new();let mut y=Vec::new();let mut w=Vec::new();
    for (study,row) in studies.iter().zip(parsed){
        let Some((_,_,n,events))=binary_score_inputs(study,"ODDS_RATIO") else{
            return json!({"status":"NOT_ESTIMABLE_MISSING_OR_INVALID_BINARY_COUNTS"});
        };
        if (n-row.5 as f64).abs()>1e-9 {
            return json!({"status":"NOT_ESTIMABLE_BINARY_TOTAL_DOES_NOT_MATCH_VALIDATED_SAMPLE_SIZE","study_id":row.0,"declared_sample_size":row.5,"binary_total":n});
        }
        let data=&study["binary_data"];
        let a=data["treatment_events"].as_f64().unwrap_or(0.0);
        let n1=data["treatment_total"].as_f64().unwrap_or(0.0);
        let c=data["control_events"].as_f64().unwrap_or(0.0);
        let n2=data["control_total"].as_f64().unwrap_or(0.0);
        let b=n1-a;let d=n2-c;
        let weight=(a+c)*(b+d)/n;
        if weight<=0.0||!weight.is_finite(){return json!({"status":"NOT_ESTIMABLE_ZERO_INFORMATION"});}
        x.push(1.0/n);y.push(row.3);w.push(weight);
        let _=events;
    }
    match weighted_line(&x,&y,&w){
        Ok((slope,se,t,p,df))=>json!({"status":"COMPUTED","method":"PETERS_WEIGHTED_LOG_ODDS_RATIO_ON_INVERSE_TOTAL_SAMPLE_SIZE","slope":slope,"standard_error":se,"t_statistic":t,"degrees_of_freedom":df,"p_value_two_sided":p}),
        Err(error)=>json!({"status":"NOT_ESTIMABLE","reason":error})
    }
}

fn deb_ray_fiv_survival_test(studies:&[Value],parsed:&[ParsedStudy])->Value{
    let mut x=Vec::new();let mut y=Vec::new();let mut weights=Vec::new();
    for (study,row) in studies.iter().zip(parsed){
        let events=study.get("survival_data").and_then(|v|v.get("total_events")).and_then(Value::as_u64);
        let Some(events)=events else{
            return json!({"status":"NOT_ESTIMABLE_MISSING_TOTAL_EVENT_COUNTS","required_field":"survival_data.total_events"});
        };
        if events==0 || events>row.5{
            return json!({"status":"NOT_ESTIMABLE_INVALID_TOTAL_EVENT_COUNT","study_id":row.0,"total_events":events,"validated_sample_size":row.5});
        }
        x.push(1.0/events as f64);
        y.push(row.3);
        weights.push(1.0/row.4.powi(2));
    }
    match weighted_line(&x,&y,&weights){
        Ok((slope,se,t,p,df))=>json!({
            "status":"COMPUTED",
            "method":"DEBRAY_RILEY_D_FIV_SURVIVAL_SMALL_STUDY_EFFECTS",
            "predictor":"INVERSE_TOTAL_EVENT_COUNT",
            "outcome":"LOG_HAZARD_RATIO",
            "weighting":"INVERSE_VARIANCE_OF_LOG_HAZARD_RATIO",
            "slope":slope,"standard_error":se,"t_statistic":t,
            "degrees_of_freedom":df,"p_value_two_sided":p
        }),
        Err(error)=>json!({"status":"NOT_ESTIMABLE","reason":error})
    }
}

fn small_study_effects(
    studies:&[Value],parsed:&[ParsedStudy],effect_measure:&str
)->Value{
    if parsed.len()<MIN_ASYMMETRY_STUDIES{
        return json!({"status":"NOT_COMPUTED_FEWER_THAN_TEN_STUDIES","study_count":parsed.len(),"minimum_studies":10,"tests":[]});
    }
    let variances=parsed.iter().map(|row|row.4.powi(2)).collect::<Vec<_>>();
    let min_var=variances.iter().copied().fold(f64::INFINITY,f64::min);
    let max_var=variances.iter().copied().fold(0.0_f64,f64::max);
    if min_var<=0.0||max_var/min_var<=4.0{
        return json!({"status":"NOT_APPLICABLE_SIMILAR_STUDY_PRECISION","study_count":parsed.len(),"variance_ratio":max_var/min_var,"tests":[]});
    }
    let begg=begg_tau_b(parsed);
    let begg_computed=begg["status"]=="COMPUTED";
    let studies_json=studies;
    let specific=match effect_measure{
        "MEAN_DIFFERENCE"=>{
            let x=parsed.iter().map(|row|row.4).collect::<Vec<_>>();
            let y=parsed.iter().map(|row|row.3).collect::<Vec<_>>();
            let w=parsed.iter().map(|row|1.0/row.4.powi(2)).collect::<Vec<_>>();
            match weighted_line(&x,&y,&w){
                Ok((slope,se,t,p,df))=>json!({"test":"EGGER_WEIGHTED_REGRESSION","status":"COMPUTED","slope_effect_on_se":slope,"standard_error":se,"t_statistic":t,"degrees_of_freedom":df,"p_value_two_sided":p}),
                Err(error)=>json!({"test":"EGGER_WEIGHTED_REGRESSION","status":"NOT_ESTIMABLE","reason":error})
            }
        }
        "STANDARDIZED_MEAN_DIFFERENCE"=>{
            let mut x=Vec::new();let mut y=Vec::new();let mut w=Vec::new();
            let mut missing=false;
            for (study,row) in studies_json.iter().zip(parsed){
                let group=study.get("group_sizes");
                let n1=group.and_then(|v|v.get("treatment_n")).and_then(Value::as_u64);
                let n2=group.and_then(|v|v.get("control_n")).and_then(Value::as_u64);
                let (Some(n1),Some(n2))=(n1,n2) else{missing=true;break;};
                if n1==0||n2==0||n1.saturating_add(n2)!=row.5{missing=true;break;}
                x.push((1.0/n1 as f64+1.0/n2 as f64).sqrt());
                y.push(row.3);w.push(1.0/row.4.powi(2));
            }
            if missing{json!({"test":"PUSTEJOVSKY_RODGERS","status":"NOT_ESTIMABLE_MISSING_GROUP_SIZES","required_fields":["group_sizes.treatment_n","group_sizes.control_n"]})}
            else{match weighted_line(&x,&y,&w){
                Ok((slope,se,t,p,df))=>json!({"test":"PUSTEJOVSKY_RODGERS_WEIGHTED_SMD_REGRESSION","status":"COMPUTED","slope":slope,"standard_error":se,"t_statistic":t,"degrees_of_freedom":df,"p_value_two_sided":p}),
                Err(error)=>json!({"test":"PUSTEJOVSKY_RODGERS","status":"NOT_ESTIMABLE","reason":error})
            }}
        }
        "ODDS_RATIO"|"RISK_RATIO"=>{
            let harbord=harbord_test(studies,parsed,effect_measure);
            let peters=if effect_measure=="ODDS_RATIO"{Some(peters_test(studies,parsed))}else{None};
            json!({"harbord":harbord,"peters":peters})
        }
        "HAZARD_RATIO"=>deb_ray_fiv_survival_test(studies,parsed),
        _=>json!({"status":"NO_VALIDATED_EFFECT_SPECIFIC_REGRESSION_TEST_FOR_THIS_INPUT_SCHEMA","effect_measure":effect_measure})
    };
    let effect_specific_computed=match effect_measure{
        "MEAN_DIFFERENCE"|"STANDARDIZED_MEAN_DIFFERENCE"|"HAZARD_RATIO" => specific["status"]=="COMPUTED",
        "RISK_RATIO" => specific["harbord"]["status"]=="COMPUTED",
        "ODDS_RATIO" => specific["harbord"]["status"]=="COMPUTED" && specific["peters"]["status"]=="COMPUTED",
        _ => false
    };
    let overall_status=if effect_specific_computed{
        "SMALL_STUDY_EFFECTS_ASSESSMENT_COMPLETED"
    }else if begg_computed{
        "SMALL_STUDY_EFFECTS_PARTIALLY_ASSESSED"
    }else{
        "SMALL_STUDY_EFFECTS_EFFECT_SPECIFIC_TESTS_NOT_ESTIMABLE"
    };
    json!({
        "status":overall_status,
        "label":"SMALL_STUDY_EFFECTS_ARE_NOT_PROOF_OF_PUBLICATION_BIAS",
        "study_count":parsed.len(),"study_variance_ratio":max_var/min_var,
        "begg_mazumdar":begg,"effect_specific_test":specific,
        "interpretation":"Funnel asymmetry can arise from non-reporting bias, true heterogeneity, methodological differences, chance, or artefacts. Non-significance does not exclude missing evidence. Interpret tests with funnel-plot inspection, protocol, registry searches, and ROB-ME assessment.",
        "human_review_required":true,"grade_certainty_changed":false
    })
}

pub(crate) fn publication_bias_assessment(studies:&[Value],parsed:&[ParsedStudy],effect_measure:&str)->Value{
    let points=parsed.iter().map(|row|json!({
        "study_id":row.0,"effect_on_analysis_scale":row.3,
        "standard_error":row.4,"precision":1.0/row.4
    })).collect::<Vec<_>>();
    let fixed_weights=parsed.iter().map(|row|1.0/row.4.powi(2)).collect::<Vec<_>>();
    let fixed_sum=fixed_weights.iter().sum::<f64>();
    let fixed_mean=if fixed_sum>0.0{
        parsed.iter().zip(&fixed_weights).map(|(row,w)|row.3*w).sum::<f64>()/fixed_sum
    }else{f64::NAN};
    let q=parsed.iter().zip(&fixed_weights).map(|(row,w)|w*(row.3-fixed_mean).powi(2)).sum::<f64>();
    let df=parsed.len().saturating_sub(1);
    let c=fixed_sum-fixed_weights.iter().map(|w|w.powi(2)).sum::<f64>()/fixed_sum.max(1e-300);
    let tau_squared=if df>0&&c>0.0{((q-df as f64)/c).max(0.0)}else{0.0};
    let random_weights=parsed.iter().map(|row|1.0/(row.4.powi(2)+tau_squared)).collect::<Vec<_>>();
    let random_sum=random_weights.iter().sum::<f64>();
    let funnel_center=if parsed.is_empty()||!random_sum.is_finite()||random_sum<=0.0{
        Value::Null
    }else{
        json!(parsed.iter().zip(&random_weights).map(|(row,w)|row.3*w).sum::<f64>()/random_sum)
    };
    // Contour-enhanced funnel regions use the null effect (0 on the
    // analysis scale), not the pooled estimate. The pooled estimate is
    // reported separately as a reference marker for the reviewer.
    let null_effect=0.0_f64;
    let mut contours=if funnel_center.is_some(){
        parsed.iter().map(|row|{
            let se=row.4;
            json!({
                "study_id":row.0,
                "standard_error":se,
                "90_percent":{"lower":null_effect-1.6448536269514722*se,"upper":null_effect+1.6448536269514722*se},
                "95_percent":{"lower":null_effect-1.959963984540054*se,"upper":null_effect+1.959963984540054*se},
                "99_percent":{"lower":null_effect-2.5758293035489004*se,"upper":null_effect+2.5758293035489004*se}
            })
        }).collect::<Vec<_>>()
    }else{Vec::new()};
    contours.sort_by(|left,right| {
        left["standard_error"].as_f64().unwrap_or(0.0)
            .total_cmp(&right["standard_error"].as_f64().unwrap_or(0.0))
    });
    let tests=small_study_effects(studies,parsed,effect_measure);
    json!({
        "status":tests["status"],
        "tests":tests,
        "funnel_plot":{
            "status":if parsed.len()>=3{"DATA_READY_FOR_RESEARCHER_PLOT"}else{"INSUFFICIENT_STUDIES_FOR_PLOT_INTERPRETATION"},
            "x_axis":"STUDY_EFFECT_ON_ANALYSIS_SCALE_LOG_SCALE_FOR_RATIO_MEASURES",
            "y_axis":"STANDARD_ERROR_INCREASING_DOWNWARD",
            "summary_effect_on_analysis_scale":funnel_center,
            "null_effect_on_analysis_scale":null_effect,
            "points":points,
            "contour_reference_lines":{
                "status":if parsed.len()>=2{"COMPUTED_90_95_99_PERCENT_CONTOURS"}else{"NOT_ESTIMABLE"},
                "method":"NORMAL_THEORETICAL_TEST_STATISTIC_CONTOURS_AROUND_NULL_EFFECT",
                "points":contours
            }
        },
        "risk_of_missing_evidence_assessment":"NOT_REPLACED_BY_ASYMMETRY_TESTS; use source registries and ROB-ME",
        "human_review_required":true,
        "grade_certainty_changed":false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(i:usize,effect:f64,se:f64)->ParsedStudy{
        (format!("study-{i}"),format!("result-{i}"),format!("source-{i}"),effect,se,100)
    }

    #[test]
    fn hksj_prediction_interval_uses_student_t_k_minus_one_and_hksj_se(){
        let (report,display)=prediction_interval_95(5,1.0,0.25,0.4,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"HARTUNG_KNAPP_STUDENT_T_PREDICTION_INTERVAL_REPORTED");
        assert_eq!(report["degrees_of_freedom"],4);
        assert!((report["critical_value"].as_f64().unwrap()-2.7764451051977987).abs()<1e-7);
        let half=report["upper_on_analysis_scale"].as_f64().unwrap()-1.0;
        assert!(half>2.776*0.4);
        assert_eq!(display["scale"],"ORIGINAL_EFFECT_SCALE");
        let (four,_)=prediction_interval_95(4,1.0,0.25,0.4,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(four["status"],"NOT_REPORTED_FEWER_THAN_FIVE_STUDIES");
        let (one,_)=prediction_interval_95(1,1.0,0.0,0.2,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(one["status"],"NOT_ESTIMABLE_FROM_ONE_STUDY");
    }

    #[test]
    fn ratio_prediction_interval_exponentiates_only_the_display_bounds(){
        let pooled=1.5_f64.ln();
        let (interval,display)=prediction_interval_95(8,pooled,0.16,0.12,"HAZARD_RATIO").unwrap();
        let lower=interval["lower_on_analysis_scale"].as_f64().unwrap();
        let upper=interval["upper_on_analysis_scale"].as_f64().unwrap();
        assert!((display["lower"].as_f64().unwrap()-lower.exp()).abs()<1e-12);
        assert!((display["upper"].as_f64().unwrap()-upper.exp()).abs()<1e-12);
        assert!(display["lower"].as_f64().unwrap()<display["upper"].as_f64().unwrap());
        assert_eq!(display["scale"],"RATIO_SCALE");
    }

    #[test]
    fn student_t_quantiles_and_tails_are_numerically_stable(){
        assert!((student_t_critical_975(1)-12.706204736).abs()<1e-6);
        assert!((student_t_critical_975(4)-2.776445105).abs()<1e-7);
        assert!((student_t_critical_975(30)-2.042272456).abs()<1e-6);
        assert!(student_t_critical_975(100)<student_t_critical_975(30));
        assert!(student_t_two_sided_p(0.0,10)>0.999999);
        assert!(chi_square_upper_tail(0.0,1)>0.999999);
    }

    #[test]
    fn subgroup_requires_prespecification_and_tests_interaction(){
        let parsed=vec![row(1,1.0,0.5),row(2,1.2,0.5),row(3,2.0,0.5),row(4,2.2,0.5)];
        let analysis=json!({
            "studies":[
                {"subgroups":{"stage":"EARLY"}},{"subgroups":{"stage":"EARLY"}},
                {"subgroups":{"stage":"LATE"}},{"subgroups":{"stage":"LATE"}}
            ],
            "subgroup_analysis":{"pre_specified":true,"protocol_reference":"PROTOCOL-4.2","variable":"stage","minimum_studies_per_group":2}
        });
        let report=subgroup_analysis(&analysis,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"PRE_SPECIFIED_SUBGROUP_ANALYSIS_COMPUTED");
        assert_eq!(report["groups"].as_array().unwrap().len(),2);
        assert_eq!(report["between_subgroup_test"]["degrees_of_freedom"],1);
        assert!(report["between_subgroup_test"]["p_value"].as_f64().unwrap()<0.05);
        assert_eq!(report["grade_certainty_changed"],false);
        let unplanned=json!({"studies":[],"subgroup_analysis":{"pre_specified":false,"variable":"stage"}});
        assert!(subgroup_analysis(&unplanned,&parsed,"MEAN_DIFFERENCE").unwrap_err().contains("pre_specified=true"));
    }

    #[test]
    fn meta_regression_recovers_continuous_moderator_slope_with_hksj(){
        let mut parsed=Vec::new();let mut studies=Vec::new();
        for i in 0..20{
            let x=i as f64;
            parsed.push(row(i,2.0+0.5*x,0.5));
            studies.push(json!({"moderators":{"age_mean":x}}));
        }
        let analysis=json!({
            "studies":studies,
            "meta_regression":{"pre_specified":true,"protocol_reference":"PROTOCOL-5","moderators":[{"name":"age_mean","type":"CONTINUOUS","unit":"years"}]}
        });
        let report=meta_regression(&analysis,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"RANDOM_EFFECTS_META_REGRESSION_COMPUTED");
        let coefficient=report["coefficients"].as_array().unwrap().iter()
            .find(|row|row["term"].as_str().unwrap().contains("age_mean")).unwrap();
        assert!((coefficient["coefficient_on_analysis_scale"].as_f64().unwrap()-0.5).abs()<1e-8);
        assert!(report["overall_moderator_test"]["p_value"].as_f64().unwrap()<1e-10);
        assert_eq!(report["grade_certainty_changed"],false);
    }

    #[test]
    fn categorical_meta_regression_uses_deterministic_reference_level(){
        let mut parsed=Vec::new();let mut studies=Vec::new();
        for i in 0..30usize{
            let group=match i/10{0=>"A",1=>"B",_=>"C"};
            let within=(i%10) as f64;
            let base=match group{"A"=>1.0,"B"=>2.0,_=>3.0};
            let effect=base+0.01*within;
            parsed.push(row(i,effect,0.4));
            studies.push(json!({"moderators":{"treatment_class":group}}));
        }
        let analysis=json!({
            "studies":studies,
            "meta_regression":{
                "pre_specified":true,"protocol_reference":"PROTOCOL-CATEGORICAL",
                "moderators":[{"name":"treatment_class","type":"CATEGORICAL"}]
            }
        });
        let report=meta_regression(&analysis,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"RANDOM_EFFECTS_META_REGRESSION_COMPUTED");
        assert_eq!(report["moderator_coding"][0]["reference_level"],"A");
        let terms=report["coefficients"].as_array().unwrap();
        assert_eq!(terms.len(),3);
        assert!(terms.iter().any(|v|v["term"]=="treatment_class=B vs A"));
        assert!(terms.iter().any(|v|v["term"]=="treatment_class=C vs A"));
    }

    #[test]
    fn subgroup_analysis_withholds_groups_below_declared_minimum(){
        let parsed=vec![row(1,1.0,0.5),row(2,1.2,0.5),row(3,2.0,0.5)];
        let analysis=json!({
            "studies":[
                {"subgroups":{"stage":"A"}},{"subgroups":{"stage":"A"}},
                {"subgroups":{"stage":"B"}}
            ],
            "subgroup_analysis":{"pre_specified":true,"protocol_reference":"P","variable":"stage","minimum_studies_per_group":2}
        });
        let report=subgroup_analysis(&analysis,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"NOT_COMPUTED_GROUP_BELOW_PRE_SPECIFIED_MINIMUM");
        assert_eq!(report["between_subgroup_test"],Value::Null);
        let one_allowed=json!({
            "studies":[
                {"subgroups":{"stage":"A"}},{"subgroups":{"stage":"A"}},
                {"subgroups":{"stage":"B"}}
            ],
            "subgroup_analysis":{"pre_specified":true,"protocol_reference":"P","variable":"stage","minimum_studies_per_group":1}
        });
        let one_report=subgroup_analysis(&one_allowed,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(one_report["status"],"PRE_SPECIFIED_SUBGROUP_ANALYSIS_COMPUTED");
        let singleton=one_report["groups"].as_array().unwrap().iter().find(|g|g["group"]=="B").unwrap();
        assert_eq!(singleton["subgroup_status"],"SINGLE_STUDY_NO_POOLING");
        assert_eq!(singleton["confidence_interval_method"],"WALD_SINGLE_STUDY");
    }

    #[test]
    fn meta_regression_withholds_underpowered_or_singular_models(){
        let parsed=(0..9).map(|i|row(i,i as f64,0.3)).collect::<Vec<_>>();
        let studies=(0..9).map(|i|json!({"moderators":{"dose":i}})).collect::<Vec<_>>();
        let under=json!({"studies":studies,"meta_regression":{"pre_specified":true,"protocol_reference":"P","moderators":[{"name":"dose","type":"CONTINUOUS"}]}});
        let report=meta_regression(&under,&parsed,"MEAN_DIFFERENCE").unwrap();
        assert_eq!(report["status"],"NOT_COMPUTED_INSUFFICIENT_STUDIES_PER_PARAMETER");

        let parsed_many=(0..20).map(|i|row(i,i as f64,0.3)).collect::<Vec<_>>();
        let duplicate_studies=(0..20).map(|i|json!({"moderators":{"dose_a":i as f64,"dose_b":i as f64}})).collect::<Vec<_>>();
        let singular=json!({
            "studies":duplicate_studies,
            "meta_regression":{"pre_specified":true,"protocol_reference":"P","moderators":[
                {"name":"dose_a","type":"CONTINUOUS"},{"name":"dose_b","type":"CONTINUOUS"}
            ]}
        });
        assert!(meta_regression(&singular,&parsed_many,"MEAN_DIFFERENCE").unwrap_err().contains("singular"));
    }

    #[test]
    fn subgroup_and_meta_regression_reject_malformed_thresholds(){
        let parsed=vec![row(1,1.0,0.5),row(2,1.2,0.4),row(3,2.0,0.3),row(4,2.2,0.2)];
        let subgroup=json!({
            "studies":[
                {"subgroups":{"stage":"A"}},{"subgroups":{"stage":"A"}},
                {"subgroups":{"stage":"B"}},{"subgroups":{"stage":"B"}}
            ],
            "subgroup_analysis":{"pre_specified":true,"protocol_reference":"P","variable":"stage","minimum_studies_per_group":2.5}
        });
        assert!(subgroup_analysis(&subgroup,&parsed,"MEAN_DIFFERENCE").unwrap_err().contains("unsigned integer"));
        let regression=json!({
            "studies":[
                {"moderators":{"dose":1}},{"moderators":{"dose":2}},
                {"moderators":{"dose":3}},{"moderators":{"dose":4}}
            ],
            "meta_regression":{"pre_specified":true,"protocol_reference":"P","minimum_studies_per_parameter":"ten","moderators":[{"name":"dose","type":"CONTINUOUS"}]}
        });
        assert!(meta_regression(&regression,&parsed, "MEAN_DIFFERENCE").unwrap_err().contains("unsigned integer"));
    }

    #[test]
    fn begg_mazumdar_uses_standardized_effects_and_study_variances(){
        let parsed=(0..10).map(|i|{
            let se=0.1+i as f64*0.04;
            row(i,0.2+i as f64*0.13,se)
        }).collect::<Vec<_>>();
        let report=begg_tau_b(&parsed);
        assert_eq!(report["status"],"COMPUTED");
        assert_eq!(report["method"],"BEGG_MAZUMDAR_STANDARDIZED_EFFECT_VS_VARIANCE_KENDALL_TAU_B");
        assert!(report["fixed_effect_center"].as_f64().is_some());
        assert!(report["p_value_two_sided"].as_f64().unwrap().is_finite());
    }

    #[test]
    fn similar_precision_withholds_small_study_asymmetry_tests(){
        let parsed=(0..10).map(|i|row(i,i as f64*0.1,0.2+i as f64*0.001)).collect::<Vec<_>>();
        let studies=(0..10).map(|_|json!({})).collect::<Vec<_>>();
        let report=publication_bias_assessment(&studies,&parsed,"MEAN_DIFFERENCE");
        assert_eq!(report["tests"]["status"],"NOT_APPLICABLE_SIMILAR_STUDY_PRECISION");
        assert!(report["tests"]["variance_ratio"].as_f64().unwrap()<=4.0);
    }

    #[test]
    fn publication_bias_withholds_small_k_and_outputs_effect_specific_test(){
        let nine=(0..9).map(|i|row(i,i as f64*0.3,0.1+i as f64*0.04)).collect::<Vec<_>>();
        let nine_studies=(0..9).map(|_|json!({})).collect::<Vec<_>>();
        assert_eq!(publication_bias_assessment(&nine_studies,&nine,"MEAN_DIFFERENCE")["status"],"NOT_COMPUTED_FEWER_THAN_TEN_STUDIES");
        let ten=(0..10).map(|i|row(i,i as f64*0.25,0.1+i as f64*0.08)).collect::<Vec<_>>();
        let studies=(0..10).map(|_|json!({})).collect::<Vec<_>>();
        let report=publication_bias_assessment(&studies,&ten,"MEAN_DIFFERENCE");
        assert_eq!(report["tests"]["status"],"SMALL_STUDY_EFFECTS_ASSESSMENT_COMPLETED");
        assert_eq!(report["tests"]["effect_specific_test"]["test"],"EGGER_WEIGHTED_REGRESSION");
        assert_eq!(report["funnel_plot"]["points"].as_array().unwrap().len(),10);
    }

    #[test]
    fn harbord_and_peters_tests_execute_on_validated_binary_counts(){
        let mut parsed=Vec::new();let mut studies=Vec::new();
        for i in 0..10usize{
            let n1=40+30*i;let n2=45+28*i;
            let a=(n1 as f64*0.30).round() as usize;
            let c=(n2 as f64*0.20).round() as usize;
            let b=n1-a;let d=n2-c;
            let effect=((a*d) as f64/((b*c) as f64)).ln();
            let se=(1.0/a as f64+1.0/b as f64+1.0/c as f64+1.0/d as f64).sqrt();
            parsed.push((format!("s{i}"),format!("r{i}"),format!("src{i}"),effect,se,(n1+n2) as u64));
            studies.push(json!({"binary_data":{
                "treatment_events":a,"treatment_total":n1,
                "control_events":c,"control_total":n2
            }}));
        }
        let report=publication_bias_assessment(&studies,&parsed,"ODDS_RATIO");
        assert_eq!(report["tests"]["status"],"SMALL_STUDY_EFFECTS_ASSESSMENT_COMPLETED");
        assert_eq!(report["tests"]["effect_specific_test"]["harbord"]["status"],"COMPUTED");
        assert_eq!(report["tests"]["effect_specific_test"]["peters"]["status"],"COMPUTED");
        assert_eq!(report["tests"]["effect_specific_test"]["harbord"]["method"],"HARBORD_SCORE_REGRESSION");

        let mut rr_rows=Vec::new();
        let mut rr_studies=Vec::new();
        for i in 0..10usize{
            let n1=40+30*i;let n2=45+28*i;
            let a=(n1 as f64*0.30).round() as usize;
            let c=(n2 as f64*0.20).round() as usize;
            let b=n1-a;let d=n2-c;
            let effect=((a as f64/n1 as f64)/(c as f64/n2 as f64)).ln();
            let se=(1.0/a as f64-1.0/n1 as f64+1.0/c as f64-1.0/n2 as f64).sqrt();
            rr_rows.push((format!("s{i}"),format!("r{i}"),format!("src{i}"),effect,se,(n1+n2) as u64));
            rr_studies.push(json!({"binary_data":{
                "treatment_events":a,"treatment_total":n1,
                "control_events":c,"control_total":n2
            }}));
        }
        let rr_report=publication_bias_assessment(&rr_studies,&rr_rows,"RISK_RATIO");
        assert_eq!(rr_report["tests"]["effect_specific_test"]["harbord"]["status"],"COMPUTED");
        assert_eq!(rr_report["tests"]["effect_specific_test"]["peters"],Value::Null);
        let mut mismatched=rr_rows.clone();
        mismatched[0].5+=1;
        let mismatch_report=publication_bias_assessment(&rr_studies,&mismatched,"RISK_RATIO");
        assert_eq!(mismatch_report["tests"]["effect_specific_test"]["harbord"]["status"],"NOT_ESTIMABLE_BINARY_TOTAL_DOES_NOT_MATCH_VALIDATED_SAMPLE_SIZE");
    }

    #[test]
    fn pustejovsky_rodgers_requires_and_uses_validated_group_sizes(){
        let mut parsed=Vec::new();let mut studies=Vec::new();
        for i in 0..10usize{
            let n1=30+20*i;let n2=35+18*i;
            let se=(1.0/n1 as f64+1.0/n2 as f64).sqrt();
            parsed.push((format!("s{i}"),format!("r{i}"),format!("src{i}"),1.0+0.1*i as f64,se,(n1+n2) as u64));
            studies.push(json!({"group_sizes":{"treatment_n":n1,"control_n":n2}}));
        }
        let report=publication_bias_assessment(&studies,&parsed,"STANDARDIZED_MEAN_DIFFERENCE");
        assert_eq!(report["tests"]["effect_specific_test"]["status"],"COMPUTED");
        assert_eq!(report["tests"]["effect_specific_test"]["test"],"PUSTEJOVSKY_RODGERS_WEIGHTED_SMD_REGRESSION");
        let mut mismatch=studies.clone();
        mismatch[0]["group_sizes"]["control_n"]=json!(1);
        let rejected=publication_bias_assessment(&mismatch,&parsed,"STANDARDIZED_MEAN_DIFFERENCE");
        assert_eq!(rejected["tests"]["effect_specific_test"]["status"],"NOT_ESTIMABLE_MISSING_GROUP_SIZES");
    }

    #[test]
    fn survival_hazard_ratio_uses_event_count_d_fiv_and_rejects_missing_events(){
        let mut parsed=Vec::new();let mut studies=Vec::new();
        for i in 0..10usize{
            let n=300+20*i;
            let events=35+12*i;
            let se=0.40-0.025*i as f64;
            let log_hr=-0.35+0.004*i as f64;
            parsed.push((format!("s{i}"),format!("r{i}"),format!("src{i}"),log_hr,se,n as u64));
            studies.push(json!({"survival_data":{"total_events":events}}));
        }
        let report=publication_bias_assessment(&studies,&parsed,"HAZARD_RATIO");
        assert_eq!(report["tests"]["status"],"SMALL_STUDY_EFFECTS_ASSESSMENT_COMPLETED");
        assert_eq!(report["tests"]["effect_specific_test"]["status"],"COMPUTED");
        assert_eq!(report["tests"]["effect_specific_test"]["method"],"DEBRAY_RILEY_D_FIV_SURVIVAL_SMALL_STUDY_EFFECTS");
        let missing=(0..10).map(|_|json!({})).collect::<Vec<_>>();
        let withheld=publication_bias_assessment(&missing,&parsed,"HAZARD_RATIO");
        assert_eq!(withheld["tests"]["effect_specific_test"]["status"],"NOT_ESTIMABLE_MISSING_TOTAL_EVENT_COUNTS");
        assert_eq!(withheld["tests"]["status"],"SMALL_STUDY_EFFECTS_PARTIALLY_ASSESSED");
    }

    #[test]
    fn funnel_plot_contours_are_centered_on_null_and_report_summary_separately(){
        let parsed=(0..5).map(|i|row(i,0.3+i as f64*0.08,0.1+i as f64*0.05)).collect::<Vec<_>>();
        let studies=(0..5).map(|_|json!({})).collect::<Vec<_>>();
        let report=publication_bias_assessment(&studies,&parsed,"MEAN_DIFFERENCE");
        let funnel=&report["funnel_plot"];
        assert_eq!(funnel["contour_reference_lines"]["status"],"COMPUTED_90_95_99_PERCENT_CONTOURS");
        assert_eq!(funnel["contour_reference_lines"]["points"].as_array().unwrap().len(),5);
        assert!(funnel["summary_effect_on_analysis_scale"].as_f64().is_some());
        assert_eq!(funnel["null_effect_on_analysis_scale"],0.0);
        assert_eq!(funnel["contour_reference_lines"]["method"],"NORMAL_THEORETICAL_TEST_STATISTIC_CONTOURS_AROUND_NULL_EFFECT");
        assert!(funnel["contour_reference_lines"]["points"][0]["95_percent"]["upper"].as_f64().unwrap()>0.0);
        assert!(funnel["summary_effect_on_analysis_scale"].as_f64().unwrap()>0.0);
    }

    #[test]
    fn binary_effect_tests_require_valid_2_by_2_data_instead_of_misusing_egger(){
        let parsed=(0..10).map(|i|row(i,0.2+i as f64*0.03,0.1+i as f64*0.05)).collect::<Vec<_>>();
        let missing=(0..10).map(|_|json!({})).collect::<Vec<_>>();
        let report=publication_bias_assessment(&missing,&parsed,"ODDS_RATIO");
        assert_eq!(report["tests"]["effect_specific_test"]["harbord"]["status"],"NOT_ESTIMABLE_MISSING_OR_INVALID_BINARY_COUNTS");
        assert_eq!(report["tests"]["effect_specific_test"]["peters"]["status"],"NOT_ESTIMABLE_MISSING_OR_INVALID_BINARY_COUNTS");
        assert_eq!(report["tests"]["status"],"SMALL_STUDY_EFFECTS_PARTIALLY_ASSESSED");
    }
}

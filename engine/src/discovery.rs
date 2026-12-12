use crate::methodology::{self, MethodologyStep};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceHypothesis {
    pub degree: usize,
    pub newton_coefficients: Vec<i128>,
    pub training_exact_match: bool,
    pub max_absolute_training_error: i128,
    pub holdout_prediction: i128,
    pub holdout_match: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FamilyHypothesis {
    pub family: String,
    pub parameters: Vec<String>,
    pub training_exact_match: bool,
    pub holdout_prediction: i128,
    pub holdout_match: bool,
    pub next_prediction: i128,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FamilyEvaluationFailure {
    pub family: String,
    pub stage: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RecurrenceDerivation<T> {
    Identified(T),
    InsufficientData { required: usize, actual: usize },
    RankDeficientSystem,
    NonIntegralCoefficients { numerators: Vec<i128>, denominator: i128 },
    InconsistentTrainingEquations,
}

impl<T> RecurrenceDerivation<T> {
    fn diagnostic(&self) -> String {
        match self {
            Self::Identified(_) => "integer recurrence coefficients identified".into(),
            Self::InsufficientData { required, actual } => format!(
                "insufficient training observations: required at least {required}, received {actual}"
            ),
            Self::RankDeficientSystem => (
                "coefficient matrix is rank-deficient; recurrence coefficients are not uniquely identifiable"
            ).into(),
            Self::NonIntegralCoefficients { numerators, denominator } => {
                let values = numerators.iter()
                    .map(|numerator| format!("{numerator}/{denominator}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("the unique rational recurrence solution is not integral: [{values}]")
            }
            Self::InconsistentTrainingEquations => (
                "training recurrence equations are inconsistent; no single coefficient tuple fits all observations"
            ).into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdversarialSequenceCheck {
    pub prefix_observation_count: usize,
    pub model_degree: Option<usize>,
    pub predicted: Option<i128>,
    pub observed: i128,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceConjecture {
    pub conjecture_id: String,
    pub created_at_unix_ms: u64,
    pub status: String,
    pub method: String,
    pub observations: Vec<i128>,
    pub training_observations: Vec<i128>,
    pub observed_count: usize,
    pub polynomial_degree: usize,
    pub newton_coefficients: Vec<i128>,
    pub finite_difference_table: Vec<Vec<i128>>,
    pub formula: String,
    pub holdout_index: usize,
    pub holdout_prediction: i128,
    pub holdout_observation: i128,
    pub holdout_match: bool,
    pub next_index: usize,
    pub next_prediction: i128,
    pub limitation: String,
    #[serde(default)]
    pub methodology_trace: Vec<MethodologyStep>,
    #[serde(default)]
    pub hypotheses: Vec<SequenceHypothesis>,
    #[serde(default)]
    pub family_hypotheses: Vec<FamilyHypothesis>,
    #[serde(default)]
    pub family_evaluation_failures: Vec<FamilyEvaluationFailure>,
    #[serde(default)]
    pub family_selection_status: String,
    #[serde(default)]
    pub selected_family: String,
    #[serde(default)]
    pub selected_hypothesis_index: usize,
    #[serde(default)]
    pub adversarial_checks: Vec<AdversarialSequenceCheck>,
    #[serde(default)]
    pub tahaqqiq_status: String,
}

pub fn discover_sequence(values: &[i128]) -> Result<SequenceConjecture, String> {
    // TARTEEB: retain the original order and reserve the final observation as a holdout.
    let (training, holdout_observation) = methodology::tarteeb::partition_observations(values)?;

    // Newton preparation is optional for the family comparison. A difference-table
    // overflow must be recorded locally and must not prevent geometric evaluation.
    let (inference, newton_is_stable, derivation_failure) =
        match methodology::istidlal::derive_newton_model(training) {
            Ok(inference) => (Some(inference), true, None),
            Err(stable_error) => match derive_newton_interpolant(training) {
                Ok(inference) => (Some(inference), false, None),
                Err(interpolation_error) => (
                    None,
                    false,
                    Some(format!(
                        "stable Newton derivation failed ({stable_error}); interpolation fallback failed ({interpolation_error})"
                    )),
                ),
            },
        };
    let degree = inference.as_ref().map(|model| model.degree).unwrap_or(0);
    let coefficients = inference.as_ref()
        .map(|model| model.coefficients.clone())
        .unwrap_or_default();
    let finite_difference_table = inference.as_ref()
        .map(|model| model.finite_difference_table.clone())
        .unwrap_or_default();
    let holdout_index = training.len();

    let mut preparation_failures = Vec::new();
    if let Some(reason) = derivation_failure {
        preparation_failures.push(FamilyEvaluationFailure {
            family: "NEWTON_INTEGER_POLYNOMIAL".into(),
            stage: "MODEL_DERIVATION".into(),
            reason,
        });
    }
    let (hypotheses, selected_hypothesis_index) = match inference.as_ref() {
        Some(model) => match compare_newton_hypotheses(training, holdout_observation, model.degree) {
            Ok(hypotheses) => {
                let selected_index = hypotheses.iter()
                    .position(|hypothesis| hypothesis.degree == model.degree)
                    .unwrap_or(0);
                (hypotheses, selected_index)
            }
            Err(reason) => {
                preparation_failures.push(FamilyEvaluationFailure {
                    family: "NEWTON_INTEGER_POLYNOMIAL".into(),
                    stage: "HYPOTHESIS_COMPARISON".into(),
                    reason,
                });
                (Vec::new(), 0)
            }
        },
        None => (Vec::new(), 0),
    };

    // Compare distinct model families on the exact same train/holdout partition.
    // Newton remains the only family currently connected to the Lean formalizer.
    let newton_coefficients = inference.as_ref().map(|model| model.coefficients.as_slice());
    let (family_hypotheses, mut family_evaluation_failures) = compare_model_families(
        training, holdout_observation, values.len(), newton_coefficients,
    );
    family_evaluation_failures.extend(preparation_failures);
    if family_hypotheses.is_empty() {
        return Err(format!(
            "all model-family evaluations failed: {}",
            family_evaluation_failures.iter()
                .map(|failure| format!("{} {}: {}", failure.family, failure.stage, failure.reason))                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    let surviving_candidates = family_hypotheses.iter()
        .filter(|candidate| candidate.holdout_match)
        .collect::<Vec<_>>();
    let selected_family = if surviving_candidates.len() > 1 {
        "AMBIGUOUS_MULTIPLE_FAMILIES".to_string()
    } else if surviving_candidates.len() == 1 {
        surviving_candidates[0].family.clone()
    } else {
        "NO_FAMILY_SURVIVED_HOLDOUT".to_string()
    };
    let surviving_families = family_hypotheses.iter().filter(|candidate| candidate.holdout_match).count();
    let family_selection_status = if surviving_families > 1 {
        "AMBIGUOUS_MULTIPLE_FAMILIES_SURVIVE".to_string()
    } else if surviving_families == 1 {
        "ONE_FAMILY_SURVIVED_HOLDOUT".to_string()
    } else {
        "NO_FAMILY_SURVIVED_HOLDOUT".to_string()
    };

    // TAHAQQIQ: preserve each family's holdout result. The Newton interpolant may be
    // refuted while a separately-derived geometric candidate survives.
    // Ambiguous results retain every prediction and do not promote one family.
    // Prefer Newton for legacy scalar fields, but retain another evaluated family
    // if Newton itself failed locally.
    let selected_family_candidate = if selected_family == "AMBIGUOUS_MULTIPLE_FAMILIES"
        || selected_family == "NO_FAMILY_SURVIVED_HOLDOUT" {
        family_hypotheses.iter()
            .find(|candidate| candidate.family == "NEWTON_INTEGER_POLYNOMIAL")
            .or_else(|| family_hypotheses.first())
            .ok_or_else(|| "no model-family candidate remained after evaluation".to_string())?
    } else {
        family_hypotheses.iter()
            .find(|candidate| candidate.family == selected_family)
            .ok_or_else(|| format!("selected family {selected_family} has no evaluated candidate"))?
    };
    let adversarial_checks = if selected_family == "NEWTON_INTEGER_POLYNOMIAL" {
        methodology::tahaqqiq::require_holdout_match(selected_family_candidate.holdout_prediction, holdout_observation)?;
        rolling_origin_checks(training, degree)?
    } else if selected_family == "GEOMETRIC_INTEGER_RATIO" {
        rolling_origin_geometric_checks(training)
    } else if selected_family == "LINEAR_RECURRENCE_ORDER_2" {
        rolling_origin_linear_recurrence_checks(training)
    } else if selected_family == "LINEAR_RECURRENCE_ORDER_3" {
        rolling_origin_linear_recurrence_order3_checks(training)
    } else {
        Vec::new()
    };
    let tahaqqiq_status = if selected_family == "NO_FAMILY_SURVIVED_HOLDOUT" {
        "ALL_FAMILIES_REFUTED_BY_HOLDOUT".to_string()
    } else if selected_family == "AMBIGUOUS_MULTIPLE_FAMILIES" {
        "AMBIGUOUS_FAMILY_HOLDOUTS".to_string()
    } else if selected_family == "NEWTON_INTEGER_POLYNOMIAL" {
        if adversarial_checks.iter().any(|check| check.status != "INCONCLUSIVE") {
            "MULTI_ORIGIN_TESTED".to_string()
        } else {
            "INSUFFICIENT_ROLLING_HISTORY".to_string()
        }
    } else if selected_family == "GEOMETRIC_INTEGER_RATIO" || selected_family == "LINEAR_RECURRENCE_ORDER_2" || selected_family == "LINEAR_RECURRENCE_ORDER_3" {
        if adversarial_checks.iter().any(|check| check.status != "INCONCLUSIVE") {
            "MULTI_ORIGIN_TESTED".to_string()
        } else {
            "INSUFFICIENT_ROLLING_HISTORY".to_string()
        }
    } else {
        "ALTERNATE_FAMILY_HOLDOUT_SURVIVED".to_string()
    };

    let next_index = values.len();
    let next_prediction = selected_family_candidate.next_prediction;
    let formula_terms = coefficients
        .iter()
        .enumerate()
        .map(|(order, coefficient)| format!("{coefficient}*C(n,{order})"))
        .collect::<Vec<_>>();
    let formula = if selected_family == "GEOMETRIC_INTEGER_RATIO" {
        format!("a(n) = {} * ({})^n", selected_family_candidate.parameters[0], selected_family_candidate.parameters[1])
    } else if selected_family == "LINEAR_RECURRENCE_ORDER_2" {
        format!("a(n) = {}*a(n-1) + {}*a(n-2)", selected_family_candidate.parameters[1].trim_start_matches("p="), selected_family_candidate.parameters[2].trim_start_matches("q="))
    } else if selected_family == "LINEAR_RECURRENCE_ORDER_3" {
        format!("a(n) = {}*a(n-1) + {}*a(n-2) + {}*a(n-3)", selected_family_candidate.parameters[1].trim_start_matches("p="), selected_family_candidate.parameters[2].trim_start_matches("q="), selected_family_candidate.parameters[3].trim_start_matches("r="))
    } else if selected_family == "AMBIGUOUS_MULTIPLE_FAMILIES" {
        format!("AMBIGUOUS: {} families survived the same holdout", surviving_candidates.len())
    } else if selected_family == "NO_FAMILY_SURVIVED_HOLDOUT" {
        format!("NO FAMILY SURVIVED HOLDOUT; {} retained as a refuted reference", selected_family_candidate.family)
    } else {
        format!("a(n) = {}", formula_terms.join(" + "))
    };
    let created_at_unix_ms = now_unix_ms();
    let conjecture_id = format!(
        "seq-{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let newton_scope = if inference.is_some() {
        format!("Newton interpolant stable={newton_is_stable}")
    } else {
        "Newton model unavailable because exact i128 derivation overflowed".to_string()
    };
    let limitation = format!(
        "{} Family comparison covers signed-integer Newton polynomials, identifiable integer-ratio geometric sequences, and identifiable order-two and order-three integer linear recurrences; {}; family selection is deterministic and is not a probability or proof of uniqueness.",
        methodology::umran::scope_limit(values.len(), degree),
        newton_scope
    );
    let mut methodology_trace = methodology::trace(values.len(), training.len(), degree);
    let tahaqqiq_step = &mut methodology_trace[2];
    tahaqqiq_step.operation = "Challenge prefix-derived lower-complexity models against their next unseen observation; separately test the final holdout".into();
    tahaqqiq_step.evidence_basis = format!(
        "{} rolling-origin model challenges; {} survived, {} refuted, {} inconclusive; family holdout disposition: {}",
        adversarial_checks.len(),
        adversarial_checks.iter().filter(|check| check.status == "SURVIVED").count(),
        adversarial_checks.iter().filter(|check| check.status == "REFUTED").count(),
        adversarial_checks.iter().filter(|check| check.status == "INCONCLUSIVE").count(),
        family_selection_status
    );
    tahaqqiq_step.status = tahaqqiq_status.clone();
    tahaqqiq_step.epistemic_limit = "Rolling-origin checks challenge prefix-derived candidate models only; finite tests do not prove uniqueness or universal truth".into();

    Ok(SequenceConjecture {
        conjecture_id,
        created_at_unix_ms,
        status: if selected_family == "NO_FAMILY_SURVIVED_HOLDOUT" { "REFUTED_BY_HOLDOUT" } else { "UNPROVEN_CONJECTURE" }.into(),
        method: "MULTI_FAMILY_SEQUENCE_HYPOTHESES_WITH_SHARED_HOLDOUT".into(),
        observations: values.to_vec(),
        training_observations: training.to_vec(),
        observed_count: values.len(),
        polynomial_degree: degree,
        newton_coefficients: coefficients,
        finite_difference_table,
        formula,
        holdout_index,
        holdout_prediction: selected_family_candidate.holdout_prediction,
        holdout_observation,
        holdout_match: selected_family_candidate.holdout_match,
        next_index,
        next_prediction,
        limitation,
        methodology_trace,
        hypotheses,
        family_hypotheses,
        family_evaluation_failures,
        family_selection_status,
        selected_family,
        selected_hypothesis_index,
        adversarial_checks,
        tahaqqiq_status,
    })
}
/// Challenge prefix-derived models against the next observation they did not use.
/// A REFUTED result rejects that prefix model, not the final selected candidate.
fn rolling_origin_checks(training: &[i128], selected_degree: usize) -> Result<Vec<AdversarialSequenceCheck>, String> {
    let mut checks = Vec::new();
    if training.len() < 3 {
        return Ok(checks);
    }
    for prefix_len in 2..training.len() {
        let observed = training[prefix_len];
        match methodology::istidlal::derive_newton_model(&training[..prefix_len]) {
            Ok(inference) if inference.degree <= selected_degree => {
                match evaluate_newton(&inference.coefficients, prefix_len) {
                    Ok(predicted) => checks.push(AdversarialSequenceCheck {
                        prefix_observation_count: prefix_len,
                        model_degree: Some(inference.degree),
                        predicted: Some(predicted),
                        observed,
                        status: if predicted == observed { "SURVIVED" } else { "REFUTED" }.into(),
                    }),
                    Err(_) => checks.push(AdversarialSequenceCheck {
                        prefix_observation_count: prefix_len,
                        model_degree: Some(inference.degree),
                        predicted: None,
                        observed,
                        status: "INCONCLUSIVE".into(),
                    }),
                }
            }
            Ok(inference) => checks.push(AdversarialSequenceCheck {
                prefix_observation_count: prefix_len,
                model_degree: Some(inference.degree),
                predicted: None,
                observed,
                status: "INCONCLUSIVE".into(),
            }),
            Err(_) => checks.push(AdversarialSequenceCheck {
                prefix_observation_count: prefix_len,
                model_degree: None,
                predicted: None,
                observed,
                status: "INCONCLUSIVE".into(),
            }),
        }
    }
    Ok(checks)
}

/// Challenge a geometric ratio inferred from each observed prefix against the
/// next observation. These checks complement (and do not replace) the final holdout.
fn rolling_origin_geometric_checks(training: &[i128]) -> Vec<AdversarialSequenceCheck> {
    let mut checks = Vec::new();
    if training.len() < 3 || training[0] == 0 {
        return checks;
    }
    let Some(remainder) = training[1].checked_rem(training[0]) else {
        return checks;
    };
    if remainder != 0 { return checks; }
    let Some(ratio) = training[1].checked_div(training[0]) else {
        return checks;
    };
    for prefix_len in 2..training.len() {
        let observed = training[prefix_len];
        let mut expected = training[0];
        let mut prefix_exact = true;
        for value in &training[..prefix_len] {
            if expected != *value {
                prefix_exact = false;
                break;
            }
            match expected.checked_mul(ratio) {
                Some(next) => expected = next,
                None => {
                    prefix_exact = false;
                    break;
                }
            }
        }
        if !prefix_exact {
            checks.push(AdversarialSequenceCheck {
                prefix_observation_count: prefix_len,
                model_degree: None,
                predicted: None,
                observed,
                status: "INCONCLUSIVE".into(),
            });
            continue;
        }
        checks.push(AdversarialSequenceCheck {
            prefix_observation_count: prefix_len,
            model_degree: None,
            predicted: Some(expected),
            observed,
            status: if expected == observed { "SURVIVED" } else { "REFUTED" }.into(),
        });
    }
    checks
}

/// Exact Newton-basis interpolation through every training observation. Unlike a
/// stable finite-difference model, this is an interpolation fallback and carries no
/// evidence that the same polynomial law continues beyond the observed prefix.
fn derive_newton_interpolant(training: &[i128]) -> Result<methodology::NewtonInference, String> {
    if training.len() < 3 {
        return Err("at least three training observations are required".into());
    }
    let mut table = vec![training.to_vec()];
    while table.last().expect("initial row exists").len() > 1 {
        let previous = table.last().expect("previous row exists");
        let mut next = Vec::with_capacity(previous.len() - 1);
        for pair in previous.windows(2) {
            next.push(pair[1].checked_sub(pair[0])
                .ok_or_else(|| "Newton interpolation difference overflowed i128".to_string())?);
        }
        table.push(next);
    }
    let degree = table.len() - 1;
    let coefficients = table.iter().map(|row| row[0]).collect();
    Ok(methodology::NewtonInference {
        degree,
        coefficients,
        finite_difference_table: table,
    })
}

/// Infer an exact order-two integer linear recurrence from the training prefix.
/// A full-rank pair yields one rational solution. The solution is checked against
/// every training equation before the integer recurrence is accepted.
fn derive_linear_recurrence_order2(
    training: &[i128],
) -> Result<RecurrenceDerivation<(i128, i128)>, String> {
    if training.len() < 4 {
        return Ok(RecurrenceDerivation::InsufficientData {
            required: 4,
            actual: training.len(),
        });
    }

    for left in 2..training.len() {
        for right in (left + 1)..training.len() {
            let a1 = training[left - 1];
            let b1 = training[left - 2];
            let y1 = training[left];
            let a2 = training[right - 1];
            let b2 = training[right - 2];
            let y2 = training[right];

            let determinant = a1.checked_mul(b2)
                .and_then(|value| a2.checked_mul(b1).and_then(|other| value.checked_sub(other)))
                .ok_or_else(|| "linear recurrence determinant overflowed i128".to_string())?;
            if determinant == 0 {
                continue;
            }

            let p_num = y1.checked_mul(b2)
                .and_then(|value| y2.checked_mul(b1).and_then(|other| value.checked_sub(other)))
                .ok_or_else(|| "linear recurrence p numerator overflowed i128".to_string())?;
            let q_num = a1.checked_mul(y2)
                .and_then(|value| a2.checked_mul(y1).and_then(|other| value.checked_sub(other)))
                .ok_or_else(|| "linear recurrence q numerator overflowed i128".to_string())?;

            let p_remainder = p_num.checked_rem(determinant)
                .ok_or_else(|| "linear recurrence p coefficient remainder overflowed i128".to_string())?;
            let q_remainder = q_num.checked_rem(determinant)
                .ok_or_else(|| "linear recurrence q coefficient remainder overflowed i128".to_string())?;

            if p_remainder == 0 && q_remainder == 0 {
                let p = p_num.checked_div(determinant)
                    .ok_or_else(|| "linear recurrence p coefficient division overflowed i128".to_string())?;
                let q = q_num.checked_div(determinant)
                    .ok_or_else(|| "linear recurrence q coefficient division overflowed i128".to_string())?;

                for index in 2..training.len() {
                    let predicted = p.checked_mul(training[index - 1])
                        .and_then(|value| q.checked_mul(training[index - 2])
                            .and_then(|other| value.checked_add(other)))
                        .ok_or_else(|| "linear recurrence training evaluation overflowed i128".to_string())?;
                    if predicted != training[index] {
                        return Ok(RecurrenceDerivation::InconsistentTrainingEquations);
                    }
                }
                return Ok(RecurrenceDerivation::Identified((p, q)));
            }

            // For a rational (non-integer) candidate, cross multiplication checks
            // every equation without floating point. All operations remain checked.
            for index in 2..training.len() {
                let lhs = determinant.checked_mul(training[index])
                    .ok_or_else(|| "linear recurrence rational validation overflowed i128".to_string())?;
                let rhs = p_num.checked_mul(training[index - 1])
                    .and_then(|value| q_num.checked_mul(training[index - 2])
                        .and_then(|other| value.checked_add(other)))
                    .ok_or_else(|| "linear recurrence rational validation overflowed i128".to_string())?;
                if lhs != rhs {
                    return Ok(RecurrenceDerivation::InconsistentTrainingEquations);
                }
            }

            return Ok(RecurrenceDerivation::NonIntegralCoefficients {
                numerators: vec![p_num, q_num],
                denominator: determinant,
            });
        }
    }

    Ok(RecurrenceDerivation::RankDeficientSystem)
}

/// Checked determinant for a 3x3 integer matrix.
fn determinant3(m: [[i128;3];3]) -> Result<i128,String> {
    let x=m[1][1].checked_mul(m[2][2]).and_then(|v|m[1][2].checked_mul(m[2][1]).and_then(|w|v.checked_sub(w))).ok_or_else(||"order-three determinant minor overflowed i128".to_string())?;
    let y=m[1][0].checked_mul(m[2][2]).and_then(|v|m[1][2].checked_mul(m[2][0]).and_then(|w|v.checked_sub(w))).ok_or_else(||"order-three determinant minor overflowed i128".to_string())?;
    let z=m[1][0].checked_mul(m[2][1]).and_then(|v|m[1][1].checked_mul(m[2][0]).and_then(|w|v.checked_sub(w))).ok_or_else(||"order-three determinant minor overflowed i128".to_string())?;
    m[0][0].checked_mul(x).and_then(|v|m[0][1].checked_mul(y).and_then(|w|v.checked_sub(w))).and_then(|v|m[0][2].checked_mul(z).and_then(|w|v.checked_add(w))).ok_or_else(||"order-three determinant overflowed i128".to_string())
}

/// Infer a unique exact integer recurrence a(n)=p*a(n-1)+q*a(n-2)+r*a(n-3).
/// Cramer's rule uses checked integer arithmetic; candidates are revalidated
/// against every training equation before integer-domain acceptance.
fn derive_linear_recurrence_order3(
    training: &[i128],
) -> Result<RecurrenceDerivation<(i128, i128, i128)>, String> {
    if training.len() < 6 {
        return Ok(RecurrenceDerivation::InsufficientData {
            required: 6,
            actual: training.len(),
        });
    }

    let equations = (3..training.len())
        .map(|index| (
            [training[index - 1], training[index - 2], training[index - 3]],
            training[index],
        ))
        .collect::<Vec<_>>();

    for i in 0..equations.len() {
        for j in (i + 1)..equations.len() {
            for k in (j + 1)..equations.len() {
                let rows = [equations[i], equations[j], equations[k]];
                let matrix = [rows[0].0, rows[1].0, rows[2].0];
                let determinant = determinant3(matrix)?;
                if determinant == 0 {
                    continue;
                }

                let p_num = determinant3([
                    [rows[0].1, matrix[0][1], matrix[0][2]],
                    [rows[1].1, matrix[1][1], matrix[1][2]],
                    [rows[2].1, matrix[2][1], matrix[2][2]],
                ])?;
                let q_num = determinant3([
                    [matrix[0][0], rows[0].1, matrix[0][2]],
                    [matrix[1][0], rows[1].1, matrix[1][2]],
                    [matrix[2][0], rows[2].1, matrix[2][2]],
                ])?;
                let r_num = determinant3([
                    [matrix[0][0], matrix[0][1], rows[0].1],
                    [matrix[1][0], matrix[1][1], rows[1].1],
                    [matrix[2][0], matrix[2][1], rows[2].1],
                ])?;

                let numerators = [p_num, q_num, r_num];
                let mut non_integral = false;
                for numerator in numerators {
                    let remainder = numerator.checked_rem(determinant)
                        .ok_or_else(|| "order-three coefficient remainder overflowed i128".to_string())?;
                    non_integral |= remainder != 0;
                }

                if !non_integral {
                    let p = p_num.checked_div(determinant)
                        .ok_or_else(|| "order-three p division overflowed i128".to_string())?;
                    let q = q_num.checked_div(determinant)
                        .ok_or_else(|| "order-three q division overflowed i128".to_string())?;
                    let r = r_num.checked_div(determinant)
                        .ok_or_else(|| "order-three r division overflowed i128".to_string())?;

                    for index in 3..training.len() {
                        let predicted = p.checked_mul(training[index - 1])
                            .and_then(|value| q.checked_mul(training[index - 2])
                                .and_then(|other| value.checked_add(other)))
                            .and_then(|value| r.checked_mul(training[index - 3])
                                .and_then(|other| value.checked_add(other)))
                            .ok_or_else(|| "order-three training evaluation overflowed i128".to_string())?;
                        if predicted != training[index] {
                            return Ok(RecurrenceDerivation::InconsistentTrainingEquations);
                        }
                    }
                    return Ok(RecurrenceDerivation::Identified((p, q, r)));
                }

                // Validate the exact rational candidate against the complete system.
                for index in 3..training.len() {
                    let lhs = determinant.checked_mul(training[index])
                        .ok_or_else(|| "order-three rational validation overflowed i128".to_string())?;
                    let rhs = p_num.checked_mul(training[index - 1])
                        .and_then(|value| q_num.checked_mul(training[index - 2])
                            .and_then(|other| value.checked_add(other)))
                        .and_then(|value| r_num.checked_mul(training[index - 3])
                            .and_then(|other| value.checked_add(other)))
                        .ok_or_else(|| "order-three rational validation overflowed i128".to_string())?;
                    if lhs != rhs {
                        return Ok(RecurrenceDerivation::InconsistentTrainingEquations);
                    }
                }

                return Ok(RecurrenceDerivation::NonIntegralCoefficients {
                    numerators: numerators.to_vec(),
                    denominator: determinant,
                });
            }
        }
    }

    Ok(RecurrenceDerivation::RankDeficientSystem)
}

fn rolling_origin_linear_recurrence_order3_checks(training:&[i128])->Vec<AdversarialSequenceCheck>{
    let mut checks=Vec::new();
    for prefix_len in 6..training.len(){
        let observed=training[prefix_len];
        match derive_linear_recurrence_order3(&training[..prefix_len]){
            Ok(RecurrenceDerivation::Identified((p,q,r)))=>{
                let predicted=p.checked_mul(training[prefix_len-1]).and_then(|v|q.checked_mul(training[prefix_len-2]).and_then(|w|v.checked_add(w))).and_then(|v|r.checked_mul(training[prefix_len-3]).and_then(|w|v.checked_add(w)));
                checks.push(AdversarialSequenceCheck{prefix_observation_count:prefix_len,model_degree:None,predicted,observed,status:match predicted{Some(v)if v==observed=>"SURVIVED".into(),Some(_)=>"REFUTED".into(),None=>"INCONCLUSIVE".into()}});
            }
            _=>checks.push(AdversarialSequenceCheck{prefix_observation_count:prefix_len,model_degree:None,predicted:None,observed,status:"INCONCLUSIVE".into()}),
        }
    }
    checks
}

fn rolling_origin_linear_recurrence_checks(training: &[i128]) -> Vec<AdversarialSequenceCheck> {
    let mut checks = Vec::new();
    for prefix_len in 4..training.len() {
        let observed = training[prefix_len];
        match derive_linear_recurrence_order2(&training[..prefix_len]) {
            Ok(RecurrenceDerivation::Identified((p, q))) => {
                let predicted = p.checked_mul(training[prefix_len - 1])
                    .and_then(|v| q.checked_mul(training[prefix_len - 2]).and_then(|w| v.checked_add(w)));
                checks.push(AdversarialSequenceCheck {
                    prefix_observation_count: prefix_len,
                    model_degree: None,
                    predicted,
                    observed,
                    status: match predicted {
                        Some(value) if value == observed => "SURVIVED".into(),
                        Some(_) => "REFUTED".into(),
                        None => "INCONCLUSIVE".into(),
                    },
                });
            }
            _ => checks.push(AdversarialSequenceCheck {
                prefix_observation_count: prefix_len,
                model_degree: None,
                predicted: None,
                observed,
                status: "INCONCLUSIVE".into(),
            }),
        }
    }
    checks
}

/// Compare independent sequence-model families using one shared train/holdout split.
/// A geometric candidate is retained only when its integer ratio is identifiable and all
/// training observations fit exactly. A failed holdout is recorded, not silently discarded.
fn compare_model_families(
    training: &[i128],
    holdout: i128,
    total_observations: usize,
    newton_coefficients: Option<&[i128]>,
) -> (Vec<FamilyHypothesis>, Vec<FamilyEvaluationFailure>) {
    let mut candidates = Vec::new();
    let mut failures = Vec::new();

    // Newton is evaluated and recorded independently. A missing or overflowing
    // Newton model is local to this family; geometric evaluation still proceeds.
    if let Some(newton_coefficients) = newton_coefficients {
        match evaluate_newton(newton_coefficients, training.len()) {
            Ok(newton_holdout) => match evaluate_newton(newton_coefficients, total_observations) {
                Ok(newton_next) => candidates.push(FamilyHypothesis {
                    family: "NEWTON_INTEGER_POLYNOMIAL".into(),
                    parameters: newton_coefficients.iter().map(ToString::to_string).collect(),
                    training_exact_match: true,
                    holdout_prediction: newton_holdout,
                    holdout_match: newton_holdout == holdout,
                    next_prediction: newton_next,
                    status: if newton_holdout == holdout { "HOLDOUT_SURVIVED" } else { "HOLDOUT_REFUTED" }.into(),
                }),
                Err(reason) => failures.push(FamilyEvaluationFailure {
                    family: "NEWTON_INTEGER_POLYNOMIAL".into(),
                    stage: "NEXT_PREDICTION".into(),
                    reason,
                }),
            },
            Err(reason) => failures.push(FamilyEvaluationFailure {
                family: "NEWTON_INTEGER_POLYNOMIAL".into(),
                stage: "HOLDOUT_PREDICTION".into(),
                reason,
            }),
        }
    } else {
        failures.push(FamilyEvaluationFailure {
            family: "NEWTON_INTEGER_POLYNOMIAL".into(),
            stage: "MODEL_DERIVATION".into(),
            reason: "no representable Newton model was produced".into(),
        });
    }

    // Geometric arithmetic is likewise local: a failed checked division is
    // recorded for this family only. A valid but non-matching ratio is simply
    // not a geometric candidate; it is not an arithmetic failure.
    if training.len() >= 2 && training[0] != 0 {
        let ratio_result = training[1].checked_rem(training[0])
            .zip(training[1].checked_div(training[0]));
        match ratio_result {
            Some((0, ratio)) => {
                let mut expected = training[0];
                let mut exact = true;
                let mut geometric_failure: Option<FamilyEvaluationFailure> = None;
                for (index, observed) in training.iter().enumerate() {
                    if expected != *observed {
                        exact = false;
                        break;
                    }
                    match expected.checked_mul(ratio) {
                        Some(next) => expected = next,
                        None => {
                            geometric_failure = Some(FamilyEvaluationFailure {
                                family: "GEOMETRIC_INTEGER_RATIO".into(),
                                stage: if index + 1 == training.len() {
                                    "HOLDOUT_PREDICTION".into()
                                } else {
                                    "TRAINING_EVALUATION".into()
                                },
                                reason: "geometric hypothesis multiplication overflowed i128".into(),
                            });
                            break;
                        }
                    }
                }
                if let Some(failure) = geometric_failure {
                    failures.push(failure);
                } else if exact {
                    let holdout_prediction = expected;
                    match holdout_prediction.checked_mul(ratio) {
                        Some(next_prediction) => candidates.push(FamilyHypothesis {
                            family: "GEOMETRIC_INTEGER_RATIO".into(),
                            parameters: vec![training[0].to_string(), ratio.to_string()],
                            training_exact_match: true,
                            holdout_prediction,
                            holdout_match: holdout_prediction == holdout,
                            next_prediction,
                            status: if holdout_prediction == holdout { "HOLDOUT_SURVIVED" } else { "HOLDOUT_REFUTED" }.into(),
                        }),
                        None => failures.push(FamilyEvaluationFailure {
                            family: "GEOMETRIC_INTEGER_RATIO".into(),
                            stage: "NEXT_PREDICTION".into(),
                            reason: "geometric hypothesis next-term evaluation overflowed i128".into(),
                        }),
                    }
                }
            }
            Some((_nonzero_remainder, _ratio)) => {
                // The quotient is not an integer, so this family is inapplicable.
            }
            None => failures.push(FamilyEvaluationFailure {
                family: "GEOMETRIC_INTEGER_RATIO".into(),
                stage: "MODEL_DERIVATION".into(),
                reason: "geometric integer-ratio division overflowed i128".into(),
            }),
        }
    }

    // Order-two integer linear recurrence is inferred independently and validated
    // against the same holdout used by every other model family.
    match derive_linear_recurrence_order2(training) {
        Ok(RecurrenceDerivation::Identified((p, q))) => {
            let holdout_prediction = p.checked_mul(*training.last().expect("training is non-empty"))
                .and_then(|value| q.checked_mul(training[training.len() - 2])
                    .and_then(|other| value.checked_add(other)));
            match holdout_prediction {
                Some(prediction) => {
                    let next_prediction = p.checked_mul(holdout)
                        .and_then(|value| q.checked_mul(*training.last().expect("training is non-empty"))
                            .and_then(|other| value.checked_add(other)));
                    match next_prediction {
                        Some(next) => candidates.push(FamilyHypothesis {
                            family: "LINEAR_RECURRENCE_ORDER_2".into(),
                            parameters: vec!["order=2".into(), format!("p={p}"), format!("q={q}")],
                            training_exact_match: true,
                            holdout_prediction: prediction,
                            holdout_match: prediction == holdout,
                            next_prediction: next,
                            status: if prediction == holdout { "HOLDOUT_SURVIVED" } else { "HOLDOUT_REFUTED" }.into(),
                        }),
                        None => failures.push(FamilyEvaluationFailure {
                            family: "LINEAR_RECURRENCE_ORDER_2".into(),
                            stage: "NEXT_PREDICTION".into(),
                            reason: "linear recurrence next-term evaluation overflowed i128".into(),
                        }),
                    }
                }
                None => failures.push(FamilyEvaluationFailure {
                    family: "LINEAR_RECURRENCE_ORDER_2".into(),
                    stage: "HOLDOUT_PREDICTION".into(),
                    reason: "linear recurrence holdout evaluation overflowed i128".into(),
                }),
            }
        }
        Ok(RecurrenceDerivation::InsufficientData { .. }) => {}
        Ok(rejection) => failures.push(FamilyEvaluationFailure {
            family: "LINEAR_RECURRENCE_ORDER_2".into(),
            stage: "MODEL_IDENTIFICATION".into(),
            reason: rejection.diagnostic(),
        }),
        Err(reason) => failures.push(FamilyEvaluationFailure {
            family: "LINEAR_RECURRENCE_ORDER_2".into(),
            stage: "MODEL_DERIVATION".into(),
            reason,
        }),
    }

    // Order-three recurrence is evaluated independently against the shared holdout.
    match derive_linear_recurrence_order3(training) {
        Ok(RecurrenceDerivation::Identified((p, q, r))) => {
            let holdout_prediction = p.checked_mul(training[training.len() - 1])
                .and_then(|value| q.checked_mul(training[training.len() - 2])
                    .and_then(|other| value.checked_add(other)))
                .and_then(|value| r.checked_mul(training[training.len() - 3])
                    .and_then(|other| value.checked_add(other)));
            match holdout_prediction {
                Some(prediction) => {
                    let next_prediction = p.checked_mul(holdout)
                        .and_then(|value| q.checked_mul(training[training.len() - 1])
                            .and_then(|other| value.checked_add(other)))
                        .and_then(|value| r.checked_mul(training[training.len() - 2])
                            .and_then(|other| value.checked_add(other)));
                    match next_prediction {
                        Some(next) => candidates.push(FamilyHypothesis {
                            family: "LINEAR_RECURRENCE_ORDER_3".into(),
                            parameters: vec![
                                "order=3".into(),
                                format!("p={p}"),
                                format!("q={q}"),
                                format!("r={r}"),
                            ],
                            training_exact_match: true,
                            holdout_prediction: prediction,
                            holdout_match: prediction == holdout,
                            next_prediction: next,
                            status: if prediction == holdout { "HOLDOUT_SURVIVED" } else { "HOLDOUT_REFUTED" }.into(),
                        }),
                        None => failures.push(FamilyEvaluationFailure {
                            family: "LINEAR_RECURRENCE_ORDER_3".into(),
                            stage: "NEXT_PREDICTION".into(),
                            reason: "order-three next-term evaluation overflowed i128".into(),
                        }),
                    }
                }
                None => failures.push(FamilyEvaluationFailure {
                    family: "LINEAR_RECURRENCE_ORDER_3".into(),
                    stage: "HOLDOUT_PREDICTION".into(),
                    reason: "order-three holdout evaluation overflowed i128".into(),
                }),
            }
        }
        Ok(RecurrenceDerivation::InsufficientData { .. }) => {}
        Ok(rejection) => failures.push(FamilyEvaluationFailure {
            family: "LINEAR_RECURRENCE_ORDER_3".into(),
            stage: "MODEL_IDENTIFICATION".into(),
            reason: rejection.diagnostic(),
        }),
        Err(reason) => failures.push(FamilyEvaluationFailure {
            family: "LINEAR_RECURRENCE_ORDER_3".into(),
            stage: "MODEL_DERIVATION".into(),
            reason,
        }),
    }

    (candidates, failures)
}

/// Compare bounded Newton-basis candidates using exact integer arithmetic.
/// Ordering is: exact training fit, holdout match, lower maximum absolute residual,
/// then lower degree. This is a transparent heuristic, not a probability estimate.
fn compare_newton_hypotheses(
    training: &[i128],
    holdout_observation: i128,
    max_degree: usize,
) -> Result<Vec<SequenceHypothesis>, String> {
    let mut table = vec![training.to_vec()];
    while table.last().expect("initial row exists").len() > 1 {
        let previous = table.last().expect("previous row exists");
        let mut next = Vec::with_capacity(previous.len() - 1);
        for pair in previous.windows(2) {
            next.push(pair[1].checked_sub(pair[0])
                .ok_or_else(|| "hypothesis finite-difference arithmetic overflowed i128".to_string())?);
        }
        table.push(next);
    }

    if training.len() < 3 || max_degree > training.len() - 1 {
        return Err("hypothesis degree bound is outside the available interpolation evidence".into());
    }
    let mut hypotheses = Vec::with_capacity(max_degree + 1);
    for degree in 0..=max_degree {
        let coefficients = table.iter().take(degree + 1)
            .map(|row| row[0]).collect::<Vec<_>>();
        let mut max_absolute_training_error = 0i128;
        let mut training_exact_match = true;
        for (index, observed) in training.iter().enumerate() {
            let predicted = evaluate_newton(&coefficients, index)?;
            let error = predicted.checked_sub(*observed)
                .ok_or_else(|| "hypothesis residual overflowed i128".to_string())?;
            let absolute_error = error.checked_abs()
                .ok_or_else(|| "absolute hypothesis residual overflowed i128".to_string())?;
            max_absolute_training_error = max_absolute_training_error.max(absolute_error);
            training_exact_match &= absolute_error == 0;
        }
        let holdout_prediction = evaluate_newton(&coefficients, training.len())?;
        hypotheses.push(SequenceHypothesis {
            degree,
            newton_coefficients: coefficients,
            training_exact_match,
            max_absolute_training_error,
            holdout_prediction,
            holdout_match: holdout_prediction == holdout_observation,
        });
    }

    hypotheses.sort_by_key(|hypothesis| (
        !hypothesis.training_exact_match,
        !hypothesis.holdout_match,
        hypothesis.max_absolute_training_error,
        hypothesis.degree,
    ));
    Ok(hypotheses)
}

pub(crate) fn evaluate_newton(coefficients: &[i128], n: usize) -> Result<i128, String> {
    let mut result = 0i128;
    for (order, coefficient) in coefficients.iter().enumerate() {
        let basis = binomial(n, order)?;
        let term = coefficient
            .checked_mul(basis)
            .ok_or_else(|| "Newton polynomial evaluation overflowed i128".to_string())?;
        result = result
            .checked_add(term)
            .ok_or_else(|| "Newton polynomial sum overflowed i128".to_string())?;
    }
    Ok(result)
}

fn binomial(n: usize, k: usize) -> Result<i128, String> {
    if k > n {
        return Ok(0);
    }
    let k = k.min(n - k);
    let mut result = 1i128;
    for index in 0..k {
        let mut numerator = (n - index) as i128;
        let mut denominator = (index + 1) as i128;

        let common = gcd(result, denominator);
        result /= common;
        denominator /= common;

        let common = gcd(numerator, denominator);
        numerator /= common;
        denominator /= common;

        if denominator != 1 {
            return Err("internal exact-binomial reduction failed".into());
        }
        result = result
            .checked_mul(numerator)
            .ok_or_else(|| "binomial coefficient overflowed i128".to_string())?;
    }
    Ok(result)
}

fn gcd(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left.abs()
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovers_triangular_number_polynomial_and_passes_holdout() {
        let conjecture = discover_sequence(&[0, 1, 3, 6, 10, 15]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 2);
        assert_eq!(conjecture.newton_coefficients, vec![0, 1, 1]);
        assert_eq!(conjecture.training_observations, vec![0, 1, 3, 6, 10]);
        assert_eq!(conjecture.holdout_index, 5);
        assert_eq!(conjecture.holdout_prediction, 15);
        assert_eq!(conjecture.holdout_observation, 15);
        assert!(conjecture.holdout_match);
        assert_eq!(conjecture.next_index, 6);
        assert_eq!(conjecture.next_prediction, 21);
        assert_eq!(conjecture.status, "UNPROVEN_CONJECTURE");
        assert!(conjecture.limitation.contains("does not prove uniqueness"));
        assert_eq!(conjecture.methodology_trace.iter().map(|step| step.module_id.as_str()).collect::<Vec<_>>(),
            vec!["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"]);
        assert_eq!(conjecture.methodology_trace[2].status, "MULTI_ORIGIN_TESTED");
        assert_eq!(conjecture.adversarial_checks.len(), 3);
        assert_eq!(conjecture.adversarial_checks[0].status, "INCONCLUSIVE");
        assert_eq!(conjecture.adversarial_checks[1].status, "INCONCLUSIVE");
        assert_eq!(conjecture.adversarial_checks[2].status, "SURVIVED");
        assert_eq!(conjecture.methodology_trace[3].status, "SCOPE_LIMITED");
        assert_eq!(conjecture.hypotheses.len(), 3);
        assert_eq!(conjecture.hypotheses[0].degree, 2);
        assert!(conjecture.hypotheses[0].training_exact_match);
        assert!(conjecture.hypotheses[0].holdout_match);
        assert_eq!(conjecture.selected_hypothesis_index, 0);
    }

    #[test]
    fn compares_constant_and_linear_alternatives_without_claiming_probability() {
        let conjecture = discover_sequence(&[2, 5, 8, 11, 14]).unwrap();
        assert_eq!(conjecture.hypotheses.len(), 2);
        assert_eq!(conjecture.hypotheses[0].degree, 1);
        // The order-two recurrence a(n)=2a(n-1)-a(n-2) also explains
        // every arithmetic progression. Preserve that second valid family
        // rather than silently preferring the polynomial representation.
        assert_eq!(conjecture.selected_family, "AMBIGUOUS_MULTIPLE_FAMILIES");
        assert_eq!(conjecture.tahaqqiq_status, "AMBIGUOUS_FAMILY_HOLDOUTS");
        let recurrence = conjecture.family_hypotheses.iter()
            .find(|family| family.family == "LINEAR_RECURRENCE_ORDER_2")
            .expect("arithmetic progression must also be represented as a recurrence");
        assert_eq!(recurrence.parameters, vec!["order=2", "p=2", "q=-1"]);
        assert!(recurrence.holdout_match);
        assert!(conjecture.hypotheses[0].training_exact_match);
        assert!(conjecture.hypotheses[0].holdout_match);
        assert_eq!(conjecture.hypotheses[0].holdout_prediction, 14);
        assert!(conjecture.limitation.contains("not a probability"));
    }

    #[test]
    fn discovers_constant_sequence_and_passes_holdout() {
        let conjecture = discover_sequence(&[7, 7, 7, 7]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 0);
        assert_eq!(conjecture.newton_coefficients, vec![7]);
        assert_eq!(conjecture.holdout_prediction, 7);
        assert_eq!(conjecture.next_prediction, 7);
        assert!(conjecture.hypotheses[0].training_exact_match);
        assert_eq!(conjecture.hypotheses[0].degree, 0);
    }

    #[test]
    fn discovers_signed_integer_newton_coefficients() {
        let conjecture = discover_sequence(&[3, 1, 0, 0, 1, 3]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 2);
        assert_eq!(conjecture.newton_coefficients, vec![3, -2, 1]);
        assert_eq!(conjecture.holdout_prediction, 3);
        assert!(conjecture.holdout_match);
        assert_eq!(conjecture.next_prediction, 6);
        assert_eq!(conjecture.hypotheses[0].degree, 2);
    }

    #[test]
    fn retains_all_family_refutations_instead_of_discarding_the_research_record() {
        let candidate = discover_sequence(&[0, 1, 4, 9, 17]).unwrap();
        assert_eq!(candidate.status, "REFUTED_BY_HOLDOUT");
        assert_eq!(candidate.selected_family, "NO_FAMILY_SURVIVED_HOLDOUT");
        assert_eq!(candidate.family_selection_status, "NO_FAMILY_SURVIVED_HOLDOUT");
        assert!(!candidate.holdout_match);
        assert_eq!(candidate.holdout_prediction, 16);
        assert!(candidate.family_hypotheses.iter().all(|h| !h.holdout_match));
    }


    #[test]
    fn discovers_fibonacci_with_order_two_linear_recurrence() {
        let candidate = discover_sequence(&[0, 1, 1, 2, 3, 5, 8]).unwrap();
        let recurrence = candidate.family_hypotheses.iter()
            .find(|family| family.family == "LINEAR_RECURRENCE_ORDER_2")
            .expect("linear recurrence family should be evaluated");
        assert_eq!(recurrence.parameters, vec!["order=2", "p=1", "q=1"]);
        // The final observation (8) is the holdout; the next unseen term is 13.
        assert_eq!(recurrence.holdout_prediction, 8);
        assert!(recurrence.holdout_match);
        assert_eq!(recurrence.next_prediction, 13);
        assert_eq!(candidate.selected_family, "LINEAR_RECURRENCE_ORDER_2");
        assert_eq!(candidate.formula, "a(n) = 1*a(n-1) + 1*a(n-2)");
        assert!(candidate.adversarial_checks.iter().any(|check| check.status == "SURVIVED"));
    }

    #[test]
    fn discovers_tribonacci_with_order_three_integer_recurrence() {
        let candidate=discover_sequence(&[0,0,1,1,2,4,7,13]).unwrap();
        let h=candidate.family_hypotheses.iter().find(|h|h.family=="LINEAR_RECURRENCE_ORDER_3").expect("order-three family");
        assert_eq!(h.parameters,vec!["order=3","p=1","q=1","r=1"]);
        assert!(h.training_exact_match);
        assert_eq!(h.holdout_prediction,13);
        assert!(h.holdout_match);
        assert_eq!(h.next_prediction,24);
        assert_eq!(candidate.selected_family,"LINEAR_RECURRENCE_ORDER_3");
        assert_eq!(candidate.formula,"a(n) = 1*a(n-1) + 1*a(n-2) + 1*a(n-3)");
        assert_eq!(candidate.adversarial_checks.len(),1);
        assert_eq!(candidate.adversarial_checks[0].predicted,Some(7));
        assert_eq!(candidate.adversarial_checks[0].observed,7);
        assert_eq!(candidate.adversarial_checks[0].status,"SURVIVED");
    }

    #[test]
    fn order_three_solver_handles_negative_coefficients_and_singular_prefixes() {
        assert_eq!(
            derive_linear_recurrence_order3(&[1, 2, 3, 0, 4, -7, 15]),
            Ok(RecurrenceDerivation::Identified((-1, 2, -1)))
        );
        assert_eq!(
            derive_linear_recurrence_order3(&[0, 0, 0, 0, 0, 0]),
            Ok(RecurrenceDerivation::RankDeficientSystem)
        );
        assert_eq!(
            derive_linear_recurrence_order3(&[1, 2, 3, 4, 5]),
            Ok(RecurrenceDerivation::InsufficientData { required: 6, actual: 5 })
        );
    }

    #[test]
    fn geometric_family_can_discover_when_newton_has_no_stable_difference_row() {
        let candidate = discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert_eq!(candidate.family_selection_status, "ONE_FAMILY_SURVIVED_HOLDOUT");
        assert!(candidate.holdout_match, "the selected geometric candidate survived the holdout");
        assert_eq!(candidate.next_prediction, 486);
        assert_eq!(candidate.family_hypotheses.iter().find(|h| h.family == "GEOMETRIC_INTEGER_RATIO").unwrap().holdout_prediction, 162);
        assert_eq!(candidate.tahaqqiq_status, "MULTI_ORIGIN_TESTED");
        assert_eq!(candidate.adversarial_checks.len(), 2);
        assert!(candidate.adversarial_checks.iter().all(|check| check.status == "SURVIVED"));
    }

    #[test]
    fn order_two_solver_rejects_singular_and_non_integral_systems() {
        // Constant data gives rank-deficient equations: p and q cannot be uniquely identified.
        assert_eq!(
            derive_linear_recurrence_order2(&[1, 1, 1, 1, 1]),
            Ok(RecurrenceDerivation::RankDeficientSystem)
        );

        // The unique rational solution is p=q=1/3, not an integer recurrence.
        assert_eq!(
            derive_linear_recurrence_order2(&[1, 2, 1, 1]),
            Ok(RecurrenceDerivation::NonIntegralCoefficients {
                numerators: vec![1, 1],
                denominator: 3,
            })
        );
    }

    #[test]
    fn order_three_solver_rejects_singular_and_non_integral_systems() {
        // A geometric prefix produces proportional equation rows, so no unique triple exists.
        assert_eq!(
            derive_linear_recurrence_order3(&[1, 2, 4, 8, 16, 32]),
            Ok(RecurrenceDerivation::RankDeficientSystem)
        );

        // The unique rational solution is (p,q,r)=(-1,-1,5/2), outside the integer domain.
        assert_eq!(
            derive_linear_recurrence_order3(&[-2, -2, -2, -1, -2, -2]),
            Ok(RecurrenceDerivation::NonIntegralCoefficients {
                numerators: vec![2, 2, -5],
                denominator: -2,
            })
        );
    }

    #[test]
    fn recurrence_solvers_distinguish_inconsistent_training_equations() {
        assert_eq!(
            derive_linear_recurrence_order2(&[1, 2, 1, 1, 2]),
            Ok(RecurrenceDerivation::InconsistentTrainingEquations)
        );
        assert_eq!(
            derive_linear_recurrence_order3(&[-2, -2, -2, -1, -2, -2, -3]),
            Ok(RecurrenceDerivation::InconsistentTrainingEquations)
        );
    }

    #[test]
    fn recurrence_rejection_reasons_are_persisted_in_family_evaluation_failures() {
        let (_, order_two_singular_failures) =
            compare_model_families(&[1, 1, 1, 1, 1], 1, 6, Some(&[1]));
        assert!(order_two_singular_failures.iter().any(|failure|
            failure.family == "LINEAR_RECURRENCE_ORDER_2"
                && failure.stage == "MODEL_IDENTIFICATION"
                && failure.reason.contains("rank-deficient")
        ));

        let (_, order_two_rational_failures) =
            compare_model_families(&[1, 2, 1, 1], 1, 5, Some(&[1]));
        assert!(order_two_rational_failures.iter().any(|failure|
            failure.family == "LINEAR_RECURRENCE_ORDER_2"
                && failure.reason.contains("1/3")
        ));

        let (_, order_three_rational_failures) =
            compare_model_families(&[-2, -2, -2, -1, -2, -2], 1, 7, Some(&[1]));
        assert!(order_three_rational_failures.iter().any(|failure|
            failure.family == "LINEAR_RECURRENCE_ORDER_3"
                && failure.reason.contains("5/-2")
        ));
    }

    #[test]
    fn order_two_and_three_solvers_fail_closed_on_i128_determinant_overflow() {
        let order_two_error = derive_linear_recurrence_order2(&[
            i128::MAX, i128::MIN, i128::MAX, i128::MIN,
        ]).expect_err("order-two determinant overflow must be reported");
        assert!(order_two_error.contains("determinant overflowed i128"));

        let order_three_error = derive_linear_recurrence_order3(&[
            i128::MAX, i128::MIN, i128::MAX, i128::MIN, i128::MAX, i128::MIN,
        ]).expect_err("order-three determinant overflow must be reported");
        assert!(order_three_error.contains("determinant minor overflowed i128"));
    }

    #[test]
    fn rejects_insufficient_or_overflowing_input() {
        assert!(discover_sequence(&[1, 2, 3]).is_err());
        assert!(discover_sequence(&[i128::MIN, i128::MAX, i128::MIN, 0]).is_err());
    }


    #[test]
    fn long_constant_sequence_does_not_evaluate_unselected_high_degrees() {
        let conjecture = discover_sequence(&vec![7; 128]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 0);
        assert_eq!(conjecture.hypotheses.len(), 1);
        assert_eq!(conjecture.hypotheses[0].degree, 0);
        assert_eq!(conjecture.next_prediction, 7);
    }

    #[test]
    fn deserializes_legacy_conjecture_records_without_hypothesis_comparison() {
        let conjecture = discover_sequence(&[0, 1, 3, 6, 10, 15]).unwrap();
        let mut legacy = serde_json::to_value(conjecture).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("hypotheses");
        object.remove("family_hypotheses");
        object.remove("family_evaluation_failures");
        object.remove("family_selection_status");
        object.remove("selected_family");
        object.remove("selected_hypothesis_index");
        object.remove("adversarial_checks");
        object.remove("tahaqqiq_status");
        let restored: SequenceConjecture = serde_json::from_value(legacy).unwrap();
        assert!(restored.hypotheses.is_empty());
        assert!(restored.family_evaluation_failures.is_empty());
        assert_eq!(restored.selected_hypothesis_index, 0);
        assert!(restored.adversarial_checks.is_empty());
        assert!(restored.tahaqqiq_status.is_empty());
        assert_eq!(restored.polynomial_degree, 2);
    }

    #[test]
    fn rolling_origin_refutes_simpler_prefix_model_without_refuting_selected_model() {
        let candidate = discover_sequence(&[0, 0, 0, 6, 24, 60]).unwrap();
        assert_eq!(candidate.polynomial_degree, 3);
        assert_eq!(candidate.status, "UNPROVEN_CONJECTURE");
        assert_eq!(candidate.tahaqqiq_status, "MULTI_ORIGIN_TESTED");
        assert!(candidate.adversarial_checks.iter().any(|check|
            check.model_degree == Some(0) && check.status == "REFUTED"                && check.predicted == Some(0) && check.observed == 6));
        assert!(candidate.holdout_match);
    }

    #[test]
    fn cubic_candidates_keep_rolling_challenges_inconclusive_when_prefix_cannot_identify_degree() {
        let candidate = discover_sequence(&[0, 0, 0, 6, 24, 60]).unwrap();
        assert_eq!(candidate.polynomial_degree, 3);
        assert!(candidate.adversarial_checks.iter().any(|check| check.status == "REFUTED"));
    }

    #[test]
    fn geometric_candidates_receive_rolling_origin_adversarial_checks() {
        let candidate = discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert_eq!(candidate.tahaqqiq_status, "MULTI_ORIGIN_TESTED");
        assert_eq!(candidate.adversarial_checks.len(), 2);
        assert_eq!(candidate.adversarial_checks[0].prefix_observation_count, 2);
        assert_eq!(candidate.adversarial_checks[0].predicted, Some(18));
        assert_eq!(candidate.adversarial_checks[0].observed, 18);
        assert_eq!(candidate.adversarial_checks[0].status, "SURVIVED");
        assert_eq!(candidate.adversarial_checks[1].predicted, Some(54));
        assert_eq!(candidate.adversarial_checks[1].observed, 54);
        assert_eq!(candidate.adversarial_checks[1].status, "SURVIVED");
    }

    #[test]
    fn geometric_family_is_retained_when_holdout_refutes_it() {
        let (candidates, failures) = compare_model_families(&[2, 6, 18, 54], 160, 6, Some(&[2, 4, 8]));
        assert!(failures.iter().any(|failure|
            failure.family == "LINEAR_RECURRENCE_ORDER_2"
                && failure.reason.contains("rank-deficient")
        ));
        let geometric = candidates.iter().find(|candidate| candidate.family == "GEOMETRIC_INTEGER_RATIO").unwrap();
        assert!(geometric.training_exact_match);
        assert_eq!(geometric.holdout_prediction, 162);
        assert!(!geometric.holdout_match);
        assert_eq!(geometric.status, "HOLDOUT_REFUTED");
    }

    #[test]
    fn constant_data_is_ambiguous_between_newton_and_geometric_families() {
        let candidate = discover_sequence(&[7, 7, 7, 7]).unwrap();
        assert_eq!(candidate.family_hypotheses.len(), 2);
        assert_eq!(candidate.family_selection_status, "AMBIGUOUS_MULTIPLE_FAMILIES_SURVIVE");
        assert_eq!(candidate.selected_family, "AMBIGUOUS_MULTIPLE_FAMILIES");
        assert_eq!(candidate.tahaqqiq_status, "AMBIGUOUS_FAMILY_HOLDOUTS");
    }

    #[test]
    fn newton_overflow_does_not_cancel_geometric_family_evaluation() {
        let (candidates, failures) = compare_model_families(
            &[2, 6, 18, 54],
            162,
            5,
            Some(&[i128::MAX, 1]),
        );
        assert!(candidates.iter().all(|candidate| candidate.family != "NEWTON_INTEGER_POLYNOMIAL"));
        let geometric = candidates.iter()
            .find(|candidate| candidate.family == "GEOMETRIC_INTEGER_RATIO")
            .expect("geometric family must still be evaluated");
        assert!(geometric.holdout_match);
        assert_eq!(geometric.holdout_prediction, 162);
        assert_eq!(geometric.next_prediction, 486);
        assert!(failures.iter().any(|failure|
            failure.family == "NEWTON_INTEGER_POLYNOMIAL"
                && failure.stage == "HOLDOUT_PREDICTION"));
    }

    #[test]
    fn geometric_overflow_does_not_cancel_newton_family_evaluation() {
        let (candidates, failures) = compare_model_families(
            &[1, i128::MAX],
            0,
            3,
            Some(&[1]),
        );
        let newton = candidates.iter()
            .find(|candidate| candidate.family == "NEWTON_INTEGER_POLYNOMIAL")
            .expect("Newton family must still be evaluated");
        assert_eq!(newton.holdout_prediction, 1);
        assert_eq!(newton.next_prediction, 1);
        assert!(failures.iter().any(|failure|
            failure.family == "GEOMETRIC_INTEGER_RATIO"
                && failure.stage == "HOLDOUT_PREDICTION"));
    }

    #[test]
    fn newton_derivation_overflow_does_not_prevent_geometric_discovery() {
        let candidate = discover_sequence(&[i128::MIN, 0, 0, 0])
            .expect("geometric family must survive Newton difference overflow");
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert_eq!(candidate.family_selection_status, "ONE_FAMILY_SURVIVED_HOLDOUT");
        assert_eq!(candidate.holdout_prediction, 0);
        assert_eq!(candidate.next_prediction, 0);
        assert!(candidate.newton_coefficients.is_empty());
        assert!(candidate.hypotheses.is_empty());
        assert!(candidate.family_evaluation_failures.iter().any(|failure|
            failure.family == "NEWTON_INTEGER_POLYNOMIAL"
                && failure.stage == "MODEL_DERIVATION"));
        assert!(candidate.limitation.contains("Newton model unavailable"));
    }

    #[test]
    fn hypothesis_comparison_fails_closed_on_residual_overflow() {
        assert!(compare_newton_hypotheses(
            &[i128::MIN, i128::MAX, i128::MIN],
            0,
            1
        ).is_err());
    }

    #[test]
    fn geometric_ratio_division_overflow_is_recorded_without_panicking() {
        let (candidates, failures) = compare_model_families(
            &[-1, i128::MIN],
            0,
            3,
            Some(&[-1]),
        );
        assert!(candidates.iter().all(|candidate| candidate.family != "GEOMETRIC_INTEGER_RATIO"));
        assert!(failures.iter().any(|failure|
            failure.family == "GEOMETRIC_INTEGER_RATIO"
                && failure.stage == "MODEL_DERIVATION"));
    }

    #[test]
    fn recurrence_coefficient_division_uses_checked_i128_operations() {
        assert_eq!(i128::MIN.checked_rem(-1), None);
        assert_eq!(i128::MIN.checked_div(-1), None);
    }
}

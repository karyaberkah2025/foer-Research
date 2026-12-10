use crate::methodology::{self, MethodologyStep};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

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
}

pub fn discover_sequence(values: &[i128]) -> Result<SequenceConjecture, String> {
    // TARTEEB: retain the original order and reserve the final observation as a holdout.
    let (training, holdout_observation) = methodology::tarteeb::partition_observations(values)?;

    // ISTIDLAL: derive an explicit model from the training prefix only.
    let inference = methodology::istidlal::derive_newton_model(training)?;
    let degree = inference.degree;
    let coefficients = inference.coefficients;

    // TAHAQQIQ: challenge the inferred model with the withheld observation.
    let holdout_index = training.len();
    let holdout_prediction = evaluate_newton(&coefficients, holdout_index)?;
    methodology::tahaqqiq::require_holdout_match(holdout_prediction, holdout_observation)?;

    let next_index = values.len();
    let next_prediction = evaluate_newton(&coefficients, next_index)?;
    let formula_terms = coefficients
        .iter()
        .enumerate()
        .map(|(order, coefficient)| format!("{coefficient}*C(n,{order})"))
        .collect::<Vec<_>>();
    let formula = format!("a(n) = {}", formula_terms.join(" + "));
    let created_at_unix_ms = now_unix_ms();
    let conjecture_id = format!(
        "seq-{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let limitation = methodology::umran::scope_limit(values.len(), degree);
    let methodology_trace = methodology::trace(values.len(), training.len(), degree);

    Ok(SequenceConjecture {
        conjecture_id,
        created_at_unix_ms,
        status: "UNPROVEN_CONJECTURE".into(),
        method: "NEWTON_FORWARD_FINITE_DIFFERENCES_WITH_HOLDOUT".into(),
        observations: values.to_vec(),
        training_observations: training.to_vec(),
        observed_count: values.len(),
        polynomial_degree: degree,
        newton_coefficients: coefficients,
        finite_difference_table: inference.finite_difference_table,
        formula,
        holdout_index,
        holdout_prediction,
        holdout_observation,
        holdout_match: true,
        next_index,
        next_prediction,
        limitation,
        methodology_trace,
    })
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
        assert_eq!(conjecture.methodology_trace[2].status, "HOLDOUT_PASSED");
        assert_eq!(conjecture.methodology_trace[3].status, "SCOPE_LIMITED");
    }

    #[test]
    fn discovers_constant_sequence_and_passes_holdout() {
        let conjecture = discover_sequence(&[7, 7, 7, 7]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 0);
        assert_eq!(conjecture.newton_coefficients, vec![7]);
        assert_eq!(conjecture.holdout_prediction, 7);
        assert_eq!(conjecture.next_prediction, 7);
    }

    #[test]
    fn discovers_signed_integer_newton_coefficients() {
        let conjecture = discover_sequence(&[3, 1, 0, 0, 1, 3]).unwrap();
        assert_eq!(conjecture.polynomial_degree, 2);
        assert_eq!(conjecture.newton_coefficients, vec![3, -2, 1]);
        assert_eq!(conjecture.holdout_prediction, 3);
        assert!(conjecture.holdout_match);
        assert_eq!(conjecture.next_prediction, 6);
    }

    #[test]
    fn rejects_candidate_that_fails_held_out_observation() {
        let error = discover_sequence(&[0, 1, 4, 9, 17]).unwrap_err();
        assert!(error.contains("one-step holdout"));
        assert!(error.contains("predicted 16, observed 17"));
    }

    #[test]
    fn refuses_to_extrapolate_without_stable_difference_evidence() {
        assert!(discover_sequence(&[1, 2, 4, 8]).is_err());
    }

    #[test]
    fn rejects_insufficient_or_overflowing_input() {
        assert!(discover_sequence(&[1, 2, 3]).is_err());
        assert!(discover_sequence(&[i128::MIN, i128::MAX, i128::MIN, 0]).is_err());
    }
}

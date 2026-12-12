use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MethodologyStep {
    pub module_id: String,
    pub intellectual_anchor: String,
    pub operation: String,
    pub evidence_basis: String,
    pub status: String,
    pub epistemic_limit: String,
}

pub struct NewtonInference {
    pub degree: usize,
    pub coefficients: Vec<i128>,
    pub finite_difference_table: Vec<Vec<i128>>,
}

/// TARTEEB — engineering interpretation of al-Khwarizmi's reduction/ordering:
/// preserve the input order and explicitly separate fitting evidence from holdout evidence.
pub mod tarteeb {
    pub fn partition_observations(values: &[i128]) -> Result<(&[i128], i128), String> {
        if values.len() < 4 {
            return Err("at least four terms are required: three for fitting and one held-out term".into());
        }
        if values.len() > 128 {
            return Err("sequence input is capped at 128 terms to bound exact arithmetic".into());
        }
        let (training, holdout) = values.split_at(values.len() - 1);
        Ok((training, holdout[0]))
    }
}

/// ISTIDLAL — engineering interpretation of Ibn Sina's structured inference:
/// derive an explicit candidate from declared premises using exact finite differences.
pub mod istidlal {
    use super::NewtonInference;

    pub fn derive_newton_model(training: &[i128]) -> Result<NewtonInference, String> {
        let mut table = vec![training.to_vec()];
        while table.last().expect("initial row exists").len() > 1 {
            let previous = table.last().expect("previous row exists");
            let mut next = Vec::with_capacity(previous.len() - 1);
            for pair in previous.windows(2) {
                next.push(pair[1].checked_sub(pair[0])
                    .ok_or_else(|| "finite-difference arithmetic overflowed i128".to_string())?);
            }
            table.push(next);
        }
        let degree = table.iter().enumerate()
            .find(|(_, row)| row.len() >= 2 && row.iter().all(|value| value == &row[0]))
            .map(|(degree, _)| degree)
            .ok_or_else(|| "no stable finite-difference row found in training prefix; no polynomial conjecture emitted".to_string())?;
        let coefficients = table.iter().take(degree + 1).map(|row| row[0]).collect::<Vec<_>>();
        Ok(NewtonInference {
            degree,
            coefficients,
            finite_difference_table: table.into_iter().take(degree + 1).collect(),
        })
    }
}

/// TAHAQQIQ — engineering interpretation of Ibn al-Haytham's test-and-refute discipline:
/// a candidate is rejected unless its prediction matches a genuinely held-out observation.
pub mod tahaqqiq {
    pub fn require_holdout_match(predicted: i128, observed: i128) -> Result<(), String> {
        if predicted != observed {
            return Err(format!(
                "candidate rejected by one-step holdout: predicted {predicted}, observed {observed}"
            ));
        }
        Ok(())
    }
}

/// UMRAN — engineering interpretation of Ibn Khaldun's contextual/source-critical method:
/// record the domain and evidence boundary; do not generalize beyond the supplied observations.
pub mod umran {
    pub fn scope_limit(observation_count: usize, degree: usize) -> String {
        format!(
            "UMRAN scope review: mathematical sequence only; {observation_count} finite observations; Newton degree {degree}; no external domain/source context was supplied. A one-step holdout does not prove uniqueness or a universal law."
        )
    }
}

#[derive(Debug, Clone)]
pub struct MethodologyEvidence {
    pub selected_family: String,
    pub candidate_record_count: usize,
    pub holdout_survivor_count: usize,
    pub family_diagnostic_count: usize,
    pub rolling_origin_count: usize,
    pub rolling_origin_survived_count: usize,
    pub rolling_origin_refuted_count: usize,
    pub rolling_origin_inconclusive_count: usize,
    pub tahaqqiq_status: String,
}

/// Build a trace from observed pipeline outcomes, never from assumed success labels.
pub fn trace(
    observation_count: usize,
    training_count: usize,
    degree: usize,
    evidence: &MethodologyEvidence,
) -> Vec<MethodologyStep> {
    let istidlal_status = if evidence.holdout_survivor_count > 1 {
        "AMBIGUOUS_MULTIPLE_HYPOTHESES"
    } else if evidence.holdout_survivor_count == 1 {
        "ONE_HYPOTHESIS_SURVIVED_HOLDOUT"
    } else {
        "NO_HYPOTHESIS_SURVIVED_HOLDOUT"
    };

    vec![
        MethodologyStep {
            module_id: "TARTEEB".into(),
            intellectual_anchor: "Al-Khwarizmi".into(),
            operation: "Preserve input order and partition fitting observations from an excluded holdout".into(),
            evidence_basis: format!(
                "{observation_count} ordered integer observations; {training_count} training terms; final observation withheld"
            ),
            status: "PARTITIONED".into(),
            epistemic_limit: "This sequence-specific ordering step is not yet a general scientific-data normalization pipeline".into(),
        },
        MethodologyStep {
            module_id: "ISTIDLAL".into(),
            intellectual_anchor: "Ibn Sina".into(),
            operation: "Derive and compare exact-integer Newton, geometric-ratio, order-two and order-three recurrence hypotheses".into(),
            evidence_basis: format!(
                "selected_family={}; candidate_records={}; holdout_survivors={}; family_diagnostic_records={}; Newton_degree={degree}",
                evidence.selected_family,
                evidence.candidate_record_count,
                evidence.holdout_survivor_count,
                evidence.family_diagnostic_count
            ),
            status: istidlal_status.into(),
            epistemic_limit: "This is bounded deterministic comparison over implemented sequence families; it is not probabilistic abductive inference, causal explanation, or proof of uniqueness".into(),
        },
        MethodologyStep {
            module_id: "TAHAQQIQ".into(),
            intellectual_anchor: "Ibn al-Haytham".into(),
            operation: "Challenge prefix-derived sequence models with rolling-origin observations and separately evaluate the final holdout".into(),
            evidence_basis: format!(
                "rolling_origin_checks={}; survived={}; refuted={}; inconclusive={}; final_family_disposition={}",
                evidence.rolling_origin_count,
                evidence.rolling_origin_survived_count,
                evidence.rolling_origin_refuted_count,
                evidence.rolling_origin_inconclusive_count,
                evidence.tahaqqiq_status
            ),
            status: evidence.tahaqqiq_status.clone(),
            epistemic_limit: "Challenges are limited to implemented sequence families and available prefixes; finite tests do not prove a universal law".into(),
        },
        MethodologyStep {
            module_id: "UMRAN".into(),
            intellectual_anchor: "Ibn Khaldun".into(),
            operation: "Record the scope boundary and explicitly withhold causal or cross-domain generalization when context is absent".into(),
            evidence_basis: format!(
                "numeric sequence only; {observation_count} finite observations; no external domain evidence, source context, causal mechanism, population, or confounder model supplied"
            ),
            status: "SCOPE_RECORDED_CAUSAL_REVIEW_NOT_PERFORMED".into(),
            epistemic_limit: "This is a scope guard, not causal validation, source criticism, or historical/social analysis".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_evidence() -> MethodologyEvidence {
        MethodologyEvidence {
            selected_family: "LINEAR_RECURRENCE_ORDER_2".into(),
            candidate_record_count: 3,
            holdout_survivor_count: 1,
            family_diagnostic_count: 2,
            rolling_origin_count: 4,
            rolling_origin_survived_count: 3,
            rolling_origin_refuted_count: 1,
            rolling_origin_inconclusive_count: 0,
            tahaqqiq_status: "MULTI_ORIGIN_TESTED".into(),
        }
    }

    #[test]
    fn trace_reports_observed_operations_and_does_not_claim_unperformed_causal_review() {
        let steps = trace(8, 7, 2, &sample_evidence());
        assert_eq!(
            steps.iter().map(|step| step.module_id.as_str()).collect::<Vec<_>>(),
            vec!["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"]
        );
        assert_eq!(steps[0].status, "PARTITIONED");
        assert!(steps[1].operation.contains("geometric-ratio"));
        assert!(steps[1].evidence_basis.contains("holdout_survivors=1"));
        assert_eq!(steps[1].status, "ONE_HYPOTHESIS_SURVIVED_HOLDOUT");
        assert!(steps[2].evidence_basis.contains("rolling_origin_checks=4"));
        assert_eq!(steps[2].status, "MULTI_ORIGIN_TESTED");
        assert_eq!(steps[3].status, "SCOPE_RECORDED_CAUSAL_REVIEW_NOT_PERFORMED");
        assert!(steps[3].epistemic_limit.contains("not causal validation"));
    }

    #[test]
    fn trace_preserves_ambiguity_between_multiple_surviving_hypotheses() {
        let mut evidence = sample_evidence();
        evidence.holdout_survivor_count = 2;
        evidence.selected_family = "AMBIGUOUS_MULTIPLE_FAMILIES".into();
        let steps = trace(7, 6, 1, &evidence);
        assert_eq!(steps[1].status, "AMBIGUOUS_MULTIPLE_HYPOTHESES");
    }
}

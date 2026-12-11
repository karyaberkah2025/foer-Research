use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub fn trace(
    observation_count: usize,
    training_count: usize,
    degree: usize,
) -> Vec<MethodologyStep> {
    vec![
        MethodologyStep {
            module_id: "TARTEEB".into(),
            intellectual_anchor: "Al-Khwarizmi".into(),
            operation: "Preserve sequence order; partition fitting prefix from held-out observation".into(),
            evidence_basis: format!("{observation_count} ordered integer observations; {training_count} training terms; final term withheld"),
            status: "PASSED".into(),
            epistemic_limit: "Normalization does not establish truth of a model".into(),
        },
        MethodologyStep {
            module_id: "ISTIDLAL".into(),
            intellectual_anchor: "Ibn Sina".into(),
            operation: "Derive an explicit Newton-basis candidate from exact finite differences".into(),
            evidence_basis: format!("Stable finite-difference row found at degree {degree}"),
            status: "CANDIDATE_DERIVED".into(),
            epistemic_limit: "Inference is conditional on the selected model family".into(),
        },
        MethodologyStep {
            module_id: "TAHAQQIQ".into(),
            intellectual_anchor: "Ibn al-Haytham".into(),
            operation: "Test one observation excluded from fitting (single holdout only)".into(),
            evidence_basis: "One-step holdout matched; no general counterexample search is implemented for this sequence domain".into(),
            status: "HOLDOUT_PASSED".into(),
            epistemic_limit: "A single held-out falsification opportunity is not systematic adversarial search or universal verification".into(),
        },
        MethodologyStep {
            module_id: "UMRAN".into(),
            intellectual_anchor: "Ibn Khaldun".into(),
            operation: "Record mathematical domain, data-provenance boundary, and limits of generalization".into(),
            evidence_basis: format!("{observation_count} observations; no external domain, source provenance, or causal model supplied"),
            status: "SCOPE_LIMITED".into(),
            epistemic_limit: "This records missing context; it does not perform causal validation, source criticism, or historical/social analysis".into(),
        },
    ]
}

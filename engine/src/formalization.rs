use crate::{
    config::MizanConfig,
    discovery::SequenceConjecture,
    verifier,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const FORMALIZATION_ID: &str = "NEWTON_FORWARD_DIFFERENCE_TRIANGULAR_SPECIALIZATION_V1";
const SCOPE_LIMIT: &str = "The proof establishes that the explicitly formalized Newton polynomial model Nat.choose n 1 + Nat.choose n 2 equals the triangular finite sum for every Nat and matches the recorded observations. Finite observations do not uniquely determine an arbitrary unknown sequence.";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceProofReport {
    pub proof_id: String,
    pub conjecture_id: String,
    pub created_at_unix_ms: u64,
    pub status: String,
    pub formalization: String,
    pub theorem_name: String,
    pub statement: String,
    pub candidate_model: String,
    pub generated_lean_path: String,
    pub generated_lean_sha256: String,
    pub artifact_sha256: String,
    pub lean_version: String,
    pub axiom_dependencies: Vec<String>,
    pub checked_observations: usize,
    pub diagnostics: Vec<String>,
    pub scope_limit: String,
}

impl SequenceProofReport {
    pub fn is_proven(&self) -> bool {
        self.status == "FORMALLY_PROVEN"
    }
}

pub fn prove_sequence_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
) -> SequenceProofReport {
    let created_at_unix_ms = now_unix_ms();
    let suffix = candidate.conjecture_id.strip_prefix("seq-").unwrap_or("");
    let safe_id = !suffix.is_empty()
        && suffix.len() <= 64
        && suffix.bytes().all(|byte| byte.is_ascii_hexdigit());
    let mut report = SequenceProofReport {
        proof_id: format!("proof-{}", if safe_id { suffix } else { "invalid" }),
        conjecture_id: candidate.conjecture_id.clone(),
        created_at_unix_ms,
        status: "FORMALIZATION_UNSUPPORTED".into(),
        formalization: FORMALIZATION_ID.into(),
        theorem_name: String::new(),
        statement: String::new(),
        candidate_model: "Nat.choose n 1 + Nat.choose n 2 (Newton coefficients [0, 1, 1])".into(),
        generated_lean_path: String::new(),
        generated_lean_sha256: String::new(),
        artifact_sha256: String::new(),
        lean_version: "unavailable".into(),
        axiom_dependencies: Vec::new(),
        checked_observations: 0,
        diagnostics: Vec::new(),
        scope_limit: SCOPE_LIMIT.into(),
    };

    if !safe_id {
        report.diagnostics.push("candidate identifier is not a generated seq-<hex> identifier".into());
        return report;
    }
    if let Err(reason) = validate_triangular_candidate(candidate) {
        report.diagnostics.push(reason);
        return report;
    }

    let suffix = suffix.to_ascii_lowercase();
    let model_name = format!("mizan_seq_{suffix}_model");
    let triangular_name = format!("mizan_seq_{suffix}_is_triangular");
    let identity_name = format!("mizan_seq_{suffix}_sum_identity");
    let observations_name = format!("mizan_seq_{suffix}_observations");
    let theorem_name = format!("mizan_seq_{suffix}_formal_bundle");
    report.theorem_name = theorem_name.clone();
    let observations = candidate.observations.iter().enumerate()
        .map(|(index, value)| format!("{model_name} {index} = {value}"))
        .collect::<Vec<_>>()
        .join(" ∧ ");
    report.statement = format!(
        "(∀ n : Nat, {model_name} n = (Finset.range (n + 1)).sum id) ∧ ({observations})"
    );

    let lean_dir = engine_dir.join(&config.lean.project_dir);
    let expected_toolchain = match fs::read_to_string(lean_dir.join("lean-toolchain")) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot read pinned Lean toolchain: {error}"));
            return report;
        }
    };
    let version = match verifier::run("lean", &["--version"], &lean_dir) {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        Ok(output) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("Lean version command failed: {}", String::from_utf8_lossy(&output.stderr)));
            return report;
        }
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("Lean version command unavailable: {error}"));
            return report;
        }
    };
    report.lean_version = version.clone();
    let expected_version = expected_toolchain.rsplit(':').next().unwrap_or(expected_toolchain.as_str()).trim_start_matches('v');
    if !version.contains(expected_version) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("Lean toolchain drift: expected {expected_version}, detected {version}"));
        return report;
    }

    let build = match verifier::run("lake", &["build", &config.lean.library], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("Lake build could not complete: {error}"));
            return report;
        }
    };
    if !build.status.success() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("Lake build failed (exit {:?}): {}", build.status.code(), String::from_utf8_lossy(&build.stderr)));
        return report;
    }

    let source = format!(
        "import {module}\n\n\
         /- Generated from a validated Newton forward-difference candidate.\n\
            This formalizes the model; it does not infer uniqueness from finite data. -/\n\
         def {model_name} (n : Nat) : Nat := Nat.choose n 1 + Nat.choose n 2\n\n\
         theorem {triangular_name} (n : Nat) :\n\
             Nat.choose n 1 + Nat.choose n 2 = n * (n + 1) / 2 := by\n\
           rw [Nat.choose_one_right, Nat.choose_two_right]\n\
           calc\n\
             n + n * (n - 1) / 2 = n * (n - 1) / 2 + n := Nat.add_comm _ _\n\
             _ = (n + 1) * ((n + 1) - 1) / 2 := (Nat.triangle_succ n).symm\n\
             _ = n * (n + 1) / 2 := by\n\
               simpa using congrArg (fun value : Nat => value / 2) (Nat.mul_comm (n + 1) n)\n\n\
         theorem {identity_name} :\n\
             ∀ n : Nat, {model_name} n = (Finset.range (n + 1)).sum id := by\n\
           intro n\n\
           calc\n\
             {model_name} n = n * (n + 1) / 2 := {triangular_name} n\n\
             _ = (Finset.range (n + 1)).sum id := (sum_of_naturals n).symm\n\n\
         theorem {observations_name} :\n\
             {observations} := by\n\
           norm_num [{model_name}, Nat.choose]\n\n\
         theorem {theorem_name} :\n\
             (∀ n : Nat, {model_name} n = (Finset.range (n + 1)).sum id) ∧\n\
             ({observations}) := by\n\
           exact ⟨{identity_name}, {observations_name}⟩\n\n\
         #print axioms {theorem_name}\n",
        module = config.lean.module,
    );

    let relative = PathBuf::from(".mizan").join("discovery").join(format!("{suffix}.lean"));
    let full_path = lean_dir.join(&relative);
    if let Some(parent) = full_path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot create generated Lean workspace: {error}"));
            return report;
        }
    }
    let mut generated = match OpenOptions::new().write(true).create_new(true).open(&full_path) {
        Ok(file) => file,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot create unique generated Lean source: {error}"));
            return report;
        }
    };
    if let Err(error) = generated.write_all(source.as_bytes()) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("cannot write generated Lean source: {error}"));
        return report;
    }
    drop(generated);

    report.generated_lean_path = relative.to_string_lossy().into_owned();
    report.generated_lean_sha256 = sha256(source.as_bytes());
    report.artifact_sha256 = match verifier::artifact_digest(engine_dir) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot digest trusted artifacts: {error}"));
            return report;
        }
    };

    let relative_string = relative.to_string_lossy().into_owned();
    let proof = match verifier::run("lake", &["env", "lean", &relative_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated Lean proof check did not complete: {error}"));
            return report;
        }
    };
    let stdout = String::from_utf8_lossy(&proof.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&proof.stderr).into_owned();
    if !proof.status.success() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("generated Lean proof failed (exit {:?}): {stderr}", proof.status.code()));
        report.diagnostics.push(stdout);
        return report;
    }

    let dependencies = match verifier::parse_axiom_dependencies(&stdout, &theorem_name) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated theorem axiom audit is inconclusive: {error}"));
            report.diagnostics.extend([stdout, stderr]);
            return report;
        }
    };
    let forbidden = dependencies.iter()
        .filter(|axiom| !config.lean.allowed_axioms.contains(axiom))
        .cloned()
        .collect::<Vec<_>>();
    report.axiom_dependencies = dependencies;
    if !forbidden.is_empty() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("generated theorem uses non-allowlisted axioms: {}", forbidden.join(", ")));
        report.diagnostics.extend([stdout, stderr]);
        return report;
    }

    report.status = "FORMALLY_PROVEN".into();
    report.checked_observations = candidate.observations.len();
    report.diagnostics.push("Lean elaborated the generated Newton-model theorem and the complete recorded-observation conjunction.".into());
    report.diagnostics.push(format!(
        "Lean kernel axiom audit passed with dependencies: {}",
        if report.axiom_dependencies.is_empty() { "(none)".into() } else { report.axiom_dependencies.join(", ") }
    ));
    report.diagnostics.push(format!("Generated source SHA-256: {}", report.generated_lean_sha256));
    report.diagnostics.push(format!("Trusted artifact SHA-256: {}", report.artifact_sha256));
    report.diagnostics.push("This is a proof about the explicit polynomial model, not a proof that finite observations uniquely determine an unknown sequence.".into());
    report
}

fn validate_triangular_candidate(candidate: &SequenceConjecture) -> Result<(), String> {
    if candidate.status != "UNPROVEN_CONJECTURE"
        || candidate.method != "NEWTON_FORWARD_FINITE_DIFFERENCES_WITH_HOLDOUT"
        || candidate.polynomial_degree != 2
        || candidate.newton_coefficients.as_slice() != &[0, 1, 1]
    {
        return Err("no formalizer is registered for this candidate signature; supported signature is degree 2 with Newton coefficients [0, 1, 1]".into());
    }
    if candidate.observations.len() < 4
        || candidate.observed_count != candidate.observations.len()
        || candidate.training_observations != candidate.observations[..candidate.observations.len() - 1]
    {
        return Err("candidate observation/training provenance is inconsistent".into());
    }
    if candidate.holdout_index != candidate.training_observations.len()
        || candidate.holdout_observation != *candidate.observations.last().unwrap()
        || candidate.holdout_prediction != candidate.holdout_observation
        || !candidate.holdout_match
        || candidate.next_index != candidate.observations.len()
    {
        return Err("candidate holdout metadata is inconsistent".into());
    }
    for (index, observed) in candidate.observations.iter().enumerate() {
        if *observed < 0 || Some(*observed) != triangular_number(index) {
            return Err(format!("observation at index {index} does not match the recognized Newton polynomial model"));
        }
    }
    if Some(candidate.next_prediction) != triangular_number(candidate.next_index) {
        return Err("candidate next-term prediction does not match the recognized Newton polynomial model".into());
    }
    Ok(())
}

fn triangular_number(index: usize) -> Option<i128> {
    let n = i128::try_from(index).ok()?;
    n.checked_mul(n.checked_add(1)?)?.checked_div(2)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::discover_sequence;

    #[test]
    fn rejects_candidates_outside_the_registered_formalization_domain() {
        let candidate = discover_sequence(&[1, 4, 9, 16, 25]).unwrap();
        assert!(validate_triangular_candidate(&candidate).is_err());
    }

    #[test]
    fn live_discovery_candidate_crosses_formalization_lean_audit_and_ledger_payload() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        let candidate = discover_sequence(&[0, 1, 3, 6, 10, 15]).unwrap();
        let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
        assert!(report.is_proven(), "{:?}", report.diagnostics);
        assert_eq!(report.checked_observations, 6);
        assert_eq!(report.generated_lean_sha256.len(), 64);
        assert_eq!(report.artifact_sha256.len(), 64);
        assert!(report.axiom_dependencies.iter().all(|axiom| config.lean.allowed_axioms.contains(axiom)));
    }
}

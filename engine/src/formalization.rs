use crate::{
    config::MizanConfig,
    discovery::{self, SequenceConjecture},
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct LemmaObligation {
    lemma_id: String,
    role: String,
    coefficient_order: Option<usize>,
    coefficient: Option<String>,
    reusable_lemma: String,
    depends_on: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct LemmaSearchPlan {
    schema_version: u32,
    search_family: String,
    search_order: Vec<String>,
    obligations: Vec<LemmaObligation>,
    scope_limit: String,
}

fn plan_newton_lemma_search(coefficients: &[i128]) -> Result<LemmaSearchPlan, String> {
    if coefficients.is_empty() || coefficients.len() > 17 {
        return Err("lemma search is bounded to signed Newton degree 0..=16".into());
    }
    let mut obligations = vec![
        LemmaObligation {
            lemma_id: "sum_choose_fixed".into(),
            role: "TRUSTED_LIBRARY_LEMMA".into(),
            coefficient_order: None,
            coefficient: None,
            reusable_lemma: "Mizan.sum_choose_fixed".into(),
            depends_on: vec![],
        },
        LemmaObligation {
            lemma_id: "sum_scaled_choose_int".into(),
            role: "TRUSTED_LIBRARY_LEMMA".into(),
            coefficient_order: None,
            coefficient: None,
            reusable_lemma: "Mizan.sum_scaled_choose_int".into(),
            depends_on: vec!["sum_choose_fixed".into()],
        },
    ];
    for (order, coefficient) in coefficients.iter().enumerate().filter(|(_, value)| **value != 0) {
        obligations.push(LemmaObligation {
            lemma_id: format!("scaled-binomial-sum-r{order}"),
            role: "TERM_SUMMATION_INSTANCE".into(),
            coefficient_order: Some(order),
            coefficient: Some(coefficient.to_string()),
            reusable_lemma: "sum_scaled_choose_int".into(),
            depends_on: vec!["sum_scaled_choose_int".into()],
        });
    }
    let term_dependencies = obligations.iter().map(|item| item.lemma_id.clone()).collect::<Vec<_>>();
    obligations.push(LemmaObligation {
        lemma_id: "finite-sum-reconstruction".into(),
        role: "FINITE_SUM_REARRANGEMENT".into(),
        coefficient_order: None,
        coefficient: None,
        reusable_lemma: "Finset.sum_comm + Finset.sum_congr".into(),
        depends_on: term_dependencies,
    });
    obligations.push(LemmaObligation {
        lemma_id: "finite-difference-coefficient-model".into(),
        role: "MODEL_CONSTRUCTION".into(),
        coefficient_order: None,
        coefficient: None,
        reusable_lemma: "generated Newton coefficient definition".into(),
        depends_on: vec![],
    });
    obligations.push(LemmaObligation {
        lemma_id: "observation-conjunction".into(),
        role: "MODEL_OBSERVATION_CHECK".into(),
        coefficient_order: None,
        coefficient: None,
        reusable_lemma: "Lean norm_num".into(),
        depends_on: vec!["finite-difference-coefficient-model".into()],
    });
    obligations.push(LemmaObligation {
        lemma_id: "formal-bundle".into(),
        role: "FINAL_THEOREM_BUNDLE".into(),
        coefficient_order: None,
        coefficient: None,
        reusable_lemma: "Lean kernel checked conjunction".into(),
        depends_on: vec!["finite-sum-reconstruction".into(), "observation-conjunction".into()],
    });
    let plan = LemmaSearchPlan {
        schema_version: 1,
        search_family: "SIGNED_INTEGER_NEWTON_FINITE_SUM".into(),
        search_order: vec!["TERMWISE_SCALED_BINOMIAL_LEMMAS".into(),"GENERIC_NEWTON_FINITE_SUM_FALLBACK".into()],
        obligations,
        scope_limit: "Bounded library-directed tactic strategy selection for signed-integer Newton polynomials, degree <=16; not general-domain conjecture or autonomous lemma discovery.".into(),
    };
    validate_lemma_search_plan(&plan)?;
    Ok(plan)
}

fn validate_lemma_search_plan(plan: &LemmaSearchPlan) -> Result<(), String> {
    use std::collections::{HashMap, HashSet};
    let mut by_id = HashMap::new();
    for obligation in &plan.obligations {
        if obligation.lemma_id.trim().is_empty() || by_id.insert(obligation.lemma_id.as_str(), obligation).is_some() {
            return Err(format!("lemma plan contains an empty or duplicate obligation id: {}", obligation.lemma_id));
        }
    }
    for obligation in &plan.obligations {
        for dependency in &obligation.depends_on {
            if !by_id.contains_key(dependency.as_str()) {
                return Err(format!("lemma obligation {} references missing dependency {}", obligation.lemma_id, dependency));
            }
        }
    }
    fn visit<'a>(
        id: &'a str,
        by_id: &HashMap<&'a str, &'a LemmaObligation>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> Result<(), String> {
        if visited.contains(id) { return Ok(()); }
        if !visiting.insert(id) { return Err(format!("lemma dependency cycle detected at {id}")); }
        let obligation = by_id.get(id).ok_or_else(|| format!("unknown lemma obligation {id}"))?;
        for dependency in &obligation.depends_on {
            visit(dependency.as_str(), by_id, visiting, visited)?;
        }
        visiting.remove(id);
        visited.insert(id);
        Ok(())
    }
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    for id in by_id.keys() { visit(id, &by_id, &mut visiting, &mut visited)?; }
    Ok(())
}

impl SequenceProofReport {
    pub fn is_proven(&self) -> bool {
        self.status == "FORMALLY_PROVEN"
    }
}

fn is_supported_newton_discovery_method(method: &str) -> bool {
    method == "NEWTON_FORWARD_FINITE_DIFFERENCES_WITH_HOLDOUT"
        || method == "MULTI_FAMILY_SEQUENCE_HYPOTHESES_WITH_SHARED_HOLDOUT"
}

pub fn prove_sequence_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
) -> SequenceProofReport {
    if candidate.selected_family == "GEOMETRIC_INTEGER_RATIO" {
        return prove_geometric_sequence_candidate(config, candidate, engine_dir);
    }
    if let Some(order) = recurrence_order_from_family(&candidate.selected_family) {
        return prove_linear_recurrence_candidate(config, candidate, engine_dir, order);
    }
    let newton_family_survived = candidate.family_hypotheses.iter()
        .any(|hypothesis| hypothesis.family == "NEWTON_INTEGER_POLYNOMIAL" && hypothesis.holdout_match);
    let selected_family_allows_newton_proof = candidate.selected_family == "NEWTON_INTEGER_POLYNOMIAL"
        || (candidate.selected_family == "AMBIGUOUS_MULTIPLE_FAMILIES" && newton_family_survived)
        || (candidate.selected_family.is_empty()
            && candidate.method == "NEWTON_FORWARD_FINITE_DIFFERENCES_WITH_HOLDOUT");
    if !selected_family_allows_newton_proof {
        return SequenceProofReport {
            proof_id: format!("proof-{}", candidate.conjecture_id.strip_prefix("seq-").unwrap_or("invalid")),
            conjecture_id: candidate.conjecture_id.clone(),
            created_at_unix_ms: now_unix_ms(),
            status: "FORMALIZATION_UNSUPPORTED".into(),
            formalization: "NO_FORMALIZER_FOR_SELECTED_FAMILY".into(),
            theorem_name: String::new(),
            statement: String::new(),
            candidate_model: format!("{} with parameters {:?}", candidate.selected_family, candidate.family_hypotheses.iter().find(|h| h.family == candidate.selected_family).map(|h| &h.parameters)),
            generated_lean_path: String::new(),
            generated_lean_sha256: String::new(),
            artifact_sha256: String::new(),
            lean_version: "not-invoked".into(),
            axiom_dependencies: Vec::new(),
            checked_observations: candidate.training_observations.len(),
            diagnostics: vec!["No family-specific Lean formalizer is registered; empirical holdout survival is not a formal proof.".into()],
            scope_limit: "This candidate is an empirical sequence hypothesis only. No theorem-level claim was generated.".into(),
        };
    }
    if candidate.polynomial_degree <= 1
        && candidate.newton_coefficients.iter().all(|coefficient| *coefficient >= 0)
    {
        return prove_low_degree_candidate(config, candidate, engine_dir);
    }
    if candidate.newton_coefficients != [0, 1, 1] {
        return prove_general_newton_candidate(config, candidate, engine_dir);
    }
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

    if let Err(error) = verifier::rebuild_trusted_lean_library(&lean_dir, &config.lean.library) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("targeted clean/re-hash Lean build failed: {error}"));
        return report;
    }

    let source = format!(
r#"import {module}

/- Generated from a validated Newton forward-difference candidate.
   This formalizes the model; it does not infer uniqueness from finite data. -/
def {model_name} (n : Nat) : Nat := Nat.choose n 1 + Nat.choose n 2

theorem {triangular_name} (n : Nat) :
    Nat.choose n 1 + Nat.choose n 2 = n * (n + 1) / 2 := by
  rw [Nat.choose_one_right, Nat.choose_two_right]
  calc
    n + n * (n - 1) / 2 = n * (n - 1) / 2 + n := Nat.add_comm _ _
    _ = (n + 1) * ((n + 1) - 1) / 2 := (Nat.triangle_succ n).symm
    _ = n * (n + 1) / 2 := by
      simpa using congrArg (fun value : Nat => value / 2) (Nat.mul_comm (n + 1) n)

theorem {identity_name} :
    ∀ n : Nat, {model_name} n = (Finset.range (n + 1)).sum id := by
  intro n
  calc
    {model_name} n = n * (n + 1) / 2 := {triangular_name} n
    _ = (Finset.range (n + 1)).sum id := (sum_of_naturals n).symm

theorem {observations_name} :
    {observations} := by
  norm_num [{model_name}, Nat.choose]

theorem {theorem_name} :
    (∀ n : Nat, {model_name} n = (Finset.range (n + 1)).sum id) ∧
    ({observations}) := by
  exact ⟨{identity_name}, {observations_name}⟩

#print axioms {theorem_name}
"#,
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
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "before Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
    report.artifact_sha256 = match verifier::artifact_digest(engine_dir) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot digest trusted artifacts: {error}"));
            return report;
        }
    };

    let relative_string = relative.to_string_lossy().into_owned();
    let import_digests_before = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot hash Lean source/.olean closure before checking: {error}")); return report; }
    };
    let import_closure_diagnostic = format!(
        "Lean source closure SHA-256 {}; .olean closure SHA-256 {}; checker isolation {}",
        import_digests_before.source_sha256, import_digests_before.olean_sha256, verifier::checker_isolation_label()
    );
    let proof = match verifier::run_lean_checker("lake", &["env", "lean", "--trust=0", &relative_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated Lean proof check did not complete: {error}"));
            return report;
        }
    };
    let import_digests_after = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot recheck Lean source/.olean closure: {error}")); return report; }
    };
    if import_digests_before != import_digests_after {
        report.status = "UNKNOWN".into();
        report.diagnostics.push("Lean source/.olean import closure changed during checker execution".into());
        return report;
    }
    report.diagnostics.push(import_closure_diagnostic);
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "after Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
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



fn prove_general_newton_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
) -> SequenceProofReport {
    let suffix = candidate.conjecture_id.strip_prefix("seq-").unwrap_or("");
    let safe_id = !suffix.is_empty() && suffix.len() <= 64
        && suffix.bytes().all(|byte| byte.is_ascii_hexdigit());
    let degree = candidate.polynomial_degree;
    let coefficients = &candidate.newton_coefficients;
    let mut report = SequenceProofReport {
        proof_id: format!("proof-{}", if safe_id { suffix } else { "invalid" }),
        conjecture_id: candidate.conjecture_id.clone(),
        created_at_unix_ms: now_unix_ms(),
        status: "FORMALIZATION_UNSUPPORTED".into(),
        formalization: "NEWTON_FINITE_SUM_GENERAL_INT_COEFFICIENTS_V2".into(),
        theorem_name: String::new(),
        statement: String::new(),
        candidate_model: "finite Newton-basis polynomial with signed integer coefficients".into(),
        generated_lean_path: String::new(),
        generated_lean_sha256: String::new(),
        artifact_sha256: String::new(),
        lean_version: "unavailable".into(),
        axiom_dependencies: Vec::new(),
        checked_observations: 0,
        diagnostics: Vec::new(),
        scope_limit: "The Lean theorem proves the finite-sum identity for the explicit Newton-basis polynomial with signed integer coefficients, and separately proves every recorded observation. Coefficients are bounded by i128 at discovery time and degree is capped at 16. Finite observations do not uniquely determine an arbitrary unknown sequence.".into(),
    };
    if !safe_id {
        report.diagnostics.push("candidate identifier is not a generated seq-<hex> identifier".into());
        return report;
    }
    if degree > 16 || coefficients.len() != degree + 1
        || candidate.status != "UNPROVEN_CONJECTURE"
        || !is_supported_newton_discovery_method(&candidate.method)
        || candidate.observations.len() < degree + 3
        || candidate.observed_count != candidate.observations.len()
        || candidate.training_observations != candidate.observations[..candidate.observations.len() - 1]
        || candidate.holdout_index != candidate.training_observations.len()
        || candidate.holdout_observation != *candidate.observations.last().unwrap()
        || candidate.holdout_prediction != candidate.holdout_observation
        || !candidate.holdout_match
        || candidate.next_index != candidate.observations.len()
        || candidate.finite_difference_table.len() != degree + 1
        || candidate.finite_difference_table.iter().map(|row| row.first().copied()).collect::<Option<Vec<_>>>().as_deref() != Some(coefficients.as_slice())
    {
        report.diagnostics.push("candidate metadata, degree cap (16), or finite-difference signature is outside the signed-integer Newton formalization domain".into());
        return report;
    }
    for (index, observed) in candidate.observations.iter().enumerate() {
        match discovery::evaluate_newton(coefficients, index) {
            Ok(predicted) if predicted == *observed => {}
            Ok(predicted) => {
                report.diagnostics.push(format!("observation at index {index} does not match the Newton model: predicted {predicted}, observed {observed}"));
                return report;
            }
            Err(error) => {
                report.diagnostics.push(format!("Newton model evaluation failed at index {index}: {error}"));
                return report;
            }
        }
    }
    match discovery::evaluate_newton(coefficients, candidate.next_index) {
        Ok(predicted) if predicted == candidate.next_prediction => {}
        Ok(predicted) => {
            report.diagnostics.push(format!("next-term prediction does not match the Newton model: expected {predicted}, candidate reports {}", candidate.next_prediction));
            return report;
        }
        Err(error) => {
            report.diagnostics.push(format!("Newton model next-term evaluation failed: {error}"));
            return report;
        }
    }

    let lemma_plan = match plan_newton_lemma_search(coefficients) {
        Ok(plan) => plan,
        Err(error) => { report.diagnostics.push(error); return report; }
    };
    report.diagnostics.push(format!(
        "LEMMA_SEARCH_PLAN: {}",
        serde_json::to_string(&lemma_plan).unwrap_or_else(|_| "{\"serialization\":\"failed\"}".into())
    ));

    let suffix = suffix.to_ascii_lowercase();
    let coeff_name = format!("mizan_seq_{suffix}_coeff");
    let model_name = format!("mizan_seq_{suffix}_model");
    let sum_name = format!("mizan_seq_{suffix}_sum_identity");
    let scaled_sum_name = format!("mizan_seq_{suffix}_scaled_binomial_sum");
    let observations_name = format!("mizan_seq_{suffix}_observations");
    let theorem_name = format!("mizan_seq_{suffix}_formal_bundle");
    let coefficient_arms = coefficients.iter().enumerate()
        .map(|(index, value)| format!("  | {index} => {value}"))
        .collect::<Vec<_>>().join("\n");
    let coeff_definition = format!(
        "def {coeff_name} (r : Nat) : Int :=\n  match r with\n{coefficient_arms}\n  | _ => 0"
    );
    let model_definition = format!(
        "def {model_name} (n : Nat) : Int := (Finset.range {}).sum (fun r => {coeff_name} r * (Nat.choose n r : Int))",
        coefficients.len()
    );
    let sum_statement = format!(
        "∀ n : Nat, (Finset.range (n + 1)).sum (fun k => {model_name} k) = (Finset.range {}).sum (fun r => {coeff_name} r * (Nat.choose (n + 1) (r + 1) : Int))",
        coefficients.len()
    );
    let observations = candidate.observations.iter().enumerate()
        .map(|(index, value)| format!("{model_name} {index} = ({value} : Int)"))
        .collect::<Vec<_>>().join(" ∧ ");
    report.theorem_name = theorem_name.clone();
    report.statement = format!("({sum_statement}) ∧ ({observations})");
    report.candidate_model = format!(
        "a(n) = {}",
        coefficients.iter().enumerate().map(|(r, c)| format!("{c}*C(n,{r})")).collect::<Vec<_>>().join(" + ")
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
    if let Err(error) = verifier::rebuild_trusted_lean_library(&lean_dir, &config.lean.library) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("targeted clean/re-hash Lean build failed: {error}"));
        return report;
    }

    let proof_search_attempts = lemma_plan.search_order.iter().map(|strategy| {
        match strategy.as_str() {
            "TERMWISE_SCALED_BINOMIAL_LEMMAS" => format!(
                "  | (simp only [{model_name}]; rw [Finset.sum_comm]; apply Finset.sum_congr rfl; intro r hr; exact {scaled_sum_name} n r)"
            ),
            "GENERIC_NEWTON_FINITE_SUM_FALLBACK" => format!(
                "  | simpa [{model_name}] using sum_newton_polynomial_int {coeff_name} {degree} n"
            ),
            _ => "  | fail_if_success exact True.intro".into(),
        }
    }).collect::<Vec<_>>().join("\n");

    let source = format!(
        r#"import {module}

/- Generated from a validated finite Newton-basis candidate.
   The bounded lemma planner tries a termwise reusable lemma first, then the
   generic Newton finite-sum fallback. Lean elaborates and checks the chosen term. -/
{coeff_definition}

{model_definition}

theorem {scaled_sum_name} (n r : Nat) :
    (Finset.range (n + 1)).sum (fun k => {coeff_name} r * (Nat.choose k r : Int))
      = {coeff_name} r * (Nat.choose (n + 1) (r + 1) : Int) := by
  exact sum_scaled_choose_int ({coeff_name} r) n r

theorem {sum_name} :
    {sum_statement} := by
  intro n
  first
{proof_search_attempts}

theorem {observations_name} :
    ({observations}) := by
  norm_num [{model_name}, {coeff_name}, Finset.sum_range_succ, Nat.choose_two_right]

theorem {theorem_name} :
    ({sum_statement}) ∧ ({observations}) := by
  exact ⟨{sum_name}, {observations_name}⟩

#print axioms {theorem_name}
"#,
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
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "before Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
    report.artifact_sha256 = match verifier::artifact_digest(engine_dir) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot digest trusted artifacts: {error}"));
            return report;
        }
    };
    let relative_string = relative.to_string_lossy().into_owned();
    let import_digests_before = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot hash Lean source/.olean closure before checking: {error}")); return report; }
    };
    let import_closure_diagnostic = format!(
        "Lean source closure SHA-256 {}; .olean closure SHA-256 {}; checker isolation {}",
        import_digests_before.source_sha256, import_digests_before.olean_sha256, verifier::checker_isolation_label()
    );
    let proof = match verifier::run_lean_checker("lake", &["env", "lean", "--trust=0", &relative_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated Lean proof check did not complete: {error}"));
            return report;
        }
    };
    let import_digests_after = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot recheck Lean source/.olean closure: {error}")); return report; }
    };
    if import_digests_before != import_digests_after {
        report.status = "UNKNOWN".into();
        report.diagnostics.push("Lean source/.olean import closure changed during checker execution".into());
        return report;
    }
    report.diagnostics.push(import_closure_diagnostic);
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "after Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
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
        .cloned().collect::<Vec<_>>();
    report.axiom_dependencies = dependencies;
    if !forbidden.is_empty() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("generated theorem uses non-allowlisted axioms: {}", forbidden.join(", ")));
        report.diagnostics.extend([stdout, stderr]);
        return report;
    }
    report.status = "FORMALLY_PROVEN".into();
    report.checked_observations = candidate.observations.len();
    report.diagnostics.push("Lean kernel checked the generic finite-sum identity for the explicit Newton-basis model and every recorded observation.".into());
    report.diagnostics.push(format!("Lean kernel axiom audit passed: {}", report.axiom_dependencies.join(", ")));
    report.diagnostics.push(format!("Generated source SHA-256: {}", report.generated_lean_sha256));
    report.diagnostics.push(format!("Trusted artifact SHA-256: {}", report.artifact_sha256));
    report.diagnostics.push("This proves the explicit finite Newton model, not uniqueness of an unknown sequence from finite observations.".into());
    report
}

fn prove_low_degree_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
) -> SequenceProofReport {
    let suffix = candidate.conjecture_id.strip_prefix("seq-").unwrap_or("");
    let safe_id = !suffix.is_empty() && suffix.len() <= 64
        && suffix.bytes().all(|byte| byte.is_ascii_hexdigit());
    let mut report = SequenceProofReport {
        proof_id: format!("proof-{}", if safe_id { suffix } else { "invalid" }),
        conjecture_id: candidate.conjecture_id.clone(),
        created_at_unix_ms: now_unix_ms(),
        status: "FORMALIZATION_UNSUPPORTED".into(),
        formalization: "NEWTON_CONSTANT_OR_LINEAR_SEQUENCE_V1".into(),
        theorem_name: String::new(), statement: String::new(),
        candidate_model: "unvalidated low-degree Newton model".into(),
        generated_lean_path: String::new(), generated_lean_sha256: String::new(),
        artifact_sha256: String::new(), lean_version: "unavailable".into(),
        axiom_dependencies: Vec::new(), checked_observations: 0,
        diagnostics: Vec::new(),
        scope_limit: "The proof establishes a universal finite-sum identity for the explicitly formalized constant or arithmetic-progression model and its recorded observations. Finite observations do not uniquely determine an arbitrary unknown sequence.".into(),
    };
    if !safe_id {
        report.diagnostics.push("candidate identifier is not a generated seq-<hex> identifier".into());
        return report;
    }
    let degree = candidate.polynomial_degree;
    let coefficients = &candidate.newton_coefficients;
    if candidate.status != "UNPROVEN_CONJECTURE"
        || !is_supported_newton_discovery_method(&candidate.method)
        || !((degree == 0 && coefficients.len() == 1) || (degree == 1 && coefficients.len() == 2))
        || coefficients.iter().any(|value| *value < 0)
        || candidate.observations.len() < 4
        || candidate.observed_count != candidate.observations.len()
        || candidate.training_observations != candidate.observations[..candidate.observations.len() - 1]
        || candidate.holdout_index != candidate.training_observations.len()
        || candidate.holdout_observation != *candidate.observations.last().unwrap()
        || candidate.holdout_prediction != candidate.holdout_observation
        || !candidate.holdout_match
        || candidate.next_index != candidate.observations.len()
    {
        report.diagnostics.push("candidate metadata or coefficient signature is outside the registered constant/linear formalization domain".into());
        return report;
    }
    let a = coefficients[0];
    let d = if degree == 1 { coefficients[1] } else { 0 };
    let expected_at = |index: usize| -> Option<i128> {
        a.checked_add(d.checked_mul(i128::try_from(index).ok()?)?)
    };
    for (index, observed) in candidate.observations.iter().enumerate() {
        if expected_at(index) != Some(*observed) {
            report.diagnostics.push(format!("observation at index {index} does not match the registered constant/linear model"));
            return report;
        }
    }
    if expected_at(candidate.next_index) != Some(candidate.next_prediction) {
        report.diagnostics.push("next-term prediction does not match the registered constant/linear model".into());
        return report;
    }

    let suffix = suffix.to_ascii_lowercase();
    let model_name = format!("mizan_seq_{suffix}_model");
    let sum_name = format!("mizan_seq_{suffix}_sum_identity");
    let observations_name = format!("mizan_seq_{suffix}_observations");
    let theorem_name = format!("mizan_seq_{suffix}_formal_bundle");
    let a_nat = a.to_string();
    let d_nat = d.to_string();
    let model_definition = if degree == 0 {
        format!("def {model_name} (_n : Nat) : Nat := {a_nat}")
    } else {
        format!("def {model_name} (n : Nat) : Nat := {a_nat} + {d_nat} * n")
    };
    let sum_statement = if degree == 0 {
        format!("∀ n : Nat, (Finset.range (n + 1)).sum (fun k => {model_name} k) = (n + 1) * {a_nat}")
    } else {
        format!("∀ n : Nat, (Finset.range (n + 1)).sum (fun k => {model_name} k) = (n + 1) * {a_nat} + {d_nat} * (n * (n + 1) / 2)")
    };
    let observations = candidate.observations.iter().enumerate()
        .map(|(index, value)| format!("{model_name} {index} = {value}"))
        .collect::<Vec<_>>().join(" ∧ ");
    report.formalization = if degree == 0 {
        "NEWTON_CONSTANT_SEQUENCE_V1".into()
    } else {
        "NEWTON_ARITHMETIC_PROGRESSION_V1".into()
    };
    report.candidate_model = if degree == 0 {
        format!("a(n) = {a_nat}")
    } else {
        format!("a(n) = {a_nat} + {d_nat}*n")
    };
    report.theorem_name = theorem_name.clone();
    report.statement = format!("({sum_statement}) ∧ ({observations})");

    let lean_dir = engine_dir.join(&config.lean.project_dir);
    let expected_toolchain = match fs::read_to_string(lean_dir.join("lean-toolchain")) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot read pinned Lean toolchain: {error}")); return report; }
    };
    let version = match verifier::run("lean", &["--version"], &lean_dir) {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        Ok(output) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("Lean version command failed: {}", String::from_utf8_lossy(&output.stderr))); return report; }
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("Lean version command unavailable: {error}")); return report; }
    };
    report.lean_version = version.clone();
    let expected_version = expected_toolchain.rsplit(':').next().unwrap_or(expected_toolchain.as_str()).trim_start_matches('v');
    if !version.contains(expected_version) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("Lean toolchain drift: expected {expected_version}, detected {version}"));
        return report;
    }
    if let Err(error) = verifier::rebuild_trusted_lean_library(&lean_dir, &config.lean.library) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("targeted clean/re-hash Lean build failed: {error}"));
        return report;
    }

    let observation_statement = format!("({observations})");
    let proof_tactic = if degree == 0 {
        format!("  simpa [{model_name}] using sum_constant_sequence {a_nat} n")
    } else {
        format!("  simpa [{model_name}] using sum_linear_sequence {a_nat} {d_nat} n")
    };
    let source = format!(
        "import {module}\n\n/- Generated from validated Newton finite differences. -/\n{model_definition}\n\ntheorem {sum_name} :\n    {sum_statement} := by\n  intro n\n{proof_tactic}\n\ntheorem {observations_name} :\n    {observation_statement} := by\n  norm_num [{model_name}]\n\ntheorem {theorem_name} :\n    ({sum_statement}) ∧ {observation_statement} := by\n  exact ⟨{sum_name}, {observations_name}⟩\n\n#print axioms {theorem_name}\n",
        module = config.lean.module
    );
    let relative = PathBuf::from(".mizan").join("discovery").join(format!("{suffix}.lean"));
    let full_path = lean_dir.join(&relative);
    if let Some(parent) = full_path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot create generated Lean workspace: {error}")); return report;
        }
    }
    let mut generated = match OpenOptions::new().write(true).create_new(true).open(&full_path) {
        Ok(file) => file,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot create unique generated Lean source: {error}")); return report; }
    };
    if let Err(error) = generated.write_all(source.as_bytes()) {
        report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot write generated Lean source: {error}")); return report;
    }
    drop(generated);
    report.generated_lean_path = relative.to_string_lossy().into_owned();
    report.generated_lean_sha256 = sha256(source.as_bytes());
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "before Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
    report.artifact_sha256 = match verifier::artifact_digest(engine_dir) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot digest trusted artifacts: {error}")); return report; }
    };
    let relative_string = relative.to_string_lossy().into_owned();
    let import_digests_before = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot hash Lean source/.olean closure before checking: {error}")); return report; }
    };
    let import_closure_diagnostic = format!(
        "Lean source closure SHA-256 {}; .olean closure SHA-256 {}; checker isolation {}",
        import_digests_before.source_sha256, import_digests_before.olean_sha256, verifier::checker_isolation_label()
    );
    let proof = match verifier::run_lean_checker("lake", &["env", "lean", "--trust=0", &relative_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("generated Lean proof check did not complete: {error}")); return report; }
    };
    let import_digests_after = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("cannot recheck Lean source/.olean closure: {error}")); return report; }
    };
    if import_digests_before != import_digests_after {
        report.status = "UNKNOWN".into();
        report.diagnostics.push("Lean source/.olean import closure changed during checker execution".into());
        return report;
    }
    report.diagnostics.push(import_closure_diagnostic);
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "after Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return report;
    }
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
        Err(error) => { report.status = "UNKNOWN".into(); report.diagnostics.push(format!("generated theorem axiom audit is inconclusive: {error}")); report.diagnostics.extend([stdout, stderr]); return report; }
    };
    let forbidden = dependencies.iter().filter(|axiom| !config.lean.allowed_axioms.contains(axiom)).cloned().collect::<Vec<_>>();
    report.axiom_dependencies = dependencies;
    if !forbidden.is_empty() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("generated theorem uses non-allowlisted axioms: {}", forbidden.join(", ")));
        report.diagnostics.extend([stdout, stderr]);
        return report;
    }
    report.status = "FORMALLY_PROVEN".into();
    report.checked_observations = candidate.observations.len();
    report.diagnostics.push("Lean kernel checked the universal finite-sum identity and every recorded observation.".into());
    report.diagnostics.push(format!("Lean kernel axiom audit passed: {}", report.axiom_dependencies.join(", ")));
    report.diagnostics.push(format!("Generated source SHA-256: {}", report.generated_lean_sha256));
    report.diagnostics.push(format!("Trusted artifact SHA-256: {}", report.artifact_sha256));
    report.diagnostics.push("This proves the explicit constant/linear model, not uniqueness of an unknown sequence from finite observations.".into());
    report
}


fn recurrence_order_from_family(family: &str) -> Option<usize> {
    match family {
        "LINEAR_RECURRENCE_ORDER_2" => Some(2),
        "LINEAR_RECURRENCE_ORDER_3" => Some(3),
        _ => None,
    }
}

fn parse_recurrence_parameter(parameters: &[String], index: usize, prefix: &str) -> Result<i128, String> {
    let value = parameters.get(index)
        .and_then(|parameter| parameter.strip_prefix(prefix))
        .ok_or_else(|| format!("recurrence parameter {prefix} is missing or malformed"))?;
    value.parse::<i128>()
        .map_err(|error| format!("recurrence parameter {prefix} is not a signed i128 integer: {error}"))
}

fn evaluate_integer_recurrence(values: &[i128], index: usize, coefficients: &[i128]) -> Option<i128> {
    if coefficients.is_empty() || index < coefficients.len() || index > values.len() {
        return None;
    }
    let mut total = 0i128;
    for (offset, coefficient) in coefficients.iter().enumerate() {
        let observed = *values.get(index.checked_sub(offset + 1)?)?;
        total = coefficient.checked_mul(observed)?.checked_add(total)?;
    }
    Some(total)
}

fn validate_linear_recurrence_candidate(
    candidate: &SequenceConjecture,
    order: usize,
) -> Result<Vec<i128>, String> {
    if order != 2 && order != 3 {
        return Err(format!("no recurrence formalizer is registered for order {order}"));
    }
    let family = format!("LINEAR_RECURRENCE_ORDER_{order}");
    let expected_order_parameter = format!("order={order}");
    if candidate.selected_family != family
        || candidate.family_selection_status != "ONE_FAMILY_SURVIVED_HOLDOUT"
        || candidate.status != "UNPROVEN_CONJECTURE"
        || candidate.method != "MULTI_FAMILY_SEQUENCE_HYPOTHESES_WITH_SHARED_HOLDOUT"
    {
        return Err("candidate is not a uniquely selected, holdout-surviving recurrence conjecture".into());
    }
    let required_observations = order + 3;
    if candidate.observations.len() < required_observations
        || candidate.observed_count != candidate.observations.len()
        || candidate.training_observations != candidate.observations[..candidate.observations.len() - 1]
    {
        return Err("candidate observation/training provenance is inconsistent or insufficient for this recurrence order".into());
    }
    if candidate.holdout_index != candidate.training_observations.len()
        || candidate.holdout_observation != *candidate.observations.last().unwrap()
        || candidate.holdout_prediction != candidate.holdout_observation
        || !candidate.holdout_match
        || candidate.next_index != candidate.observations.len()
    {
        return Err("candidate holdout or next-index metadata is inconsistent".into());
    }

    let matching = candidate.family_hypotheses.iter()
        .filter(|hypothesis| hypothesis.family == family)
        .collect::<Vec<_>>();
    if matching.len() != 1 {
        return Err("candidate must contain exactly one hypothesis for its selected recurrence family".into());
    }
    let hypothesis = matching[0];
    if !hypothesis.training_exact_match
        || !hypothesis.holdout_match
        || hypothesis.status != "HOLDOUT_SURVIVED"
        || hypothesis.holdout_prediction != candidate.holdout_observation
        || hypothesis.next_prediction != candidate.next_prediction
        || hypothesis.parameters.first().map(String::as_str) != Some(expected_order_parameter.as_str())
        || hypothesis.parameters.len() != order + 1
    {
        return Err("selected recurrence hypothesis does not satisfy the common discovery contract".into());
    }

    let mut coefficients = Vec::with_capacity(order);
    coefficients.push(parse_recurrence_parameter(&hypothesis.parameters, 1, "p=")?);
    coefficients.push(parse_recurrence_parameter(&hypothesis.parameters, 2, "q=")?);
    if order == 3 {
        coefficients.push(parse_recurrence_parameter(&hypothesis.parameters, 3, "r=")?);
    }

    if candidate.family_hypotheses.iter()
        .any(|item| item.family != family && item.holdout_match)
    {
        return Err("another model family also survived the holdout; recurrence selection must remain explicitly ambiguous".into());
    }
    for index in order..candidate.observations.len() {
        let predicted = evaluate_integer_recurrence(&candidate.observations, index, &coefficients)
            .ok_or_else(|| format!("recurrence evaluation overflowed or lacked history at observation {index}"))?;
        if predicted != candidate.observations[index] {
            return Err(format!("recurrence coefficients do not reproduce observation {index}: predicted {predicted}, observed {}", candidate.observations[index]));
        }
    }
    let next = evaluate_integer_recurrence(&candidate.observations, candidate.next_index, &coefficients)
        .ok_or_else(|| "recurrence next-term evaluation overflowed i128".to_string())?;
    if next != candidate.next_prediction {
        return Err(format!("recurrence next term differs from candidate report: computed {next}, reported {}", candidate.next_prediction));
    }
    Ok(coefficients)
}

fn prove_linear_recurrence_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
    order: usize,
) -> SequenceProofReport {
    let suffix = candidate.conjecture_id.strip_prefix("seq-").unwrap_or("");
    let safe_id = !suffix.is_empty()
        && suffix.len() <= 64
        && suffix.bytes().all(|byte| byte.is_ascii_hexdigit());
    let family = format!("LINEAR_RECURRENCE_ORDER_{order}");
    let mut report = SequenceProofReport {
        proof_id: format!("proof-{}", if safe_id { suffix } else { "invalid" }),
        conjecture_id: candidate.conjecture_id.clone(),
        created_at_unix_ms: now_unix_ms(),
        status: "FORMALIZATION_UNSUPPORTED".into(),
        formalization: "INTEGER_LINEAR_RECURRENCE_KERNEL_V1".into(),
        theorem_name: String::new(),
        statement: String::new(),
        candidate_model: format!("{family} candidate"),
        generated_lean_path: String::new(),
        generated_lean_sha256: String::new(),
        artifact_sha256: String::new(),
        lean_version: "not-invoked".into(),
        axiom_dependencies: Vec::new(),
        checked_observations: candidate.observations.len(),
        diagnostics: Vec::new(),
        scope_limit: "The Lean kernel theorem establishes the universal recurrence equation for the explicitly defined Int-valued recursive model, and verifies every recorded observation, the holdout, and the reported next term. Finite observations and holdout survival do not prove that this recurrence is the unique law generating an unknown sequence.".into(),
    };
    if !safe_id {
        report.diagnostics.push("candidate identifier is not a generated seq-<hex> identifier".into());
        return report;
    }
    let coefficients = match validate_linear_recurrence_candidate(candidate, order) {
        Ok(values) => values,
        Err(error) => {
            report.diagnostics.push(error);
            return report;
        }
    };
    let seeds = &candidate.observations[..order];
    let model_name = format!("mizan_seq_{}_model", suffix.to_ascii_lowercase());
    let recurrence_name = format!("mizan_seq_{}_recurrence", suffix.to_ascii_lowercase());
    let observations_name = format!("mizan_seq_{}_observations", suffix.to_ascii_lowercase());
    let theorem_name = format!("mizan_seq_{}_formal_bundle", suffix.to_ascii_lowercase());
    let coefficient_terms = coefficients.iter().map(|value| format!("({value} : Int)")).collect::<Vec<_>>();
    let model_definition = if order == 2 {
        format!(
            r#"def {model_name} : Nat → Int
  | 0 => ({seed0} : Int)
  | 1 => ({seed1} : Int)
  | n + 2 => {p} * {model_name} (n + 1) + {q} * {model_name} n"#,
            seed0 = seeds[0],
            seed1 = seeds[1],
            p = coefficient_terms[0],
            q = coefficient_terms[1],
        )
    } else {
        format!(
            r#"def {model_name} : Nat → Int
  | 0 => ({seed0} : Int)
  | 1 => ({seed1} : Int)
  | 2 => ({seed2} : Int)
  | n + 3 => {p} * {model_name} (n + 2) + {q} * {model_name} (n + 1) + {r} * {model_name} n"#,
            seed0 = seeds[0],
            seed1 = seeds[1],
            seed2 = seeds[2],
            p = coefficient_terms[0],
            q = coefficient_terms[1],
            r = coefficient_terms[2],
        )
    };
    let recurrence_statement = if order == 2 {
        format!(
            "∀ n : Nat, {model_name} (n + 2) = {p} * {model_name} (n + 1) + {q} * {model_name} n",
            p = coefficient_terms[0],
            q = coefficient_terms[1],
        )
    } else {
        format!(
            "∀ n : Nat, {model_name} (n + 3) = {p} * {model_name} (n + 2) + {q} * {model_name} (n + 1) + {r} * {model_name} n",
            p = coefficient_terms[0],
            q = coefficient_terms[1],
            r = coefficient_terms[2],
        )
    };
    let mut concrete_checks = candidate.observations.iter().enumerate()
        .map(|(index, value)| format!("{model_name} {index} = ({value} : Int)"))
        .collect::<Vec<_>>();
    concrete_checks.push(format!("{model_name} {} = ({} : Int)", candidate.next_index, candidate.next_prediction));
    let concrete_statement = concrete_checks.join(" ∧ ");
    report.theorem_name = theorem_name.clone();
    report.candidate_model = format!(
        "a(n) = {} with initial values {:?}",
        coefficients.iter().enumerate().map(|(index, value)| format!("{value}*a(n-{})", index + 1)).collect::<Vec<_>>().join(" + "),
        seeds
    );
    report.statement = format!("({recurrence_statement}) ∧ ({concrete_statement})");

    let source = format!(
        r#"import {module}

/- Generated from a validated signed-integer linear recurrence candidate.
   The theorem proves the recursive model, not uniqueness from finite data. -/
{model_definition}

theorem {recurrence_name} :
    {recurrence_statement} := by
  intro n
  rfl

theorem {observations_name} :
    ({concrete_statement}) := by
  norm_num [{model_name}]

theorem {theorem_name} :
    ({recurrence_statement}) ∧ ({concrete_statement}) := by
  exact ⟨{recurrence_name}, {observations_name}⟩

#print axioms {theorem_name}
"#,
        module = config.lean.module,
    );
    let relative = PathBuf::from(".mizan").join("discovery").join(format!("{suffix}.lean"));
    if !verify_generated_lean_source(config, engine_dir, &relative, &source, &theorem_name, &mut report) {
        return report;
    }
    report.status = "FORMALLY_PROVEN".into();
    report.checked_observations = candidate.observations.len();
    report.diagnostics.push("Lean kernel checked the universal integer recurrence equation and every recorded observation, including the holdout and next-term prediction.".into());
    report.diagnostics.push(format!(
        "Lean kernel axiom audit passed with dependencies: {}",
        if report.axiom_dependencies.is_empty() { "(none)".into() } else { report.axiom_dependencies.join(", ") }
    ));
    report.diagnostics.push(format!("Generated source SHA-256: {}", report.generated_lean_sha256));
    report.diagnostics.push(format!("Trusted artifact SHA-256: {}", report.artifact_sha256));
    report.diagnostics.push("This theorem concerns the explicitly defined recursive model; it does not establish uniqueness of a generating law from finite observations.".into());
    report
}

fn validate_geometric_candidate(candidate: &SequenceConjecture) -> Result<(i128, i128), String> {
    if candidate.selected_family != "GEOMETRIC_INTEGER_RATIO"
        || candidate.family_selection_status != "ONE_FAMILY_SURVIVED_HOLDOUT"
        || candidate.status != "UNPROVEN_CONJECTURE"
        || candidate.method != "MULTI_FAMILY_SEQUENCE_HYPOTHESES_WITH_SHARED_HOLDOUT" {
        return Err("candidate is not a uniquely selected, holdout-surviving geometric conjecture".into());
    }
    if candidate.observations.len() < 4
        || candidate.observed_count != candidate.observations.len()
        || candidate.training_observations != candidate.observations[..candidate.observations.len() - 1] {
        return Err("geometric candidate observation/training provenance is inconsistent or insufficient".into());
    }
    if candidate.holdout_index != candidate.training_observations.len()
        || candidate.holdout_observation != *candidate.observations.last().unwrap()
        || candidate.holdout_prediction != candidate.holdout_observation
        || !candidate.holdout_match
        || candidate.next_index != candidate.observations.len() {
        return Err("geometric candidate holdout or next-index metadata is inconsistent".into());
    }

    let matching = candidate.family_hypotheses.iter()
        .filter(|hypothesis| hypothesis.family == "GEOMETRIC_INTEGER_RATIO")
        .collect::<Vec<_>>();
    if matching.len() != 1 {
        return Err("candidate must contain exactly one geometric family hypothesis".into());
    }
    let hypothesis = matching[0];
    if !hypothesis.training_exact_match
        || !hypothesis.holdout_match
        || hypothesis.status != "HOLDOUT_SURVIVED"
        || hypothesis.holdout_prediction != candidate.holdout_observation
        || hypothesis.next_prediction != candidate.next_prediction
        || hypothesis.parameters.len() != 2 {
        return Err("geometric family hypothesis does not satisfy the shared discovery contract".into());
    }
    if candidate.family_hypotheses.iter()
        .any(|item| item.family != "GEOMETRIC_INTEGER_RATIO" && item.holdout_match) {
        return Err("another model family also survived the holdout; geometric selection must remain explicitly ambiguous".into());
    }

    let initial = hypothesis.parameters[0].parse::<i128>()
        .map_err(|error| format!("geometric initial value is not a signed i128 integer: {error}"))?;
    let ratio = hypothesis.parameters[1].parse::<i128>()
        .map_err(|error| format!("geometric ratio is not a signed i128 integer: {error}"))?;
    if candidate.observations[0] != initial {
        return Err("geometric initial parameter does not match the first observation".into());
    }

    let mut expected = initial;
    for (index, observed) in candidate.observations.iter().enumerate() {
        if expected != *observed {
            return Err(format!("geometric ratio does not reproduce observation {index}: predicted {expected}, observed {observed}"));
        }
        expected = expected.checked_mul(ratio)
            .ok_or_else(|| format!("geometric model overflowed i128 after observation {index}"))?;
    }
    if expected != candidate.next_prediction {
        return Err(format!("geometric next term differs from candidate report: computed {expected}, reported {}", candidate.next_prediction));
    }
    Ok((initial, ratio))
}

fn prove_geometric_sequence_candidate(
    config: &MizanConfig,
    candidate: &SequenceConjecture,
    engine_dir: &Path,
) -> SequenceProofReport {
    let suffix = candidate.conjecture_id.strip_prefix("seq-").unwrap_or("");
    let safe_id = !suffix.is_empty()
        && suffix.len() <= 64
        && suffix.bytes().all(|byte| byte.is_ascii_hexdigit());
    let mut report = SequenceProofReport {
        proof_id: format!("proof-{}", if safe_id { suffix } else { "invalid" }),
        conjecture_id: candidate.conjecture_id.clone(),
        created_at_unix_ms: now_unix_ms(),
        status: "FORMALIZATION_UNSUPPORTED".into(),
        formalization: "INTEGER_GEOMETRIC_SEQUENCE_KERNEL_V1".into(),
        theorem_name: String::new(),
        statement: String::new(),
        candidate_model: "integer geometric recurrence model".into(),
        generated_lean_path: String::new(),
        generated_lean_sha256: String::new(),
        artifact_sha256: String::new(),
        lean_version: "not-invoked".into(),
        axiom_dependencies: Vec::new(),
        checked_observations: candidate.observations.len(),
        diagnostics: Vec::new(),
        scope_limit: "The Lean kernel theorem proves the universal recurrence equation for the explicitly defined Int-valued geometric model, and verifies every recorded observation, the holdout, and the reported next term. Finite observations and holdout survival do not prove that this recurrence is the unique law generating an unknown sequence.".into(),
    };
    if !safe_id {
        report.diagnostics.push("candidate identifier is not a generated seq-<hex> identifier".into());
        return report;
    }
    let (initial, ratio) = match validate_geometric_candidate(candidate) {
        Ok(values) => values,
        Err(error) => {
            report.diagnostics.push(error);
            return report;
        }
    };

    let suffix = suffix.to_ascii_lowercase();
    let model_name = format!("mizan_seq_{suffix}_model");
    let recurrence_name = format!("mizan_seq_{suffix}_recurrence");
    let observations_name = format!("mizan_seq_{suffix}_observations");
    let theorem_name = format!("mizan_seq_{suffix}_formal_bundle");
    let recurrence_statement = format!(
        "∀ n : Nat, {model_name} (n + 1) = ({ratio} : Int) * {model_name} n"
    );
    let mut concrete_checks = candidate.observations.iter().enumerate()
        .map(|(index, value)| format!("{model_name} {index} = ({value} : Int)"))
        .collect::<Vec<_>>();
    concrete_checks.push(format!(
        "{model_name} {} = ({} : Int)",
        candidate.next_index, candidate.next_prediction
    ));
    let concrete_statement = concrete_checks.join(" ∧ ");
    report.theorem_name = theorem_name.clone();
    report.candidate_model = format!("a(0) = {initial}; a(n+1) = {ratio} * a(n)");
    report.statement = format!("({recurrence_statement}) ∧ ({concrete_statement})");

    let source = format!(
        r#"import {module}

/- Generated from a validated integer geometric-ratio candidate.
   The theorem proves the explicit recursive model, not uniqueness from finite data. -/
def {model_name} : Nat → Int
  | 0 => ({initial} : Int)
  | n + 1 => ({ratio} : Int) * {model_name} n

theorem {recurrence_name} :
    {recurrence_statement} := by
  intro n
  rfl

theorem {observations_name} :
    ({concrete_statement}) := by
  norm_num [{model_name}]

theorem {theorem_name} :
    ({recurrence_statement}) ∧ ({concrete_statement}) := by
  exact ⟨{recurrence_name}, {observations_name}⟩

#print axioms {theorem_name}
"#,
        module = config.lean.module,
    );
    let relative = PathBuf::from(".mizan").join("discovery").join(format!("{suffix}.lean"));
    if !verify_generated_lean_source(config, engine_dir, &relative, &source, &theorem_name, &mut report) {
        return report;
    }
    report.status = "FORMALLY_PROVEN".into();
    report.checked_observations = candidate.observations.len();
    report.diagnostics.push("Lean kernel checked the universal integer geometric recurrence equation and every recorded observation, including the holdout and next-term prediction.".into());
    report.diagnostics.push(format!(
        "Lean kernel axiom audit passed with dependencies: {}",
        if report.axiom_dependencies.is_empty() { "(none)".into() } else { report.axiom_dependencies.join(", ") }
    ));
    report.diagnostics.push(format!("Generated source SHA-256: {}", report.generated_lean_sha256));
    report.diagnostics.push(format!("Trusted artifact SHA-256: {}", report.artifact_sha256));
    report.diagnostics.push("This theorem concerns the explicitly defined integer geometric model; it does not establish uniqueness of a generating law from finite observations.".into());
    report
}

fn verify_generated_lean_source(
    config: &MizanConfig,
    engine_dir: &Path,
    relative: &Path,
    source: &str,
    theorem_name: &str,
    report: &mut SequenceProofReport,
) -> bool {
    let lean_dir = engine_dir.join(&config.lean.project_dir);
    let full_path = lean_dir.join(relative);
    if let Some(parent) = full_path.parent() {
        if let Err(error) = fs::create_dir_all(parent) {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot create generated Lean workspace: {error}"));
            return false;
        }
    }
    let mut generated = match OpenOptions::new().write(true).create_new(true).open(&full_path) {
        Ok(file) => file,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot create unique generated Lean source: {error}"));
            return false;
        }
    };
    if let Err(error) = generated.write_all(source.as_bytes()) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("cannot write generated Lean source: {error}"));
        return false;
    }
    drop(generated);
    report.generated_lean_path = relative.to_string_lossy().into_owned();
    report.generated_lean_sha256 = sha256(source.as_bytes());
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "before Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return false;
    }

    let expected_toolchain = match fs::read_to_string(lean_dir.join("lean-toolchain")) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot read pinned Lean toolchain: {error}"));
            return false;
        }
    };
    let version = match verifier::run("lean", &["--version"], &lean_dir) {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        Ok(output) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("Lean version command failed: {}", String::from_utf8_lossy(&output.stderr)));
            return false;
        }
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("Lean version command unavailable: {error}"));
            return false;
        }
    };
    report.lean_version = version.clone();
    let expected_version = expected_toolchain.rsplit(':').next().unwrap_or(expected_toolchain.as_str()).trim_start_matches('v');
    if !version.contains(expected_version) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("Lean toolchain drift: expected {expected_version}, detected {version}"));
        return false;
    }
    if let Err(error) = verifier::rebuild_trusted_lean_library(&lean_dir, &config.lean.library) {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(format!("targeted clean/re-hash Lean build failed: {error}"));
        return false;
    }
    report.artifact_sha256 = match verifier::artifact_digest(engine_dir) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot digest trusted artifacts: {error}"));
            return false;
        }
    };

    let relative_string = relative.to_string_lossy().into_owned();
    let import_digests_before = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot hash Lean source/.olean closure before checking: {error}"));
            return false;
        }
    };
    let import_closure_diagnostic = format!(
        "Lean source closure SHA-256 {}; .olean closure SHA-256 {}; checker isolation {}",
        import_digests_before.source_sha256,
        import_digests_before.olean_sha256,
        verifier::checker_isolation_label()
    );
    let proof = match verifier::run_lean_checker("lake", &["env", "lean", "--trust=0", &relative_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated Lean proof check did not complete: {error}"));
            return false;
        }
    };
    let import_digests_after = match verifier::lean_import_dependency_digests(&lean_dir, &relative_string) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("cannot recheck Lean source/.olean closure: {error}"));
            return false;
        }
    };
    if import_digests_before != import_digests_after {
        report.status = "UNKNOWN".into();
        report.diagnostics.push("Lean source/.olean import closure changed during checker execution".into());
        return false;
    }
    report.diagnostics.push(import_closure_diagnostic);
    if let Err(error) = ensure_generated_source_digest(&full_path, &report.generated_lean_sha256, "after Lean check") {
        report.status = "UNKNOWN".into();
        report.diagnostics.push(error);
        return false;
    }

    let stdout = String::from_utf8_lossy(&proof.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&proof.stderr).into_owned();
    if !proof.status.success() {
        report.status = "PROOF_FAILED".into();
        report.diagnostics.push(format!("generated Lean proof failed (exit {:?}): {stderr}", proof.status.code()));
        report.diagnostics.push(stdout);
        return false;
    }
    let dependencies = match verifier::parse_axiom_dependencies(&stdout, theorem_name) {
        Ok(value) => value,
        Err(error) => {
            report.status = "UNKNOWN".into();
            report.diagnostics.push(format!("generated theorem axiom audit is inconclusive: {error}"));
            report.diagnostics.extend([stdout, stderr]);
            return false;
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
        return false;
    }
    true
}

fn validate_triangular_candidate(candidate: &SequenceConjecture) -> Result<(), String> {
    if candidate.status != "UNPROVEN_CONJECTURE"
        || !is_supported_newton_discovery_method(&candidate.method)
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

fn ensure_generated_source_digest(path: &Path, expected_sha256: &str, phase: &str) -> Result<(), String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("cannot re-read generated Lean source {phase}: {error}"))?;
    let actual_sha256 = sha256(&bytes);
    if actual_sha256 != expected_sha256 {
        return Err(format!(
            "generated Lean source integrity mismatch {phase}: expected SHA-256 {expected_sha256}, found {actual_sha256}"
        ));
    }
    Ok(())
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
    fn lemma_search_plan_is_a_closed_acyclic_dependency_graph() {
        let plan = plan_newton_lemma_search(&[2, 3, 4]).unwrap();
        assert!(plan.obligations.iter().any(|item| item.lemma_id == "sum_choose_fixed"));
        assert!(plan.obligations.iter().any(|item| item.lemma_id == "sum_scaled_choose_int"));
        assert!(plan.obligations.iter().any(|item| item.lemma_id == "finite-difference-coefficient-model"));
        assert!(validate_lemma_search_plan(&plan).is_ok());
        assert!(plan.scope_limit.contains("not general-domain conjecture"));

        let mut missing = plan.clone();
        missing.obligations.iter_mut().find(|item| item.lemma_id == "formal-bundle").unwrap()
            .depends_on.push("missing-lemma".into());
        assert!(validate_lemma_search_plan(&missing).unwrap_err().contains("missing dependency"));

        let mut cyclic = plan;
        cyclic.obligations.iter_mut().find(|item| item.lemma_id == "finite-difference-coefficient-model").unwrap()
            .depends_on.push("formal-bundle".into());
        assert!(validate_lemma_search_plan(&cyclic).unwrap_err().contains("cycle"));
    }

    #[test]
    fn generated_lean_source_digest_detects_mutation_before_or_after_checker() {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir().join(format!("mizan-generated-lean-integrity-{}-{nonce}.lean", std::process::id()));
        let original = b"theorem mizan_integrity_test : True := trivial";
        fs::write(&path, original).unwrap();
        let expected = sha256(original);
        assert!(ensure_generated_source_digest(&path, &expected, "before Lean check").is_ok());
        fs::write(&path, b"axiom mizan_integrity_test : True").unwrap();
        let error = ensure_generated_source_digest(&path, &expected, "after Lean check").unwrap_err();
        assert!(error.contains("generated Lean source integrity mismatch"));
        assert!(error.contains("after Lean check"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn live_constant_and_arithmetic_sequences_are_formally_proven() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        for values in [&[7, 7, 7, 7][..], &[2, 5, 8, 11, 14][..]] {
            let candidate = discover_sequence(values).unwrap();
            let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
            assert!(report.is_proven(), "model {:?}: {:?}", values, report.diagnostics);
            assert_eq!(report.checked_observations, values.len());
            assert_eq!(report.generated_lean_sha256.len(), 64);
        }
    }

    #[test]
    fn live_general_newton_quadratic_with_arbitrary_coefficients_is_formally_proven() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        let candidate = discover_sequence(&[2, 5, 12, 23, 38]).unwrap();
        assert_eq!(candidate.newton_coefficients, vec![2, 3, 4]);
        let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
        assert!(report.is_proven(), "{:?}", report.diagnostics);
        assert_eq!(report.checked_observations, 5);
        assert_eq!(report.generated_lean_sha256.len(), 64);
    }

    #[test]
    fn geometric_candidate_receives_a_validated_lean_model_proof() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        let candidate = discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert!(report.is_proven(), "{:?}", report.diagnostics);
        assert_eq!(report.formalization, "INTEGER_GEOMETRIC_SEQUENCE_KERNEL_V1");
        assert_eq!(report.checked_observations, 5);
        assert!(report.lean_version.contains("4.19.0"));
        assert_eq!(report.generated_lean_sha256.len(), 64);
        assert_eq!(report.artifact_sha256.len(), 64);
        assert!(report.statement.contains("∀ n : Nat"));
        assert!(report.statement.contains("(486 : Int)"));
        assert!(report.diagnostics.iter().any(|item| item.contains("explicitly defined integer geometric model")));
    }

    #[test]
    fn geometric_formalizer_rejects_tampered_ratio_before_lean() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        let mut candidate = discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        let hypothesis = candidate.family_hypotheses.iter_mut()
            .find(|item| item.family == "GEOMETRIC_INTEGER_RATIO").unwrap();
        hypothesis.parameters[1] = "99".into();
        let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
        assert_eq!(report.status, "FORMALIZATION_UNSUPPORTED");
        assert_eq!(report.lean_version, "not-invoked");
        assert!(report.generated_lean_path.is_empty());
        assert!(report.diagnostics.iter().any(|item| item.contains("does not reproduce observation")));
    }

    #[test]
    fn geometric_formalizer_validates_negative_integer_ratio() {
        let candidate = discover_sequence(&[-1, 2, -4, 8, -16]).unwrap();
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert_eq!(validate_geometric_candidate(&candidate), Ok((-1, -2)));
        assert_eq!(candidate.next_prediction, 32);
    }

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
    fn assert_recurrence_contract(report: &SequenceProofReport, expected_observations: usize) {
        assert!(report.is_proven(), "{:?}", report.diagnostics);
        assert_eq!(report.formalization, "INTEGER_LINEAR_RECURRENCE_KERNEL_V1");
        assert_eq!(report.checked_observations, expected_observations);
        assert!(report.lean_version.contains("4.19.0"));
        assert_eq!(report.generated_lean_sha256.len(), 64);
        assert_eq!(report.artifact_sha256.len(), 64);
        assert!(report.statement.contains("∀ n : Nat"));
        assert!(report.statement.contains("Int"));
        assert!(report.axiom_dependencies.iter().all(|axiom| {
            ["propext", "Classical.choice", "Quot.sound"].contains(&axiom.as_str())
        }));
    }

    #[test]
    fn order_two_and_three_recurrences_share_one_live_lean_contract() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();

        // a(n) = -a(n-1) + 2*a(n-2); signed coefficients are checked by Lean.
        let order_two_values = [1, 2, 0, 4, -4, 12, -20, 44, -84];
        let order_two = discover_sequence(&order_two_values).unwrap();
        assert_eq!(order_two.selected_family, "LINEAR_RECURRENCE_ORDER_2");
        let h2 = order_two.family_hypotheses.iter()
            .find(|h| h.family == "LINEAR_RECURRENCE_ORDER_2").unwrap();
        assert_eq!(h2.parameters, vec!["order=2", "p=-1", "q=2"]);
        assert_eq!(order_two.next_prediction, 172);
        let proof_two = prove_sequence_candidate(&config, &order_two, &engine_dir);
        assert_recurrence_contract(&proof_two, order_two_values.len());

        // Tribonacci: a(n) = a(n-1) + a(n-2) + a(n-3).
        let order_three_values = [0, 0, 1, 1, 2, 4, 7, 13];
        let order_three = discover_sequence(&order_three_values).unwrap();
        assert_eq!(order_three.selected_family, "LINEAR_RECURRENCE_ORDER_3");
        let h3 = order_three.family_hypotheses.iter()
            .find(|h| h.family == "LINEAR_RECURRENCE_ORDER_3").unwrap();
        assert_eq!(h3.parameters, vec!["order=3", "p=1", "q=1", "r=1"]);
        assert_eq!(order_three.next_prediction, 24);
        let proof_three = prove_sequence_candidate(&config, &order_three, &engine_dir);
        assert_recurrence_contract(&proof_three, order_three_values.len());

        assert_eq!(proof_two.formalization, proof_three.formalization);
        assert_eq!(proof_two.scope_limit, proof_three.scope_limit);
        assert!(proof_two.theorem_name.ends_with("_formal_bundle"));
        assert!(proof_three.theorem_name.ends_with("_formal_bundle"));
    }

    #[test]
    fn recurrence_formalizer_rejects_tampered_coefficients_before_lean() {
        let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine_dir.join("mizan.toml")).unwrap();
        let mut candidate = discover_sequence(&[0, 1, 1, 2, 3, 5, 8]).unwrap();
        let hypothesis = candidate.family_hypotheses.iter_mut()
            .find(|h| h.family == "LINEAR_RECURRENCE_ORDER_2").unwrap();
        hypothesis.parameters[1] = "p=99".into();
        let report = prove_sequence_candidate(&config, &candidate, &engine_dir);
        assert_eq!(report.status, "FORMALIZATION_UNSUPPORTED");
        assert_eq!(report.lean_version, "not-invoked");
        assert!(report.generated_lean_path.is_empty());
        assert!(report.diagnostics.iter().any(|message| message.contains("do not reproduce observation")));
    }

}

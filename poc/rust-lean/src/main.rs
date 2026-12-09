use serde::Serialize;
use std::{
    path::PathBuf,
    process::{Command, Output},
};

const PROJECT_NAME: &str = "foer Research";
const THEOREM_NAME: &str = "sum_of_naturals";
const ALLOWED_AXIOMS: &[&str] = &["propext", "Classical.choice", "Quot.sound"];

#[derive(Debug, Serialize)]
#[serde(tag = "status", content = "detail", rename_all = "SCREAMING_SNAKE_CASE")]
enum ProofStatus {
    FormallyProven,
    ProofFailed(String),
    Unknown(String),
}

#[derive(Debug, Serialize)]
struct VerificationReport {
    project: &'static str,
    theorem_name: &'static str,
    status: ProofStatus,
    lean_version: String,
    diagnostics: Vec<String>,
    human_action_required: bool,
}

fn main() {
    let report = verify();
    println!("{}", serde_json::to_string_pretty(&report).expect("serialize report"));

    if !matches!(report.status, ProofStatus::FormallyProven) {
        std::process::exit(1);
    }
}

fn verify() -> VerificationReport {
    let project_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let toolchain_path = project_dir.join("lean-toolchain");
    let expected_toolchain = match std::fs::read_to_string(&toolchain_path) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Cannot read pinned Lean toolchain: {error}")),
                "unavailable".into(),
                vec![],
            );
        }
    };

    let version_output = match run("lean", &["--version"], &project_dir) {
        Ok(output) if output.status.success() => output,
        Ok(output) => {
            return report(
                ProofStatus::Unknown(format!(
                    "Lean version command failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                )),
                "unavailable".into(),
                vec![],
            );
        }
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Lean is unavailable: {error}")),
                "unavailable".into(),
                vec![],
            );
        }
    };

    let lean_version = String::from_utf8_lossy(&version_output.stdout)
        .trim()
        .to_owned();
    let expected_version = expected_toolchain
        .rsplit(':')
        .next()
        .unwrap_or(expected_toolchain.as_str())
        .trim_start_matches('v');

    if !lean_version.contains(expected_version) {
        return report(
            ProofStatus::Unknown(format!(
                "Lean toolchain drift: expected {expected_version}, detected {lean_version}"
            )),
            lean_version,
            vec![],
        );
    }

    // Lake resolves the pinned Mathlib dependency and builds the Lean library.
    let build_output = match run("lake", &["build", "FoerResearch"], &project_dir) {
        Ok(output) => output,
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Could not start lake build: {error}")),
                lean_version,
                vec![],
            );
        }
    };

    if !build_output.status.success() {
        return report(
            ProofStatus::ProofFailed(format!(
                "lake build failed (exit {:?}): {}",
                build_output.status.code(),
                String::from_utf8_lossy(&build_output.stderr)
            )),
            lean_version,
            vec![String::from_utf8_lossy(&build_output.stdout).into_owned()],
        );
    }

    // Re-run the module through Lake's environment so #print axioms is observable.
    let proof_output = match run(
        "lake",
        &["env", "lean", "FoerResearch/Main.lean"],
        &project_dir,
    ) {
        Ok(output) => output,
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Could not run Lean axiom audit: {error}")),
                lean_version,
                vec![],
            );
        }
    };

    let stdout = String::from_utf8_lossy(&proof_output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&proof_output.stderr).into_owned();

    if !proof_output.status.success() {
        return report(
            ProofStatus::ProofFailed(format!(
                "Lean axiom-audit invocation failed (exit {:?}): {stderr}",
                proof_output.status.code()
            )),
            lean_version,
            vec![stdout],
        );
    }

    let dependencies = match parse_axiom_dependencies(&stdout, THEOREM_NAME) {
        Ok(dependencies) => dependencies,
        Err(error) => {
            return report(
                ProofStatus::Unknown(error),
                lean_version,
                vec![stdout],
            );
        }
    };

    let forbidden = dependencies
        .iter()
        .filter(|axiom| !ALLOWED_AXIOMS.contains(&axiom.as_str()))
        .cloned()
        .collect::<Vec<_>>();

    if !forbidden.is_empty() {
        return report(
            ProofStatus::ProofFailed(format!(
                "The theorem depends on non-allowlisted axioms: {}",
                forbidden.join(", ")
            )),
            lean_version,
            dependencies,
        );
    }

    if !stderr.trim().is_empty() {
        return report(
            ProofStatus::Unknown("Lean emitted unclassified stderr after the axiom audit; failing closed".into()),
            lean_version,
            vec![stderr, stdout],
        );
    }

    report(
        ProofStatus::FormallyProven,
        lean_version,
        vec![
            "Lake built the FoerResearch library successfully.".into(),
            format!(
                "Lean kernel reported only allowlisted foundational axioms: {}",
                if dependencies.is_empty() {
                    "(none)".into()
                } else {
                    dependencies.join(", ")
                }
            ),
            "Human acceptance remains a separate decision.".into(),
        ],
    )
}

fn run(program: &str, args: &[&str], cwd: &PathBuf) -> std::io::Result<Output> {
    Command::new(program).args(args).current_dir(cwd).output()
}

fn parse_axiom_dependencies(output: &str, theorem: &str) -> Result<Vec<String>, String> {
    let no_axiom_report = format!("'{theorem}' does not depend on any axioms");
    if output.lines().any(|line| line.trim() == no_axiom_report) {
        return Ok(Vec::new());
    }

    let marker = format!("'{theorem}' depends on axioms:");
    let line = output
        .lines()
        .find(|line| line.contains(&marker))
        .ok_or_else(|| format!("Lean output did not contain the axiom report for {theorem}"))?;

    let (_, report) = line
        .split_once("depends on axioms:")
        .ok_or_else(|| "Malformed Lean axiom report".to_string())?;
    let report = report.trim();

    let body = report
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("Unrecognized Lean axiom-list format: {report}"))?;

    if body.trim().is_empty() {
        return Ok(Vec::new());
    }

    Ok(body
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect())
}

fn report(
    status: ProofStatus,
    lean_version: String,
    diagnostics: Vec<String>,
) -> VerificationReport {
    VerificationReport {
        project: PROJECT_NAME,
        theorem_name: THEOREM_NAME,
        status,
        lean_version,
        diagnostics,
        human_action_required: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_allowlisted_mathlib_axioms() {
        let output = "'sum_of_naturals' depends on axioms: [propext, Classical.choice, Quot.sound]";
        let parsed = parse_axiom_dependencies(output, THEOREM_NAME).unwrap();
        assert_eq!(parsed, vec!["propext", "Classical.choice", "Quot.sound"]);
        assert!(parsed.iter().all(|axiom| ALLOWED_AXIOMS.contains(&axiom.as_str())));
    }

    #[test]
    fn accepts_a_theorem_with_no_axioms() {
        let output = "'sum_of_naturals' does not depend on any axioms";
        assert_eq!(parse_axiom_dependencies(output, THEOREM_NAME).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn detects_sorry_axiom_transitively() {
        let output = "'sum_of_naturals' depends on axioms: [propext, sorryAx]";
        let parsed = parse_axiom_dependencies(output, THEOREM_NAME).unwrap();
        assert!(parsed.iter().any(|axiom| axiom == "sorryAx"));
        assert!(parsed.iter().any(|axiom| !ALLOWED_AXIOMS.contains(&axiom.as_str())));
    }

    #[test]
    fn rejects_user_defined_axioms() {
        let output = "'sum_of_naturals' depends on axioms: [myUnverifiedAssumption]";
        let parsed = parse_axiom_dependencies(output, THEOREM_NAME).unwrap();
        assert!(parsed.iter().any(|axiom| !ALLOWED_AXIOMS.contains(&axiom.as_str())));
    }

    #[test]
    fn rejects_missing_or_unrecognized_reports() {
        assert!(parse_axiom_dependencies("no report", THEOREM_NAME).is_err());
        assert!(parse_axiom_dependencies(
            "'sum_of_naturals' depends on axioms: unknown-format",
            THEOREM_NAME
        )
        .is_err());
    }
}

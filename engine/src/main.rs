use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
};

const PROJECT_NAME: &str = "MIZAN";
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
    let project_dir = lean_project_dir();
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

    let build_output = match run("lake", &["build", "Mizan"], &project_dir) {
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

    // The audit module imports the built theorem module and emits one kernel
    // axiom report. Warnings on stderr are diagnostics, not proof verdicts.
    let audit_output = match run(
        "lake",
        &["env", "lean", "Mizan/AxiomCheck.lean"],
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

    let stdout = String::from_utf8_lossy(&audit_output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&audit_output.stderr).into_owned();

    if !audit_output.status.success() {
        return report(
            ProofStatus::ProofFailed(format!(
                "Lean axiom-audit invocation failed (exit {:?}): {}",
                audit_output.status.code(),
                stderr
            )),
            lean_version,
            vec![stdout],
        );
    }

    let dependencies = match parse_axiom_dependencies(&stdout, THEOREM_NAME) {
        Ok(dependencies) => dependencies,
        Err(error) => {
            return report(ProofStatus::Unknown(error), lean_version, vec![stdout, stderr]);
        }
    };

    let forbidden = forbidden_axioms(&dependencies);
    if !forbidden.is_empty() {
        return report(
            ProofStatus::ProofFailed(format!(
                "The theorem depends on non-allowlisted axioms: {}",
                forbidden.join(", ")
            )),
            lean_version,
            vec![stdout, stderr],
        );
    }

    let mut diagnostics = vec![
        "Lake built the Mizan library successfully.".into(),
        format!(
            "Lean kernel reported only allowlisted foundational axioms: {}",
            if dependencies.is_empty() {
                "(none)".into()
            } else {
                dependencies.join(", ")
            }
        ),
        "Human acceptance remains a separate decision.".into(),
    ];
    if !String::from_utf8_lossy(&build_output.stderr).trim().is_empty() {
        diagnostics.push(format!(
            "Non-fatal Lake stderr (exit 0): {}",
            String::from_utf8_lossy(&build_output.stderr).trim()
        ));
    }
    if !stderr.trim().is_empty() {
        diagnostics.push(format!("Non-fatal Lean stderr (exit 0): {}", stderr.trim()));
    }

    report(ProofStatus::FormallyProven, lean_version, diagnostics)
}

fn lean_project_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lean")
}

fn run(program: &str, args: &[&str], cwd: &Path) -> std::io::Result<Output> {
    Command::new(program).args(args).current_dir(cwd).output()
}

fn parse_axiom_dependencies(output: &str, theorem: &str) -> Result<Vec<String>, String> {
    let no_axiom_report = format!("'{theorem}' does not depend on any axioms");
    let marker = format!("'{theorem}' depends on axioms:");

    let reports = output
        .lines()
        .map(str::trim)
        .filter(|line| line.contains(&no_axiom_report) || line.contains(&marker))
        .collect::<Vec<_>>();

    if reports.len() != 1 {
        return Err(format!(
            "Expected exactly one Lean axiom report for {theorem}; found {}",
            reports.len()
        ));
    }

    let line = reports[0];
    if line == no_axiom_report {
        return Ok(Vec::new());
    }

    let (_, report) = line
        .split_once(&marker)
        .ok_or_else(|| "Malformed Lean axiom report".to_string())?;
    let body = report
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("Unrecognized Lean axiom-list format: {}", report.trim()))?;

    if body.trim().is_empty() {
        return Err("Lean emitted an empty bracketed axiom list; failing closed".into());
    }

    let mut dependencies = Vec::new();
    for item in body.split(',') {
        let name = item.trim();
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return Err(format!("Malformed axiom name in Lean report: {body}"));
        }
        if dependencies.iter().any(|existing| existing == name) {
            return Err(format!("Duplicate axiom name in Lean report: {name}"));
        }
        dependencies.push(name.to_owned());
    }

    Ok(dependencies)
}

fn forbidden_axioms(dependencies: &[String]) -> Vec<String> {
    dependencies
        .iter()
        .filter(|axiom| !ALLOWED_AXIOMS.contains(&axiom.as_str()))
        .cloned()
        .collect()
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

    fn run_lean_fixture(path: &str) -> Output {
        let project_dir = lean_project_dir();
        run("lake", &["env", "lean", path], &project_dir)
            .unwrap_or_else(|error| panic!("could not execute Lean fixture {path}: {error}"))
    }

    #[test]
    fn parses_allowlisted_mathlib_axioms() {
        let output = "'sum_of_naturals' depends on axioms: [propext, Classical.choice, Quot.sound]";
        let parsed = parse_axiom_dependencies(output, THEOREM_NAME).unwrap();
        assert_eq!(parsed, vec!["propext", "Classical.choice", "Quot.sound"]);
        assert!(forbidden_axioms(&parsed).is_empty());
    }

    #[test]
    fn accepts_a_theorem_with_no_axioms() {
        let output = "'sum_of_naturals' does not depend on any axioms";
        assert_eq!(parse_axiom_dependencies(output, THEOREM_NAME).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn rejects_malformed_or_ambiguous_reports() {
        assert!(parse_axiom_dependencies("no report", THEOREM_NAME).is_err());
        assert!(parse_axiom_dependencies(
            "'sum_of_naturals' depends on axioms: unknown-format",
            THEOREM_NAME
        )
        .is_err());
        assert!(parse_axiom_dependencies(
            "'sum_of_naturals' depends on axioms: [propext,,sorryAx]",
            THEOREM_NAME
        )
        .is_err());
        assert!(parse_axiom_dependencies(
            "'sum_of_naturals' does not depend on any axioms\n'sum_of_naturals' depends on axioms: [sorryAx]",
            THEOREM_NAME
        )
        .is_err());
    }

    #[test]
    fn rejects_every_non_allowlisted_axiom() {
        let output = "'sum_of_naturals' depends on axioms: [propext, sorryAx, injected_assumption]";
        let parsed = parse_axiom_dependencies(output, THEOREM_NAME).unwrap();
        assert_eq!(forbidden_axioms(&parsed), vec!["sorryAx", "injected_assumption"]);
    }

    #[test]
    fn live_lean_report_detects_sorry_dependency() {
        let output = run_lean_fixture("tests/fixtures/sorry.lean");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8_lossy(&output.stdout);
        let dependencies = parse_axiom_dependencies(&stdout, "adversarial_sorry").unwrap();
        assert!(dependencies.iter().any(|name| name == "sorryAx"));
        assert!(!forbidden_axioms(&dependencies).is_empty());
    }

    #[test]
    fn live_lean_report_detects_user_defined_axiom_transitively() {
        let output = run_lean_fixture("tests/fixtures/user_axiom.lean");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8_lossy(&output.stdout);
        let dependencies = parse_axiom_dependencies(&stdout, "adversarial_user_axiom").unwrap();
        assert!(dependencies.iter().any(|name| name == "injected_assumption"));
        assert!(!forbidden_axioms(&dependencies).is_empty());
    }

    #[test]
    fn opaque_definition_is_not_mistaken_for_an_axiom() {
        let output = run_lean_fixture("tests/fixtures/opaque_definition.lean");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let stdout = String::from_utf8_lossy(&output.stdout);
        let dependencies = parse_axiom_dependencies(&stdout, "opaque_target").unwrap();
        assert!(dependencies.is_empty(), "unexpected dependencies: {dependencies:?}");
    }
}

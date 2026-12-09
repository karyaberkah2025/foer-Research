use serde::Serialize;
use std::fs;
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

const THEOREM_NAME: &str = "one_add_one";
const EXPECTED_AXIOM_REPORT: &str = "does not depend on any axioms";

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
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let toolchain_path = manifest_dir.join("lean-toolchain");
    let proof_path = manifest_dir.join("proofs").join("one_add_one.lean");

    let expected_toolchain = match read_trimmed(&toolchain_path) {
        Ok(value) => value,
        Err(error) => return report(ProofStatus::Unknown(error), "unavailable".into(), vec![]),
    };

    let version_output = match Command::new("lean").arg("--version").output() {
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
                ProofStatus::Unknown(format!("Lean 4 is not executable from PATH: {error}")),
                "unavailable".into(),
                vec![],
            );
        }
    };

    let version = String::from_utf8_lossy(&version_output.stdout).trim().to_owned();
    let expected_version = expected_toolchain
        .rsplit(':')
        .next()
        .unwrap_or(expected_toolchain.as_str())
        .trim_start_matches('v');

    if !version.contains(expected_version) {
        return report(
            ProofStatus::Unknown(format!(
                "Toolchain drift: expected {expected_version}, detected {version}"
            )),
            version,
            vec![],
        );
    }

    if !proof_path.is_file() {
        return report(
            ProofStatus::Unknown(format!("Proof source does not exist: {}", proof_path.display())),
            version,
            vec![],
        );
    }

    // The proof file is repository-controlled and fixed. No untrusted text is passed as Lean code.
    let output = match Command::new("lean")
        .arg("--json")
        .arg(&proof_path)
        .current_dir(&manifest_dir)
        .output()
    {
        Ok(output) => output,
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Could not start Lean: {error}")),
                version,
                vec![],
            );
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let mut diagnostics = Vec::new();

    let parsed_messages = match parse_json_lines(&stdout) {
        Ok(messages) => messages,
        Err(error) => {
            return report(
                ProofStatus::Unknown(format!("Could not parse Lean --json output: {error}")),
                version,
                vec![error],
            );
        }
    };

    let flattened = parsed_messages
        .iter()
        .map(collect_strings)
        .collect::<Vec<_>>()
        .join("\n");

    for message in &parsed_messages {
        let Some(severity) = message.get("severity").and_then(Value::as_str) else {
            return report(
                ProofStatus::Unknown("Lean JSON message has no recognized severity field".into()),
                version,
                diagnostics,
            );
        };

        if severity.eq_ignore_ascii_case("error") {
            diagnostics.push(format!("Lean error diagnostic: {}", collect_strings(message)));
        } else if severity.eq_ignore_ascii_case("warning") {
            diagnostics.push(format!("Lean warning diagnostic: {}", collect_strings(message)));
        } else if !severity.eq_ignore_ascii_case("information")
            && !severity.eq_ignore_ascii_case("info")
        {
            return report(
                ProofStatus::Unknown(format!("Unrecognized Lean diagnostic severity: {severity}")),
                version,
                diagnostics,
            );
        }
    }

    if !stderr.trim().is_empty() {
        diagnostics.push(format!("Lean stderr: {}", stderr.trim()));
        return report(
            ProofStatus::Unknown("Lean wrote unclassified output to stderr; failing closed".into()),
            version,
            diagnostics,
        );
    }

    if !output.status.success() {
        return report(
            ProofStatus::ProofFailed(format!(
                "Lean exited with status {:?}",
                output.status.code()
            )),
            version,
            diagnostics,
        );
    }

    if diagnostics.iter().any(|line| line.contains("Lean error diagnostic")) {
        return report(
            ProofStatus::ProofFailed("Lean reported an error diagnostic".into()),
            version,
            diagnostics,
        );
    }

    // Conservative policy: warnings are not accepted as proof success.
    if diagnostics.iter().any(|line| line.contains("Lean warning diagnostic")) {
        return report(
            ProofStatus::ProofFailed("Lean reported a warning; proof acceptance is blocked".into()),
            version,
            diagnostics,
        );
    }

    // Check transitive proof dependencies, not merely source spelling.
    if flattened.contains("sorryAx") || flattened.contains("admitAx") {
        return report(
            ProofStatus::ProofFailed("The theorem depends on a forbidden placeholder axiom".into()),
            version,
            diagnostics,
        );
    }

    if !flattened.contains(THEOREM_NAME) {
        return report(
            ProofStatus::ProofFailed("Lean output did not identify the expected theorem".into()),
            version,
            diagnostics,
        );
    }

    if !flattened.contains(EXPECTED_AXIOM_REPORT) {
        return report(
            ProofStatus::Unknown(
                "Could not confirm the clean axiom report for the expected theorem".into(),
            ),
            version,
            diagnostics,
        );
    }

    diagnostics.push(
        "Lean accepted the fixed theorem and reported no axiomatic dependencies.".into(),
    );

    report(ProofStatus::FormallyProven, version, diagnostics)
}

fn parse_json_lines(stdout: &str) -> Result<Vec<Value>, String> {
    let mut messages = Vec::new();

    for (index, line) in stdout.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }

        let value: Value = serde_json::from_str(line)
            .map_err(|error| format!("line {}: {error}", index + 1))?;
        if !value.is_object() {
            return Err(format!("line {}: expected a JSON object", index + 1));
        }
        messages.push(value);
    }

    if messages.is_empty() {
        return Err("Lean returned no structured diagnostic messages".into());
    }

    Ok(messages)
}

fn collect_strings(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items.iter().map(collect_strings).collect::<Vec<_>>().join(" "),
        Value::Object(map) => map
            .values()
            .map(collect_strings)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn read_trimmed(path: &Path) -> Result<String, String> {
    fs::read_to_string(path)
        .map(|value| value.trim().to_owned())
        .map_err(|error| format!("Could not read {}: {error}", path.display()))
}

fn report(
    status: ProofStatus,
    lean_version: String,
    diagnostics: Vec<String>,
) -> VerificationReport {
    VerificationReport {
        project: "foer Research",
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
    fn parses_json_lines() {
        let parsed = parse_json_lines(r#"{"severity":"information","data":"hello"}"#).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["severity"], "information");
    }

    #[test]
    fn rejects_malformed_json() {
        assert!(parse_json_lines("not-json").is_err());
    }

    #[test]
    fn rejects_non_object_json() {
        assert!(parse_json_lines(r#"["not","an","object"]"#).is_err());
    }

    #[test]
    fn detects_transitive_placeholder_axiom_text() {
        let output = r#"{"severity":"information","data":"'one_add_one' depends on axioms: [sorryAx]"}"#;
        let parsed = parse_json_lines(output).unwrap();
        assert!(collect_strings(&parsed[0]).contains("sorryAx"));
    }
}

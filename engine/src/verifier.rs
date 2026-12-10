use crate::{
    config::MizanConfig,
    model::{ProofStatus, VerificationReport},
};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn verify(config: &MizanConfig, engine_dir: &Path) -> VerificationReport {
    let created_at_unix_ms = now_unix_ms();
    let run_id = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    let lean_dir = engine_dir.join(&config.lean.project_dir);
    let mut report = VerificationReport {
        schema_version: 1,
        run_id,
        created_at_unix_ms,
        project: config.project.name.clone(),
        module_name: config.lean.module.clone(),
        theorem_name: config.lean.theorem.clone(),
        status: ProofStatus::Unknown("verification has not completed".into()),
        lean_version: "unavailable".into(),
        source_sha256: String::new(),
        axiom_dependencies: vec![],
        diagnostics: vec![],
        human_action_required: true,
    };

    report.source_sha256 = match source_digest(&lean_dir, &engine_dir.join("mizan.toml")) {
        Ok(hash) => hash,
        Err(error) => {
            report.status = ProofStatus::Unknown(format!("cannot fingerprint formal source: {error}"));
            return report;
        }
    };

    let expected_toolchain = match std::fs::read_to_string(lean_dir.join("lean-toolchain")) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => {
            report.status = ProofStatus::Unknown(format!("cannot read pinned Lean toolchain: {error}"));
            return report;
        }
    };

    let version_output = match run("lean", &["--version"], &lean_dir) {
        Ok(output) if output.status.success() => output,
        Ok(output) => {
            report.status = ProofStatus::Unknown(format!(
                "Lean version command failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
            return report;
        }
        Err(error) => {
            report.status = ProofStatus::Unknown(format!("Lean is unavailable: {error}"));
            return report;
        }
    };

    report.lean_version = String::from_utf8_lossy(&version_output.stdout).trim().to_owned();
    let expected_version = expected_toolchain
        .rsplit(':')
        .next()
        .unwrap_or(expected_toolchain.as_str())
        .trim_start_matches('v');
    if !report.lean_version.contains(expected_version) {
        report.status = ProofStatus::Unknown(format!(
            "Lean toolchain drift: expected {expected_version}, detected {}",
            report.lean_version
        ));
        return report;
    }

    let build = match run("lake", &["build", &config.lean.library], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = ProofStatus::Unknown(format!("cannot start Lake build: {error}"));
            return report;
        }
    };
    if !build.status.success() {
        report.status = ProofStatus::ProofFailed(format!(
            "Lake build failed (exit {:?}): {}",
            build.status.code(),
            String::from_utf8_lossy(&build.stderr)
        ));
        report.diagnostics.push(String::from_utf8_lossy(&build.stdout).into_owned());
        return report;
    }

    let audit_relative = Path::new(".mizan").join("AxiomCheck.lean");
    let audit_path = lean_dir.join(&audit_relative);
    if let Some(parent) = audit_path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            report.status = ProofStatus::Unknown(format!("cannot create audit directory: {error}"));
            return report;
        }
    }
    let audit_source = format!(
        "import {}\n\n#print axioms {}\n",
        config.lean.module, config.lean.theorem
    );
    if let Err(error) = std::fs::write(&audit_path, audit_source) {
        report.status = ProofStatus::Unknown(format!("cannot write generated axiom audit: {error}"));
        return report;
    }

    let audit_path_string = audit_relative.to_string_lossy().into_owned();
    let audit = match run("lake", &["env", "lean", &audit_path_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => {
            report.status = ProofStatus::Unknown(format!("cannot start Lean axiom audit: {error}"));
            return report;
        }
    };
    let stdout = String::from_utf8_lossy(&audit.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&audit.stderr).into_owned();
    if !audit.status.success() {
        report.status = ProofStatus::ProofFailed(format!(
            "Lean axiom audit failed (exit {:?}): {stderr}",
            audit.status.code()
        ));
        report.diagnostics.push(stdout);
        return report;
    }

    let dependencies = match parse_axiom_dependencies(&stdout, &config.lean.theorem) {
        Ok(value) => value,
        Err(error) => {
            report.status = ProofStatus::Unknown(error);
            report.diagnostics.extend([stdout, stderr]);
            return report;
        }
    };
    let forbidden = dependencies
        .iter()
        .filter(|axiom| !config.lean.allowed_axioms.contains(axiom))
        .cloned()
        .collect::<Vec<_>>();
    report.axiom_dependencies = dependencies.clone();

    if !forbidden.is_empty() {
        report.status = ProofStatus::ProofFailed(format!(
            "theorem depends on non-allowlisted axioms: {}",
            forbidden.join(", ")
        ));
        report.diagnostics.extend([stdout, stderr]);
        return report;
    }

    report.status = ProofStatus::FormallyProven;
    report.diagnostics.push(format!("Lake built library '{}' successfully.", config.lean.library));
    report.diagnostics.push(format!(
        "Lean kernel reported only allowlisted axioms: {}",
        if dependencies.is_empty() { "(none)".into() } else { dependencies.join(", ") }
    ));
    if !String::from_utf8_lossy(&build.stderr).trim().is_empty() {
        report.diagnostics.push(format!(
            "Non-fatal Lake stderr: {}",
            String::from_utf8_lossy(&build.stderr).trim()
        ));
    }
    if !stderr.trim().is_empty() {
        report.diagnostics.push(format!("Non-fatal Lean stderr: {}", stderr.trim()));
    }
    report.diagnostics.push("Human acceptance is recorded separately in the local MIZAN ledger.".into());
    report
}

fn run(program: &str, args: &[&str], cwd: &Path) -> std::io::Result<Output> {
    Command::new(program).args(args).current_dir(cwd).output()
}

fn source_digest(lean_dir: &Path, config_path: &Path) -> Result<String, String> {
    let mut files = Vec::<PathBuf>::new();
    collect_formal_files(lean_dir, &mut files)
        .map_err(|error| format!("cannot enumerate Lean sources: {error}"))?;
    files.push(config_path.to_path_buf());
    files.sort();

    let mut digest = Sha256::new();
    for path in files {
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let label = path
            .strip_prefix(lean_dir)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| PathBuf::from("mizan.toml"));
        digest.update(label.to_string_lossy().as_bytes());
        digest.update([0]);
        digest.update(&bytes);
        digest.update([0]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn collect_formal_files(current: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if name == ".lake" || name == ".mizan" {
            continue;
        }
        if path.is_dir() {
            collect_formal_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "lean")
            || matches!(name.to_str(), Some("lakefile.lean" | "lean-toolchain" | "lake-manifest.json"))
        {
            files.push(path);
        }
    }
    Ok(())
}

fn parse_axiom_dependencies(output: &str, theorem: &str) -> Result<Vec<String>, String> {
    let no_axiom = format!("'{theorem}' does not depend on any axioms");
    let marker = format!("'{theorem}' depends on axioms:");
    let reports = output
        .lines()
        .map(str::trim)
        .filter(|line| line.contains(&no_axiom) || line.contains(&marker))
        .collect::<Vec<_>>();
    if reports.len() != 1 {
        return Err(format!("expected exactly one Lean axiom report for {theorem}; found {}", reports.len()));
    }
    let line = reports[0];
    if line.ends_with(&no_axiom) {
        return Ok(Vec::new());
    }
    let (_, report) = line.split_once(&marker).ok_or_else(|| "malformed Lean axiom report".to_string())?;
    let body = report
        .trim()
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or_else(|| format!("unrecognized Lean axiom-list format: {}", report.trim()))?;
    if body.trim().is_empty() {
        return Err("Lean emitted an empty bracketed axiom list; failing closed".into());
    }
    let mut dependencies = Vec::new();
    for item in body.split(',') {
        let name = item.trim();
        if name.is_empty() || name.chars().any(char::is_whitespace) {
            return Err(format!("malformed axiom name in Lean report: {body}"));
        }
        if dependencies.iter().any(|existing| existing == name) {
            return Err(format!("duplicate axiom name in Lean report: {name}"));
        }
        dependencies.push(name.to_owned());
    }
    Ok(dependencies)
}

fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MizanConfig;

    #[test]
    fn parses_allowlisted_and_forbidden_dependencies() {
        let parsed = parse_axiom_dependencies(
            "'sum_of_naturals' depends on axioms: [propext, Classical.choice, Quot.sound]",
            "sum_of_naturals",
        )
        .unwrap();
        assert_eq!(parsed, vec!["propext", "Classical.choice", "Quot.sound"]);
        let forbidden = parsed.iter().filter(|name| !["propext", "Classical.choice", "Quot.sound"].contains(&name.as_str())).count();
        assert_eq!(forbidden, 0);
    }

    #[test]
    fn rejects_malformed_and_ambiguous_axiom_reports() {
        assert!(parse_axiom_dependencies("no report", "t").is_err());
        assert!(parse_axiom_dependencies("'t' depends on axioms: []", "t").is_err());
        assert!(parse_axiom_dependencies("'t' depends on axioms: [foo,,bar]", "t").is_err());
        assert!(parse_axiom_dependencies("'t' does not depend on any axioms\n't' depends on axioms: [sorryAx]", "t").is_err());
    }

    fn lean_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lean")
    }

    fn run_fixture(path: &str) -> Output {
        run("lake", &["env", "lean", path], &lean_dir()).unwrap()
    }

    #[test]
    fn live_lean_detects_sorry_and_user_axiom_but_not_valid_opaque() {
        let sorry = run_fixture("tests/fixtures/sorry.lean");
        assert!(sorry.status.success(), "{}", String::from_utf8_lossy(&sorry.stderr));
        let sorry_deps = parse_axiom_dependencies(&String::from_utf8_lossy(&sorry.stdout), "adversarial_sorry").unwrap();
        assert!(sorry_deps.iter().any(|name| name == "sorryAx"));

        let user_axiom = run_fixture("tests/fixtures/user_axiom.lean");
        assert!(user_axiom.status.success(), "{}", String::from_utf8_lossy(&user_axiom.stderr));
        let user_deps = parse_axiom_dependencies(&String::from_utf8_lossy(&user_axiom.stdout), "adversarial_user_axiom").unwrap();
        assert!(user_deps.iter().any(|name| name == "injected_assumption"));

        let opaque = run_fixture("tests/fixtures/opaque_definition.lean");
        assert!(opaque.status.success(), "{}", String::from_utf8_lossy(&opaque.stderr));
        let opaque_deps = parse_axiom_dependencies(&String::from_utf8_lossy(&opaque.stdout), "opaque_target").unwrap();
        assert!(opaque_deps.is_empty());
    }

    #[test]
    fn current_configuration_points_to_existing_lean_project() {
        let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine.join("mizan.toml")).unwrap();
        assert!(engine.join(config.lean.project_dir).join("lean-toolchain").exists());
    }
}

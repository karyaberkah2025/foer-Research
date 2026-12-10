use crate::{
    config::MizanConfig,
    model::{ProofStatus, VerificationReport},
};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub fn verify(config: &MizanConfig, engine_dir: &Path) -> VerificationReport {
    let created_at_unix_ms = now_unix_ms();
    let run_id = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    let lean_dir = engine_dir.join(&config.lean.project_dir);
    let config_bytes = match std::fs::read(engine_dir.join("mizan.toml")) {
        Ok(bytes) => bytes,
        Err(error) => return failed_report(config, run_id, created_at_unix_ms, format!("cannot read trusted config: {error}")),
    };
    let statement_sha256 = sha256(config.lean.expected_statement.as_bytes());
    let config_sha256 = sha256(&config_bytes);
    let mut report = VerificationReport {
        schema_version: 2, run_id, created_at_unix_ms,
        project: config.project.name.clone(),
        module_name: config.lean.module.clone(),
        theorem_name: config.lean.theorem.clone(),
        expected_statement: config.lean.expected_statement.clone(),
        status: ProofStatus::Unknown("verification has not completed".into()),
        lean_version: "unavailable".into(),
        source_sha256: String::new(), config_sha256, statement_sha256,
        axiom_dependencies: vec![], diagnostics: vec![], human_action_required: true,
    };
    report.source_sha256 = match artifact_digest(engine_dir) {
        Ok(hash) => hash,
        Err(error) => { report.status = ProofStatus::Unknown(error); return report; }
    };

    let expected_toolchain = match std::fs::read_to_string(lean_dir.join("lean-toolchain")) {
        Ok(value) => value.trim().to_owned(),
        Err(error) => { report.status = ProofStatus::Unknown(format!("cannot read pinned Lean toolchain: {error}")); return report; }
    };
    let version_output = match run("lean", &["--version"], &lean_dir) {
        Ok(output) if output.status.success() => output,
        Ok(output) => { report.status = ProofStatus::Unknown(format!("Lean version command failed: {}", String::from_utf8_lossy(&output.stderr))); return report; }
        Err(error) => { report.status = ProofStatus::Unknown(format!("Lean is unavailable: {error}")); return report; }
    };
    report.lean_version = String::from_utf8_lossy(&version_output.stdout).trim().to_owned();
    let expected_version = expected_toolchain.rsplit(':').next().unwrap_or(expected_toolchain.as_str()).trim_start_matches('v');
    if !report.lean_version.contains(expected_version) {
        report.status = ProofStatus::Unknown(format!("Lean toolchain drift: expected {expected_version}, detected {}", report.lean_version));
        return report;
    }

    let build = match run("lake", &["build", &config.lean.library], &lean_dir) {
        Ok(output) => output,
        Err(error) => { report.status = ProofStatus::Unknown(format!("cannot start Lake build: {error}")); return report; }
    };
    if !build.status.success() {
        report.status = ProofStatus::ProofFailed(format!("Lake build failed (exit {:?}): {}", build.status.code(), String::from_utf8_lossy(&build.stderr)));
        report.diagnostics.push(String::from_utf8_lossy(&build.stdout).into_owned());
        return report;
    }

    let audit_relative = Path::new(".mizan").join("StatementAndAxiomCheck.lean");
    let audit_path = lean_dir.join(&audit_relative);
    if let Some(parent) = audit_path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            report.status = ProofStatus::Unknown(format!("cannot create audit directory: {error}")); return report;
        }
    }
    // The configured statement is pinned against compiled trust-root constants in config.rs.
    // Lean elaboration now checks the theorem's actual type before its transitive axioms.
    let audit_source = format!(
        "import {}\n\nexample : {} := {}\n\n#print axioms {}\n",
        config.lean.module, config.lean.expected_statement, config.lean.theorem, config.lean.theorem
    );
    if let Err(error) = std::fs::write(&audit_path, audit_source) {
        report.status = ProofStatus::Unknown(format!("cannot write generated statement/axiom audit: {error}")); return report;
    }
    let audit_path_string = audit_relative.to_string_lossy().into_owned();
    let audit = match run("lake", &["env", "lean", &audit_path_string], &lean_dir) {
        Ok(output) => output,
        Err(error) => { report.status = ProofStatus::Unknown(format!("cannot start Lean statement/axiom audit: {error}")); return report; }
    };
    let stdout = String::from_utf8_lossy(&audit.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&audit.stderr).into_owned();
    if !audit.status.success() {
        report.status = ProofStatus::ProofFailed(format!("Lean statement/axiom audit failed (exit {:?}): {stderr}", audit.status.code()));
        report.diagnostics.push(stdout);
        return report;
    }
    let dependencies = match parse_axiom_dependencies(&stdout, &config.lean.theorem) {
        Ok(value) => value,
        Err(error) => { report.status = ProofStatus::Unknown(error); report.diagnostics.extend([stdout, stderr]); return report; }
    };
    let forbidden = dependencies.iter().filter(|axiom| !config.lean.allowed_axioms.contains(axiom)).cloned().collect::<Vec<_>>();
    report.axiom_dependencies = dependencies.clone();
    if !forbidden.is_empty() {
        report.status = ProofStatus::ProofFailed(format!("theorem depends on non-allowlisted axioms: {}", forbidden.join(", ")));
        report.diagnostics.extend([stdout, stderr]);
        return report;
    }
    report.status = ProofStatus::FormallyProven;
    report.diagnostics.push(format!("Lean elaborated the pinned statement against '{}'.", config.lean.theorem));
    report.diagnostics.push(format!("Lean kernel reported only allowlisted axioms: {}", if dependencies.is_empty() { "(none)".into() } else { dependencies.join(", ") }));
    if !String::from_utf8_lossy(&build.stderr).trim().is_empty() {
        report.diagnostics.push(format!("Non-fatal Lake stderr: {}", String::from_utf8_lossy(&build.stderr).trim()));
    }
    if !stderr.trim().is_empty() { report.diagnostics.push(format!("Non-fatal Lean stderr: {}", stderr.trim())); }
    report.diagnostics.push("Human decision requires a detached Ed25519 signature over the content-addressed run and report provenance.".into());
    report
}

fn failed_report(config: &MizanConfig, run_id: String, created_at_unix_ms: u64, reason: String) -> VerificationReport {
    VerificationReport {
        schema_version: 2, run_id, created_at_unix_ms, project: config.project.name.clone(),
        module_name: config.lean.module.clone(), theorem_name: config.lean.theorem.clone(),
        expected_statement: config.lean.expected_statement.clone(),
        status: ProofStatus::Unknown(reason), lean_version: "unavailable".into(),
        source_sha256: String::new(), config_sha256: String::new(), statement_sha256: String::new(),
        axiom_dependencies: vec![], diagnostics: vec![], human_action_required: true,
    }
}

pub fn artifact_digest(engine_dir: &Path) -> Result<String, String> {
    let mut files = Vec::<PathBuf>::new();
    for directory in ["src", "lean"] {
        collect_artifact_files(&engine_dir.join(directory), engine_dir, &mut files)
            .map_err(|e| format!("cannot enumerate {directory} artifacts: {e}"))?;
    }
    for name in ["mizan.toml", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
        files.push(engine_dir.join(name));
    }
    files.sort();
    let mut digest = Sha256::new();
    for path in files {
        let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let label = path.strip_prefix(engine_dir).map_err(|e| e.to_string())?.to_string_lossy();
        digest.update(label.as_bytes()); digest.update([0]); digest.update(&bytes); digest.update([0]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn collect_artifact_files(current: &Path, root: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if name == ".lake" || name == ".mizan" || name == "target" { continue; }
        if path.is_dir() { collect_artifact_files(&path, root, files)?; }
        else if matches!(path.extension().and_then(|x| x.to_str()), Some("rs" | "lean"))
            || matches!(name.to_str(), Some("lakefile.lean" | "lean-toolchain" | "lake-manifest.json")) {
            let _ = root;
            files.push(path);
        }
    }
    Ok(())
}

fn sha256(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

pub(crate) fn run(program: &str, args: &[&str], cwd: &Path) -> std::io::Result<Output> {
    run_with_timeout(program, args, cwd, Duration::from_secs(180))
}

fn run_with_timeout(program: &str, args: &[&str], cwd: &Path, timeout: Duration) -> std::io::Result<Output> {
    // The Linux CI/runtime contract uses GNU coreutils timeout. It terminates
    // the command after the deadline and escalates to SIGKILL after five seconds.
    let seconds = timeout.as_secs_f64().max(0.001);
    let limit = format!("{seconds:.3}s");
    let output = Command::new("/usr/bin/timeout")
        .args(["--signal=TERM", "--kill-after=5s", &limit, program])
        .args(args)
        .current_dir(cwd)
        .output()?;
    if output.status.code() == Some(124) {
        return Err(std::io::Error::new(std::io::ErrorKind::TimedOut,
            format!("{program} exceeded the MIZAN subprocess deadline")));
    }
    Ok(output)
}

pub(crate) fn parse_axiom_dependencies(output: &str, theorem: &str) -> Result<Vec<String>, String> {
    let no_axiom = format!("'{theorem}' does not depend on any axioms");
    let marker = format!("'{theorem}' depends on axioms:");
    let reports = output.lines().map(str::trim).filter(|line| line.contains(&no_axiom) || line.contains(&marker)).collect::<Vec<_>>();
    if reports.len() != 1 { return Err(format!("expected exactly one Lean axiom report for {theorem}; found {}", reports.len())); }
    let line = reports[0];
    if line.ends_with(&no_axiom) { return Ok(Vec::new()); }
    let (_, report) = line.split_once(&marker).ok_or_else(|| "malformed Lean axiom report".to_string())?;
    let body = report.trim().strip_prefix('[').and_then(|v| v.strip_suffix(']'))
        .ok_or_else(|| format!("unrecognized Lean axiom-list format: {}", report.trim()))?;
    if body.trim().is_empty() { return Err("Lean emitted an empty bracketed axiom list; failing closed".into()); }
    let mut dependencies = Vec::new();
    for item in body.split(',') {
        let name = item.trim();
        if name.is_empty() || name.chars().any(char::is_whitespace) { return Err(format!("malformed axiom name in Lean report: {body}")); }
        if dependencies.iter().any(|existing| existing == name) { return Err(format!("duplicate axiom name in Lean report: {name}")); }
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
    use std::time::Instant;

    #[test]
    fn parses_allowlisted_and_forbidden_dependencies() {
        let parsed = parse_axiom_dependencies("'sum_of_naturals' depends on axioms: [propext, Classical.choice, Quot.sound]", "sum_of_naturals").unwrap();
        assert_eq!(parsed, vec!["propext", "Classical.choice", "Quot.sound"]);
        assert!(parsed.iter().all(|x| ["propext", "Classical.choice", "Quot.sound"].contains(&x.as_str())));
    }

    #[test]
    fn rejects_malformed_and_ambiguous_axiom_reports() {
        assert!(parse_axiom_dependencies("no report", "t").is_err());
        assert!(parse_axiom_dependencies("'t' depends on axioms: []", "t").is_err());
        assert!(parse_axiom_dependencies("'t' depends on axioms: [foo,,bar]", "t").is_err());
        assert!(parse_axiom_dependencies("'t' does not depend on any axioms\n't' depends on axioms: [sorryAx]", "t").is_err());
    }

    fn lean_dir() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("lean") }
    fn run_fixture(path: &str) -> Output { run("lake", &["env", "lean", path], &lean_dir()).unwrap() }

    #[test]
    fn live_lean_detects_sorry_user_axiom_and_valid_opaque() {
        let sorry = run_fixture("tests/fixtures/sorry.lean");
        assert!(sorry.status.success(), "{}", String::from_utf8_lossy(&sorry.stderr));
        assert!(parse_axiom_dependencies(&String::from_utf8_lossy(&sorry.stdout), "adversarial_sorry").unwrap().iter().any(|x| x == "sorryAx"));
        let user_axiom = run_fixture("tests/fixtures/user_axiom.lean");
        assert!(user_axiom.status.success(), "{}", String::from_utf8_lossy(&user_axiom.stderr));
        assert!(parse_axiom_dependencies(&String::from_utf8_lossy(&user_axiom.stdout), "adversarial_user_axiom").unwrap().iter().any(|x| x == "injected_assumption"));
        let opaque = run_fixture("tests/fixtures/opaque_definition.lean");
        assert!(opaque.status.success(), "{}", String::from_utf8_lossy(&opaque.stderr));
        assert!(parse_axiom_dependencies(&String::from_utf8_lossy(&opaque.stdout), "opaque_target").unwrap().is_empty());
    }

    #[test]
    fn live_lean_rejects_valid_but_wrong_statement_substitution() {
        let swapped = run_fixture("tests/fixtures/statement_swap.lean");
        assert!(!swapped.status.success(), "statement substitution unexpectedly compiled");
    }

    #[cfg(unix)]
    #[test]
    fn subprocess_deadline_terminates_long_running_command() {
        let start = Instant::now();
        let error = run_with_timeout("sleep", &["3"], Path::new("/tmp"), Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn artifact_digest_changes_when_a_trusted_input_changes() {
        let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config = MizanConfig::load(&engine.join("mizan.toml")).unwrap();
        assert_eq!(config.lean.expected_statement, crate::config::EXPECTED_STATEMENT);
        let root = std::env::temp_dir().join(format!("mizan-digest-test-{}", now_unix_ms()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("lean")).unwrap();
        for name in ["mizan.toml", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml"] {
            std::fs::write(root.join(name), "locked-input").unwrap();
        }
        std::fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(root.join("lean/Main.lean"), "theorem t : True := trivial").unwrap();
        let first = artifact_digest(&root).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() { panic!() }").unwrap();
        let second = artifact_digest(&root).unwrap();
        assert_ne!(first, second);
        let _ = std::fs::remove_dir_all(root);
    }
}

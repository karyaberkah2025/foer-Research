#[path = "../toolchain.rs"]
mod toolchain;

use std::{env, fs, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.first().map(String::as_str) {
        Some("measure") if args.len() == 2 => {
            let lean_dir = match resolve_lean_dir() {
                Ok(v) => v,
                Err(e) => { eprintln!("{e}"); return ExitCode::from(2); }
            };
            let manifest = match toolchain::measure_toolchain(&lean_dir) {
                Ok(v) => v,
                Err(e) => { eprintln!("toolchain measurement failed: {e}"); return ExitCode::from(1); }
            };
            let raw = match toml::to_string_pretty(&manifest) {
                Ok(v) => v,
                Err(e) => { eprintln!("cannot serialize toolchain manifest: {e}"); return ExitCode::from(1); }
            };
            let path = PathBuf::from(&args[1]);
            if let Some(parent) = path.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    eprintln!("cannot create manifest directory: {e}");
                    return ExitCode::from(1);
                }
            }
            if let Err(e) = fs::write(&path, raw.as_bytes()) {
                eprintln!("cannot write manifest {}: {e}", path.display());
                return ExitCode::from(1);
            }
            let report_path = path.with_extension("report.json");
            let report = serde_json::json!({
                "schema_version": manifest.schema_version,
                "status": if manifest.deployment_status == "PRODUCTION" { "MEASURED_PENDING_SIGNATURE" } else { "BOOTSTRAP_ONLY" },
                "deployment_status": manifest.deployment_status,
                "dependency_observation": manifest.dependency_observation,
                "target": manifest.target,
                "artifact_count": manifest.artifacts.len(),
                "artifacts": manifest.artifacts
            });
            let report_bytes = serde_json::to_vec_pretty(&report).expect("serialize measurement report");
            if let Err(e) = fs::write(&report_path, report_bytes) {
                eprintln!("cannot write measurement report {}: {e}", report_path.display());
                return ExitCode::from(1);
            }
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize measurement report"));
            ExitCode::SUCCESS
        }
        Some("verify") if args.len() == 3 => {
            let lean_dir = match resolve_lean_dir() {
                Ok(v) => v,
                Err(e) => { eprintln!("{e}"); return ExitCode::from(2); }
            };
            let report = toolchain::verify_production_manifest(
                &PathBuf::from(&args[1]),
                &PathBuf::from(&args[2]),
                &lean_dir,
            );
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize toolchain report"));
            if report.status == "PASS" { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        _ => {
            eprintln!("usage: mizan-toolchain measure <output.toml> | verify <manifest.toml> <signature.hex>");
            ExitCode::from(2)
        }
    }
}

fn resolve_lean_dir() -> Result<PathBuf, String> {
    if let Some(value) = env::var_os("MIZAN_LEAN_DIR") {
        return PathBuf::from(value).canonicalize().map_err(|e| format!("invalid MIZAN_LEAN_DIR: {e}"));
    }
    let cwd = env::current_dir().map_err(|e| format!("cannot resolve current directory: {e}"))?;
    if cwd.join("lean-toolchain").is_file() { return Ok(cwd); }
    if cwd.join("lean/lean-toolchain").is_file() {
        return cwd.join("lean").canonicalize().map_err(|e| format!("cannot resolve Lean project directory: {e}"));
    }
    Err("run mizan-toolchain from engine/ or engine/lean, or set MIZAN_LEAN_DIR".into())
}

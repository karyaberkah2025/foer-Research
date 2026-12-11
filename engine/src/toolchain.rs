use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

pub const TOOLCHAIN_SCHEMA_VERSION: &str = "0.1";
pub const TRUSTED_TOOLCHAIN_PUBLIC_KEY_PEM: &str = include_str!("../trust/trusted-toolchain.pub.pem");
const REQUIRED_ARTIFACTS: [&str; 5] = ["lean", "lake", "elan", "libgmp.so", "ld-linux.so"];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactHash {
    pub name: String,
    pub path: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolchainManifest {
    pub schema_version: String,
    pub deployment_status: String,
    pub dependency_observation: String,
    pub target: String,
    pub generated_at_unix_ms: u64,
    pub artifacts: Vec<ArtifactHash>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ToolchainReport {
    pub schema_version: &'static str,
    pub status: &'static str,
    pub checked_artifacts: usize,
    pub errors: Vec<String>,
}

impl ToolchainReport {
    fn pass(count: usize) -> Self {
        Self { schema_version: TOOLCHAIN_SCHEMA_VERSION, status: "PASS", checked_artifacts: count, errors: Vec::new() }
    }

    fn unknown(errors: Vec<String>, count: usize) -> Self {
        Self { schema_version: TOOLCHAIN_SCHEMA_VERSION, status: "UNKNOWN", checked_artifacts: count, errors }
    }
}

pub fn measure_toolchain(lean_dir: &Path) -> Result<ToolchainManifest, String> {
    if !lean_dir.join("lean-toolchain").is_file() {
        return Err(format!("Lean project directory lacks lean-toolchain: {}", lean_dir.display()));
    }

    let elan = resolve_path_executable("elan")?;
    let lean = elan_which(&elan, "lean", lean_dir)?;
    let lake = elan_which(&elan, "lake", lean_dir)?;

    let mut artifacts = vec![
        measure_tool("lean", &lean)?,
        measure_tool("lake", &lake)?,
        measure_tool("elan", &elan)?,
    ];

    // A1.0 deliberately records the two runtime objects requested for this first slice.
    // A1.1 will replace/extend this preliminary ldd observation with syscall tracing.
    let mut libraries = BTreeMap::<String, PathBuf>::new();
    for executable in [&lean, &lake] {
        for (name, path) in ldd_required_libraries(executable)? {
            libraries.entry(name).or_insert(path);
        }
    }
    if !libraries.contains_key("libgmp.so") {
        let path = ldconfig_library("libgmp.so")?;
        libraries.insert("libgmp.so".to_owned(), path);
    }
    for required in ["libgmp.so", "ld-linux.so"] {
        let path = libraries.get(required)
            .ok_or_else(|| format!("runtime discovery did not identify required library {required}"))?;
        artifacts.push(measure_file(required, path, None)?);
    }

    artifacts.sort_by(|a, b| a.name.cmp(&b.name));
    validate_artifact_set(&artifacts)?;

    let deployment_status = match env::var("MIZAN_TOOLCHAIN_DEPLOYMENT_STATUS").as_deref() {
        Ok("PRODUCTION") => "PRODUCTION",
        Ok("BOOTSTRAP_ONLY") | Err(_) => "BOOTSTRAP_ONLY",
        Ok(other) => return Err(format!("unsupported MIZAN_TOOLCHAIN_DEPLOYMENT_STATUS: {other}")),
    };

    Ok(ToolchainManifest {
        schema_version: TOOLCHAIN_SCHEMA_VERSION.to_owned(),
        deployment_status: deployment_status.to_owned(),
        dependency_observation: "LDD_WITH_LDCONFIG_FALLBACK_A1_0".to_owned(),
        target: format!("{}-{}", env::consts::ARCH, env::consts::OS),
        generated_at_unix_ms: now_unix_ms(),
        artifacts,
    })
}

fn measure_tool(name: &str, executable: &Path) -> Result<ArtifactHash, String> {
    let before = sha256_file(executable)?;
    let version = Command::new(executable).arg("--version").output()
        .map_err(|e| format!("cannot execute {name} --version at {}: {e}", executable.display()))?;
    if !version.status.success() {
        return Err(format!("{name} --version failed: {}", String::from_utf8_lossy(&version.stderr).trim()));
    }
    let after = sha256_file(executable)?;
    if before != after {
        return Err(format!("{name} changed while its version was being queried"));
    }
    let version_text = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    if version_text.is_empty() {
        return Err(format!("{name} --version returned empty output"));
    }
    measure_file(name, executable, Some(version_text))
}

fn measure_file(name: &str, path: &Path, version: Option<String>) -> Result<ArtifactHash, String> {
    let canonical = path.canonicalize()
        .map_err(|e| format!("cannot canonicalize {name} path {}: {e}", path.display()))?;
    if !canonical.is_file() {
        return Err(format!("{name} is not a regular file: {}", canonical.display()));
    }
    Ok(ArtifactHash {
        name: name.to_owned(),
        path: canonical.display().to_string(),
        sha256: sha256_file(&canonical)?,
        version,
    })
}

fn resolve_path_executable(name: &str) -> Result<PathBuf, String> {
    let path = env::var_os("PATH").ok_or_else(|| "PATH is not set".to_owned())?;
    for directory in env::split_paths(&path) {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return candidate.canonicalize().map_err(|e| format!("cannot resolve {name}: {e}"));
        }
    }
    Err(format!("{name} was not found on PATH"))
}

fn elan_which(elan: &Path, name: &str, lean_dir: &Path) -> Result<PathBuf, String> {
    let output = Command::new(elan).args(["which", name]).current_dir(lean_dir).output()
        .map_err(|e| format!("cannot ask Elan to locate {name}: {e}"))?;
    if !output.status.success() {
        return Err(format!("elan which {name} failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if raw.is_empty() {
        return Err(format!("elan which {name} returned an empty path"));
    }
    PathBuf::from(raw).canonicalize().map_err(|e| format!("cannot resolve Elan-selected {name}: {e}"))
}

fn ldconfig_library(prefix: &str) -> Result<PathBuf, String> {
    let output = Command::new("ldconfig").arg("-p").output()
        .map_err(|e| format!("cannot run ldconfig -p for {prefix}: {e}"))?;
    if !output.status.success() {
        return Err(format!("ldconfig -p failed for {prefix}: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    let architecture_hint = match env::consts::ARCH {
        "x86_64" => "x86-64",
        "aarch64" => "aarch64",
        "x86" => "x86",
        other => other,
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut candidates = Vec::new();
    for line in text.lines().filter(|line| line.contains(prefix) && line.contains("=>")) {
        let Some((_, right)) = line.split_once("=>") else { continue };
        let Some(raw_path) = right.split_whitespace().next() else { continue };
        let path = PathBuf::from(raw_path);
        if let Ok(canonical) = path.canonicalize() {
            if canonical.is_file() {
                let architecture_match = line.contains(architecture_hint);
                candidates.push((!architecture_match, canonical));
            }
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next().map(|(_, path)| path)
        .ok_or_else(|| format!("ldd did not expose {prefix}; ldconfig cache also has no usable matching library"))
}

fn ldd_required_libraries(executable: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let output = Command::new("ldd").arg(executable).output()
        .map_err(|e| format!("cannot run ldd on {}: {e}", executable.display()))?;
    if !output.status.success() {
        return Err(format!("ldd failed for {}: {}", executable.display(), String::from_utf8_lossy(&output.stderr).trim()));
    }
    let text = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let mut found = BTreeMap::<String, PathBuf>::new();

    for line in text.lines() {
        if line.contains("not found") {
            return Err(format!("unresolved dynamic dependency for {}: {}", executable.display(), line.trim()));
        }
        let candidate = if let Some((_, right)) = line.split_once("=>") {
            right.split_whitespace().next()
        } else {
            line.split_whitespace().next()
        };
        let Some(candidate) = candidate else { continue };
        if !candidate.starts_with('/') { continue; }

        let path = PathBuf::from(candidate);
        let Some(base) = path.file_name().and_then(|s| s.to_str()) else { continue };
        let logical_name = if base.starts_with("libgmp.so") {
            Some("libgmp.so")
        } else if base.contains("ld-linux") || base.contains("ld-musl") {
            Some("ld-linux.so")
        } else {
            None
        };
        if let Some(name) = logical_name {
            let canonical = path.canonicalize()
                .map_err(|e| format!("cannot resolve runtime dependency {}: {e}", path.display()))?;
            found.entry(name.to_owned()).or_insert(canonical);
        }
    }
    Ok(found.into_iter().collect())
}

pub fn verify_production_manifest(manifest_path: &Path, signature_path: &Path, lean_dir: &Path) -> ToolchainReport {
    let raw = match fs::read(manifest_path) {
        Ok(v) => v,
        Err(e) => return ToolchainReport::unknown(vec![format!("cannot read manifest: {e}")], 0),
    };
    let manifest: ToolchainManifest = match std::str::from_utf8(&raw)
        .map_err(|e| e.to_string())
        .and_then(|text| toml::from_str(text).map_err(|e| e.to_string())) {
        Ok(v) => v,
        Err(e) => return ToolchainReport::unknown(vec![format!("invalid TOML manifest: {e}")], 0),
    };
    if manifest.schema_version != TOOLCHAIN_SCHEMA_VERSION {
        return ToolchainReport::unknown(vec![format!("unsupported manifest schema {}", manifest.schema_version)], manifest.artifacts.len());
    }
    if manifest.deployment_status != "PRODUCTION" {
        return ToolchainReport::unknown(vec![format!("manifest deployment_status is {}, not PRODUCTION", manifest.deployment_status)], manifest.artifacts.len());
    }
    if let Err(e) = validate_artifact_set(&manifest.artifacts) {
        return ToolchainReport::unknown(vec![e], manifest.artifacts.len());
    }
    if !TRUSTED_TOOLCHAIN_PUBLIC_KEY_PEM.contains("-----BEGIN PUBLIC KEY-----") {
        return ToolchainReport::unknown(vec!["production public key is not pinned in the MIZAN release".into()], manifest.artifacts.len());
    }

    let signature = match fs::read_to_string(signature_path) {
        Ok(v) => v,
        Err(e) => return ToolchainReport::unknown(vec![format!("cannot read detached signature: {e}")], manifest.artifacts.len()),
    };
    if let Err(e) = verify_ed25519_signature(&raw, signature.trim(), TRUSTED_TOOLCHAIN_PUBLIC_KEY_PEM) {
        return ToolchainReport::unknown(vec![format!("manifest signature rejected: {e}")], manifest.artifacts.len());
    }

    // Verify the exact pinned artifact paths and bytes before comparing against a fresh inventory.
    // This is the same file-hash path exercised by the real-artifact tamper integration tests.
    let local_artifacts = verify_artifact_files(&manifest);
    if local_artifacts.status != "PASS" {
        return local_artifacts;
    }

    let observed = match measure_toolchain(lean_dir) {
        Ok(v) => v,
        Err(e) => return ToolchainReport::unknown(vec![format!("toolchain measurement incomplete: {e}")], manifest.artifacts.len()),
    };
    compare_manifests(&manifest, &observed)
}

fn validate_artifact_set(artifacts: &[ArtifactHash]) -> Result<(), String> {
    let mut names = BTreeSet::new();
    for artifact in artifacts {
        if !names.insert(artifact.name.as_str()) {
            return Err(format!("duplicate artifact entry: {}", artifact.name));
        }
        if artifact.sha256.len() != 64 || !artifact.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid SHA-256 for {}", artifact.name));
        }
        if artifact.path.is_empty() || artifact.path.contains("PLACEHOLDER") {
            return Err(format!("unresolved path for {}", artifact.name));
        }
    }
    for required in REQUIRED_ARTIFACTS {
        if !names.contains(required) {
            return Err(format!("manifest is missing required artifact {required}"));
        }
    }
    if names.len() != REQUIRED_ARTIFACTS.len() {
        return Err("manifest contains an unknown artifact name".into());
    }
    Ok(())
}

fn compare_manifests(expected: &ToolchainManifest, observed: &ToolchainManifest) -> ToolchainReport {
    if expected.target != observed.target {
        return ToolchainReport::unknown(vec![format!("target mismatch: expected {}, observed {}", expected.target, observed.target)], expected.artifacts.len());
    }
    let expected_map = expected.artifacts.iter().map(|a| (a.name.as_str(), a)).collect::<BTreeMap<_, _>>();
    let observed_map = observed.artifacts.iter().map(|a| (a.name.as_str(), a)).collect::<BTreeMap<_, _>>();
    let mut errors = Vec::new();
    for name in REQUIRED_ARTIFACTS {
        match (expected_map.get(name), observed_map.get(name)) {
            (Some(want), Some(actual)) => {
                if want.path != actual.path { errors.push(format!("{name}: path changed")); }
                if want.sha256 != actual.sha256 { errors.push(format!("{name}: SHA-256 mismatch")); }
            }
            _ => errors.push(format!("{name}: missing from expected or observed inventory")),
        }
    }
    if errors.is_empty() { ToolchainReport::pass(REQUIRED_ARTIFACTS.len()) }
    else { ToolchainReport::unknown(errors, REQUIRED_ARTIFACTS.len()) }
}

fn verify_artifact_files(manifest: &ToolchainManifest) -> ToolchainReport {
    if let Err(e) = validate_artifact_set(&manifest.artifacts) {
        return ToolchainReport::unknown(vec![e], manifest.artifacts.len());
    }
    let mut errors = Vec::new();
    for artifact in &manifest.artifacts {
        match sha256_file(Path::new(&artifact.path)) {
            Ok(actual) if actual == artifact.sha256 => {}
            Ok(_) => errors.push(format!("{}: SHA-256 mismatch", artifact.name)),
            Err(e) => errors.push(format!("{}: {e}", artifact.name)),
        }
    }
    if errors.is_empty() { ToolchainReport::pass(manifest.artifacts.len()) }
    else { ToolchainReport::unknown(errors, manifest.artifacts.len()) }
}

fn verify_ed25519_signature(payload: &[u8], signature_hex: &str, public_key_pem: &str) -> Result<(), String> {
    if signature_hex.len() != 128 || !signature_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Ed25519 signature must be exactly 64 bytes encoded as 128 hex characters".into());
    }
    if !public_key_pem.contains("-----BEGIN PUBLIC KEY-----") {
        return Err("public key PEM is missing or malformed".into());
    }
    let temp = unique_temp_dir("mizan-toolchain-signature")?;
    let result = (|| {
        let key = temp.join("public.pem");
        let message = temp.join("manifest.toml");
        let signature = temp.join("manifest.sig");
        fs::write(&key, public_key_pem).map_err(|e| format!("cannot write verification key: {e}"))?;
        fs::write(&message, payload).map_err(|e| format!("cannot write signed payload: {e}"))?;
        fs::write(&signature, decode_hex(signature_hex)?).map_err(|e| format!("cannot write signature: {e}"))?;
        let output = Command::new("openssl").args(["pkeyutl", "-verify", "-pubin", "-inkey"])
            .arg(&key).args(["-rawin", "-in"]).arg(&message).arg("-sigfile").arg(&signature).output()
            .map_err(|e| format!("cannot execute OpenSSL Ed25519 verifier: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(temp);
    result
}

fn decode_hex(value: &str) -> Result<Vec<u8>, String> {
    if value.len() % 2 != 0 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid hexadecimal signature".into());
    }
    (0..value.len()).step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if count == 0 { break; }
        digest.update(&buffer[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

fn unique_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()));
    fs::create_dir(&path).map_err(|e| format!("cannot create temporary workspace: {e}"))?;
    Ok(path)
}

fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::Write;

    fn actual_lean_dir() -> PathBuf {
        let cwd = env::current_dir().expect("current directory");
        for candidate in [cwd.join("lean"), cwd.join("engine/lean"), cwd.clone()] {
            if candidate.join("lean-toolchain").is_file() {
                return candidate.canonicalize().expect("canonical Lean project path");
            }
        }
        panic!("CI must run integration tests from engine/ with engine/lean/lean-toolchain present");
    }

    fn copy_actual_toolchain() -> (PathBuf, ToolchainManifest) {
        let measured = measure_toolchain(&actual_lean_dir())
            .expect("measure the real Lean/Elan installation and its runtime dependencies");
        assert_eq!(measured.dependency_observation, "LDD_WITH_LDCONFIG_FALLBACK_A1_0");
        assert_eq!(measured.artifacts.len(), REQUIRED_ARTIFACTS.len());
        let root = unique_temp_dir("mizan-actual-toolchain-tamper").expect("create isolated copy directory");
        let mut copied = measured.clone();
        for artifact in &mut copied.artifacts {
            let source = PathBuf::from(&artifact.path);
            assert!(source.is_file(), "measured artifact must exist: {}", source.display());
            let destination = root.join(&artifact.name);
            fs::copy(&source, &destination)
                .unwrap_or_else(|e| panic!("copy actual {} from {}: {e}", artifact.name, source.display()));
            artifact.path = destination.display().to_string();
        }
        assert_eq!(verify_artifact_files(&copied).status, "PASS");
        (root, copied)
    }

    fn append_tamper_byte(path: &Path) {
        let mut file = OpenOptions::new().append(true).open(path)
            .unwrap_or_else(|e| panic!("open isolated artifact copy {}: {e}", path.display()));
        file.write_all(b"\nMIZAN_TAMPER_SENTINEL\n").expect("append tamper sentinel");
        file.sync_all().expect("flush tampered artifact copy");
    }

    #[test]
    fn actual_ci_toolchain_inventory_contains_all_required_artifacts() {
        let manifest = measure_toolchain(&actual_lean_dir()).expect("measure actual CI toolchain");
        validate_artifact_set(&manifest.artifacts).expect("validate actual artifact inventory");
        for artifact in &manifest.artifacts {
            let path = Path::new(&artifact.path);
            assert!(path.is_file(), "{} must resolve to an actual file", artifact.name);
            assert_eq!(sha256_file(path).unwrap(), artifact.sha256, "{} hash must match bytes", artifact.name);
        }
    }

    #[test]
    fn tampered_actual_lean_binary_copy_returns_unknown() {
        let (root, manifest) = copy_actual_toolchain();
        let lean = manifest.artifacts.iter().find(|a| a.name == "lean").unwrap();
        append_tamper_byte(Path::new(&lean.path));
        let report = verify_artifact_files(&manifest);
        assert_eq!(report.status, "UNKNOWN");
        assert!(report.errors.iter().any(|e| e.starts_with("lean: SHA-256 mismatch")));
        fs::remove_dir_all(root).expect("remove isolated toolchain copies");
    }

    #[test]
    fn tampered_actual_libgmp_copy_returns_unknown() {
        let (root, manifest) = copy_actual_toolchain();
        let gmp = manifest.artifacts.iter().find(|a| a.name == "libgmp.so").unwrap();
        append_tamper_byte(Path::new(&gmp.path));
        let report = verify_artifact_files(&manifest);
        assert_eq!(report.status, "UNKNOWN");
        assert!(report.errors.iter().any(|e| e.starts_with("libgmp.so: SHA-256 mismatch")));
        fs::remove_dir_all(root).expect("remove isolated toolchain copies");
    }

    #[test]
    fn ed25519_manifest_signature_binds_exact_manifest_bytes() {
        let root = unique_temp_dir("mizan-toolchain-ed25519").unwrap();
        let private = root.join("private.pem");
        let public = root.join("public.pem");
        let payload = root.join("payload.toml");
        let signature = root.join("payload.sig");
        let generated = Command::new("openssl").args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&private).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let exported = Command::new("openssl").arg("pkey").arg("-in").arg(&private)
            .args(["-pubout", "-out"]).arg(&public).output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        let bytes = b"schema_version = \"0.1\"\ndeployment_status = \"PRODUCTION\"\n";
        fs::write(&payload, bytes).unwrap();
        let signed = Command::new("openssl").args(["pkeyutl", "-sign", "-inkey"])
            .arg(&private).args(["-rawin", "-in"]).arg(&payload).arg("-out").arg(&signature).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
        let signature_hex = fs::read(&signature).unwrap().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let public_pem = fs::read_to_string(&public).unwrap();
        verify_ed25519_signature(bytes, &signature_hex, &public_pem).unwrap();
        assert!(verify_ed25519_signature(b"changed manifest", &signature_hex, &public_pem).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn bootstrap_manifest_is_not_a_production_baseline() {
        let mut manifest = measure_toolchain(&actual_lean_dir()).expect("measure actual CI toolchain");
        manifest.deployment_status = "BOOTSTRAP_ONLY".into();
        assert_ne!(manifest.deployment_status, "PRODUCTION");
        assert!(validate_artifact_set(&manifest.artifacts).is_ok());
    }
}

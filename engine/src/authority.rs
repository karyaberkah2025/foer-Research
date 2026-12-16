use serde::Serialize;
use sha2::{Digest, Sha256};
use crate::model::VerificationReport;
use std::{ffi::OsString, process::Command, time::{SystemTime, UNIX_EPOCH}};

// Production trust anchor: owner pins only the public key here; private key
// custody remains outside the MIZAN process and repository. Empty means fail closed.
pub const TRUSTED_PUBLIC_KEY_PEM: &str = "";

#[cfg(feature = "test-trust-anchor")]
#[cfg(not(debug_assertions))]
compile_error!("test-trust-anchor is forbidden in optimized/release builds");

#[cfg(feature = "test-trust-anchor")]
pub const AUTHORITY_KEY_ID: &str = "test-authority-ci-only";
#[cfg(not(feature = "test-trust-anchor"))]
pub const AUTHORITY_KEY_ID: &str = "human-authority-1";

pub fn trusted_public_key_pem() -> String {
    #[cfg(feature = "test-trust-anchor")]
    {
        if let Ok(key) = std::env::var("MIZAN_TEST_TRUSTED_PUBLIC_KEY_PEM") {
            if !key.trim().is_empty() { return key; }
        }
    }
    // Production deployment may inject the owner's public trust anchor without
    // recompiling the binary. Private-key material is never accepted here.
    if let Ok(key) = std::env::var("MIZAN_TRUSTED_PUBLIC_KEY_PEM") {
        if !key.trim().is_empty() { return key; }
    }
    TRUSTED_PUBLIC_KEY_PEM.to_string()
}
fn openssl_binary() -> OsString {
    std::env::var_os("MIZAN_OPENSSL_BIN").unwrap_or_else(|| OsString::from("openssl"))
}

#[derive(Debug, Serialize)]
pub struct DecisionPayload<'a> {
    pub domain: &'static str,
    pub run_id: &'a str,
    pub decision: &'a str,
    pub actor: &'static str,
    pub rationale: &'a str,
    pub created_at_unix_ms: u64,
    pub source_sha256: &'a str,
    pub config_sha256: &'a str,
    pub statement_sha256: &'a str,
    pub report_sha256: &'a str,
}

pub fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

pub fn payload_bytes<'a>(
    run_id: &'a str, decision: &'a str, rationale: &'a str, created_at_unix_ms: u64,
    source_sha256: &'a str, config_sha256: &'a str, statement_sha256: &'a str, report_sha256: &'a str,
) -> Result<Vec<u8>, String> {
    let payload = DecisionPayload {
        domain: "MIZAN-HUMAN-DECISION-v1",
        run_id, decision, actor: AUTHORITY_KEY_ID, rationale, created_at_unix_ms,
        source_sha256, config_sha256, statement_sha256, report_sha256,
    };
    serde_json::to_vec(&payload).map_err(|e| format!("cannot encode decision payload: {e}"))
}

#[derive(Debug, Serialize)]
pub struct ResearchDecisionPayload<'a> {
    pub domain: &'static str,
    pub dossier_id: &'a str,
    pub dossier_record_sha256: &'a str,
    pub decision: &'a str,
    pub actor: &'static str,
    pub rationale: &'a str,
    pub created_at_unix_ms: u64,
}

pub fn research_decision_payload_bytes(
    dossier_id: &str, dossier_record_sha256: &str, decision: &str,
    rationale: &str, created_at_unix_ms: u64,
) -> Result<Vec<u8>, String> {
    let payload = ResearchDecisionPayload {
        domain: "MIZAN-RESEARCH-HUMAN-DECISION-v1",
        dossier_id, dossier_record_sha256, decision, actor: AUTHORITY_KEY_ID,
        rationale, created_at_unix_ms,
    };
    serde_json::to_vec(&payload).map_err(|e| format!("cannot encode research decision payload: {e}"))
}

pub fn capability_assurance_decision_payload_bytes(
    record_sha256: &str,
    report_sha256: &str,
    decision: &str,
    rationale: &str,
    created_at_unix_ms: u64,
) -> Result<Vec<u8>, String> {
    #[derive(Serialize)]
    struct Payload<'a> {
        domain: &'static str,
        record_sha256: &'a str,
        report_sha256: &'a str,
        decision: &'a str,
        actor: &'static str,
        rationale: &'a str,
        created_at_unix_ms: u64,
    }
    let payload = Payload {
        domain: "MIZAN-CAPABILITY-HUMAN-DECISION-v1",
        record_sha256,
        report_sha256,
        decision,
        actor: AUTHORITY_KEY_ID,
        rationale,
        created_at_unix_ms,
    };
    serde_json::to_vec(&payload).map_err(|e| format!("cannot encode capability assurance decision payload: {e}"))
}

pub fn report_sha256(report: &VerificationReport) -> Result<String, String> {
    let bytes = serde_json::to_vec(report).map_err(|e| format!("cannot encode verification report digest: {e}"))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(value: &str) -> Result<Vec<u8>, String> {
    if value.is_empty() || value.len() % 2 != 0 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("signature must be a non-empty even-length hexadecimal string".into());
    }
    (0..value.len()).step_by(2).map(|i| {
        u8::from_str_radix(&value[i..i + 2], 16).map_err(|e| e.to_string())
    }).collect()
}

pub fn sign_payload_with_private_key(payload: &[u8], private_key_path: &std::path::Path) -> Result<String, String> {
    let metadata = std::fs::symlink_metadata(private_key_path)
        .map_err(|e| format!("cannot inspect private key file: {e}"))?;
    if !metadata.file_type().is_file() {
        return Err("private key path must be a regular file, not a symlink or special file".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err("private key permissions are too broad; set mode 0600 before signing".into());
        }
    }
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("mizan-checkpoint-sign-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("cannot create exclusive checkpoint signing workspace: {e}"))?;
    let payload_path = dir.join("checkpoint.payload");
    let signature_path = dir.join("checkpoint.sig");
    let result = (|| {
        std::fs::write(&payload_path, payload).map_err(|e| format!("cannot write checkpoint payload: {e}"))?;
        let status = Command::new(openssl_binary())
            .args(["pkeyutl", "-sign", "-inkey"])
            .arg(private_key_path)
            .args(["-rawin", "-in"])
            .arg(&payload_path)
            .arg("-out")
            .arg(&signature_path)
            .status()
            .map_err(|e| format!("cannot execute OpenSSL Ed25519 signer: {e}"))?;
        if !status.success() {
            return Err("OpenSSL refused to sign the checkpoint; confirm the encrypted private-key passphrase and key format".into());
        }
        let signature = std::fs::read(&signature_path)
            .map_err(|e| format!("cannot read generated checkpoint signature: {e}"))?;
        Ok(hex_encode(&signature))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

pub fn verify_signature(payload: &[u8], signature_hex: &str) -> Result<(), String> {
    let trusted_key = trusted_public_key_pem();
    verify_signature_with_key(payload, signature_hex, &trusted_key)
}

pub fn verify_signature_with_key(payload: &[u8], signature_hex: &str, public_key_pem: &str) -> Result<(), String> {
    if public_key_pem.trim().is_empty() {
        return Err("human authorization is disabled: pin the operator's public key in authority.rs; unsigned/free-text decisions are not accepted".into());
    }
    let signature = hex_decode(signature_hex)?;
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("mizan-signature-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("cannot create exclusive signature verification workspace: {e}"))?;
    let key_path = dir.join("trusted-public.pem");
    let payload_path = dir.join("decision.payload");
    let signature_path = dir.join("decision.sig");
    let result = (|| {
        std::fs::write(&key_path, public_key_pem).map_err(|e| e.to_string())?;
        std::fs::write(&payload_path, payload).map_err(|e| e.to_string())?;
        std::fs::write(&signature_path, signature).map_err(|e| e.to_string())?;
        let output = Command::new(openssl_binary())
            .args(["pkeyutl", "-verify", "-pubin", "-inkey"])
            .arg(&key_path)
            .args(["-rawin", "-in"])
            .arg(&payload_path)
            .arg("-sigfile")
            .arg(&signature_path)
            .output()
            .map_err(|e| format!("cannot execute OpenSSL Ed25519 verifier: {e}"))?;
        if !output.status.success() {
            return Err(format!("human decision signature is invalid: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ed25519_signature_accepts_exact_payload_and_rejects_tampering() {
        let dir = std::env::temp_dir().join(format!("mizan-ed25519-test-{}", now_unix_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let private = dir.join("private.pem");
        let public = dir.join("public.pem");
        let payload_file = dir.join("payload");
        let signature_file = dir.join("signature");
        let generated = Command::new(openssl_binary()).args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&private).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let exported = Command::new(openssl_binary()).arg("pkey").arg("-in").arg(&private)
            .args(["-pubout", "-out"]).arg(&public).output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        let message = b"MIZAN decision test payload";
        std::fs::write(&payload_file, message).unwrap();
        let signed = Command::new(openssl_binary()).args(["pkeyutl", "-sign", "-inkey"])
            .arg(&private).args(["-rawin", "-in"]).arg(&payload_file)
            .arg("-out").arg(&signature_file).output().unwrap();
        assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
        let sig = std::fs::read(&signature_file).unwrap();
        let public_pem = std::fs::read_to_string(&public).unwrap();
        let sig_hex = hex_encode(&sig);
        verify_signature_with_key(message, &sig_hex, &public_pem).unwrap();
        assert!(verify_signature_with_key(b"tampered payload", &sig_hex, &public_pem).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn checkpoint_signer_creates_verifiable_signature_from_owner_private_key() {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("mizan-checkpoint-sign-test-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let private = dir.join("private.pem");
        let public = dir.join("public.pem");
        let generated = Command::new(openssl_binary()).args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&private).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let exported = Command::new(openssl_binary()).arg("pkey").arg("-in").arg(&private)
            .args(["-pubout", "-out"]).arg(&public).output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let payload = b"MIZAN external checkpoint signing test";
        let signature = sign_payload_with_private_key(payload, &private).unwrap();
        let public_pem = std::fs::read_to_string(&public).unwrap();
        verify_signature_with_key(payload, &signature, &public_pem).unwrap();
        assert!(verify_signature_with_key(b"tampered checkpoint", &signature, &public_pem).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn production_authority_fails_closed_without_pinned_key() {
        if TRUSTED_PUBLIC_KEY_PEM.is_empty() {
            assert!(verify_signature(b"payload", "00").unwrap_err().contains("disabled"));
        }
    }
}

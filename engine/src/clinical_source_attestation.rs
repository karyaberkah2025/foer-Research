//! Cryptographic attestation for clinical source-verification reports.
//! A valid signature proves that the configured acquisition/review authority signed
//! these exact bytes. It does not authenticate the publisher or prove extraction fidelity.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const SCHEMA: &str = "MIZAN-CLINICAL-SOURCE-ATTESTATION-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttestedSourceReports {
    pub schema_id: String,
    pub schema_version: u32,
    pub signer_id: String,
    pub reports_sha256: String,
    pub reports: Value,
    pub signature_hex: String,
}
#[derive(Serialize)]
struct SigningPayload<'a> {
    domain: &'static str,
    schema_version: u32,
    signer_id: &'a str,
    reports_sha256: &'a str,
    reports: &'a Value,
}
fn digest(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }

pub fn create_unsigned_envelope(signer_id: &str, reports: Value) -> Result<AttestedSourceReports, String> {
    if signer_id.trim().is_empty() { return Err("source attestation requires a non-empty signer_id".into()); }
    if !reports.is_array() { return Err("source attestation reports must be a JSON array".into()); }
    let bytes = serde_json::to_vec(&reports).map_err(|e| e.to_string())?;
    Ok(AttestedSourceReports {
        schema_id: SCHEMA.into(), schema_version: 1, signer_id: signer_id.trim().into(),
        reports_sha256: digest(&bytes), reports, signature_hex: String::new(),
    })
}
pub fn signing_payload(envelope: &AttestedSourceReports) -> Result<Vec<u8>, String> {
    let payload = SigningPayload { domain: SCHEMA, schema_version: envelope.schema_version,
        signer_id: &envelope.signer_id, reports_sha256: &envelope.reports_sha256, reports: &envelope.reports };
    serde_json::to_vec(&payload).map_err(|e| format!("cannot encode source attestation payload: {e}"))
}
pub fn verify_attested_reports_json(envelope_raw: &str, trusted_public_key_pem: &str) -> Result<Value, String> {
    let envelope: AttestedSourceReports = serde_json::from_str(envelope_raw)
        .map_err(|e| format!("invalid source attestation envelope: {e}"))?;
    if envelope.schema_id != SCHEMA || envelope.schema_version != 1 {
        return Err("unsupported clinical source attestation schema".into());
    }
    if envelope.signer_id.trim().is_empty() || !envelope.reports.is_array() {
        return Err("source attestation signer or reports payload is invalid".into());
    }
    let bytes = serde_json::to_vec(&envelope.reports).map_err(|e| e.to_string())?;
    let actual_digest = digest(&bytes);
    if actual_digest != envelope.reports_sha256 { return Err("source attestation reports digest mismatch".into()); }
    crate::authority::verify_signature_with_key(&signing_payload(&envelope)?, &envelope.signature_hex, trusted_public_key_pem)?;
    let reports = envelope.reports.as_array().expect("array checked above");
    if reports.iter().any(|r| r.get("synthetic_source").and_then(Value::as_bool) == Some(true)
        || r.get("fixture_marker").and_then(Value::as_str).is_some_and(|v| v.contains("SYNTHETIC"))) {
        return Err("synthetic source reports cannot satisfy production source attestation".into());
    }
    Ok(serde_json::json!({
        "status":"SOURCE_REPORT_ATTESTATION_SIGNATURE_VALID","schema_id":SCHEMA,
        "signer_id":envelope.signer_id,"reports_sha256":actual_digest,"report_count":reports.len(),
        "attestation_scope":"TRUSTED_ACQUISITION_REVIEWER_SIGNED_EXACT_REPORT_BYTES",
        "publisher_authentication":"NOT_ESTABLISHED_BY_THIS_SIGNATURE",
        "source_download_chain":"REQUIRES_INDEPENDENT_PROVENANCE_REVIEW",
        "extraction_fidelity":"REQUIRES_INDEPENDENT_SOURCE_TO_TEXT_COLLATION","human_source_review":"REQUIRED"
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authority::sign_payload_with_private_key;
    use std::{fs, process::Command, time::{SystemTime, UNIX_EPOCH}};
    fn keypair() -> (std::path::PathBuf, String, std::path::PathBuf) {
        let n=SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir=std::env::temp_dir().join(format!("mizan-source-attest-{}-{n}",std::process::id()));
        fs::create_dir_all(&dir).unwrap(); let private=dir.join("private.pem"); let public=dir.join("public.pem");
        let bin=std::env::var_os("MIZAN_OPENSSL_BIN").unwrap_or_else(||"openssl".into());
        assert!(Command::new(&bin).args(["genpkey","-algorithm","ED25519","-out"]).arg(&private).output().unwrap().status.success());
        #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap(); }
        assert!(Command::new(&bin).arg("pkey").arg("-in").arg(&private).args(["-pubout","-out"]).arg(&public).output().unwrap().status.success());
        (private,fs::read_to_string(public).unwrap(),dir)
    }
    #[test] fn verifies_signature_and_rejects_tampering() {
        let (private,public,dir)=keypair();
        let mut e=create_unsigned_envelope("clinical-reviewer-1",serde_json::json!([{"source_id":"study-1","synthetic_source":false}])).unwrap();
        e.signature_hex=sign_payload_with_private_key(&signing_payload(&e).unwrap(),&private).unwrap();
        assert_eq!(verify_attested_reports_json(&serde_json::to_string(&e).unwrap(),&public).unwrap()["status"],"SOURCE_REPORT_ATTESTATION_SIGNATURE_VALID");
        e.reports[0]["source_id"]=Value::String("tampered".into());
        assert!(verify_attested_reports_json(&serde_json::to_string(&e).unwrap(),&public).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn signed_synthetic_reports_are_still_rejected() {
        let (private,public,dir)=keypair();
        let mut e=create_unsigned_envelope("ci",serde_json::json!([{"synthetic_source":true}])).unwrap();
        e.signature_hex=sign_payload_with_private_key(&signing_payload(&e).unwrap(),&private).unwrap();
        assert!(verify_attested_reports_json(&serde_json::to_string(&e).unwrap(),&public).unwrap_err().contains("synthetic"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn signature_binds_signer_identity() {
        let (private,public,dir)=keypair();
        let mut e=create_unsigned_envelope("reviewer-a",serde_json::json!([])).unwrap();
        e.signature_hex=sign_payload_with_private_key(&signing_payload(&e).unwrap(),&private).unwrap();
        e.signer_id="reviewer-b".into();
        assert!(verify_attested_reports_json(&serde_json::to_string(&e).unwrap(),&public).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}

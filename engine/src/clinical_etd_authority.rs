//! Cryptographic identity binding for human Evidence-to-Decision panels.
//!
//! A root-signed credential registry binds MIZAN member IDs to Ed25519 public
//! keys. Every present, non-recused panel member attests their own vote,
//! attendance/conflict record, and assigned criterion judgements over the exact
//! source-bound EtD decision. Private keys remain outside MIZAN.
//!
//! A verified key proves possession of the enrolled key, not civil identity.
//! Identity proof and key enrollment remain an external organizational duty.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
#[cfg(test)]
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const REGISTRY_SCHEMA: &str = "MIZAN-ETD-PANEL-CREDENTIAL-REGISTRY-v1";
const REGISTRY_ENVELOPE_SCHEMA: &str = "MIZAN-ETD-PANEL-CREDENTIAL-ENVELOPE-v1";
const SIGNATURE_BUNDLE_SCHEMA: &str = "MIZAN-ETD-PANEL-SIGNATURE-BUNDLE-v1";
const RECORD_SCHEMA: &str = "MIZAN-CLINICAL-ETD-AUTHENTICATED-RECORD-v1";
const MAX_REGISTRY_MEMBERS: usize = 1000;
const MAX_REGISTRY_LIFETIME_MS: u64 = 90 * 24 * 60 * 60 * 1000;
const MAX_CHALLENGE_AGE_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Clone)]
struct Credential {
    member_id: String,
    credential_id: String,
    public_key_pem: String,
    key_fingerprint_sha256: String,
    status: String,
    valid_from_unix_ms: u64,
    valid_until_unix_ms: u64,
    allowed_roles: BTreeSet<String>,
}

struct VerifiedRegistry {
    registry_id: String,
    epoch: u64,
    issued_at_unix_ms: u64,
    expires_at_unix_ms: u64,
    registry_sha256: String,
    envelope: Value,
    credentials: BTreeMap<String, Credential>,
}

struct EtDContext {
    report: Value,
    decision_id: String,
    workspace_id: String,
    decision_sha256: String,
    workspace_sha256: String,
    verified_source_reports_sha256: String,
    disease_registry_sha256: String,
    validated_report_sha256: String,
}

fn now_unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH)
        .unwrap_or_default().as_millis() as u64
}

pub(crate) fn validate_new_challenge_freshness(
    challenge_issued_at_unix_ms: u64,
    registry_expires_at_unix_ms: u64,
    now_unix_ms: u64,
) -> Result<(), String> {
    if challenge_issued_at_unix_ms > now_unix_ms.saturating_add(5 * 60 * 1000) {
        return Err("EtD panel challenge timestamp is more than five minutes in the future".into());
    }
    if now_unix_ms.saturating_sub(challenge_issued_at_unix_ms) > MAX_CHALLENGE_AGE_MS {
        return Err("EtD panel signing challenge has expired; issue fresh member signing payloads".into());
    }
    if now_unix_ms > registry_expires_at_unix_ms {
        return Err("EtD panel credential registry expired before approval".into());
    }
    Ok(())
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

fn required_u64(value: &Value, key: &str, context: &str) -> Result<u64, String> {
    value.get(key).and_then(Value::as_u64)
        .ok_or_else(|| format!("{context} requires unsigned integer {key}"))
}

/// Return source bytes exactly as represented by the JSON string. Unlike
/// required_text, this must never trim: trailing newlines and whitespace are
/// part of the signed/provenance-bound input digest.
fn required_exact_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty exact string {key}"))
}

fn require_exact_keys(
    value: &Value,
    required: &[&str],
    allowed: &[&str],
    context: &str,
) -> Result<(), String> {
    let object = value.as_object()
        .ok_or_else(|| format!("{context} must be a JSON object"))?;
    for key in required {
        if !object.contains_key(*key) {
            return Err(format!("{context} is missing required field {key}"));
        }
    }
    if let Some(unexpected) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(format!("{context} contains unsupported field {unexpected}"));
    }
    Ok(())
}

fn decode_hex(value: &str) -> Result<Vec<u8>, String> {
    if value.is_empty() || value.len() % 2 != 0
        || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("signature payload must be non-empty even-length hexadecimal".into());
    }
    (0..value.len()).step_by(2).map(|index| {
        u8::from_str_radix(&value[index..index + 2], 16)
            .map_err(|error| format!("invalid hexadecimal byte: {error}"))
    }).collect()
}

fn openssl_binary() -> OsString {
    std::env::var_os("MIZAN_OPENSSL_BIN").unwrap_or_else(|| OsString::from("openssl"))
}

fn ed25519_public_key_der(public_key_pem: &str) -> Result<Vec<u8>, String> {
    if public_key_pem.len() > 16_384 || !public_key_pem.contains("-----BEGIN PUBLIC KEY-----") {
        return Err("panel credential public key must be a bounded PEM SubjectPublicKeyInfo".into());
    }
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)
        .unwrap_or_default().as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "mizan-etd-key-fingerprint-{}-{nonce}", std::process::id()
    ));
    std::fs::create_dir(&directory)
        .map_err(|error| format!("cannot create public-key validation workspace: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("cannot protect public-key validation workspace: {error}"))?;
    }
    let key_path = directory.join("member-public.pem");
    let result = (|| {
        std::fs::write(&key_path, public_key_pem)
            .map_err(|error| format!("cannot write public key for validation: {error}"))?;
        let output = Command::new(openssl_binary())
            .args(["pkey", "-pubin", "-in"])
            .arg(&key_path)
            .args(["-outform", "DER"])
            .output()
            .map_err(|error| format!("cannot execute OpenSSL public-key parser: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "panel public key cannot be parsed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        // SubjectPublicKeyInfo for Ed25519: SEQUENCE(AlgorithmIdentifier OID
        // 1.3.101.112, BIT STRING of exactly 32 raw public-key bytes).
        const ED25519_SPKI_PREFIX: [u8; 12] = [
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00
        ];
        if output.stdout.len() != 44
            || !output.stdout.starts_with(&ED25519_SPKI_PREFIX) {
            return Err("panel credential key must be Ed25519 (not RSA, EC, or another key type)".into());
        }
        Ok(output.stdout)
    })();
    let _ = std::fs::remove_dir_all(&directory);
    result
}

fn validate_registry_structure(registry: &Value) -> Result<VerifiedRegistry, String> {
    require_exact_keys(
        registry,
        &["schema_id", "schema_version", "registry_id", "epoch", "issued_at_unix_ms", "expires_at_unix_ms", "members"],
        &["schema_id", "schema_version", "registry_id", "epoch", "issued_at_unix_ms", "expires_at_unix_ms", "members"],
        "panel credential registry"
    )?;
    if required_text(registry, "schema_id", "panel credential registry")? != REGISTRY_SCHEMA
        || registry.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(format!("unsupported panel credential registry; expected {REGISTRY_SCHEMA} version 1"));
    }
    let registry_id = required_text(registry, "registry_id", "panel credential registry")?.to_string();
    let epoch = required_u64(registry, "epoch", "panel credential registry")?;
    if epoch == 0 { return Err("panel credential registry epoch must be greater than zero".into()); }
    let issued_at_unix_ms = required_u64(registry, "issued_at_unix_ms", "panel credential registry")?;
    let expires_at_unix_ms = required_u64(registry, "expires_at_unix_ms", "panel credential registry")?;
    if expires_at_unix_ms <= issued_at_unix_ms {
        return Err("panel credential registry expiry must follow its issue time".into());
    }
    if expires_at_unix_ms - issued_at_unix_ms > MAX_REGISTRY_LIFETIME_MS {
        return Err("panel credential registry lifetime must not exceed 90 days".into());
    }
    let rows = registry.get("members").and_then(Value::as_array)
        .filter(|rows| !rows.is_empty() && rows.len() <= MAX_REGISTRY_MEMBERS)
        .ok_or_else(|| format!("panel credential registry requires 1..={MAX_REGISTRY_MEMBERS} members"))?;
    let mut credentials = BTreeMap::new();
    let mut credential_ids = BTreeSet::new();
    let mut key_fingerprints = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let context = format!("panel credential #{index}");
        require_exact_keys(
            row,
            &["member_id", "credential_id", "status", "public_key_pem", "key_fingerprint_sha256", "valid_from_unix_ms", "valid_until_unix_ms", "allowed_roles"],
            &["member_id", "credential_id", "status", "public_key_pem", "key_fingerprint_sha256", "valid_from_unix_ms", "valid_until_unix_ms", "allowed_roles", "revoked_at_unix_ms"],
            &context
        )?;
        let member_id = required_text(row, "member_id", &context)?.to_string();
        let credential_id = required_text(row, "credential_id", &context)?.to_string();
        let status = required_text(row, "status", &context)?.to_string();
        let public_key_pem = required_text(row, "public_key_pem", &context)?.to_string();
        let key_fingerprint_sha256 = required_text(row, "key_fingerprint_sha256", &context)?.to_string();
        let valid_from_unix_ms = required_u64(row, "valid_from_unix_ms", &context)?;
        let valid_until_unix_ms = required_u64(row, "valid_until_unix_ms", &context)?;
        if !["ACTIVE", "REVOKED"].contains(&status.as_str()) {
            return Err(format!("{context} has unsupported status {status}"));
        }
        if valid_from_unix_ms < issued_at_unix_ms
            || valid_until_unix_ms > expires_at_unix_ms
            || valid_from_unix_ms >= valid_until_unix_ms {
            return Err(format!("{context} validity must lie within the registry validity window"));
        }
        if status == "ACTIVE" && row.get("revoked_at_unix_ms").is_some() {
            return Err(format!("{context} ACTIVE credential must not carry revoked_at_unix_ms"));
        }
        if status == "REVOKED" {
            let revoked = required_u64(row, "revoked_at_unix_ms", &context)?;
            if revoked < valid_from_unix_ms || revoked > valid_until_unix_ms {
                return Err(format!("{context} revoked_at_unix_ms is outside the credential validity window"));
            }
        }
        let role_rows = row.get("allowed_roles").and_then(Value::as_array)
            .filter(|roles| !roles.is_empty())
            .ok_or_else(|| format!("{context} requires non-empty allowed_roles"))?;
        let mut allowed_roles = BTreeSet::new();
        for role in role_rows {
            let role = role.as_str().map(str::trim).filter(|role| !role.is_empty())
                .ok_or_else(|| format!("{context} allowed_roles must contain non-empty strings"))?;
            if !allowed_roles.insert(role.to_string()) {
                return Err(format!("{context} contains duplicate allowed role {role}"));
            }
        }
        let der = ed25519_public_key_der(&public_key_pem)?;
        let actual_fingerprint = digest(&der);
        if !is_sha256(&key_fingerprint_sha256) || actual_fingerprint != key_fingerprint_sha256 {
            return Err(format!("{context} Ed25519 public-key fingerprint mismatch"));
        }
        if !credentials.is_empty() && credentials.contains_key(&member_id) {
            return Err(format!("duplicate panel member credential {member_id}"));
        }
        if !credential_ids.insert(credential_id.clone()) {
            return Err(format!("duplicate panel credential_id {credential_id}"));
        }
        if !key_fingerprints.insert(key_fingerprint_sha256.clone()) {
            return Err("the same Ed25519 public key must not be enrolled for multiple member identities".into());
        }
        credentials.insert(member_id.clone(), Credential {
            member_id, credential_id, public_key_pem, key_fingerprint_sha256,
            status, valid_from_unix_ms, valid_until_unix_ms, allowed_roles,
        });
    }
    Ok(VerifiedRegistry {
        registry_id, epoch, issued_at_unix_ms, expires_at_unix_ms,
        registry_sha256: String::new(), envelope: Value::Null, credentials,
    })
}

fn registry_signing_payload_value(registry: &Value, authority_key_id: &str) -> Result<(Value, String), String> {
    let _validated = validate_registry_structure(registry)?;
    let registry_bytes = serde_json::to_vec(registry)
        .map_err(|error| format!("cannot serialize panel credential registry: {error}"))?;
    let registry_sha256 = digest(&registry_bytes);
    let payload = json!({
        "domain": REGISTRY_ENVELOPE_SCHEMA,
        "schema_version": 1,
        "authority_key_id": authority_key_id,
        "registry_sha256": registry_sha256,
        "registry": registry
    });
    Ok((payload, registry_sha256))
}

pub fn credential_registry_signing_payload_json(registry_raw: &str) -> Result<Value, String> {
    let registry: Value = serde_json::from_str(registry_raw)
        .map_err(|error| format!("invalid panel credential registry JSON: {error}"))?;
    let (payload, registry_sha256) =
        registry_signing_payload_value(&registry, crate::authority::AUTHORITY_KEY_ID)?;
    let payload_bytes = serde_json::to_vec(&payload)
        .map_err(|error| format!("cannot serialize panel registry signing payload: {error}"))?;
    Ok(json!({
        "status": "PANEL_CREDENTIAL_REGISTRY_PAYLOAD_READY_FOR_EXTERNAL_SIGNATURE",
        "schema_id": REGISTRY_ENVELOPE_SCHEMA,
        "authority_key_id": crate::authority::AUTHORITY_KEY_ID,
        "registry_id": registry["registry_id"],
        "registry_epoch": registry["epoch"],
        "registry_sha256": registry_sha256,
        "payload_sha256": digest(&payload_bytes),
        "payload_hex": crate::authority::hex_encode(&payload_bytes),
        "private_key_custody": "EXTERNAL_TO_MIZAN_PROCESS_AND_REPOSITORY"
    }))
}

fn verify_registry_envelope(
    envelope_raw: &str,
    authority_public_key_pem: &str,
    reference_time_unix_ms: Option<u64>,
) -> Result<VerifiedRegistry, String> {
    if authority_public_key_pem.trim().is_empty() {
        return Err("EtD panel credential verification is disabled: MIZAN_TRUSTED_PUBLIC_KEY_PEM must contain the externally pinned organization authority key".into());
    }
    let envelope: Value = serde_json::from_str(envelope_raw)
        .map_err(|error| format!("invalid panel credential envelope JSON: {error}"))?;
    require_exact_keys(
        &envelope,
        &["schema_id", "schema_version", "authority_key_id", "registry", "registry_sha256", "signature_hex"],
        &["schema_id", "schema_version", "authority_key_id", "registry", "registry_sha256", "signature_hex"],
        "panel credential envelope"
    )?;
    if required_text(&envelope, "schema_id", "panel credential envelope")? != REGISTRY_ENVELOPE_SCHEMA
        || envelope.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(format!("unsupported panel credential envelope; expected {REGISTRY_ENVELOPE_SCHEMA} version 1"));
    }
    let authority_key_id = required_text(&envelope, "authority_key_id", "panel credential envelope")?;
    if authority_key_id != crate::authority::AUTHORITY_KEY_ID {
        return Err(format!("panel credential envelope authority_key_id {authority_key_id} does not match configured authority {}", crate::authority::AUTHORITY_KEY_ID));
    }
    let registry = envelope.get("registry")
        .ok_or_else(|| "panel credential envelope requires registry object".to_string())?;
    let (payload, expected_digest) = registry_signing_payload_value(registry, authority_key_id)?;
    let recorded_digest = required_text(&envelope, "registry_sha256", "panel credential envelope")?;
    if recorded_digest != expected_digest {
        return Err("panel credential registry digest mismatch".into());
    }
    let payload_bytes = serde_json::to_vec(&payload)
        .map_err(|error| format!("cannot serialize panel credential verification payload: {error}"))?;
    let signature_hex = required_text(&envelope, "signature_hex", "panel credential envelope")?;
    if decode_hex(signature_hex)?.len() != 64 {
        return Err("organization credential-registry signature must be a 64-byte Ed25519 signature".into());
    }
    crate::authority::verify_signature_with_key(
        &payload_bytes, signature_hex, authority_public_key_pem
    ).map_err(|error| format!("organization-signed panel credential registry rejected: {error}"))?;
    let mut verified = validate_registry_structure(registry)?;
    if let Some(reference_time) = reference_time_unix_ms {
        if reference_time < verified.issued_at_unix_ms || reference_time > verified.expires_at_unix_ms {
            return Err("panel credential registry is not currently within its signed validity window".into());
        }
        if reference_time > now_unix_ms().saturating_add(5 * 60 * 1000) {
            return Err("panel signing time is more than five minutes in the future relative to the local clock".into());
        }
    }
    verified.registry_sha256 = expected_digest;
    verified.envelope = envelope;
    Ok(verified)
}

fn validate_etd_inputs(
    decision_raw: &str,
    workspace_raw: &str,
    verified_source_reports_raw: &str,
    disease_registry_raw: &str,
    allow_synthetic: bool,
) -> Result<EtDContext, String> {
    let report = crate::clinical_etd::validate_clinical_etd_json(
        decision_raw, workspace_raw, disease_registry_raw,
        verified_source_reports_raw, allow_synthetic
    )?;
    if required_text(&report, "report_status", "validated EtD report")?
        != "ETD_HUMAN_PANEL_DECISION_VALIDATED_PENDING_EXTERNAL_ADOPTION" {
        return Err("EtD validation did not produce the expected pending-adoption report".into());
    }
    let decision_id = required_text(&report, "decision_id", "validated EtD report")?.to_string();
    let workspace_id = required_text(&report, "workspace_id", "validated EtD report")?.to_string();
    let report_bytes = serde_json::to_vec(&report)
        .map_err(|error| format!("cannot serialize validated EtD report: {error}"))?;
    Ok(EtDContext {
        report,
        decision_id,
        workspace_id,
        decision_sha256: digest(decision_raw.as_bytes()),
        workspace_sha256: digest(workspace_raw.as_bytes()),
        verified_source_reports_sha256: digest(verified_source_reports_raw.as_bytes()),
        disease_registry_sha256: digest(disease_registry_raw.as_bytes()),
        validated_report_sha256: digest(&report_bytes),
    })
}

fn required_member_ids(report: &Value) -> Result<BTreeSet<String>, String> {
    let members = report.get("panel").and_then(|panel| panel.get("panel_members"))
        .and_then(Value::as_array)
        .ok_or_else(|| "validated EtD report is missing panel_members".to_string())?;
    let mut required = BTreeSet::new();
    for member in members {
        let member_id = required_text(member, "member_id", "validated EtD panel member")?;
        if member.get("attendance").and_then(Value::as_str) == Some("PRESENT")
            && member.get("conflict_management").and_then(Value::as_str)
                != Some("RECUSED_FROM_DELIBERATION") {
            required.insert(member_id.to_string());
        }
    }
    let chair_id = required_text(&report["panel"], "chair_member_id", "validated EtD panel")?;
    let confirmer_id = required_text(
        &report["grade_certainty"]["confirmation"],
        "reviewer_id", "validated GRADE confirmation"
    )?;
    if !required.contains(chair_id) {
        return Err("EtD chair is not eligible to sign the validated panel decision".into());
    }
    if !required.contains(confirmer_id) {
        return Err("GRADE certainty confirmer is not eligible to sign the validated panel decision".into());
    }
    let criteria = report.get("criteria").and_then(Value::as_array)
        .ok_or_else(|| "validated EtD report is missing criteria".to_string())?;
    for criterion in criteria {
        let assessors = criterion.get("assessed_by_member_ids").and_then(Value::as_array)
            .ok_or_else(|| "validated EtD criterion is missing assessor IDs".to_string())?;
        for assessor in assessors {
            let assessor = assessor.as_str().map(str::trim).filter(|value| !value.is_empty())
                .ok_or_else(|| "validated EtD criterion contains invalid assessor ID".to_string())?;
            if !required.contains(assessor) {
                return Err(format!("EtD criterion assessor {assessor} is not a required eligible panel signatory"));
            }
        }
    }
    if required.is_empty() {
        return Err("EtD panel has no eligible member signatories".into());
    }
    Ok(required)
}

fn member_payload_bytes(
    context: &EtDContext,
    registry: &VerifiedRegistry,
    credential: &Credential,
    challenge_issued_at_unix_ms: u64,
) -> Result<Vec<u8>, String> {
    let members = context.report["panel"]["panel_members"].as_array()
        .ok_or_else(|| "validated EtD report panel_members is missing".to_string())?;
    let member = members.iter().find(|row| row["member_id"].as_str() == Some(credential.member_id.as_str()))
        .ok_or_else(|| format!("credential member {} is not present in the EtD panel", credential.member_id))?;
    let role = required_text(member, "role", &credential.member_id)?;
    if !credential.allowed_roles.contains(role) {
        return Err(format!("panel credential {} does not authorize EtD role {role}", credential.member_id));
    }
    if credential.status != "ACTIVE" {
        return Err(format!("panel credential {} is not ACTIVE", credential.member_id));
    }
    if challenge_issued_at_unix_ms < credential.valid_from_unix_ms
        || challenge_issued_at_unix_ms > credential.valid_until_unix_ms
        || challenge_issued_at_unix_ms < registry.issued_at_unix_ms
        || challenge_issued_at_unix_ms > registry.expires_at_unix_ms {
        return Err(format!("panel credential {} is not valid at the asserted signature time", credential.member_id));
    }
    // Historical record replay must not depend on the machine's current clock.
    // Freshness and future-skew are enforced when issuing/verifying a new decision.
    let criteria = context.report["criteria"].as_array()
        .ok_or_else(|| "validated EtD report criteria is missing".to_string())?;
    let assessed_criteria = criteria.iter().filter(|criterion| {
        criterion.get("assessed_by_member_ids").and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(credential.member_id.as_str())))
    }).cloned().collect::<Vec<_>>();
    let panel = &context.report["panel"];
    let payload = json!({
        "domain": "MIZAN-ETD-PANEL-MEMBER-ATTESTATION-v1",
        "schema_version": 1,
        "decision_id": context.decision_id,
        "workspace_id": context.workspace_id,
        "outcome_id": context.report["outcome_id"],
        "decision_sha256": context.decision_sha256,
        "workspace_sha256": context.workspace_sha256,
        "verified_source_reports_sha256": context.verified_source_reports_sha256,
        "disease_registry_sha256": context.disease_registry_sha256,
        "validated_etd_report_sha256": context.validated_report_sha256,
        "credential_registry_id": registry.registry_id,
        "credential_registry_epoch": registry.epoch,
        "credential_registry_sha256": registry.registry_sha256,
        "member_id": credential.member_id,
        "credential_id": credential.credential_id,
        "key_fingerprint_sha256": credential.key_fingerprint_sha256,
        "role": role,
        "attendance": member["attendance"],
        "conflict_status": member["conflict_status"],
        "conflict_management": member["conflict_management"],
        "vote": member["vote"],
        "chair_member": panel["chair_member_id"] == credential.member_id,
        "grade_certainty_confirmer": context.report["grade_certainty"]["confirmation"]["reviewer_id"] == credential.member_id,
        "assessed_criteria": assessed_criteria,
        "panel_decision": {
            "decision_method": panel["decision_method"],
            "approval_threshold": panel["approval_threshold"],
            "approval_threshold_declared_on": panel["approval_threshold_declared_on"],
            "quorum_required": panel["quorum_required"],
            "vote_counts": panel["vote_counts"],
            "decision_status": panel["decision_status"],
            "recommendation": panel["recommendation"]
        },
        "challenge_issued_at_unix_ms": challenge_issued_at_unix_ms,
        "attestation_scope": "ATTESTS_THIS_MEMBER_RECORD_AND_DECLARED_VOTE; NOT_A_SEPARATE_APPROVAL_WHEN_THE_MEMBER_VOTED_AGAINST"
    });
    serde_json::to_vec(&payload)
        .map_err(|error| format!("cannot serialize EtD panel member signing payload: {error}"))
}

fn verify_signature_bundle(
    context: &EtDContext,
    registry: &VerifiedRegistry,
    bundle: &Value,
) -> Result<Value, String> {
    require_exact_keys(
        bundle,
        &["schema_id", "schema_version", "decision_id", "workspace_id", "decision_sha256", "workspace_sha256", "verified_source_reports_sha256", "disease_registry_sha256", "validated_etd_report_sha256", "credential_registry_sha256", "signatures"],
        &["schema_id", "schema_version", "decision_id", "workspace_id", "decision_sha256", "workspace_sha256", "verified_source_reports_sha256", "disease_registry_sha256", "validated_etd_report_sha256", "credential_registry_sha256", "signatures"],
        "EtD panel signature bundle"
    )?;
    if required_text(bundle, "schema_id", "EtD panel signature bundle")? != SIGNATURE_BUNDLE_SCHEMA
        || bundle.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err(format!("unsupported EtD panel signature bundle; expected {SIGNATURE_BUNDLE_SCHEMA} version 1"));
    }
    for (field, expected) in [
        ("decision_id", context.decision_id.as_str()),
        ("workspace_id", context.workspace_id.as_str()),
        ("decision_sha256", context.decision_sha256.as_str()),
        ("workspace_sha256", context.workspace_sha256.as_str()),
        ("verified_source_reports_sha256", context.verified_source_reports_sha256.as_str()),
        ("disease_registry_sha256", context.disease_registry_sha256.as_str()),
        ("validated_etd_report_sha256", context.validated_report_sha256.as_str()),
        ("credential_registry_sha256", registry.registry_sha256.as_str()),
    ] {
        if required_text(bundle, field, "EtD panel signature bundle")? != expected {
            return Err(format!("EtD panel signature bundle {field} does not match the validated decision context"));
        }
    }
    let required_ids = required_member_ids(&context.report)?;
    let signature_rows = bundle.get("signatures").and_then(Value::as_array)
        .ok_or_else(|| "EtD panel signature bundle requires signatures array".to_string())?;
    if signature_rows.len() != required_ids.len() {
        return Err(format!(
            "EtD panel signature bundle requires exactly {} eligible member signatures; received {}",
            required_ids.len(), signature_rows.len()
        ));
    }
    let mut signatures = BTreeMap::new();
    for row in signature_rows {
        require_exact_keys(
            row,
            &["member_id", "credential_id", "key_fingerprint_sha256", "challenge_issued_at_unix_ms", "signature_hex"],
            &["member_id", "credential_id", "key_fingerprint_sha256", "challenge_issued_at_unix_ms", "signature_hex"],
            "EtD member signature"
        )?;
        let member_id = required_text(row, "member_id", "EtD member signature")?.to_string();
        if !required_ids.contains(&member_id) {
            return Err(format!("signature bundle contains unrequired or ineligible member {member_id}"));
        }
        if signatures.insert(member_id.clone(), row).is_some() {
            return Err(format!("signature bundle contains duplicate member signature {member_id}"));
        }
    }
    if signatures.len() != required_ids.len() {
        return Err("EtD panel signature bundle omits one or more required member signatures".into());
    }
    let mut verified_signers = Vec::new();
    let mut common_challenge_issued_at_unix_ms: Option<u64> = None;
    for member_id in &required_ids {
        let credential = registry.credentials.get(member_id)
            .ok_or_else(|| format!("organization credential registry has no entry for eligible panel member {member_id}"))?;
        if credential.status != "ACTIVE" {
            return Err(format!("eligible panel member {member_id} credential is REVOKED or inactive"));
        }
        let row = signatures.get(member_id)
            .ok_or_else(|| format!("missing signature from eligible panel member {member_id}"))?;
        if required_text(row, "credential_id", member_id)? != credential.credential_id {
            return Err(format!("member {member_id} signature credential_id mismatch"));
        }
        if required_text(row, "key_fingerprint_sha256", member_id)? != credential.key_fingerprint_sha256 {
            return Err(format!("member {member_id} signature public-key fingerprint mismatch"));
        }
        let challenge_issued_at = required_u64(row, "challenge_issued_at_unix_ms", member_id)?;
        if let Some(first_challenge_time) = common_challenge_issued_at_unix_ms {
            if challenge_issued_at != first_challenge_time {
                return Err("all required EtD panel members must sign the same challenge timestamp".into());
            }
        } else {
            common_challenge_issued_at_unix_ms = Some(challenge_issued_at);
        }
        let signature_hex = required_text(row, "signature_hex", member_id)?;
        if decode_hex(signature_hex)?.len() != 64 {
            return Err(format!("member {member_id} signature is not a 64-byte Ed25519 signature"));
        }
        let payload = member_payload_bytes(context, registry, credential, challenge_issued_at)?;
        crate::authority::verify_signature_with_key(&payload, signature_hex, &credential.public_key_pem)
            .map_err(|error| format!("EtD member signature rejected for {member_id}: {error}"))?;
        let panel_members = context.report.get("panel").and_then(|panel| panel.get("panel_members"))
            .and_then(Value::as_array)
            .ok_or_else(|| "validated EtD report is missing panel_members".to_string())?;
        let panel_member = panel_members.iter()
            .find(|member| member.get("member_id").and_then(Value::as_str) == Some(member_id.as_str()))
            .ok_or_else(|| format!("validated EtD report is missing signed member {member_id}"))?;
        verified_signers.push(json!({
            "member_id": member_id,
            "credential_id": credential.credential_id,
            "key_fingerprint_sha256": credential.key_fingerprint_sha256,
            "role": panel_member["role"],
            "vote": panel_member["vote"],
            "challenge_issued_at_unix_ms": challenge_issued_at,
            "signature_sha256": digest(&decode_hex(signature_hex)?),
            "signature_status": "ED25519_SIGNATURE_VALID"
        }));
    }
    let common_challenge_issued_at_unix_ms = common_challenge_issued_at_unix_ms
        .ok_or_else(|| "EtD panel signature bundle contains no signer timestamp".to_string())?;
    Ok(json!({
        "status": "ALL_REQUIRED_ETD_PANEL_MEMBER_SIGNATURES_VALID",
        "common_challenge_issued_at_unix_ms": common_challenge_issued_at_unix_ms,
        "required_signature_count": required_ids.len(),
        "verified_signature_count": verified_signers.len(),
        "credential_registry_id": registry.registry_id,
        "credential_registry_epoch": registry.epoch,
        "credential_registry_sha256": registry.registry_sha256,
        "organization_authority_key_id": crate::authority::AUTHORITY_KEY_ID,
        "panel_identity_status": "ENROLLED_ED25519_KEY_HOLDERS_VERIFIED",
        "real_world_identity_status": "DEPENDS_ON_EXTERNAL_IDENTITY_PROOF_AND_KEY_ENROLLMENT",
        "signer_attestations": verified_signers
    }))
}

pub fn create_signing_challenge_json(
    decision_raw: &str,
    workspace_raw: &str,
    verified_source_reports_raw: &str,
    disease_registry_raw: &str,
    credential_envelope_raw: &str,
    authority_public_key_pem: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let context = validate_etd_inputs(
        decision_raw, workspace_raw, verified_source_reports_raw,
        disease_registry_raw, allow_synthetic
    )?;
    let challenge_issued_at_unix_ms = now_unix_ms();
    let registry = verify_registry_envelope(
        credential_envelope_raw, authority_public_key_pem, Some(challenge_issued_at_unix_ms)
    )?;
    let required_ids = required_member_ids(&context.report)?;
    let mut signature_payloads = Vec::new();
    for member_id in &required_ids {
        let credential = registry.credentials.get(member_id)
            .ok_or_else(|| format!("organization credential registry has no entry for eligible panel member {member_id}"))?;
        if credential.status != "ACTIVE" {
            return Err(format!("eligible panel member {member_id} has a revoked/inactive credential"));
        }
        let payload = member_payload_bytes(&context, &registry, credential, challenge_issued_at_unix_ms)?;
        let panel_members = context.report.get("panel").and_then(|panel| panel.get("panel_members"))
            .and_then(Value::as_array)
            .ok_or_else(|| "validated EtD report is missing panel_members".to_string())?;
        let panel_member = panel_members.iter()
            .find(|member| member.get("member_id").and_then(Value::as_str) == Some(member_id.as_str()))
            .ok_or_else(|| format!("validated EtD report is missing signed member {member_id}"))?;
        signature_payloads.push(json!({
            "member_id": member_id,
            "credential_id": credential.credential_id,
            "key_fingerprint_sha256": credential.key_fingerprint_sha256,
            "role": panel_member["role"],
            "vote": panel_member["vote"],
            "challenge_issued_at_unix_ms": challenge_issued_at_unix_ms,
            "payload_sha256": digest(&payload),
            "payload_hex": crate::authority::hex_encode(&payload)
        }));
    }
    let signature_bundle_template = json!({
        "schema_id": SIGNATURE_BUNDLE_SCHEMA,
        "schema_version": 1,
        "decision_id": context.decision_id,
        "workspace_id": context.workspace_id,
        "decision_sha256": context.decision_sha256,
        "workspace_sha256": context.workspace_sha256,
        "verified_source_reports_sha256": context.verified_source_reports_sha256,
        "disease_registry_sha256": context.disease_registry_sha256,
        "validated_etd_report_sha256": context.validated_report_sha256,
        "credential_registry_sha256": registry.registry_sha256,
        "signatures": []
    });
    Ok(json!({
        "schema_id": "MIZAN-ETD-PANEL-SIGNING-CHALLENGE-v1",
        "schema_version": 1,
        "status": "PANEL_MEMBER_SIGNATURE_PAYLOADS_READY",
        "decision_id": context.decision_id,
        "workspace_id": context.workspace_id,
        "outcome_id": context.report["outcome_id"],
        "challenge_issued_at_unix_ms": challenge_issued_at_unix_ms,
        "input_digests": {
            "decision_sha256": context.decision_sha256,
            "workspace_sha256": context.workspace_sha256,
            "verified_source_reports_sha256": context.verified_source_reports_sha256,
            "disease_registry_sha256": context.disease_registry_sha256,
            "validated_etd_report_sha256": context.validated_report_sha256
        },
        "credential_registry": {
            "registry_id": registry.registry_id,
            "epoch": registry.epoch,
            "registry_sha256": registry.registry_sha256
        },
        "required_signature_count": signature_payloads.len(),
        "signature_payloads": signature_payloads,
        "signature_bundle_template": signature_bundle_template,
        "private_key_custody": "EACH_PANEL_MEMBER_SIGNS_EXTERNALLY; NO_PRIVATE_KEY_ENTERS_MIZAN"
    }))
}

pub fn verify_signed_etd_decision_json(
    decision_raw: &str,
    workspace_raw: &str,
    verified_source_reports_raw: &str,
    disease_registry_raw: &str,
    credential_envelope_raw: &str,
    signature_bundle_raw: &str,
    authority_public_key_pem: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    let context = validate_etd_inputs(
        decision_raw, workspace_raw, verified_source_reports_raw,
        disease_registry_raw, allow_synthetic
    )?;
    let verified_at_unix_ms = now_unix_ms();
    let registry = verify_registry_envelope(
        credential_envelope_raw, authority_public_key_pem, Some(verified_at_unix_ms)
    )?;
    // Revocation is an authority decision and must fail closed before any
    // bundle-binding diagnostic can mask the revoked credential state.
    for member_id in required_member_ids(&context.report)? {
        let credential = registry.credentials.get(&member_id)
            .ok_or_else(|| format!("organization credential registry has no entry for eligible panel member {member_id}"))?;
        if credential.status != "ACTIVE" {
            return Err(format!("eligible panel member {member_id} has a revoked/inactive credential"));
        }
    }
    let bundle: Value = serde_json::from_str(signature_bundle_raw)
        .map_err(|error| format!("invalid EtD panel signature bundle JSON: {error}"))?;
    let signature_verification = verify_signature_bundle(&context, &registry, &bundle)?;
    let challenge_issued_at_unix_ms = signature_verification.get("common_challenge_issued_at_unix_ms")
        .and_then(Value::as_u64)
        .ok_or_else(|| "verified EtD panel signatures do not expose a common challenge timestamp".to_string())?;
    let registry_expires_at_unix_ms = registry.expires_at_unix_ms;
    validate_new_challenge_freshness(
        challenge_issued_at_unix_ms, registry_expires_at_unix_ms, verified_at_unix_ms
    )?;
    let created_at_unix_ms = verified_at_unix_ms;
    let mut artifact = json!({
        "schema_id": RECORD_SCHEMA,
        "schema_version": 1,
        "decision_id": context.decision_id,
        "workspace_id": context.workspace_id,
        "outcome_id": context.report["outcome_id"],
        "created_at_unix_ms": created_at_unix_ms,
        "input_digests": {
            "decision_sha256": context.decision_sha256,
            "workspace_sha256": context.workspace_sha256,
            "verified_source_reports_sha256": context.verified_source_reports_sha256,
            "disease_registry_sha256": context.disease_registry_sha256,
            "validated_etd_report_sha256": context.validated_report_sha256
        },
        "exact_source_inputs": {
            "decision_json_utf8": decision_raw,
            "workspace_json_utf8": workspace_raw,
            "verified_source_reports_json_utf8": verified_source_reports_raw,
            "disease_registry_json_utf8": disease_registry_raw
        },
        "validated_etd_report": context.report,
        "credential_registry_envelope": registry.envelope,
        "signature_bundle": bundle,
        "signature_verification": signature_verification,
        "report_status": "ETD_PANEL_SIGNATURES_VALIDATED_PENDING_EXTERNAL_ADOPTION",
        "human_approval_status": "ALL_REQUIRED_PANEL_MEMBERS_SIGNED_THEIR_RECORDED_PANEL_CONTRIBUTIONS",
        "recommendation_automatically_inferred_by_mizan": false,
        "clinical_recommendation_generated_by_mizan": false,
        "treatment_or_experiment_execution_authorized": false,
        "panel_identity_status": "ENROLLED_ED25519_KEY_HOLDERS_VERIFIED",
        "real_world_identity_status": "DEPENDS_ON_EXTERNAL_IDENTITY_PROOF_AND_KEY_ENROLLMENT",
        "external_adoption_required": true,
        "interpretation_limits": [
            "Each signature attests the exact decision/workspace/source-report digests, validated EtD report, that member's recorded vote, conflict/attendance record, and criteria they assessed.",
            "A signature authenticates control of the enrolled Ed25519 key. MIZAN does not independently prove the civil identity of the person enrolled to that key.",
            "A member who voted against the recommendation signs their own dissenting vote record; their signature is not represented as support for the recommendation.",
            "The organization authority key signs the credential registry; panel member private keys remain outside MIZAN and the repository.",
            "This signed record remains pending external guideline adoption and does not authorize treatment, experiments, or patient-level decisions."
        ]
    });
    let record_bytes = serde_json::to_vec(&artifact)
        .map_err(|error| format!("cannot serialize signed EtD record: {error}"))?;
    artifact["record_sha256"] = json!(digest(&record_bytes));
    Ok(artifact)
}

pub fn verify_stored_signed_record_json(
    record_raw: &str,
    authority_public_key_pem: &str,
    allow_synthetic: bool,
) -> Result<Value, String> {
    if authority_public_key_pem.trim().is_empty() {
        return Err("EtD approval-chain verification is disabled without the organization trust anchor".into());
    }
    let record: Value = serde_json::from_str(record_raw)
        .map_err(|error| format!("invalid stored signed EtD record JSON: {error}"))?;
    require_exact_keys(
        &record,
        &["schema_id", "schema_version", "decision_id", "workspace_id", "outcome_id", "created_at_unix_ms", "input_digests", "exact_source_inputs", "validated_etd_report", "credential_registry_envelope", "signature_bundle", "signature_verification", "report_status", "human_approval_status", "recommendation_automatically_inferred_by_mizan", "clinical_recommendation_generated_by_mizan", "treatment_or_experiment_execution_authorized", "panel_identity_status", "real_world_identity_status", "external_adoption_required", "interpretation_limits", "record_sha256"],
        &["schema_id", "schema_version", "decision_id", "workspace_id", "outcome_id", "created_at_unix_ms", "input_digests", "exact_source_inputs", "validated_etd_report", "credential_registry_envelope", "signature_bundle", "signature_verification", "report_status", "human_approval_status", "recommendation_automatically_inferred_by_mizan", "clinical_recommendation_generated_by_mizan", "treatment_or_experiment_execution_authorized", "panel_identity_status", "real_world_identity_status", "external_adoption_required", "interpretation_limits", "record_sha256"],
        "stored signed EtD record"
    )?;
    if required_text(&record, "schema_id", "stored signed EtD record")? != RECORD_SCHEMA
        || record.get("schema_version").and_then(Value::as_u64) != Some(1)
        || required_text(&record, "report_status", "stored signed EtD record")?
            != "ETD_PANEL_SIGNATURES_VALIDATED_PENDING_EXTERNAL_ADOPTION" {
        return Err("stored signed EtD record identity or status is invalid".into());
    }
    let input_digests = record.get("input_digests")
        .ok_or_else(|| "stored EtD record is missing input_digests".to_string())?;
    require_exact_keys(
        input_digests,
        &["decision_sha256", "workspace_sha256", "verified_source_reports_sha256", "disease_registry_sha256", "validated_etd_report_sha256"],
        &["decision_sha256", "workspace_sha256", "verified_source_reports_sha256", "disease_registry_sha256", "validated_etd_report_sha256"],
        "stored EtD input_digests"
    )?;
    let exact_inputs = record.get("exact_source_inputs")
        .ok_or_else(|| "stored EtD record is missing exact_source_inputs required for offline replay".to_string())?;
    require_exact_keys(
        exact_inputs,
        &["decision_json_utf8", "workspace_json_utf8", "verified_source_reports_json_utf8", "disease_registry_json_utf8"],
        &["decision_json_utf8", "workspace_json_utf8", "verified_source_reports_json_utf8", "disease_registry_json_utf8"],
        "stored EtD exact_source_inputs"
    )?;
    let decision_raw = required_exact_text(exact_inputs, "decision_json_utf8", "stored EtD exact_source_inputs")?;
    let workspace_raw = required_exact_text(exact_inputs, "workspace_json_utf8", "stored EtD exact_source_inputs")?;
    let source_reports_raw = required_exact_text(exact_inputs, "verified_source_reports_json_utf8", "stored EtD exact_source_inputs")?;
    let disease_registry_raw = required_exact_text(exact_inputs, "disease_registry_json_utf8", "stored EtD exact_source_inputs")?;
    for (field, raw) in [
        ("decision_sha256", decision_raw),
        ("workspace_sha256", workspace_raw),
        ("verified_source_reports_sha256", source_reports_raw),
        ("disease_registry_sha256", disease_registry_raw),
    ] {
        let expected = required_text(input_digests, field, "stored EtD input_digests")?;
        if !is_sha256(expected) || digest(raw.as_bytes()) != expected {
            return Err(format!("stored EtD exact source input digest mismatch for {field}"));
        }
    }
    let context = validate_etd_inputs(
        decision_raw, workspace_raw, source_reports_raw, disease_registry_raw, allow_synthetic
    ).map_err(|error| format!("stored EtD source inputs failed independent replay: {error}"))?;
    let report = record.get("validated_etd_report")
        .ok_or_else(|| "stored signed EtD record has no validated_etd_report".to_string())?;
    if &context.report != report {
        return Err("stored validated EtD report differs from replayed source-bound validation".into());
    }
    if required_text(&record, "decision_id", "stored signed EtD record")? != context.decision_id
        || required_text(&record, "workspace_id", "stored signed EtD record")? != context.workspace_id {
        return Err("stored EtD record decision/workspace IDs do not match the replayed source inputs".into());
    }
    let report_sha256 = required_text(input_digests, "validated_etd_report_sha256", "stored EtD input_digests")?;
    if !is_sha256(report_sha256) || context.validated_report_sha256 != report_sha256 {
        return Err("stored validated EtD report digest mismatch".into());
    }
    let envelope = record.get("credential_registry_envelope")
        .ok_or_else(|| "stored EtD record has no credential_registry_envelope".to_string())?;
    let envelope_raw = serde_json::to_string(envelope)
        .map_err(|error| format!("cannot serialize stored credential registry: {error}"))?;
    let registry = verify_registry_envelope(&envelope_raw, authority_public_key_pem, None)?;
    let bundle = record.get("signature_bundle")
        .ok_or_else(|| "stored EtD record has no signature_bundle".to_string())?;
    let verification = verify_signature_bundle(&context, &registry, bundle)?;
    let challenge_issued_at_unix_ms = verification.get("common_challenge_issued_at_unix_ms")
        .and_then(Value::as_u64)
        .ok_or_else(|| "stored EtD signature verification has no common challenge timestamp".to_string())?;
    let created_at_unix_ms = required_u64(&record, "created_at_unix_ms", "stored signed EtD record")?;
    if created_at_unix_ms < challenge_issued_at_unix_ms {
        return Err("stored EtD record creation timestamp predates its signed challenge".into());
    }
    if record.get("outcome_id") != Some(&context.report["outcome_id"]) {
        return Err("stored EtD record outcome_id does not match the replayed EtD validation report".into());
    }
    if record.get("human_approval_status").and_then(Value::as_str)
        != Some("ALL_REQUIRED_PANEL_MEMBERS_SIGNED_THEIR_RECORDED_PANEL_CONTRIBUTIONS")
        || record.get("recommendation_automatically_inferred_by_mizan") != Some(&Value::Bool(false))
        || record.get("clinical_recommendation_generated_by_mizan") != Some(&Value::Bool(false))
        || record.get("treatment_or_experiment_execution_authorized") != Some(&Value::Bool(false))
        || record.get("panel_identity_status").and_then(Value::as_str) != Some("ENROLLED_ED25519_KEY_HOLDERS_VERIFIED")
        || record.get("real_world_identity_status").and_then(Value::as_str) != Some("DEPENDS_ON_EXTERNAL_IDENTITY_PROOF_AND_KEY_ENROLLMENT")
        || record.get("external_adoption_required") != Some(&Value::Bool(true)) {
        return Err("stored EtD governance boundary metadata is missing or altered".into());
    }
    let expected_limits = json!([
        "Each signature attests the exact decision/workspace/source-report digests, validated EtD report, that member's recorded vote, conflict/attendance record, and criteria they assessed.",
        "A signature authenticates control of the enrolled Ed25519 key. MIZAN does not independently prove the civil identity of the person enrolled to that key.",
        "A member who voted against the recommendation signs their own dissenting vote record; their signature is not represented as support for the recommendation.",
        "The organization authority key signs the credential registry; panel member private keys remain outside MIZAN and the repository.",
        "This signed record remains pending external guideline adoption and does not authorize treatment, experiments, or patient-level decisions."
    ]);
    if record.get("interpretation_limits") != Some(&expected_limits) {
        return Err("stored EtD interpretation limits were altered".into());
    }
    if record.get("signature_verification") != Some(&verification) {
        return Err("stored EtD signature_verification summary does not match the independently verified signatures".into());
    }
    let record_without_digest = {
        let mut value = record.clone();
        if let Some(object) = value.as_object_mut() { object.remove("record_sha256"); }
        value
    };
    let calculated = digest(&serde_json::to_vec(&record_without_digest)
        .map_err(|error| format!("cannot serialize stored EtD record digest input: {error}"))?);
    if record.get("record_sha256").and_then(Value::as_str) != Some(calculated.as_str()) {
        return Err("stored signed EtD record_sha256 mismatch".into());
    }
    Ok(json!({
        "status": "ETD_STORED_PANEL_SIGNATURES_VALID",
        "decision_id": context.decision_id,
        "workspace_id": context.workspace_id,
        "validated_etd_report_sha256": report_sha256,
        "verified_signature_count": verification["verified_signature_count"],
        "credential_registry_sha256": registry.registry_sha256,
        "record_sha256": calculated,
        "source_input_replay_status": "EXACT_UTF8_INPUTS_REHASHED_AND_ETD_VALIDATION_REPLAYED"
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::process::Command;

    struct TestKey {
        private_path: PathBuf,
        public_pem: String,
        fingerprint: String,
    }

    fn test_keypair(directory: &PathBuf, name: &str) -> TestKey {
        std::fs::create_dir_all(directory).unwrap();
        let private_path = directory.join(format!("{name}-private.pem"));
        let public_path = directory.join(format!("{name}-public.pem"));
        let generated = Command::new(openssl_binary())
            .args(["genpkey", "-algorithm", "ED25519", "-out"])
            .arg(&private_path).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&private_path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let exported = Command::new(openssl_binary())
            .arg("pkey").arg("-in").arg(&private_path)
            .args(["-pubout", "-out"]).arg(&public_path).output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        let public_pem = std::fs::read_to_string(&public_path).unwrap();
        let fingerprint = digest(&ed25519_public_key_der(&public_pem).unwrap());
        TestKey { private_path, public_pem, fingerprint }
    }

    fn test_reports() -> String {
        json!([{
            "report_status": "PRIMARY_SOURCE_PACKET_INTEGRITY_CHECKED_PENDING_HUMAN_REVIEW",
            "packet_id": "synthetic-polo-packet",
            "disease_id": "metastatic-pancreatic-ductal-adenocarcinoma",
            "target_id": "pdac-brca1-brca2-palb2",
            "source_reference": {"source_id":"med-pancreas-polo-primary","source_type":"PRIMARY_CLINICAL_STUDY"},
            "source_identity_status":"REGISTRY_SOURCE_AND_BIBLIOGRAPHIC_IDENTIFIERS_MATCHED",
            "source_authentication_status":"NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "extraction_fidelity_status":"NOT_INDEPENDENTLY_VERIFIED",
            "source_location_status":"USER_SUPPLIED_REQUIRES_HUMAN_CONFIRMATION",
            "source_artifact_sha256":"a".repeat(64),
            "extracted_text_sha256":"b".repeat(64),
            "packet_json_sha256":"c".repeat(64),
            "artifact_format":"SYNTHETIC_FIXTURE",
            "extraction_method":"SYNTHETIC_FIXTURE",
            "rights_basis":"SYNTHETIC_TEST_FIXTURE",
            "fixture_marker":"SYNTHETIC_ETD_TEST_ONLY",
            "verified_excerpts":[{
                "excerpt_id":"synthetic-excerpt-001","exact_text_sha256":"d".repeat(64),
                "exact_occurrences":1,"match_status":"EXACT_TEXT_MATCHED_ONCE",
                "byte_start":10,"byte_end_exclusive":40
            }]
        }]).to_string()
    }

    fn signed_test_inputs(directory: &PathBuf) -> (String, String, String, String, String, BTreeMap<String, TestKey>, String) {
        let decision_raw = include_str!("../tests/fixtures/clinical-etd-synthetic-decision.json").to_string();
        let workspace_raw = include_str!("../tests/fixtures/clinical-etd-synthetic-workspace.json").to_string();
        let reports_raw = test_reports();
        let disease_registry = include_str!("../corpus/disease_research_targets.json").to_string();
        let root = test_keypair(directory, "organization-root");
        let roles = [
            ("clinician-1", "CLINICIAN"),
            ("patient-1", "PATIENT_REPRESENTATIVE"),
            ("economist-1", "HEALTH_ECONOMIST")
        ];
        let mut member_keys = BTreeMap::new();
        let mut members = Vec::new();
        let now = now_unix_ms();
        let issued = now.saturating_sub(1_000);
        let expires = now.saturating_add(30 * 24 * 60 * 60 * 1000);
        for (index, (member_id, role)) in roles.iter().enumerate() {
            let key = test_keypair(directory, &format!("member-{index}"));
            members.push(json!({
                "member_id": member_id,
                "credential_id": format!("{member_id}-credential-v1"),
                "status": "ACTIVE",
                "public_key_pem": key.public_pem,
                "key_fingerprint_sha256": key.fingerprint,
                "valid_from_unix_ms": issued,
                "valid_until_unix_ms": expires,
                "allowed_roles": [role]
            }));
            member_keys.insert(member_id.to_string(), key);
        }
        let registry = json!({
            "schema_id": REGISTRY_SCHEMA,
            "schema_version": 1,
            "registry_id": "test-organization-clinical-panel",
            "epoch": 1,
            "issued_at_unix_ms": issued,
            "expires_at_unix_ms": expires,
            "members": members
        });
        let (payload, registry_sha256) = registry_signing_payload_value(
            &registry, crate::authority::AUTHORITY_KEY_ID
        ).unwrap();
        let signature = crate::authority::sign_payload_with_private_key(
            &serde_json::to_vec(&payload).unwrap(), &root.private_path
        ).unwrap();
        let envelope = json!({
            "schema_id": REGISTRY_ENVELOPE_SCHEMA,
            "schema_version": 1,
            "authority_key_id": crate::authority::AUTHORITY_KEY_ID,
            "registry": registry,
            "registry_sha256": registry_sha256,
            "signature_hex": signature
        }).to_string();
        (decision_raw, workspace_raw, reports_raw, disease_registry, envelope, member_keys, root.public_pem)
    }

    fn signed_bundle(
        decision: &str,
        workspace: &str,
        reports: &str,
        disease_registry: &str,
        envelope: &str,
        member_keys: &BTreeMap<String, TestKey>,
        root_public: &str,
    ) -> Value {
        let challenge = create_signing_challenge_json(
            decision, workspace, reports, disease_registry, envelope,
            root_public, true
        ).unwrap();
        let mut bundle = challenge["signature_bundle_template"].clone();
        let mut signatures = Vec::new();
        for challenge_row in challenge["signature_payloads"].as_array().unwrap() {
            let member_id = challenge_row["member_id"].as_str().unwrap();
            let key = member_keys.get(member_id).unwrap();
            let payload = decode_hex(challenge_row["payload_hex"].as_str().unwrap()).unwrap();
            let signature_hex = crate::authority::sign_payload_with_private_key(&payload, &key.private_path).unwrap();
            signatures.push(json!({
                "member_id": member_id,
                "credential_id": challenge_row["credential_id"],
                "key_fingerprint_sha256": challenge_row["key_fingerprint_sha256"],
                "challenge_issued_at_unix_ms": challenge_row["challenge_issued_at_unix_ms"],
                "signature_hex": signature_hex
            }));
        }
        bundle["signatures"] = json!(signatures);
        bundle
    }

    fn recompute_record_digest(record: &mut Value) {
        if let Some(object) = record.as_object_mut() {
            object.remove("record_sha256");
        }
        let bytes = serde_json::to_vec(record).unwrap();
        record["record_sha256"] = json!(digest(&bytes));
    }

    pub(crate) fn make_signed_test_record_for_ledger() -> (Value, String, PathBuf) {
        let directory = std::env::temp_dir().join(format!(
            "mizan-etd-ledger-fixture-{}-{}", std::process::id(), now_unix_ms()
        ));
        let (decision, workspace, reports, disease, envelope, member_keys, root_public) =
            signed_test_inputs(&directory);
        let bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        let mut mismatched_timestamps = bundle.clone();
        let timestamp = mismatched_timestamps["signatures"][1]["challenge_issued_at_unix_ms"].as_u64().unwrap();
        mismatched_timestamps["signatures"][1]["challenge_issued_at_unix_ms"] = json!(timestamp + 1);
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &mismatched_timestamps.to_string(), &root_public, true
        ).unwrap_err().contains("same challenge timestamp"));
        let record = verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, true
        ).unwrap();
        (record, root_public, directory)
    }

    #[test]
    fn new_panel_challenge_freshness_enforces_age_clock_skew_and_registry_expiry() {
        const NOW: u64 = 2_000_000_000_000;
        const DAY: u64 = 24 * 60 * 60 * 1000;
        assert!(validate_new_challenge_freshness(NOW, NOW + DAY, NOW).is_ok());
        assert!(validate_new_challenge_freshness(NOW - DAY, NOW + DAY, NOW).is_ok());
        assert!(validate_new_challenge_freshness(NOW - DAY - 1, NOW + DAY, NOW)
            .unwrap_err().contains("expired"));
        assert!(validate_new_challenge_freshness(NOW + 5 * 60 * 1000 + 1, NOW + DAY, NOW)
            .unwrap_err().contains("future"));
        assert!(validate_new_challenge_freshness(NOW, NOW - 1, NOW)
            .unwrap_err().contains("registry expired"));
    }

    #[test]
    fn expired_signed_registry_remains_verifiable_as_history_but_not_for_new_approval() {
        let directory = std::env::temp_dir().join(format!(
            "mizan-etd-expired-registry-{}-{}", std::process::id(), now_unix_ms()
        ));
        let (_decision, _workspace, _reports, _disease, envelope, _member_keys, root_public) =
            signed_test_inputs(&directory);
        let mut value: Value = serde_json::from_str(&envelope).unwrap();
        let now = now_unix_ms();
        let issued = now.saturating_sub(30 * 24 * 60 * 60 * 1000);
        let expires = now.saturating_sub(1);
        value["registry"]["issued_at_unix_ms"] = json!(issued);
        value["registry"]["expires_at_unix_ms"] = json!(expires);
        for member in value["registry"]["members"].as_array_mut().unwrap() {
            member["valid_from_unix_ms"] = json!(issued);
            member["valid_until_unix_ms"] = json!(expires);
        }
        let registry = value["registry"].clone();
        let (payload, registry_sha256) =
            registry_signing_payload_value(&registry, crate::authority::AUTHORITY_KEY_ID).unwrap();
        value["registry_sha256"] = json!(registry_sha256);
        value["signature_hex"] = json!(crate::authority::sign_payload_with_private_key(
            &serde_json::to_vec(&payload).unwrap(),
            &directory.join("organization-root-private.pem")
        ).unwrap());
        let expired_envelope = value.to_string();
        assert!(verify_registry_envelope(&expired_envelope, &root_public, None).is_ok());
        assert!(verify_registry_envelope(&expired_envelope, &root_public, Some(now))
            .err().unwrap().contains("not currently within its signed validity window"));
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn credential_registry_and_all_member_signatures_round_trip() {
        let directory = std::env::temp_dir().join(format!(
            "mizan-etd-auth-test-{}-{}", std::process::id(), now_unix_ms()
        ));
        let (decision, workspace, reports, disease, envelope, member_keys, root_public) =
            signed_test_inputs(&directory);
        let bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        let record = verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, true
        ).unwrap();
        assert_eq!(record["report_status"], "ETD_PANEL_SIGNATURES_VALIDATED_PENDING_EXTERNAL_ADOPTION");
        assert_eq!(record["signature_verification"]["required_signature_count"], 3);
        assert_eq!(record["signature_verification"]["verified_signature_count"], 3);
        assert_eq!(record["validated_etd_report"]["panel"]["decision_status"], "APPROVAL_THRESHOLD_MET_WITH_RECORDED_DISSENT");
        let replay = verify_stored_signed_record_json(&record.to_string(), &root_public, true).unwrap();
        assert_eq!(replay["status"], "ETD_STORED_PANEL_SIGNATURES_VALID");
        assert_eq!(replay["source_input_replay_status"], "EXACT_UTF8_INPUTS_REHASHED_AND_ETD_VALIDATION_REPLAYED");

        let mut tampered_record = record.clone();
        tampered_record["exact_source_inputs"]["workspace_json_utf8"] = json!("{}");
        assert!(verify_stored_signed_record_json(&tampered_record.to_string(), &root_public, true)
            .unwrap_err().contains("input digest mismatch"));

        let mut forged_authority_metadata = record.clone();
        forged_authority_metadata["treatment_or_experiment_execution_authorized"] = json!(true);
        recompute_record_digest(&mut forged_authority_metadata);
        assert!(verify_stored_signed_record_json(
            &forged_authority_metadata.to_string(), &root_public, true
        ).unwrap_err().contains("governance boundary metadata"));

        let mut forged_identity_metadata = record.clone();
        forged_identity_metadata["real_world_identity_status"] = json!("CIVIL_IDENTITY_AUTHENTICATED");
        recompute_record_digest(&mut forged_identity_metadata);
        assert!(verify_stored_signed_record_json(
            &forged_identity_metadata.to_string(), &root_public, true
        ).unwrap_err().contains("governance boundary metadata"));

        let mut tampered = decision.clone();
        let mut value: Value = serde_json::from_str(&tampered).unwrap();
        value["criteria"][0]["rationale"] = json!("altered after member signing");
        tampered = value.to_string();
        assert!(verify_signed_etd_decision_json(
            &tampered, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, true
        ).unwrap_err().contains("signature"));

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn missing_duplicate_revoked_and_role_mismatched_signatures_fail_closed() {
        let directory = std::env::temp_dir().join(format!(
            "mizan-etd-auth-negative-{}-{}", std::process::id(), now_unix_ms()
        ));
        let (decision, workspace, reports, disease, envelope, member_keys, root_public) =
            signed_test_inputs(&directory);

        let mut duplicate_key_registry: Value = serde_json::from_str::<Value>(&envelope).unwrap()["registry"].clone();
        duplicate_key_registry["members"][1]["public_key_pem"] =
            duplicate_key_registry["members"][0]["public_key_pem"].clone();
        duplicate_key_registry["members"][1]["key_fingerprint_sha256"] =
            duplicate_key_registry["members"][0]["key_fingerprint_sha256"].clone();
        assert!(validate_registry_structure(&duplicate_key_registry).err().unwrap()
            .contains("same Ed25519 public key"));

        let mut bad_fingerprint_registry: Value = serde_json::from_str::<Value>(&envelope).unwrap()["registry"].clone();
        bad_fingerprint_registry["members"][0]["key_fingerprint_sha256"] = json!("0".repeat(64));
        assert!(validate_registry_structure(&bad_fingerprint_registry).err().unwrap()
            .contains("public-key fingerprint mismatch"));

        let mut unknown_field_registry: Value = serde_json::from_str::<Value>(&envelope).unwrap()["registry"].clone();
        unknown_field_registry["unreviewed_policy"] = json!("silently ignored?");
        assert!(validate_registry_structure(&unknown_field_registry).err().unwrap()
            .contains("unsupported field"));

        let mut bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        bundle["signatures"].as_array_mut().unwrap().pop();
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, true
        ).unwrap_err().contains("exactly"));

        let mut bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        let first = bundle["signatures"][0].clone();
        bundle["signatures"].as_array_mut().unwrap().push(first);
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, true
        ).is_err());

        let mut value: Value = serde_json::from_str(&envelope).unwrap();
        value["registry"]["members"][0]["status"] = json!("REVOKED");
        value["registry"]["members"][0]["revoked_at_unix_ms"] = value["registry"]["members"][0]["valid_from_unix_ms"].clone();
        let registry = value["registry"].clone();
        let (payload, registry_sha256) = registry_signing_payload_value(&registry, crate::authority::AUTHORITY_KEY_ID).unwrap();
        value["registry_sha256"] = json!(registry_sha256);
        value["signature_hex"] = json!(crate::authority::sign_payload_with_private_key(
            &serde_json::to_vec(&payload).unwrap(), &directory.join("organization-root-private.pem")
        ).unwrap());
        let revoked_envelope = value.to_string();
        let mut revoked_bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        revoked_bundle["credential_registry_sha256"] = json!(registry_sha256);
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &revoked_envelope,
            &revoked_bundle.to_string(), &root_public, true
        ).unwrap_err().contains("REVOKED"));

        // An organization-signed registry may not authorize a credential
        // for a different member role.
        let mut role_value: Value = serde_json::from_str(&envelope).unwrap();
        role_value["registry"]["members"][0]["allowed_roles"] = json!(["PATIENT_REPRESENTATIVE"]);
        let role_registry = role_value["registry"].clone();
        let (role_payload, role_registry_sha256) =
            registry_signing_payload_value(&role_registry, crate::authority::AUTHORITY_KEY_ID).unwrap();
        role_value["registry_sha256"] = json!(role_registry_sha256);
        role_value["signature_hex"] = json!(crate::authority::sign_payload_with_private_key(
            &serde_json::to_vec(&role_payload).unwrap(),
            &directory.join("organization-root-private.pem")
        ).unwrap());
        let role_envelope = role_value.to_string();
        assert!(create_signing_challenge_json(
            &decision, &workspace, &reports, &disease, &role_envelope, &root_public, true
        ).unwrap_err().contains("does not authorize EtD role"));

        // A syntactically valid-length but corrupted member signature must not
        // be accepted by the organization verifier.
        let mut corrupted_bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        let original_signature = corrupted_bundle["signatures"][0]["signature_hex"].as_str().unwrap().to_string();
        let mut signature_bytes = decode_hex(&original_signature).unwrap();
        signature_bytes[0] ^= 0x01;
        corrupted_bundle["signatures"][0]["signature_hex"] = json!(crate::authority::hex_encode(&signature_bytes));
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &corrupted_bundle.to_string(), &root_public, true
        ).unwrap_err().contains("signature rejected"));

        // Root-signed credential envelope mutation is rejected independently
        // from the member-signature bundle.
        let mut invalid_root_envelope: Value = serde_json::from_str(&envelope).unwrap();
        let mut root_signature = decode_hex(invalid_root_envelope["signature_hex"].as_str().unwrap()).unwrap();
        root_signature[0] ^= 0x01;
        invalid_root_envelope["signature_hex"] = json!(crate::authority::hex_encode(&root_signature));
        assert!(create_signing_challenge_json(
            &decision, &workspace, &reports, &disease,
            &invalid_root_envelope.to_string(), &root_public, true
        ).unwrap_err().contains("organization-signed panel credential registry rejected"));

        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn missing_organization_trust_anchor_and_synthetic_production_input_are_rejected() {
        let directory = std::env::temp_dir().join(format!(
            "mizan-etd-auth-closed-{}-{}", std::process::id(), now_unix_ms()
        ));
        let (decision, workspace, reports, disease, envelope, member_keys, root_public) =
            signed_test_inputs(&directory);
        let bundle = signed_bundle(
            &decision, &workspace, &reports, &disease, &envelope, &member_keys, &root_public
        );
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), "", true
        ).unwrap_err().contains("disabled"));
        assert!(verify_signed_etd_decision_json(
            &decision, &workspace, &reports, &disease, &envelope,
            &bundle.to_string(), &root_public, false
        ).unwrap_err().contains("synthetic"));
        let _ = std::fs::remove_dir_all(directory);
    }
}

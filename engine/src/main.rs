mod capability_assurance;
mod evidence_assurance_bridge;
mod config;
mod discovery;
mod drug_discovery;
mod molecular_discovery;
mod formalization;
mod human_report;
mod ledger;
mod methodology;
mod model;
mod research;
mod sequence_artifact;
mod registry;
mod clinical_evidence;
mod clinical_evidence_binding;
mod clinical_risk_of_bias;
mod clinical_robins_i;
mod clinical_grade;
mod clinical_research_workspace;
mod clinical_meta_analysis_extensions;
mod clinical_data_extraction;
mod systematic_review_prisma;
mod systematic_review_decisions;
mod systematic_review_reconciliation;
mod clinical_research_pipeline;
mod causal_review;
mod research_methodology;
mod artifact_persistence;
mod number_theory;
mod verifier;

use crate::{
    config::MizanConfig,
    discovery::discover_sequence,
    formalization::{prove_sequence_candidate, SequenceProofReport},
    human_report::{research_dossier_report, sequence_research_report},
    ledger::{CorpusChunk, CorpusManifest, Ledger, LedgerCheckpoint},
    research::{ResearchDossier, ResearchDossierInput},
    verifier::{artifact_digest, verify},
};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{env, path::PathBuf, process};

#[derive(Serialize)]
struct HistoryOutput { count: usize, runs: Vec<model::VerificationReport> }
#[derive(Serialize)]
struct CandidateOutput { count: usize, candidates: Vec<discovery::SequenceConjecture> }
#[derive(Serialize)]
struct SequenceProofOutput { count: usize, proofs: Vec<SequenceProofReport> }


fn is_lower_hex_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn decode_hex_bytes(value: &str) -> Result<Vec<u8>, String> {
    if value.len() % 2 != 0 {
        return Err("provider_response_raw_hex must contain an even number of hexadecimal characters".into());
    }
    if value.len() > 4 * 1024 * 1024 {
        return Err("provider response exceeds the 2 MiB retained-byte limit".into());
    }
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let mut output = Vec::with_capacity(value.len() / 2);
    for pair in value.as_bytes().chunks_exact(2) {
        let high = nibble(pair[0]).ok_or("provider_response_raw_hex contains a non-hexadecimal character")?;
        let low = nibble(pair[1]).ok_or("provider_response_raw_hex contains a non-hexadecimal character")?;
        output.push((high << 4) | low);
    }
    Ok(output)
}

/// Validate the exact provider response bytes before treating discovery metadata as retained evidence.
/// The producer's report digest is format-checked; the provider-response digest is independently recomputed here.
fn validate_source_discovery_report(
    raw: &str,
    expected_provider: &str,
    expected_query: &str,
    expected_page: u32,
    expected_page_size: u32,
) -> Result<Value, String> {
    let report: Value = serde_json::from_str(raw)
        .map_err(|error| format!("source discovery report is not valid JSON: {error}"))?;
    let (expected_schema, expected_provider_name) = match expected_provider {
        "europe-pmc" => ("MIZAN-CLINICAL-SOURCE-DISCOVERY-v1", "EUROPE_PMC"),
        "crossref" => ("MIZAN-SCHOLARLY-SOURCE-DISCOVERY-v1", "CROSSREF"),
        _ => return Err("provider must be europe-pmc or crossref".into()),
    };
    if report.get("schema_id").and_then(Value::as_str) != Some(expected_schema)
        || report.get("schema_version").and_then(Value::as_u64) != Some(1)
    {
        return Err("source discovery report schema identity or version mismatch".into());
    }
    if report.get("provider").and_then(Value::as_str) != Some(expected_provider_name) {
        return Err("source discovery provider identity mismatch".into());
    }
    let normalized_query = expected_query.split_whitespace().collect::<Vec<_>>().join(" ");
    if report.get("query").and_then(Value::as_str) != Some(normalized_query.as_str()) {
        return Err("source discovery query does not match the requested query".into());
    }
    if report.get("page").and_then(Value::as_u64) != Some(expected_page as u64)
        || report.get("page_size").and_then(Value::as_u64) != Some(expected_page_size as u64)
    {
        return Err("source discovery page or page_size does not match the request".into());
    }
    let records = report.get("records").and_then(Value::as_array)
        .ok_or("source discovery report requires a records array")?;
    let returned_count = report.get("returned_count").and_then(Value::as_u64)
        .ok_or("source discovery report requires a non-negative returned_count")?;
    if returned_count != records.len() as u64 || records.len() > expected_page_size as usize {
        return Err("source discovery returned_count does not match bounded records array".into());
    }
    let expected_status = if records.is_empty() { "NO_RESULTS" } else { "SOURCES_DISCOVERED_METADATA_ONLY" };
    if report.get("status").and_then(Value::as_str) != Some(expected_status) {
        return Err("source discovery status does not match returned record count".into());
    }
    let report_digest = report.get("report_sha256").and_then(Value::as_str)
        .ok_or("source discovery report requires report_sha256")?;
    if !is_lower_hex_sha256(report_digest) {
        return Err("source discovery report_sha256 must be a lowercase SHA-256 digest".into());
    }

    let response_hex = report.get("provider_response_raw_hex").and_then(Value::as_str)
        .ok_or("source discovery report does not retain provider_response_raw_hex")?;
    let response_bytes = decode_hex_bytes(response_hex)?;
    if response_bytes.is_empty() {
        return Err("retained provider response must not be empty".into());
    }
    let declared_bytes = report.get("provider_response_bytes").and_then(Value::as_u64)
        .ok_or("source discovery report requires provider_response_bytes")?;
    if declared_bytes != response_bytes.len() as u64 {
        return Err("provider response byte count does not match retained raw bytes".into());
    }
    let declared_digest = report.get("provider_response_sha256").and_then(Value::as_str)
        .ok_or("source discovery report requires provider_response_sha256")?;
    let calculated_digest = format!("{:x}", Sha256::digest(&response_bytes));
    if declared_digest != calculated_digest {
        return Err("provider response SHA-256 does not match retained raw bytes".into());
    }
    let parsed_response: Value = serde_json::from_slice(&response_bytes)
        .map_err(|error| format!("retained provider response is not valid JSON: {error}"))?;
    if report.get("provider_response") != Some(&parsed_response) {
        return Err("parsed provider_response does not match retained raw response bytes".into());
    }
    Ok(report)
}

fn run_clinical_source_discovery(
    engine_dir: &std::path::Path,
    provider: &str,
    query: &str,
    page: u32,
    page_size: u32,
) -> Result<Value, String> {
    if !["europe-pmc", "crossref"].contains(&provider) {
        return Err("provider must be europe-pmc or crossref".into());
    }
    let normalized_query = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized_query.chars().count() < 3 || normalized_query.chars().count() > 512 {
        return Err("query must contain 3..=512 non-whitespace characters".into());
    }
    if !(1..=100).contains(&page_size) {
        return Err("page_size must be from 1 to 100".into());
    }
    if provider == "europe-pmc" && !(1..=1000).contains(&page) {
        return Err("Europe PMC page must be from 1 to 1000".into());
    }
    if provider == "crossref" && (page == 0 || (page - 1).saturating_mul(page_size) > 10_000) {
        return Err("Crossref page exceeds its supported 10000-record offset window".into());
    }

    let script = engine_dir.join("scripts/mizan-clinical-source-acquire.py");
    if !script.is_file() {
        return Err(format!("source discovery script is missing: {}", script.display()));
    }
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("system clock is before UNIX epoch: {error}"))?
        .as_nanos();
    let staging_dir = env::temp_dir().join(format!("mizan-source-discovery-{}-{nonce}", process::id()));
    std::fs::create_dir(&staging_dir)
        .map_err(|error| format!("cannot create source discovery staging directory: {error}"))?;
    let staged_report = staging_dir.join("discovery-report.json");

    let result = (|| {
        let mut interpreters = Vec::<std::ffi::OsString>::new();
        if let Some(configured) = env::var_os("MIZAN_PYTHON") {
            if configured.is_empty() {
                return Err("MIZAN_PYTHON is set but empty".into());
            }
            interpreters.push(configured);
        } else {
            interpreters.push("python3".into());
            interpreters.push("python".into());
        }

        let mut not_found = Vec::new();
        for interpreter in interpreters {
            let output = match process::Command::new(&interpreter)
                .arg(&script)
                .arg("--discover-query")
                .arg(&normalized_query)
                .arg("--provider")
                .arg(provider)
                .arg("--page")
                .arg(page.to_string())
                .arg("--page-size")
                .arg(page_size.to_string())
                .arg("--output")
                .arg(&staged_report)
                .output()
            {
                Ok(output) => output,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound && env::var_os("MIZAN_PYTHON").is_none() => {
                    not_found.push(interpreter.to_string_lossy().to_string());
                    continue;
                }
                Err(error) => return Err(format!("cannot execute configured Python interpreter {}: {error}", interpreter.to_string_lossy())),
            };
            if !output.status.success() && output.status.code() != Some(1) {
                return Err(format!(
                    "source discovery process failed ({}): {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            let metadata = std::fs::metadata(&staged_report)
                .map_err(|error| format!("source discovery did not produce its report: {error}"))?;
            if metadata.len() > 8 * 1024 * 1024 {
                return Err("source discovery report exceeds the 8 MiB intake limit".into());
            }
            let raw_report = std::fs::read_to_string(&staged_report)
                .map_err(|error| format!("cannot read staged source discovery report: {error}"))?;
            let report = validate_source_discovery_report(&raw_report, provider, &normalized_query, page, page_size)?;
            let no_results = report.get("status").and_then(Value::as_str) == Some("NO_RESULTS");
            if (output.status.code() == Some(1)) != no_results {
                return Err("source discovery process exit status does not match its report status".into());
            }
            return Ok(report);
        }
        Err(format!("Python interpreter not found; attempted {}", not_found.join(", ")))
    })();
    let _ = std::fs::remove_dir_all(&staging_dir);
    result
}


fn reject_autonomous_legacy_approval_fields(value: &Value) -> Result<(), String> {
    const RETIRED: &[&str] = &[
        "human_review_status", "human_disposition_status", "human_acceptance",
        "exploration_authorization_required", "high_consequence_action_authorization_required",
        "treatment_or_experiment_execution_authorized", "experiment_or_treatment_authorized",
    ];
    match value {
        Value::Object(map) => {
            for key in map.keys() {
                if RETIRED.contains(&key.as_str()) {
                    return Err(format!("autonomous research artifact contains retired approval field: {key}"));
                }
            }
            for child in map.values() { reject_autonomous_legacy_approval_fields(child)?; }
        }
        Value::Array(items) => {
            for child in items { reject_autonomous_legacy_approval_fields(child)?; }
        }
        _ => {}
    }
    Ok(())
}

fn validate_autonomous_research_report(raw: &str, expected_question: &str, expected_domain: &str) -> Result<Value, String> {
    let report: Value = serde_json::from_str(raw)
        .map_err(|error| format!("autonomous research output is invalid JSON: {error}"))?;
    if report.get("schema_id").and_then(Value::as_str) != Some("MIZAN-AUTONOMOUS-RESEARCH-RUN-v1")
        || report.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err("autonomous research output schema identity/version mismatch".into());
    }
    if report.get("research_question").and_then(Value::as_str) != Some(expected_question) {
        return Err("autonomous research output question differs from the requested question".into());
    }
    let actual_domain = report.get("domain").and_then(|value| value.get("domain_id")).and_then(Value::as_str)
        .ok_or("autonomous research output omits its domain ID")?;
    let allowed_domains = [
        "mathematics", "medicine", "pharmacy", "biology", "chemistry", "physics",
        "computer_science", "engineering", "earth_sciences", "social_sciences",
        "general_science", "other",
    ];
    if !allowed_domains.contains(&actual_domain) {
        return Err("autonomous research report contains an unknown domain ID".into());
    }
    if expected_domain != "auto" && actual_domain != expected_domain {
        return Err("autonomous research output domain differs from the researcher-selected domain".into());
    }

    let runtime = report.get("model_runtime").ok_or("autonomous research report requires model_runtime")?;
    if runtime.get("backend").and_then(Value::as_str) != Some("OLLAMA_LOOPBACK")
        || runtime.get("cloud_fallback_used").and_then(Value::as_bool) != Some(false)
        || runtime.get("structured_output").and_then(Value::as_bool) != Some(true)
    {
        return Err("autonomous research report does not prove loopback-only local inference without cloud fallback and structured output".into());
    }
    let model_name = runtime.get("model").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
        .ok_or("autonomous research report omits its local model name")?;
    let _ = model_name;
    let model_digest = runtime.get("model_digest").and_then(Value::as_str)
        .ok_or("autonomous research report omits its local model digest")?;
    if !is_lower_hex_sha256(model_digest) {
        return Err("autonomous research report local model digest is malformed".into());
    }
    if runtime.get("server_version").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none() {
        return Err("autonomous research report omits its local inference server version".into());
    }
    let endpoint = runtime.get("endpoint").and_then(Value::as_str)
        .ok_or("autonomous research report omits its local inference endpoint")?;
    if !["http://127.0.0.1:11434", "http://localhost:11434", "http://[::1]:11434"].contains(&endpoint) {
        return Err("autonomous research report inference endpoint is not loopback-only".into());
    }

    if report.get("execution_boundary").and_then(Value::as_str)
        != Some("RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION") {
        return Err("autonomous research report violates the physical-intervention boundary".into());
    }
    let methodology = report.get("methodology_trace").and_then(Value::as_array)
        .ok_or("autonomous research report requires the four-method methodology trace")?;
    let expected_methods = [
        ("TARTEEB", "Al-Khwarizmi"),
        ("ISTIDLAL", "Ibn Sina"),
        ("TAHAQQIQ", "Ibn al-Haytham"),
        ("UMRAN", "Ibn Khaldun"),
    ];
    if methodology.len() != expected_methods.len() {
        return Err("autonomous research methodology trace must contain exactly TARTEEB, ISTIDLAL, TAHAQQIQ, and UMRAN".into());
    }
    for (stage, (module_id, anchor)) in methodology.iter().zip(expected_methods) {
        if stage.get("module_id").and_then(Value::as_str) != Some(module_id)
            || stage.get("intellectual_anchor").and_then(Value::as_str) != Some(anchor)
            || stage.get("status").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none()
            || stage.get("limitation").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none() {
            return Err(format!("autonomous research methodology stage {module_id} has an invalid epistemic trace"));
        }
    }
    let tahaqqiq = &methodology[2];
    if tahaqqiq.get("executed_test_count").and_then(Value::as_u64) != Some(0) {
        return Err("TAHAQQIQ must not claim that proposed falsification tests were executed".into());
    }
    let umr = &methodology[3];
    if umr.get("generalization_boundary").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none() {
        return Err("UMRAN trace must explicitly record a generalization boundary".into());
    }
    let execution = report.get("execution").ok_or("autonomous research report requires execution counts")?;
    let read_count = |key: &str| -> Result<u64, String> {
        execution.get(key).and_then(Value::as_u64)
            .ok_or_else(|| format!("autonomous research execution count {key} is missing or invalid"))
    };

    let sources = report.get("sources").and_then(Value::as_array).ok_or("autonomous research report requires sources array")?;
    let discovered = read_count("source_count_discovered")?;
    let screened = read_count("source_count_screened")?;
    let included = read_count("source_count_included")?;
    let excluded = read_count("source_count_excluded")?;
    let unclear = read_count("source_count_unclear")?;
    if discovered != sources.len() as u64 || screened != sources.len() as u64
        || included + excluded + unclear != sources.len() as u64 {
        return Err("autonomous research screening totals do not reconcile with retained source records".into());
    }

    let mut source_decisions = std::collections::BTreeMap::<String, String>::new();
    let mut source_findings = std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    let mut full_text_count = 0u64;
    for source in sources {
        let source_id = source.get("source_id").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
            .ok_or("autonomous research source omits source_id")?;
        if source_decisions.contains_key(source_id) {
            return Err(format!("autonomous research report has duplicate source ID {source_id}"));
        }
        let url = source.get("url").and_then(Value::as_str).unwrap_or("");
        if !url.starts_with("https://") {
            return Err(format!("autonomous research source {source_id} has a non-HTTPS or missing URL"));
        }
        let decision = source.get("screening").and_then(|value| value.get("decision")).and_then(Value::as_str)
            .ok_or_else(|| format!("source {source_id} omits its screening decision"))?;
        if !["INCLUDE", "EXCLUDE", "UNCLEAR"].contains(&decision) {
            return Err(format!("source {source_id} has an unsupported screening decision"));
        }
        source_decisions.insert(source_id.to_string(), decision.to_string());

        let text_digest = source.get("analysis_text_sha256").and_then(Value::as_str)
            .ok_or_else(|| format!("source {source_id} omits exact analysis-text digest"))?;
        if !is_lower_hex_sha256(text_digest) {
            return Err(format!("source {source_id} has an invalid analysis-text digest"));
        }
        if !["EXACT_TRUNCATED_TEXT_SENT_TO_LOCAL_MODEL", "EXACT_WINDOWED_TEXT_SENT_TO_LOCAL_MODEL"]
            .contains(&source.get("analysis_text_hash_scope").and_then(Value::as_str).unwrap_or("")) {
            return Err(format!("source {source_id} has an unknown model-text digest scope"));
        }
        let analysis_chars = source.get("analysis_text_chars").and_then(Value::as_u64)
            .ok_or_else(|| format!("source {source_id} omits the analysis-text character count"))?;
        if source.get("analysis_text_hash_scope").and_then(Value::as_str)
            == Some("EXACT_WINDOWED_TEXT_SENT_TO_LOCAL_MODEL") {
            let source_chars = source.get("source_document_chars_available").and_then(Value::as_u64)
                .ok_or_else(|| format!("source {source_id} omits source_document_chars_available"))?;
            let window_count = source.get("analysis_window_count").and_then(Value::as_u64)
                .ok_or_else(|| format!("source {source_id} omits analysis_window_count"))?;
            let coverage = source.get("analysis_text_coverage_ratio").and_then(Value::as_f64)
                .ok_or_else(|| format!("source {source_id} omits analysis_text_coverage_ratio"))?;
            if window_count > 6 || coverage < 0.0 || coverage > 1.0
                || (source_chars == 0 && (window_count != 0 || analysis_chars != 0 || coverage != 0.0))
                || (source_chars > 0 && (window_count == 0 || analysis_chars == 0 || coverage <= 0.0)) {
                return Err(format!("source {source_id} has inconsistent text-window coverage metadata"));
            }
        }

        let rights = source.get("rights_verification").ok_or_else(|| format!("source {source_id} omits rights verification state"))?;
        let rights_status = rights.get("status").and_then(Value::as_str).unwrap_or("");
        let basis = source.get("analysis_text_basis").and_then(Value::as_str).unwrap_or("");
        if basis == "LICENSE_VERIFIED_FULL_TEXT" {
            full_text_count += 1;
            if rights_status != "FULL_TEXT_ACQUIRED_REUSE_LICENSE_VERIFIED"
                || rights.get("commercial_reuse_allowed").and_then(Value::as_bool) != Some(true) {
                return Err(format!("source {source_id} uses full text without an explicit allowlisted reuse-rights result"));
            }
            let license = rights.get("license_id").and_then(Value::as_str).unwrap_or("");
            if !["CC-BY-2.0", "CC-BY-3.0", "CC-BY-4.0", "CC-BY-SA-3.0", "CC-BY-SA-4.0", "CC0-1.0"].contains(&license) {
                return Err(format!("source {source_id} full text has a non-allowlisted reuse licence"));
            }
            for key in ["artifact_sha256", "extracted_text_sha256", "retained_text_sha256"] {
                let digest = rights.get(key).and_then(Value::as_str)
                    .ok_or_else(|| format!("source {source_id} full-text provenance omits {key}"))?;
                if !is_lower_hex_sha256(digest) {
                    return Err(format!("source {source_id} full-text provenance has an invalid {key}"));
                }
            }
            for key in ["source_xml_artifact_path", "retained_text_path"] {
                let path = rights.get(key).and_then(Value::as_str)
                    .ok_or_else(|| format!("source {source_id} full-text provenance omits {key}"))?;
                if !path.starts_with(".mizan/research-source-cache/") || path.contains("..") {
                    return Err(format!("source {source_id} full-text path is outside the content-addressed local cache"));
                }
            }
        } else if basis == "HASH_MATCHED_LOCAL_CHUNK_TEXT_UNVERIFIED" {
            if rights_status != "LOCAL_CHUNK_SHA256_MATCH_TEXT_UNVERIFIED" {
                return Err(format!("source {source_id} local corpus text has an inconsistent verification status"));
            }
            if !["CC0-1.0", "PUBLIC-DOMAIN"].contains(&rights.get("license").and_then(Value::as_str).unwrap_or("")) {
                return Err(format!("source {source_id} local corpus text has an unapproved reuse basis"));
            }
            if !["TRANSCRIPTION_UNVERIFIED", "TRANSCRIPTION_NOT_VERIFIED", "OCR_UNVERIFIED"]
                .contains(&rights.get("text_verification_status").and_then(Value::as_str).unwrap_or("")) {
                return Err(format!("source {source_id} local corpus text was incorrectly promoted from UNVERIFIED"));
            }
            let chunk_id = source.get("local_chunk_id").and_then(Value::as_str).unwrap_or("");
            let chunk_sha = source.get("local_chunk_sha256").and_then(Value::as_str).unwrap_or("");
            if !is_lower_hex_sha256(chunk_id) || !is_lower_hex_sha256(chunk_sha) {
                return Err(format!("source {source_id} local corpus provenance omits the actual ledger chunk ID or content hash"));
            }
            if source.get("local_corpus_epistemic_status").and_then(Value::as_str) != Some("INGESTED_UNVERIFIED") {
                return Err(format!("source {source_id} local corpus epistemic status was incorrectly upgraded"));
            }
            if source.get("page_or_folio").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none() {
                return Err(format!("source {source_id} local corpus source lacks page/folio provenance"));
            }
        } else if basis != "ABSTRACT_OR_METADATA_ONLY" {
            return Err(format!("source {source_id} uses an unknown analysis text basis"));
        }
        if source.get("source_authentication_status").and_then(Value::as_str)
            != Some("NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN") {
            return Err(format!("source {source_id} contains an unsupported source-authentication claim"));
        }
        let linked = source.get("finding_ids").and_then(Value::as_array)
            .ok_or_else(|| format!("source {source_id} omits finding_ids"))?;
        let linked_ids = linked.iter().filter_map(Value::as_str).map(str::to_string).collect::<std::collections::BTreeSet<_>>();
        if linked_ids.len() != linked.len() {
            return Err(format!("source {source_id} has duplicate finding IDs"));
        }
        source_findings.insert(source_id.to_string(), linked_ids);
    }
    if read_count("full_text_count_rights_verified")? != full_text_count {
        return Err("rights-verified full-text count does not match per-source provenance".into());
    }

    let findings = report.get("findings").and_then(Value::as_array).ok_or("autonomous research report requires findings array")?;
    let findings_count = read_count("extracted_finding_count")?;
    if findings_count != findings.len() as u64 {
        return Err("extracted-finding count does not match retained finding records".into());
    }
    if findings.is_empty() {
        if report.get("status").and_then(Value::as_str) != Some("RESEARCH_EXPLORATION_COMPLETED_NO_VERIFIED_SOURCE_FINDINGS") {
            return Err("research run without source-anchored findings has an inconsistent top-level status".into());
        }
    } else if report.get("status").and_then(Value::as_str) != Some("RESEARCH_ANALYSIS_COMPLETED_WITH_SOURCE_EVIDENCE") {
        return Err("research run with source-anchored findings has an inconsistent top-level status".into());
    }
    let mut finding_ids = std::collections::BTreeMap::<String, String>::new();
    for finding in findings {
        let source_id = finding.get("source_id").and_then(Value::as_str).ok_or("finding omits source_id")?;
        if source_decisions.get(source_id).map(String::as_str) != Some("INCLUDE") {
            return Err(format!("finding references a source that was not screened INCLUDE: {source_id}"));
        }
        let finding_id = finding.get("finding_id").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
            .ok_or("finding omits finding_id")?;
        if finding_ids.insert(finding_id.to_string(), source_id.to_string()).is_some() {
            return Err(format!("autonomous research report has duplicate finding ID {finding_id}"));
        }
        if !source_findings.get(source_id).is_some_and(|ids| ids.contains(finding_id)) {
            return Err(format!("finding {finding_id} is not bound from its source record"));
        }
        let relation = finding.get("relation_to_question").and_then(Value::as_str).unwrap_or("");
        if !["SUPPORTS", "REFUTES", "INCONCLUSIVE"].contains(&relation) {
            return Err(format!("finding {finding_id} has an invalid relation to the question"));
        }
        let claim = finding.get("claim").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
            .ok_or_else(|| format!("finding {finding_id} has no claim text"))?;
        let _ = claim;
        let quote = finding.get("quote").and_then(Value::as_str).unwrap_or("");
        if quote.split_whitespace().count() == 0 || quote.split_whitespace().count() > 25 {
            return Err("finding quote must contain 1..=25 words".into());
        }
        let quote_digest = format!("{:x}", Sha256::digest(quote.as_bytes()));
        if finding.get("quote_sha256").and_then(Value::as_str) != Some(quote_digest.as_str()) {
            return Err("finding quote SHA-256 mismatch".into());
        }
    }
    for (source_id, linked_ids) in &source_findings {
        for finding_id in linked_ids {
            if finding_ids.get(finding_id).map(String::as_str) != Some(source_id.as_str()) {
                return Err(format!("source {source_id} claims an unknown or mismatched finding ID {finding_id}"));
            }
        }
    }

    let synthesis = report.get("synthesis").ok_or("autonomous research report requires synthesis")?;
    let hypotheses = synthesis.get("hypotheses").and_then(Value::as_array).ok_or("synthesis requires hypotheses array")?;
    let mut hypothesis_ids = std::collections::BTreeSet::new();
    for hypothesis in hypotheses {
        let hypothesis_id = hypothesis.get("hypothesis_id").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
            .ok_or("synthesis hypothesis omits hypothesis_id")?;
        if !hypothesis_ids.insert(hypothesis_id.to_string()) {
            return Err(format!("synthesis has duplicate hypothesis ID {hypothesis_id}"));
        }
        for (field, expected_relation) in [("supporting_finding_ids", "SUPPORTS"), ("refuting_finding_ids", "REFUTES")] {
            let ids = hypothesis.get(field).and_then(Value::as_array).ok_or_else(|| format!("hypothesis {hypothesis_id} omits {field}"))?;
            let mut seen = std::collections::BTreeSet::new();
            for value in ids {
                let finding_id = value.as_str().ok_or_else(|| format!("hypothesis {hypothesis_id} has a malformed finding ID"))?;
                if !seen.insert(finding_id.to_string()) {
                    return Err(format!("hypothesis {hypothesis_id} repeats finding ID {finding_id}"));
                }
                if finding_ids.get(finding_id).is_none() {
                    return Err(format!("hypothesis {hypothesis_id} refers to unknown finding ID {finding_id}"));
                }
                let finding = findings.iter().find(|item| item["finding_id"].as_str() == Some(finding_id)).unwrap();
                if finding.get("relation_to_question").and_then(Value::as_str) != Some(expected_relation) {
                    return Err(format!("hypothesis {hypothesis_id} assigns finding {finding_id} to the wrong evidence relation"));
                }
            }
        }
    }
    let falsification = synthesis.get("falsification_tests").and_then(Value::as_array).ok_or("synthesis requires falsification_tests array")?;
    let mut test_ids = std::collections::BTreeSet::new();
    for test in falsification {
        let test_id = test.get("test_id").and_then(Value::as_str).filter(|value| !value.trim().is_empty())
            .ok_or("falsification test omits test_id")?;
        if !test_ids.insert(test_id.to_string()) {
            return Err(format!("synthesis has duplicate falsification test ID {test_id}"));
        }
        if test.get("execution_status").and_then(Value::as_str) != Some("PROPOSED_NOT_EXECUTED") {
            return Err("falsification test is incorrectly represented as executed".into());
        }
        let hypothesis_id = test.get("hypothesis_id").and_then(Value::as_str).unwrap_or("");
        if !hypothesis_ids.contains(hypothesis_id) {
            return Err(format!("falsification test {test_id} references an unknown hypothesis"));
        }
    }
    if read_count("falsification_tests_proposed")? != falsification.len() as u64
        || read_count("falsification_tests_executed")? != 0 {
        return Err("falsification test execution accounting is inconsistent".into());
    }

    let provider_provenance = report.get("provider_provenance").and_then(Value::as_array)
        .ok_or("autonomous research report requires provider_provenance array")?;
    for provider in provider_provenance {
        let name = provider.get("provider").and_then(Value::as_str).unwrap_or("");
        if !["CROSSREF", "EUROPE_PMC", "ARXIV"].contains(&name) {
            return Err("autonomous research report contains an unsupported provider identity".into());
        }
        let expected_digest = if name == "ARXIV" {
            provider.get("response_sha256").and_then(Value::as_str)
        } else {
            provider.get("response_sha256").and_then(Value::as_str)
        }.ok_or_else(|| format!("{name} provenance omits the provider response digest"))?;
        if !is_lower_hex_sha256(expected_digest)
            || provider.get("provider_response_sha256_retained").and_then(Value::as_str) != Some(expected_digest) {
            return Err(format!("{name} provider response digest was not retained consistently"));
        }
        let bytes_key = if name == "ARXIV" { "response_bytes" } else { "response_bytes" };
        let response_bytes = provider.get(bytes_key).and_then(Value::as_u64)
            .ok_or_else(|| format!("{name} provider response byte count is missing"))?;
        if provider.get("provider_response_bytes_retained").and_then(Value::as_u64) != Some(response_bytes) {
            return Err(format!("{name} raw provider response byte count does not match retained bytes"));
        }
        let path = provider.get("provider_response_artifact_path").and_then(Value::as_str)
            .ok_or_else(|| format!("{name} raw provider response path is missing"))?;
        if !path.starts_with(".mizan/research-provider-responses/") || path.contains("..") {
            return Err(format!("{name} raw provider response is outside the content-addressed cache"));
        }
    }

    let formalization = report.get("mathematical_formalization")
        .ok_or("autonomous research report requires mathematical_formalization state")?;
    let formal_status = formalization.get("status").and_then(Value::as_str).unwrap_or("");
    if ![
        "NO_FORMALIZABLE_CANDIDATE_PROPOSED", "FORMAL_PROOF_SEARCH_COMPLETED",
        "FORMAL_PROOF_SEARCH_EXHAUSTED", "FORMAL_PROOF_SEARCH_PARTIAL_OR_UNKNOWN", "UNKNOWN",
    ].contains(&formal_status) {
        return Err("mathematical formalization has an unsupported status".into());
    }
    let formal_results = formalization.get("results").and_then(Value::as_array)
        .ok_or("mathematical formalization requires results array")?;
    if formal_results.len() > 2 {
        return Err("mathematical formalization exceeded the two-proposition run limit".into());
    }
    let actual_proven = formal_results.iter().filter(|row| row.get("status").and_then(Value::as_str) == Some("FORMALLY_PROVEN")).count() as u64;
    if formalization.get("formally_proven_count").and_then(Value::as_u64).unwrap_or(0) != actual_proven {
        return Err("formal proof count does not match exact proposition results".into());
    }
    for row in formal_results {
        let status = row.get("status").and_then(Value::as_str).unwrap_or("");
        if !["FORMALLY_PROVEN", "PROOF_SEARCH_EXHAUSTED", "UNKNOWN"].contains(&status) {
            return Err("mathematical formalization contains an unsupported per-proposition status".into());
        }
        if status == "FORMALLY_PROVEN" {
            let digest = row.get("generated_lean_sha256").and_then(Value::as_str).unwrap_or("");
            if !is_lower_hex_sha256(digest) {
                return Err("FORMALLY_PROVEN proposition omits its generated Lean source digest".into());
            }
            if row.get("novelty_status").and_then(Value::as_str)
                != Some("NOT_ESTABLISHED_LIBRARY_OR_LITERATURE_NOVELTY_NOT_CHECKED") {
                return Err("formal proof status is incorrectly represented as a novelty claim".into());
            }
        }
    }

    if report.get("human_readable_report").and_then(Value::as_str).filter(|value| !value.trim().is_empty()).is_none() {
        return Err("autonomous research report omits its human-readable report".into());
    }
    let report_digest = report.get("report_sha256").and_then(Value::as_str).ok_or("autonomous research report requires report_sha256")?;
    if !is_lower_hex_sha256(report_digest) {
        return Err("autonomous research report_sha256 is malformed".into());
    }
    let mut digest_body = report.clone();
    digest_body.as_object_mut().ok_or("autonomous research report must be an object")?.remove("report_sha256");
    let calculated = format!("{:x}", Sha256::digest(
        &serde_json::to_vec(&digest_body).map_err(|error| format!("cannot canonicalize autonomous report: {error}"))?
    ));
    if calculated != report_digest {
        return Err("autonomous research report SHA-256 mismatch".into());
    }
    reject_autonomous_legacy_approval_fields(&report)?;
    let dossier_input = report.get("dossier_input").ok_or("autonomous research report omits dossier_input")?;
    if !dossier_input.is_object() {
        return Err("autonomous research dossier_input must be an object".into());
    }
    if !dossier_input.as_object().unwrap().is_empty() && hypotheses.is_empty() {
        return Err("dossier_input exists but synthesis has no hypotheses".into());
    }
    Ok(report)
}


fn resolve_mizan_research_cache_file(
    engine_dir: &std::path::Path,
    relative_path: &str,
    expected_prefix: &str,
) -> Result<std::path::PathBuf, String> {
    if !relative_path.starts_with(expected_prefix) {
        return Err(format!("research artifact path is outside the expected cache: {relative_path}"));
    }
    let relative = std::path::Path::new(relative_path);
    if relative.is_absolute() || relative.components().any(|component| {
        matches!(component, std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_))
    }) {
        return Err(format!("research artifact path is not a safe relative path: {relative_path}"));
    }
    let root = engine_dir.canonicalize()
        .map_err(|error| format!("cannot canonicalize MIZAN engine root: {error}"))?;
    let path = engine_dir.join(relative).canonicalize()
        .map_err(|error| format!("research artifact is missing from the local cache ({relative_path}): {error}"))?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(format!("research artifact resolves outside the MIZAN engine root: {relative_path}"));
    }
    Ok(path)
}

fn verify_mizan_research_artifact_bytes(
    engine_dir: &std::path::Path,
    relative_path: &str,
    expected_prefix: &str,
    expected_sha256: &str,
    expected_bytes: Option<u64>,
    maximum_bytes: u64,
) -> Result<(), String> {
    if !is_lower_hex_sha256(expected_sha256) {
        return Err(format!("research artifact has an invalid expected SHA-256: {relative_path}"));
    }
    let path = resolve_mizan_research_cache_file(engine_dir, relative_path, expected_prefix)?;
    let metadata = std::fs::metadata(&path)
        .map_err(|error| format!("cannot stat research artifact {relative_path}: {error}"))?;
    if metadata.len() == 0 || metadata.len() > maximum_bytes {
        return Err(format!("research artifact size is invalid: {relative_path}"));
    }
    if expected_bytes.is_some_and(|value| value != metadata.len()) {
        return Err(format!("research artifact byte count mismatch: {relative_path}"));
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| format!("cannot read research artifact {relative_path}: {error}"))?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if actual != expected_sha256 {
        return Err(format!("research artifact SHA-256 mismatch: {relative_path}"));
    }
    Ok(())
}

fn verify_autonomous_research_artifacts(
    engine_dir: &std::path::Path,
    ledger: &Ledger,
    report: &Value,
) -> Result<(), String> {
    let providers = report.get("provider_provenance").and_then(Value::as_array)
        .ok_or("autonomous research report omits provider provenance")?;
    for provider in providers {
        let name = provider.get("provider").and_then(Value::as_str).unwrap_or("UNKNOWN");
        let path = provider.get("provider_response_artifact_path").and_then(Value::as_str)
            .ok_or_else(|| format!("{name} provider response artifact path is missing"))?;
        let digest = provider.get("response_sha256").and_then(Value::as_str)
            .ok_or_else(|| format!("{name} provider response digest is missing"))?;
        let bytes = provider.get("response_bytes").and_then(Value::as_u64)
            .ok_or_else(|| format!("{name} provider response byte count is missing"))?;
        verify_mizan_research_artifact_bytes(
            engine_dir, path, ".mizan/research-provider-responses/", digest, Some(bytes), 2 * 1024 * 1024
        )?;
    }

    let sources = report.get("sources").and_then(Value::as_array)
        .ok_or("autonomous research report omits sources")?;
    for source in sources {
        let source_id = source.get("source_id").and_then(Value::as_str).unwrap_or("UNKNOWN");
        let rights = source.get("rights_verification").ok_or_else(|| format!("source {source_id} omits rights verification"))?;
        if source.get("analysis_text_basis").and_then(Value::as_str) == Some("HASH_MATCHED_LOCAL_CHUNK_TEXT_UNVERIFIED") {
            let chunk_id = source.get("local_chunk_id").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its local ledger chunk ID"))?;
            let chunk_sha = source.get("local_chunk_sha256").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its local ledger chunk hash"))?;
            let page = source.get("page_or_folio").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its local ledger page/folio"))?;
            ledger.verify_unverified_knowledge_chunk(chunk_id, source_id, page, chunk_sha)?;
        }
        if rights.get("status").and_then(Value::as_str) == Some("FULL_TEXT_ACQUIRED_REUSE_LICENSE_VERIFIED") {
            let xml_path = rights.get("source_xml_artifact_path").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its original JATS artifact path"))?;
            let xml_digest = rights.get("artifact_sha256").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its original JATS digest"))?;
            verify_mizan_research_artifact_bytes(
                engine_dir, xml_path, ".mizan/research-source-cache/", xml_digest, None, 32 * 1024 * 1024
            )?;
            let text_path = rights.get("retained_text_path").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its retained extracted-text path"))?;
            let text_digest = rights.get("retained_text_sha256").and_then(Value::as_str)
                .ok_or_else(|| format!("source {source_id} omits its retained extracted-text digest"))?;
            let text_bytes = rights.get("retained_text_bytes").and_then(Value::as_u64)
                .ok_or_else(|| format!("source {source_id} omits its retained extracted-text byte count"))?;
            if rights.get("extracted_text_sha256").and_then(Value::as_str) != Some(text_digest) {
                return Err(format!("source {source_id} retained extracted text is not bound to the original JATS extraction hash"));
            }
            verify_mizan_research_artifact_bytes(
                engine_dir, text_path, ".mizan/research-source-cache/", text_digest, Some(text_bytes), 64 * 1024 * 1024
            )?;
        }
    }
    Ok(())
}

fn run_autonomous_research(
    engine_dir: &std::path::Path,
    question: &str,
    domain: &str,
    provider: &str,
    limit: usize,
    offline: bool,
    output_path: &std::path::Path,
    ledger: &mut Ledger,
) -> Result<(String, Value), String> {
    if !(1..=25).contains(&limit) {
        return Err("research source limit must be from 1 to 25".into());
    }
    if !["auto", "both", "crossref", "europe-pmc", "offline"].contains(&provider) {
        return Err("research provider must be auto, both, crossref, europe-pmc, or offline".into());
    }
    let normalized_question = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized_question.chars().count() < 8 || normalized_question.chars().count() > 1200 {
        return Err("research question must contain 8..=1200 non-whitespace characters".into());
    }
    let selected_domain = domain.trim().to_ascii_lowercase();
    let allowed_domains = [
        "auto", "mathematics", "medicine", "pharmacy", "biology", "chemistry",
        "physics", "computer_science", "engineering", "earth_sciences",
        "social_sciences", "general_science", "islamic_medicine",
        "traditional_medicine", "acupuncture", "other",
    ];
    if !allowed_domains.contains(&selected_domain.as_str()) {
        return Err("unsupported research domain ID".into());
    }
    if env::var_os("MIZAN_LOCAL_MODEL").is_none() {
        return Err("MIZAN_LOCAL_MODEL is required; MIZAN does not fall back to cloud inference".into());
    }
    let script = engine_dir.join("scripts/mizan-autonomous-research.py");
    if !script.is_file() {
        return Err(format!("autonomous research orchestrator is missing: {}", script.display()));
    }
    if output_path.exists() {
        return Err(format!("research output already exists; refusing to overwrite {}", output_path.display()));
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| format!("system clock is before UNIX epoch: {error}"))?.as_nanos();
    let staging = env::temp_dir().join(format!("mizan-autonomous-research-{}-{nonce}", process::id()));
    std::fs::create_dir(&staging).map_err(|error| format!("cannot create research staging directory: {error}"))?;
    let staged_report = staging.join("research-report.json");

    let result = (|| {
        let interpreter = env::var_os("MIZAN_PYTHON").unwrap_or_else(|| "python3".into());
        let mut command = process::Command::new(&interpreter);
        command.arg(&script)
            .arg("--question").arg(&normalized_question)
            .arg("--domain").arg(&selected_domain)
            .arg("--provider").arg(provider)
            .arg("--limit").arg(limit.to_string())
            .arg("--engine-dir").arg(engine_dir)
            .arg("--output").arg(&staged_report);
        if offline || provider == "offline" { command.arg("--offline"); }
        if let Some(model) = env::var_os("MIZAN_LOCAL_MODEL") { command.arg("--model").arg(model); }
        if let Some(url) = env::var_os("MIZAN_OLLAMA_URL") { command.arg("--ollama-url").arg(url); }
        let output = command.output().map_err(|error| format!("cannot execute MIZAN local research orchestrator: {error}"))?;
        if !output.status.success() {
            return Err(format!("MIZAN autonomous research run failed: {}", String::from_utf8_lossy(&output.stderr).trim()));
        }
        let metadata = std::fs::metadata(&staged_report).map_err(|error| format!("research orchestrator produced no report: {error}"))?;
        if metadata.len() > 8 * 1024 * 1024 {
            return Err("autonomous research report exceeds the 8 MiB intake limit".into());
        }
        let raw_report = std::fs::read_to_string(&staged_report)
            .map_err(|error| format!("cannot read staged autonomous research report: {error}"))?;
        let mut report = validate_autonomous_research_report(&raw_report, &normalized_question, &selected_domain)?;
        verify_autonomous_research_artifacts(engine_dir, ledger, &report)?;
        let dossier_input_value = report.get("dossier_input").cloned().unwrap_or(Value::Null);
        if dossier_input_value.as_object().is_some_and(|object| !object.is_empty()) {
            let dossier_input: ResearchDossierInput = serde_json::from_value(dossier_input_value)
                .map_err(|error| format!("autonomous ResearchDossierInput rejected: {error}"))?;
            let dossier = ResearchDossier::build(dossier_input)
                .map_err(|error| format!("autonomous ResearchDossier construction failed: {error}"))?;
            let dossier_id = dossier.dossier_id.clone();
            let hypothesis_count = dossier.hypotheses.len();
            let evidence_count = dossier.evidence.len();
            let dossier_record_sha256 = ledger.record_research_dossier(&dossier)
                .map_err(|error| format!("cannot persist autonomous research dossier: {error}"))?;
            let verified_records = ledger.verify_research_dossier_chain()
                .map_err(|error| format!("cannot verify autonomous research dossier chain: {error}"))?;
            report.as_object_mut().unwrap().remove("dossier_input");
            report["research_dossier"] = serde_json::json!({
                "dossier_id":dossier_id,
                "record_sha256":dossier_record_sha256,
                "verified_dossier_records":verified_records,
                "hypothesis_count":hypothesis_count,
                "evidence_count":evidence_count,
                "persistence_status":"APPENDED_AND_CHAIN_VERIFIED"
            });
        } else {
            report.as_object_mut().unwrap().remove("dossier_input");
            report["research_dossier"] = serde_json::json!({
                "persistence_status":"NOT_CREATED_NO_EXPLICIT_HYPOTHESIS",
                "reason":"The run did not produce a grounded hypothesis record. No dossier placeholder was fabricated."
            });
        }
        report.as_object_mut().unwrap().remove("report_sha256");
        let report_digest = format!("{:x}", Sha256::digest(
            &serde_json::to_vec(&report).map_err(|error| format!("cannot serialize autonomous report: {error}"))?
        ));
        report["report_sha256"] = serde_json::json!(report_digest);
        let output_bytes = serde_json::to_vec_pretty(&report)
            .map_err(|error| format!("cannot serialize autonomous research artifact: {error}"))?;
        let artifact_digest = format!("{:x}", Sha256::digest(&output_bytes));
        std::fs::create_dir_all(output_path.parent().unwrap_or_else(|| std::path::Path::new(".")))
            .map_err(|error| format!("cannot create research artifact directory: {error}"))?;
        let claim = capability_assurance::CapabilityClaim {
            schema_version: capability_assurance::ASSURANCE_SCHEMA_VERSION,
            capability_id:"mizan-autonomous-research-run-v1".into(),
            domain:selected_domain.clone(),
            declared_scope:"Local-model, cross-disciplinary literature discovery, source screening, exact-quote-grounded extraction, hypothesis synthesis, falsification-test proposal, and append-only research dossier persistence.".into(),
            supported:true,
            formalization_status:capability_assurance::FormalizationStatus::Unknown,
            required_obligations:capability_assurance::Obligation::ALL.to_vec(),
            evidence:vec![
                capability_assurance::EvidenceRecord {
                    evidence_id:"autonomous-research-report-contract".into(),
                    obligation:capability_assurance::Obligation::ScopeBoundary,
                    status:capability_assurance::EvidenceStatus::Verified,
                    test_id:Some("mizan-autonomous-research-report-validator-v1".into()),
                    artifact_sha256:Some(artifact_digest.clone()),
                    environment_id:None,reproduced:true,
                    notes:"The run artifact passed schema, source identity, exact-quote digest, execution-boundary, and report-integrity validation.".into()
                },
                capability_assurance::EvidenceRecord {
                    evidence_id:"autonomous-research-local-model-execution".into(),
                    obligation:capability_assurance::Obligation::OperationalAcceptance,
                    status:capability_assurance::EvidenceStatus::Incomplete,
                    test_id:Some("mizan-local-model-research-run-v1".into()),
                    artifact_sha256:Some(artifact_digest.clone()),
                    environment_id:None,reproduced:false,
                    notes:"A local model executed the declared research stages. Scientific truth, retrieval exhaustiveness, model calibration, and independent result reproduction remain unverified.".into()
                },
                capability_assurance::EvidenceRecord {
                    evidence_id:"autonomous-research-formalization".into(),
                    obligation:capability_assurance::Obligation::FormalizationBoundary,
                    status:capability_assurance::EvidenceStatus::Unknown,
                    test_id:None,artifact_sha256:None,environment_id:None,reproduced:false,
                    notes:"This general research run does not formally prove empirical or scientific claims. Existing Lean capabilities remain separate and bounded.".into()
                },
                capability_assurance::EvidenceRecord {
                    evidence_id:"autonomous-research-runtime".into(),
                    obligation:capability_assurance::Obligation::RuntimeEnforcement,
                    status:capability_assurance::EvidenceStatus::Unknown,
                    test_id:None,artifact_sha256:None,environment_id:None,reproduced:false,
                    notes:"Runtime isolation of the local inference server and every domain-specific computational tool is not established by this report.".into()
                }
            ]
        };
        let (record_sha256, assurance) = artifact_persistence::persist_pipeline_output(
            ledger, output_path, &output_bytes, &claim
        ).map_err(|error| format!("autonomous research artifact/assurance persistence failed: {error}"))?;
        let verified_assurance = ledger.verify_capability_assurance_chain()
            .map_err(|error| format!("cannot verify autonomous research assurance chain: {error}"))?;
        Ok((record_sha256, serde_json::json!({
            "research_report":report,
            "artifact_sha256":artifact_digest,
            "assurance_record_sha256":record_sha256,
            "assurance_status":format!("{:?}", assurance.status),
            "verified_assurance_records":verified_assurance
        })))
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn main() { process::exit(run_cli()); }

fn run_cli() -> i32 {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).unwrap_or("verify");
    if ["help", "--help", "-h"].contains(&command) { print_usage(); return 0; }

    let engine_dir = match resolve_engine_dir() {
        Ok(path) => path,
        Err(error) => { eprintln!("MIZAN project discovery error: {error}"); return 2; }
    };
    let config = match MizanConfig::load(&engine_dir.join("mizan.toml")) {
        Ok(c) => c, Err(e) => { eprintln!("MIZAN configuration error: {e}"); return 2; }
    };
    let database = engine_dir.join(&config.storage.database);
    let mut ledger = match Ledger::open(&database) {
        Ok(l) => l, Err(e) => { eprintln!("MIZAN ledger error: {e}"); return 2; }
    };

    match command {
        "verify" => {
            if args.len() > 1 { eprintln!("verify accepts no positional arguments"); return 2; }
            let report = verify(&config, &engine_dir);
            if let Err(e) = ledger.record_report(&report) { eprintln!("MIZAN persistence error: {e}"); return 2; }
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize report"));
            if report.status.is_proven() { 0 } else { 1 }
        }
        "discover-prove-sequence" => {
            if args.len() != 2 {
                eprintln!("discover-prove-sequence syntax: discover-prove-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a conjecture: {e}"); 1 }
            }
        }
        "explain-sequence" => {
            if args.len() != 2 {
                eprintln!("explain-sequence syntax: explain-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a conjecture: {e}"); 1 }
            }
        }
        "research-sequence" => {
            if args.len() != 3 {
                eprintln!("research-sequence syntax: research-sequence <comma-separated-integer-terms> <artifact.json>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    let artifact = match sequence_artifact::SequenceResearchArtifact::new(candidate.clone(), proof.clone()) {
                        Ok(value) => value, Err(e) => { eprintln!("artifact construction failed: {e}"); return 2; }
                    };
                    if let Err(e) = artifact.write_json(&PathBuf::from(&args[2])) {
                        eprintln!("artifact persistence failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    println!("\nARTIFACT SHA-256: {}", artifact.artifact_sha256);
                    println!("ARTIFACT FILE: {}", args[2]);
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a research artifact: {e}"); 1 }
            }
        }
        "verify-sequence-artifact" => {
            if args.len() != 2 {
                eprintln!("verify-sequence-artifact syntax: verify-sequence-artifact <artifact.json>");
                return 2;
            }
            match sequence_artifact::SequenceResearchArtifact::read_json(&PathBuf::from(&args[1])) {
                Ok(artifact) => {
                    print!("{}", sequence_research_report(&artifact.conjecture, Some(&artifact.proof)));
                    println!("\nARTIFACT INTEGRITY: VERIFIED");
                    println!("ARTIFACT SHA-256: {}", artifact.artifact_sha256);
                    println!("NOTE: integrity verification does not independently reproduce discovery or re-run Lean.");
                    0
                }
                Err(e) => { eprintln!("sequence artifact verification failed: {e}"); 1 }
            }
        }
        "reproduce-sequence-artifact" => {
            if args.len() != 2 {
                eprintln!("reproduce-sequence-artifact syntax: reproduce-sequence-artifact <artifact.json>");
                return 2;
            }
            let artifact = match sequence_artifact::SequenceResearchArtifact::read_json(&PathBuf::from(&args[1])) {
                Ok(value) => value, Err(e) => { eprintln!("artifact validation failed: {e}"); return 1; }
            };
            match sequence_artifact::reproduce(&artifact, &config, &engine_dir) {
                Ok(report) => {
                    println!("{}", serde_json::to_string_pretty(&report).expect("serialize reproduction report"));
                    if report.status == "REPRODUCED" { 0 } else { 1 }
                }
                Err(e) => { eprintln!("research reproduction failed: {e}"); 1 }
            }
        }
        "discover-sequence" => {
            if args.len() != 2 { eprintln!("discover-sequence syntax: discover-sequence <comma-separated-integer-terms>"); return 2; }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(c) => {
                    if let Err(e) = ledger.record_conjecture(&c) { eprintln!("ledger error: {e}"); return 2; }
                    let refuted = c.status == "REFUTED_BY_HOLDOUT";
                    println!("{}", serde_json::to_string_pretty(&c).expect("serialize conjecture"));
                    if refuted { 1 } else { 0 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a research record: {e}"); 1 }
            }
        }
        "candidates" | "history" | "proofs" => {
            let limit = match args.get(1).map(|v| v.parse::<usize>()) {
                None => 20, Some(Ok(n)) if (1..=100).contains(&n) => n,
                _ => { eprintln!("limit must be an integer from 1 to 100"); return 2; }
            };
            if command == "history" {
                match ledger.history(limit) { Ok(runs) => { println!("{}", serde_json::to_string_pretty(&HistoryOutput { count: runs.len(), runs }).unwrap()); 0 },
                    Err(e) => { eprintln!("history query failed: {e}"); 2 } }
            } else if command == "candidates" {
                match ledger.conjectures(limit) { Ok(candidates) => { println!("{}", serde_json::to_string_pretty(&CandidateOutput { count: candidates.len(), candidates }).unwrap()); 0 },
                    Err(e) => { eprintln!("candidate query failed: {e}"); 2 } }
            } else {
                match ledger.sequence_proofs(limit) { Ok(proofs) => { println!("{}", serde_json::to_string_pretty(&SequenceProofOutput { count: proofs.len(), proofs }).unwrap()); 0 },
                    Err(e) => { eprintln!("sequence proof query failed: {e}"); 2 } }
            }
        }
        "corpus-catalog" => {
            if args.len() > 2 {
                eprintln!("corpus-catalog syntax: corpus-catalog [scholar-or-work-query]");
                return 2;
            }
            let catalog_path = engine_dir.join("corpus/islamic_medical_scholars.json");
            let raw = match std::fs::read_to_string(&catalog_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read Islamic medical scholar catalog {}: {error}", catalog_path.display()); return 2; }
            };
            match filter_medical_catalog_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("Islamic medical catalog rejected: {error}"); 1 }
            }
        }
        "is-prime" => {
            if args.len() != 2 { eprintln!("is-prime syntax: is-prime <u64>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid u64 integer: {error}"); return 2; } };
            println!("{}", serde_json::json!({
                "number": value,
                "is_prime": number_theory::is_prime_u64(value),
                "method": "DETERMINISTIC_MILLER_RABIN_U64",
                "domain": "ALL_UNSIGNED_64_BIT_INTEGERS",
                "proof_status": "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF"
            }));
            0
        }
        "number-theory" => {
            if args.len() != 2 { eprintln!("number-theory syntax: number-theory <positive-integer-up-to-1e12>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid positive integer: {error}"); return 2; } };
            match number_theory::analyze_positive_integer(value) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("number-theory analysis refused: {error}"); 2 }
            }
        }
        "arithmetic-functions" => {
            if args.len() != 2 { eprintln!("arithmetic-functions syntax: arithmetic-functions <positive-integer-up-to-1e12>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid positive integer: {error}"); return 2; } };
            match number_theory::analyze_arithmetic_functions(value) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("arithmetic-functions analysis refused: {error}"); 2 }
            }
        }
        "amicable-pairs" => {
            if args.len() != 2 { eprintln!("amicable-pairs syntax: amicable-pairs <limit-2..1000000>"); return 2; }
            let limit = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid amicable-pairs limit: {error}"); return 2; } };
            match number_theory::search_amicable_pairs(limit) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("amicable-pairs search refused: {error}"); 2 }
            }
        }
        "aliquot-sequence" => {
            if !(args.len() == 2 || args.len() == 3) {
                eprintln!("aliquot-sequence syntax: aliquot-sequence <start-up-to-1e12> [max-terms-1..1000]");
                return 2;
            }
            let start = match args[1].parse::<u64>() {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid aliquot-sequence start: {error}"); return 2; }
            };
            let max_terms = match args.get(2).map(|value| value.parse::<usize>()) {
                None => 100,
                Some(Ok(value)) => value,
                Some(Err(error)) => { eprintln!("invalid aliquot-sequence max-terms: {error}"); return 2; }            };
            match number_theory::analyze_aliquot_sequence(start, max_terms) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("aliquot-sequence analysis refused: {error}"); 2 }
            }
        }
        "mathematics-catalog" => {
            if args.len() > 2 { eprintln!("mathematics-catalog syntax: mathematics-catalog [scholar-or-domain-query]"); return 2; }
            let path = engine_dir.join("corpus/mathematics_research_registry.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read mathematics registry {}: {error}", path.display()); return 2; } };
            match registry::filter_mathematics_catalog_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("mathematics registry rejected: {error}"); 1 }
            }
        }
        "disease-research-create" => {
            if args.len() != 2 { eprintln!("disease-research-create syntax: disease-research-create <disease-id>"); return 2; }
            let path = engine_dir.join("corpus/disease_research_targets.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read disease registry {}: {error}", path.display()); return 2; } };
            let input = match registry::build_disease_research_input(&raw, &args[1]) {
                Ok(value) => value, Err(error) => { eprintln!("disease research starter rejected: {error}"); return 1; }
            };
            let dossier = match ResearchDossier::build(input) {
                Ok(value) => value, Err(error) => { eprintln!("disease research dossier rejected: {error}"); return 1; }
            };
            let record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value, Err(error) => { eprintln!("disease research dossier persistence failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "RESEARCH_STARTER_CREATED_NO_EVIDENCE",
                "disease_id": args[1],
                "dossier": dossier,
                "record_sha256": record_sha256,
                "execution_boundary": "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION",
                "no_clinical_recommendation": true
            })).expect("serialize disease research starter"));
            0
        }
        "drug-discovery-prioritize" => {
            if args.len() != 2 {
                eprintln!("drug-discovery-prioritize syntax: drug-discovery-prioritize <assay-dataset.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read drug-discovery assay dataset {}: {error}", args[1]); return 2; }
            };
            let triage_report = match drug_discovery::prioritize_assay_candidates_json(&input_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery assay triage rejected: {error}"); return 1; }
            };
            let dossier = match drug_discovery::build_research_dossier(&triage_report) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery research dossier rejected: {error}"); return 1; }
            };
            let dossier_record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery dossier ledger append failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "DRUG_DISCOVERY_ASSAY_TRIAGE_RECORDED",
                "triage_report": triage_report,
                "dossier": dossier,
                "dossier_record_sha256": dossier_record_sha256,
                "execution_boundary": dossier.execution_boundary.clone(),
                "physical_intervention_executed_by_mizan": false,
                "clinical_recommendation_generated": false
            })).expect("serialize drug-discovery triage output"));
            0
        }
        "drug-discovery-integrate" => {
            if args.len() != 2 {
                eprintln!("drug-discovery-integrate syntax: drug-discovery-integrate <computed-report.json>");
                return 2;
            }
            let report_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read molecular-discovery report {}: {error}", args[1]); return 2; }
            };
            let report: serde_json::Value = match serde_json::from_str(&report_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid molecular-discovery report JSON: {error}"); return 2; }
            };
            let dossier = match molecular_discovery::build_research_dossier(&report) {
                Ok(value) => value,
                Err(error) => { eprintln!("molecular-discovery report rejected: {error}"); return 1; }
            };
            let dossier_record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("molecular-discovery dossier ledger append failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "COMPUTATIONAL_DISCOVERY_DOSSIER_RECORDED",
                "disease_id": "adult-glioblastoma",
                "candidate_id": dossier.drug_development.as_ref().map(|plan| plan.candidate_id.clone()),
                "dossier": dossier,
                "dossier_record_sha256": dossier_record_sha256,
                "execution_boundary": dossier.execution_boundary.clone(),
                "physical_intervention_executed_by_mizan": false
            })).expect("serialize computational discovery integration output"));
            0
        }
        "clinical-evidence-assess" => {
            if args.len() != 2 {
                eprintln!("clinical-evidence-assess syntax: clinical-evidence-assess <records.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical evidence intake {}: {error}", args[1]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_evidence::assess_clinical_evidence_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical evidence intake rejected: {error}"); 1 }
            }
        }
        "clinical-rob2-validate" => {
            if args.len() != 2 { eprintln!("clinical-rob2-validate syntax: clinical-rob2-validate <assessment.json>"); return 2; }
            let input_raw = match std::fs::read_to_string(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read RoB 2 assessment {}: {e}", args[1]); return 2; } };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) { Ok(v) => v, Err(e) => { eprintln!("cannot read disease/target/source registry {}: {e}", registry_path.display()); return 2; } };
            match clinical_risk_of_bias::validate_rob2_assessment_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("RoB 2 worksheet rejected: {error}"); 1 }
            }
        }
        "clinical-grade-validate" => {
            if args.len() != 2 { eprintln!("clinical-grade-validate syntax: clinical-grade-validate <assessment.json>"); return 2; }
            let input_raw = match std::fs::read_to_string(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read GRADE assessment {}: {e}", args[1]); return 2; } };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) { Ok(v) => v, Err(e) => { eprintln!("cannot read disease/target/source registry {}: {e}", registry_path.display()); return 2; } };
            match clinical_grade::validate_grade_outcome_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("GRADE outcome profile rejected: {error}"); 1 }
            }
        }
        "clinical-grade-derive" => {
            if args.len() != 3 {
                eprintln!("clinical-grade-derive syntax: clinical-grade-derive <assessment.json> <verified-source-reports.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read GRADE assessment {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_grade::derive_grade_certainty_json(
                &input_raw, &registry_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("GRADE certainty derivation rejected: {error}"); 1 }
            }
        }
        "clinical-robins-i-validate" => {
            if args.len() != 3 {
                eprintln!("clinical-robins-i-validate syntax: clinical-robins-i-validate <assessment.json> <registry.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read ROBINS-I assessment {}: {error}", args[1]); return 2; }
            };
            let registry_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read ROBINS-I registry {}: {error}", args[2]); return 2; }
            };
            match clinical_robins_i::validate_robins_i_assessment_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("ROBINS-I assessment rejected: {error}"); 1 }
            }
        }
        "clinical-appraisal-bind-verify" => {
            if args.len() != 5 {
                eprintln!("clinical-appraisal-bind-verify syntax: clinical-appraisal-bind-verify <AUTO|ROB_2|ROBINS_I|GRADE> <assessment.json> <registry.json> <verified-source-reports.json>");
                return 2;
            }
            let assessment_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical assessment {}: {error}", args[2]); return 2; }
            };
            let registry_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", args[3]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[4]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[4]); return 2; }
            };
            match clinical_evidence_binding::validate_and_bind_appraisal_json(
                &args[1], &assessment_raw, &registry_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical appraisal/evidence binding rejected: {error}"); 1 }
            }
        }
        "research-methodology" => {
            if args.len() != 2 {
                eprintln!("research-methodology syntax: research-methodology <research-input.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research methodology input {}: {error}", args[1]); return 2; }
            };
            match research_methodology::evaluate_research_methodology_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("research methodology evaluation rejected: {error}"); 1 }
            }
        }
        "causal-review" => {
            if args.len() != 2 {
                eprintln!("causal-review syntax: causal-review <causal-model.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read causal model {}: {error}", args[1]); return 2; }
            };
            match causal_review::review_causal_structure_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("causal structure review rejected: {error}"); 1 }
            }
        }
        "research-run" => {
            if !(args.len() >= 4 && args.len() <= 7) {
                eprintln!("research-run syntax: research-run <question> <domain|auto> <output.json> [provider] [max-sources] [offline]");
                return 2;
            }
            let provider = args.get(4).map(String::as_str).unwrap_or("auto");
            let limit = match args.get(5).map(|value| value.parse::<usize>()) {
                None => 10,
                Some(Ok(value)) => value,
                Some(Err(error)) => { eprintln!("invalid research source limit: {error}"); return 2; }
            };
            let offline = match args.get(6).map(String::as_str) {
                None => false,
                Some("offline") => true,
                Some("online") => false,
                Some(_) => { eprintln!("the final research-run argument must be offline or online"); return 2; }
            };
            match run_autonomous_research(
                &engine_dir, &args[1], &args[2], provider, limit, offline,
                &PathBuf::from(&args[3]), &mut ledger
            ) {
                Ok((_assurance_record, result)) => {
                    println!("{}", serde_json::to_string_pretty(&result).expect("serialize autonomous research result"));
                    0
                }
                Err(error) => { eprintln!("MIZAN autonomous research run failed: {error}"); 1 }
            }
        }
        "clinical-source-discover" => {
            if !(args.len() == 4 || args.len() == 5 || args.len() == 6) {
                eprintln!("clinical-source-discover syntax: clinical-source-discover <europe-pmc|crossref> <query> <output.json> [page] [page-size]");
                return 2;
            }
            let page = match args.get(4).map(|value| value.parse::<u32>()) {
                None => 1,
                Some(Ok(value)) => value,
                Some(Err(error)) => { eprintln!("invalid discovery page: {error}"); return 2; }
            };
            let page_size = match args.get(5).map(|value| value.parse::<u32>()) {
                None => 25,
                Some(Ok(value)) => value,
                Some(Err(error)) => { eprintln!("invalid discovery page-size: {error}"); return 2; }
            };
            let report = match run_clinical_source_discovery(&engine_dir, &args[1], &args[2], page, page_size) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical source discovery rejected: {error}"); return 1; }
            };
            let response_digest = report["provider_response_sha256"].as_str().unwrap_or("UNAVAILABLE");
            let response_bytes = report["provider_response_bytes"].as_u64().unwrap_or(0);
            let status = report["status"].as_str().unwrap_or("UNKNOWN");
            let artifact = serde_json::json!({
                "schema_id":"MIZAN-CLINICAL-SOURCE-DISCOVERY-ARTIFACT-v1",
                "schema_version":1,
                "status":status,
                "provider":report["provider"],
                "query":report["query"],
                "provider_report":report,
                "verification":{
                    "provider_response_integrity":"RAW_BYTES_SHA256_RECOMPUTED_AND_PARSED",
                    "provider_response_sha256":response_digest,
                    "provider_response_bytes":response_bytes,
                    "producer_report_digest":"FORMAT_CHECKED_ONLY_NOT_INDEPENDENTLY_RECOMPUTED_BY_RUST"
                },
                "epistemic_limits":[
                    "Discovery metadata is not source authentication, full-text acquisition, reuse-rights approval, or study eligibility.",
                    "The provider response digest proves retained-byte identity, not provider completeness or scientific truth.",
                    "Risk of bias, data extraction, effect estimation, GRADE certainty, and clinical interpretation are NOT_PERFORMED.",
                    "A zero-result response is not proof that no relevant research exists."
                ]
            });
            let output_bytes = match serde_json::to_vec_pretty(&artifact) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot serialize source discovery artifact: {error}"); return 2; }
            };
            let artifact_digest = format!("{:x}", Sha256::digest(&output_bytes));
            let claim = capability_assurance::CapabilityClaim {
                schema_version: capability_assurance::ASSURANCE_SCHEMA_VERSION,
                capability_id:"clinical-source-discovery-v1".into(),
                domain:"scholarly_source_discovery".into(),
                declared_scope:"Query-driven Europe PMC or Crossref metadata discovery with retained provider response bytes and verified response digest; no full-text or clinical appraisal claim.".into(),
                supported:true,
                formalization_status:capability_assurance::FormalizationStatus::Unknown,
                required_obligations:capability_assurance::Obligation::ALL.to_vec(),
                evidence:vec![
                    capability_assurance::EvidenceRecord {
                        evidence_id:"source-discovery-report-contract".into(),
                        obligation:capability_assurance::Obligation::ScopeBoundary,
                        status:capability_assurance::EvidenceStatus::Incomplete,
                        test_id:Some("mizan-source-discovery-report-validation-v1".into()),
                        artifact_sha256:Some(artifact_digest.clone()),
                        environment_id:None,
                        reproduced:false,
                        notes:"Provider response bytes and digest are checked at runtime; provider authentication and cross-run replay are not established.".into()
                    },
                    capability_assurance::EvidenceRecord {
                        evidence_id:"source-discovery-provider-operation".into(),
                        obligation:capability_assurance::Obligation::OperationalAcceptance,
                        status:capability_assurance::EvidenceStatus::Incomplete,
                        test_id:Some("mizan-source-discovery-live-provider-request-v1".into()),
                        artifact_sha256:Some(artifact_digest.clone()),
                        environment_id:None,
                        reproduced:false,
                        notes:"A provider request completed and its retained response was validated; full-text intake, screening, and appraisal are outside this capability.".into()
                    },
                    capability_assurance::EvidenceRecord {
                        evidence_id:"source-discovery-formalization".into(),
                        obligation:capability_assurance::Obligation::FormalizationBoundary,
                        status:capability_assurance::EvidenceStatus::Unknown,
                        test_id:None, artifact_sha256:None, environment_id:None, reproduced:false,
                        notes:"Bibliographic discovery has no formal scientific-truth proof obligation in this implementation.".into()
                    },
                    capability_assurance::EvidenceRecord {
                        evidence_id:"source-discovery-runtime".into(),
                        obligation:capability_assurance::Obligation::RuntimeEnforcement,
                        status:capability_assurance::EvidenceStatus::Unknown,
                        test_id:None, artifact_sha256:None, environment_id:None, reproduced:false,
                        notes:"Runtime hardening beyond the bounded provider/redirect/request contract is not established by this artifact.".into()
                    }
                ]
            };
            let (record_sha256, assurance) = match artifact_persistence::persist_pipeline_output(
                &mut ledger, &PathBuf::from(&args[3]), &output_bytes, &claim
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("source discovery artifact/ledger publication failed: {error}"); return 2; }
            };
            println!("{}", String::from_utf8_lossy(&output_bytes));
            println!("ASSURANCE LEDGER RECORD SHA-256: {record_sha256}");
            println!("ASSURANCE STATUS: {:?}", assurance.status);
            0
        }
        "clinical-source-verify" => {
            if args.len() != 4 {
                eprintln!("clinical-source-verify syntax: clinical-source-verify <packet.json> <original-source-bytes> <extracted-text.txt>");
                return 2;
            }
            let packet_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical source packet {}: {error}", args[1]); return 2; }
            };
            let original_artifact = match std::fs::read(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read original clinical source artifact {}: {error}", args[2]); return 2; }
            };
            let extracted_text = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read extracted clinical source text {}: {error}", args[3]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_evidence::verify_primary_source_packet_json(
                &packet_raw, &registry_raw, &original_artifact, &extracted_text
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }                Err(error) => { eprintln!("clinical source packet rejected: {error}"); 1 }
            }
        }
        "systematic-review-decisions-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-decisions-validate syntax: systematic-review-decisions-validate <decisions.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read review decisions {}: {error}", args[1]); return 2; } };
            match systematic_review_decisions::validate_systematic_review_decisions_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review decisions rejected: {error}"); 1 }
            }
        }
        "systematic-review-reconciliation-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-reconciliation-validate syntax: systematic-review-reconciliation-validate <reconciliation.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read reconciliation {}: {error}", args[1]); return 2; } };
            match systematic_review_reconciliation::reconcile_prisma_screening_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review reconciliation rejected: {error}"); 1 }
            }
        }
        "systematic-review-prisma-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-prisma-validate syntax: systematic-review-prisma-validate <review-flow.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read review flow {}: {error}", args[1]); return 2; } };
            match systematic_review_prisma::validate_prisma_2020_flow_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review PRISMA flow rejected: {error}"); 1 }
            }
        }
        "clinical-study-data-extraction-validate" => {
            if args.len() != 4 {
                eprintln!("clinical-study-data-extraction-validate syntax: clinical-study-data-extraction-validate <extraction.json> <screening-reconciliation-report.json> <verified-source-reports.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read study data extraction {}: {error}", args[1]); return 2; }
            };
            let reconciliation_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read screening reconciliation report {}: {error}", args[2]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[3]); return 2; }
            };
            match clinical_data_extraction::validate_study_data_extraction_json(
                &input_raw, &reconciliation_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical study data extraction rejected: {error}"); 1 }
            }
        }
        "clinical-research-pipeline" => {
            if args.len() != 4 {
                eprintln!("clinical-research-pipeline syntax: clinical-research-pipeline <pipeline-bundle.json> <verified-source-reports.json> <output-artifact.json>");
                return 2;
            }
            let bundle_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read pipeline bundle {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease registry {}: {error}", registry_path.display()); return 2; }
            };
            let first = match clinical_research_pipeline::run_pipeline_json(&bundle_raw, &registry_raw, &reports_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical research pipeline rejected input: {error}"); return 1; }
            };
            let second = match clinical_research_pipeline::run_pipeline_json(&bundle_raw, &registry_raw, &reports_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical research pipeline replay failed: {error}"); return 1; }
            };
            let first_bytes = match serde_json::to_vec(&first) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize pipeline artifact: {error}"); return 2; }
            };
            let second_bytes = match serde_json::to_vec(&second) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize replay artifact: {error}"); return 2; }
            };
            if first_bytes != second_bytes {
                eprintln!("clinical research pipeline replay mismatch; artifact was not accepted");
                return 1;
            }
            let digest = format!("{:x}", Sha256::digest(&first_bytes));
            let manifest = match clinical_research_pipeline::reproducibility_manifest_json(
                &bundle_raw, &registry_raw, &reports_raw, &first
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot build reproducibility manifest: {error}"); return 2; }
            };
            let manifest_bytes = match serde_json::to_vec(&manifest) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot serialize reproducibility manifest: {error}"); return 2; }
            };
            let manifest_digest = format!("{:x}", Sha256::digest(&manifest_bytes));
            let claim = clinical_research_pipeline::assurance_claim(&digest);
            let output = serde_json::json!({
                "pipeline_artifact": first,
                "artifact_sha256": digest,
                "reproducibility_manifest": manifest,
                "reproducibility_manifest_sha256": manifest_digest,
                "replay": {"status":"IDENTICAL_OUTPUT", "runs":2},
                
                "verification_boundary":"Technical validation and deterministic replay verify the recorded computational artifact only."
            });
            let output_raw = match serde_json::to_vec_pretty(&output) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize pipeline output: {error}"); return 2; }
            };
            let (record_sha256, assurance) = match artifact_persistence::persist_pipeline_output(
                &mut ledger, &PathBuf::from(&args[3]), &output_raw, &claim
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical pipeline artifact/ledger publication failed: {error}"); return 2; }
            };
            println!("{}", String::from_utf8_lossy(&output_raw));
            println!("ASSURANCE LEDGER RECORD SHA-256: {record_sha256}");
            println!("ASSURANCE STATUS: {:?}", assurance.status);
            if assurance.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
        }
        "clinical-research-workspace" => {
            if args.len() != 3 {
                eprintln!("clinical-research-workspace syntax: clinical-research-workspace <workspace.json> <verified-source-reports.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical research workspace {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_research_workspace::build_clinical_research_workspace_json(
                &input_raw, &registry_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical research workspace rejected: {error}"); 1 }
            }
        }
        "disease-targets" => {
            if args.len() > 2 { eprintln!("disease-targets syntax: disease-targets [disease-or-target-query]"); return 2; }
            let path = engine_dir.join("corpus/disease_research_targets.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read disease target registry {}: {error}", path.display()); return 2; } };
            match registry::filter_disease_target_registry_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("disease target registry rejected: {error}"); 1 }
            }
        }
        "corpus-import" => {
            if args.len() != 3 {
                eprintln!("corpus-import syntax: corpus-import <manifest.json> <chunks.jsonl>");
                return 2;
            }
            let manifest_raw = match std::fs::read(&args[1]) {
                Ok(v) => v, Err(e) => { eprintln!("cannot read corpus manifest: {e}"); return 2; }
            };
            let manifest: CorpusManifest = match serde_json::from_slice(&manifest_raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid corpus manifest: {e}"); return 2; }
            };
            let chunks_raw = match std::fs::read_to_string(&args[2]) {
                Ok(v) => v, Err(e) => { eprintln!("cannot read corpus chunks: {e}"); return 2; }
            };
            let mut chunks = Vec::new();
            for (index, line) in chunks_raw.lines().enumerate() {
                if line.trim().is_empty() { continue; }
                match serde_json::from_str::<CorpusChunk>(line) {
                    Ok(chunk) => chunks.push(chunk),
                    Err(e) => { eprintln!("invalid corpus chunk at line {}: {e}", index + 1); return 2; }
                }
            }
            match ledger.import_knowledge(&manifest, &chunks) {
                Ok(inserted) => {
                    let (sources, total_chunks) = match ledger.knowledge_counts() {
                        Ok(counts) => counts, Err(e) => { eprintln!("{e}"); return 2; }
                    };
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "status":"INGESTED_UNVERIFIED",
                        "source_id":manifest.source_id,
                        "source_sha256":manifest.source_sha256,
                        "methodology_module":manifest.methodology_module,
                        "inserted_chunks":inserted,
                        "knowledge_sources":sources,
                        "knowledge_chunks":total_chunks,
                        "eligible_as_formal_proof":false
                    })).expect("serialize corpus import result"));
                    0
                }
                Err(e) => { eprintln!("corpus import refused: {e}"); 1 }
            }
        }
        "corpus-search" => {
            if !(2..=3).contains(&args.len()) {
                eprintln!("corpus-search syntax: corpus-search <text-query> [limit]");
                return 2;
            }
            let limit = match args.get(2).map(|v| v.parse::<usize>()) {
                None => 10, Some(Ok(n)) if (1..=100).contains(&n) => n,
                _ => { eprintln!("corpus-search limit must be from 1 to 100"); return 2; }
            };
            match ledger.search_knowledge(&args[1], limit) {
                Ok(results) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count":results.len(),
                        "results":results,
                        "warning":"Corpus chunks are unverified source material and are not formal proof."                    })).expect("serialize corpus search"));
                    0
                }
                Err(e) => { eprintln!("corpus search failed: {e}"); 2 }
            }
        }
        "assurance-bridge-sequence" => {
            if args.len() != 2 {
                eprintln!("assurance-bridge-sequence syntax: assurance-bridge-sequence <sequence-artifact.json>");
                return 2;
            }
            let claim = match evidence_assurance_bridge::sequence_claim_from_artifact(
                &PathBuf::from(&args[1]), &config, &engine_dir
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("sequence evidence bridge rejected input: {error}"); return 1; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256, "claim": claim, "report": report,
                                "note": "Runtime enforcement remains UNKNOWN until a capability-specific host probe is recorded."
                    })).expect("serialize sequence assurance bridge result"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("sequence assurance ledger append failed: {error}"); 2 }
            }
        }
        "assurance-bridge-clinical" => {
            if args.len() != 6 {
                eprintln!("assurance-bridge-clinical syntax: assurance-bridge-clinical <AUTO|ROB_2|ROBINS_I|GRADE> <assessment.json> <source-packet.json> <original-source-bytes> <extracted-text.txt>");
                return 2;
            }
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let claim = match evidence_assurance_bridge::clinical_claim_from_source_and_appraisal(
                &args[1], &PathBuf::from(&args[2]), &PathBuf::from(&args[3]),
                &PathBuf::from(&args[4]), &PathBuf::from(&args[5]), &registry_path
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical evidence bridge rejected input: {error}"); return 1; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256, "claim": claim, "report": report,
                                "note": "This validates source packet integrity and appraisal structure/binding, not clinical truth, independent RoB/GRADE judgement, publisher authentication, extraction fidelity, or runtime enforcement."
                    })).expect("serialize clinical assurance bridge result"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("clinical assurance ledger append failed: {error}"); 2 }
            }
        }
        "assurance-record" => {
            if args.len() != 2 {
                eprintln!("assurance-record syntax: assurance-record <capability-claim.json>");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read capability claim: {error}"); return 2; }
            };
            let claim: capability_assurance::CapabilityClaim = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid capability claim JSON: {error}"); return 2; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256,
                        "report": report,
                                "note": "Technical assurance is not human acceptance."
                    })).expect("serialize assurance record"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("capability assurance persistence failed: {error}"); 2 }
            }
        }
        "assurance-list" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20, Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => { eprintln!("assurance-list limit must be 1..100"); return 2; }
            };
            match ledger.capability_assurance_history(limit) {
                Ok(records) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": records.len(), "records": records
                    })).expect("serialize assurance history"));
                    0
                }
                Err(error) => { eprintln!("assurance history failed: {error}"); 1 }
            }
        }
        "assurance-verify" => {
            if args.len() != 1 { eprintln!("assurance-verify accepts no arguments"); return 2; }
            match ledger.verify_capability_assurance_chain() {
                Ok(count) => {
                    println!("{}", serde_json::json!({
                        "status": "CAPABILITY_ASSURANCE_CHAIN_VALID",
                        "verified_records": count,
                    }));
                    0
                }
                Err(error) => { eprintln!("capability assurance integrity verification failed: {error}"); 1 }
            }
        }
        "research-create" => {
            if args.len() != 2 && args.len() != 3 {
                eprintln!("research-create syntax: research-create <dossier-input.json> [source-report.json]");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research dossier input: {error}"); return 2; }
            };
            if let Err(error) = research::verify_bridge_envelope_json(&raw) {
                eprintln!("research bridge envelope rejected: {error}");
                return 1;
            }
            let input: ResearchDossierInput = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid research dossier input: {error}"); return 2; }
            };
            let source_report_verified = if let Some(expected_digest) = input.source_report_sha256.as_deref() {
                if args.len() != 3 {
                    eprintln!("bridge-generated research input requires the original source report as the third argument");
                    return 1;
                }
                let source_raw = match std::fs::read(&args[2]) {
                    Ok(value) => value,
                    Err(error) => { eprintln!("cannot read original source report {}: {error}", args[2]); return 2; }
                };
                let actual_digest = format!("{:x}", Sha256::digest(&source_raw));
                if actual_digest != expected_digest {
                    eprintln!("original source report SHA-256 mismatch; provenance verification failed");
                    return 1;
                }
                true
            } else {
                if args.len() == 3 {
                    eprintln!("source-report.json was supplied but the dossier input contains no source_report_sha256");
                    return 2;
                }
                false
            };
            let dossier = match ResearchDossier::build(input) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier rejected: {error}"); return 1; }
            };
            let record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier persistence failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "dossier": dossier,
                "record_sha256": record_sha256,
                "integrity_domain": "APPEND_ONLY_SHA256_CHAIN_SHA256_ONLY",
                "source_report_integrity": if source_report_verified { "SOURCE_ARTIFACT_SHA256_MATCHED" } else { "NOT_APPLICABLE" },
                "execution_boundary": "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION"
            })).expect("serialize research dossier result"));
            0
        }
        "research-report" => {
            if args.len() != 2 {
                eprintln!("research-report syntax: research-report <dossier.json|research-create-output.json>");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research dossier report input: {error}"); return 2; }
            };
            let value: serde_json::Value = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid research dossier report JSON: {error}"); return 2; }
            };
            let dossier_value = value.get("dossier").cloned().unwrap_or(value);
            let dossier: ResearchDossier = match serde_json::from_value(dossier_value) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier report input does not match the dossier schema: {error}"); return 2; }
            };
            if dossier.schema_version != 2 || dossier.dossier_id.trim().is_empty() {
                eprintln!("unsupported research dossier schema or empty dossier_id");
                return 2;
            }
            print!("{}", research_dossier_report(&dossier));
            0
        }
        "research-list" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20, Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => { eprintln!("research-list limit must be an integer from 1 to 100"); return 2; }
            };
            match ledger.research_dossiers(limit) {
                Ok(dossiers) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": dossiers.len(), "dossiers": dossiers,
                                        "execution_boundary": "Research computation and local recording only; no physical intervention is executed."
                    })).expect("serialize research dossier history"));
                    0
                }
                Err(error) => { eprintln!("research dossier history failed: {error}"); 2 }
            }
        }
        "research-verify" => {
            if args.len() != 1 { eprintln!("research-verify accepts no arguments"); return 2; }
            match ledger.verify_research_dossier_chain() {
                Ok(count) => {
                    println!("{}", serde_json::json!({
                        "status": "RESEARCH_DOSSIER_CHAIN_VALID",
                        "verified_records": count,
                        "integrity_domain": "APPEND_ONLY_SHA256_CHAIN_SHA256_ONLY"
                    }));
                    0
                }
                Err(error) => { eprintln!("research dossier integrity failure: {error}"); 1 }
            }
        }

        "corpus-stats" => {
            if args.len() != 1 { eprintln!("corpus-stats accepts no arguments"); return 2; }
            match ledger.knowledge_counts() {
                Ok((sources, chunks)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "knowledge_sources":sources,"knowledge_chunks":chunks
                    })).expect("serialize corpus stats"));
                    0
                }
                Err(e) => { eprintln!("corpus stats failed: {e}"); 2 }
            }
        }
        "checkpoint-payload" => {
            if args.len() != 1 { eprintln!("checkpoint-payload accepts no arguments"); return 2; }
            match ledger.checkpoint().and_then(|checkpoint| checkpoint.canonical_bytes()) {
                Ok(bytes) => { print!("{}", String::from_utf8(bytes).expect("checkpoint JSON is UTF-8")); 0 }
                Err(e) => { eprintln!("ledger checkpoint failed: {e}"); 2 }
            }
        }
        "checkpoint-prefix-verify" => {
            if args.len() != 2 { eprintln!("checkpoint-prefix-verify syntax: checkpoint-prefix-verify <checkpoint-json-file>"); return 2; }
            let raw = match std::fs::read(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read checkpoint payload: {e}"); return 2; } };
            let checkpoint: LedgerCheckpoint = match serde_json::from_slice(&raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid checkpoint payload: {e}"); return 1; }
            };
            let canonical = match checkpoint.canonical_bytes() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if canonical != raw { eprintln!("checkpoint payload is not canonical; prefix verification refused"); return 1; }
            match ledger.matches_checkpoint_prefix(&checkpoint) {
                Ok(true) => { println!("LEDGER_CHECKPOINT_PREFIX_VALID"); 0 }
                Ok(false) => { eprintln!("local ledger is not an append-only extension of the signed checkpoint; rollback or mutation detected"); 1 }
                Err(e) => { eprintln!("checkpoint prefix comparison failed: {e}"); 1 }            }
        }
        _ => { print_usage(); 2 }
    }
}

fn filter_medical_catalog_json(
    raw: &str,
    query: Option<&str>,
) -> Result<serde_json::Value, String> {
    let catalog: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| format!("invalid catalog JSON: {error}"))?;
    if catalog.get("schema_version").and_then(serde_json::Value::as_u64) != Some(1)
        || catalog.get("registry_id").and_then(serde_json::Value::as_str)
            != Some("MIZAN-ISLAMIC-MEDICAL-KNOWLEDGE-CATALOG-v1")
        || catalog.get("catalog_status").and_then(serde_json::Value::as_str)
            != Some("BIBLIOGRAPHIC_METADATA_ONLY")
    {
        return Err("unsupported catalog identity, version, or status".into());
    }
    let scholars = catalog.get("scholars").and_then(serde_json::Value::as_array)
        .ok_or_else(|| "catalog scholars must be an array".to_string())?;
    let sources = catalog.get("sources").and_then(serde_json::Value::as_array)
        .ok_or_else(|| "catalog sources must be an array".to_string())?;
    let query = query.unwrap_or("").trim().to_lowercase();
    let allowed_modules = ["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"];
    let mut selected_ids = std::collections::BTreeSet::new();
    for scholar in scholars {
        let scholar_id = scholar.get("scholar_id").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog scholar is missing scholar_id".to_string())?;
        let module = scholar.get("methodology_routing_module").and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("catalog scholar {scholar_id} is missing methodology routing"))?;
        if !allowed_modules.contains(&module) {
            return Err(format!("catalog scholar {scholar_id} has unsupported methodology routing"));
        }
        if query.is_empty() || scholar.to_string().to_lowercase().contains(&query) {
            selected_ids.insert(scholar_id.to_string());
        }
    }
    let mut selected_sources = Vec::new();
    for source in sources {
        let scholar_id = source.get("scholar_id").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog source is missing scholar_id".to_string())?;
        if !scholars.iter().any(|item| item.get("scholar_id").and_then(serde_json::Value::as_str) == Some(scholar_id)) {
            return Err(format!("catalog source references unknown scholar {scholar_id}"));
        }
        let source_status = source.get("ingestion_status").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog source is missing ingestion_status".to_string())?;
        if source_status != "REGISTERED_NOT_INGESTED" {
            return Err("catalog-only sources must remain REGISTERED_NOT_INGESTED".into());
        }
        let matches_query = query.is_empty()
            || source.to_string().to_lowercase().contains(&query)
            || selected_ids.contains(scholar_id);
        if matches_query {
            selected_sources.push(source.clone());
            selected_ids.insert(scholar_id.to_string());
        }
    }
    let selected_scholars = scholars.iter()
        .filter(|scholar| scholar.get("scholar_id").and_then(serde_json::Value::as_str)
            .map(|id| selected_ids.contains(id)).unwrap_or(false))
        .cloned()
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "registry_id": "MIZAN-ISLAMIC-MEDICAL-KNOWLEDGE-CATALOG-v1",
        "catalog_status": "BIBLIOGRAPHIC_METADATA_ONLY",
        "count": selected_scholars.len(),
        "source_count": selected_sources.len(),
        "scholars": selected_scholars,
        "sources": selected_sources,
        "warning": "Catalog metadata is not an ingested transcription, a verified historical claim, or current medical advice. Rights review and specialist collation are required before ingestion."
    }))
}

fn resolve_engine_dir() -> Result<PathBuf, String> {
    if let Some(home) = env::var_os("MIZAN_HOME") {
        return find_engine_dir(&PathBuf::from(home));
    }
    let cwd = env::current_dir().map_err(|e| format!("cannot read current directory: {e}"))?;
    if let Ok(path) = find_engine_dir(&cwd) { return Ok(path); }
    let executable = env::current_exe().map_err(|e| format!("cannot locate MIZAN executable: {e}"))?;
    let parent = executable.parent().ok_or_else(|| "MIZAN executable has no parent directory".to_string())?;
    find_engine_dir(parent)
}

fn find_engine_dir(start: &std::path::Path) -> Result<PathBuf, String> {
    for candidate in start.ancestors() {
        if candidate.join("mizan.toml").is_file() && candidate.join("Cargo.toml").is_file() {
            return candidate.canonicalize().map_err(|e| format!("cannot canonicalize MIZAN project directory: {e}"));
        }
    }
    Err(format!("no MIZAN engine root found from {}; set MIZAN_HOME to the engine directory", start.display()))
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn islamic_medical_catalog_lists_eight_scholars_and_filters_by_work() {
        let raw = include_str!("../corpus/islamic_medical_scholars.json");
        let all = filter_medical_catalog_json(raw, None).unwrap();
        assert_eq!(all["count"], 8);
        assert_eq!(all["source_count"], 7);
        let filtered = filter_medical_catalog_json(raw, Some("Ibn al-Nafis")).unwrap();
        assert_eq!(filtered["count"], 1);
        assert_eq!(filtered["scholars"][0]["scholar_id"], "ibn-al-nafis");
        assert_eq!(filtered["source_count"], 1);
        assert_eq!(filtered["sources"][0]["shelfmark"], "MS A 43");
        let by_shelfmark = filter_medical_catalog_json(raw, Some("Or 9128")).unwrap();
        assert_eq!(by_shelfmark["count"], 1);
        assert_eq!(by_shelfmark["scholars"][0]["scholar_id"], "ibn-zuhr");
        assert_eq!(by_shelfmark["source_count"], 1);
    }
    #[test]
    fn islamic_medical_catalog_rejects_wrong_registry_identity() {
        let invalid = r#"{"schema_version":1,"registry_id":"OTHER","catalog_status":"BIBLIOGRAPHIC_METADATA_ONLY","scholars":[],"sources":[]}"#;
        assert!(filter_medical_catalog_json(invalid, None).unwrap_err().contains("unsupported catalog identity"));
    }

    #[test]
    fn discovers_engine_root_from_nested_runtime_directory() {
        let root = std::env::temp_dir().join(format!("mizan-engine-root-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()));
        let nested = root.join("target").join("debug");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("mizan.toml"), "[project]").unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(find_engine_dir(&nested).unwrap(), root.canonicalize().unwrap());
        let _ = std::fs::remove_dir_all(root);
    }
}


#[cfg(test)]
mod source_discovery_tests {
    use super::*;
    use serde_json::json;

    fn fixture(provider: &str, query: &str, response: &[u8]) -> String {
        let provider_name = if provider == "crossref" { "CROSSREF" } else { "EUROPE_PMC" };
        let schema = if provider == "crossref" {
            "MIZAN-SCHOLARLY-SOURCE-DISCOVERY-v1"
        } else {
            "MIZAN-CLINICAL-SOURCE-DISCOVERY-v1"
        };
        let parsed: Value = serde_json::from_slice(response).unwrap();
        json!({
            "schema_id":schema,
            "schema_version":1,
            "status":"SOURCES_DISCOVERED_METADATA_ONLY",
            "provider":provider_name,
            "query":query,
            "page":1,
            "page_size":25,
            "returned_count":1,
            "records":[{"source_id":"TEST:1"}],
            "report_sha256":"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "provider_response_bytes":response.len(),
            "provider_response_sha256":format!("{:x}",Sha256::digest(response)),
            "provider_response_raw_hex":response.iter().map(|byte|format!("{byte:02x}")).collect::<String>(),
            "provider_response":parsed
        }).to_string()
    }

    #[test]
    fn validates_source_discovery_raw_response_bytes_and_provider_contract() {
        let response = br#"{"message":{"total-results":1}}"#;
        let report = fixture("crossref","quantum gravity",response);
        let validated = validate_source_discovery_report(&report,"crossref"," quantum   gravity ",1,25).unwrap();
        assert_eq!(validated["provider"],"CROSSREF");
        assert_eq!(validated["provider_response_sha256"],format!("{:x}",Sha256::digest(response)));
    }

    #[test]
    fn rejects_source_discovery_response_byte_tampering() {
        let response = br#"{"hitCount":1}"#;
        let mut report: Value = serde_json::from_str(&fixture("europe-pmc","cancer research",response)).unwrap();
        report["provider_response_raw_hex"] = json!("7b22686974436f756e74223a327d");
        assert!(validate_source_discovery_report(&report.to_string(),"europe-pmc","cancer research",1,25)
            .unwrap_err().contains("SHA-256"));
    }

    #[test]
    fn accepts_a_valid_zero_result_report_without_claiming_no_research_exists() {
        let response = br#"{"hitCount":0,"resultList":{"result":[]}}"#;
        let mut report: Value = serde_json::from_str(&fixture("europe-pmc","rare disease research",response)).unwrap();
        report["status"] = json!("NO_RESULTS");
        report["returned_count"] = json!(0);
        report["records"] = json!([]);
        let validated = validate_source_discovery_report(
            &report.to_string(), "europe-pmc", "rare disease research", 1, 25
        ).unwrap();
        assert_eq!(validated["status"], "NO_RESULTS");
        assert_eq!(validated["returned_count"], 0);
    }

    #[test]
    fn rejects_source_discovery_parsed_payload_query_and_provider_mismatch() {
        let response = br#"{"hitCount":1}"#;
        let original = fixture("europe-pmc","cancer research",response);
        let mut report: Value = serde_json::from_str(&original).unwrap();
        report["provider_response"] = json!({"hitCount":2});
        assert!(validate_source_discovery_report(&report.to_string(),"europe-pmc","cancer research",1,25)
            .unwrap_err().contains("does not match retained raw"));
        assert!(validate_source_discovery_report(&original,"europe-pmc","different query",1,25)
            .unwrap_err().contains("query does not match"));
        assert!(validate_source_discovery_report(&original,"europe-pmc","cancer research",2,25)
            .unwrap_err().contains("page or page_size"));
        assert!(validate_source_discovery_report(&original,"crossref","cancer research",1,25)
            .unwrap_err().contains("schema identity"));
    }
}



#[cfg(test)]
mod autonomous_research_validation_tests {
    use super::*;
    use serde_json::json;

    fn valid_report() -> Value {
        let mut report = json!({
            "schema_id":"MIZAN-AUTONOMOUS-RESEARCH-RUN-v1",
            "schema_version":1,
            "status":"RESEARCH_EXPLORATION_COMPLETED_NO_VERIFIED_SOURCE_FINDINGS",
            "research_question":"Does physical model X explain observation Y?",
            "normalized_question":"Does physical model X explain observation Y?",
            "domain":{"domain_id":"physics","domain_label":"Physics"},
            "model_runtime":{
                "backend":"OLLAMA_LOOPBACK",
                "endpoint":"http://127.0.0.1:11434",
                "model":"test-model",
                "model_digest":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "server_version":"0.7.1",
                "cloud_fallback_used":false,
                "structured_output":true
            },
            "execution":{
                "source_count_discovered":0,
                "source_count_screened":0,
                "source_count_included":0,
                "source_count_excluded":0,
                "source_count_unclear":0,
                "full_text_count_rights_verified":0,
                "extracted_finding_count":0,
                "falsification_tests_proposed":0,
                "falsification_tests_executed":0
            },
            "provider_provenance":[],
            "methodology_trace":[
                {"module_id":"TARTEEB","intellectual_anchor":"Al-Khwarizmi","status":"NORMALIZED","limitation":"Input structure only."},
                {"module_id":"ISTIDLAL","intellectual_anchor":"Ibn Sina","status":"NO_HYPOTHESES","limitation":"No source findings."},
                {"module_id":"TAHAQQIQ","intellectual_anchor":"Ibn al-Haytham","status":"NO_TESTS_PROPOSED","executed_test_count":0,"limitation":"No experiment executed."},
                {"module_id":"UMRAN","intellectual_anchor":"Ibn Khaldun","status":"CONTEXT_RECORDED","generalization_boundary":"Not established.","limitation":"Context is not causal proof."}
            ],
            "sources":[],
            "findings":[],
            "synthesis":{
                "synthesis_summary":"No verified source findings were available in this run.",
                "hypotheses":[],
                "contradictions":[],
                "evidence_gaps":["No source evidence"],
                "falsification_tests":[]
            },
            "mathematical_formalization":{
                "status":"NO_FORMALIZABLE_CANDIDATE_PROPOSED",
                "input_problem_count":0,
                "formally_proven_count":0,
                "proof_search_exhausted_count":0,
                "unknown_count":0,
                "results":[],
                "novelty_status":"NOT_ESTABLISHED"
            },
            "human_readable_report":"# MIZAN Research Report\nNo verified source findings.",
            "dossier_input":{},
            "warnings":[],
            "epistemic_boundaries":["A zero-result response is not proof of non-existence."],
            "execution_boundary":"RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION"
        });
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&report).unwrap()));
        report["report_sha256"] = json!(digest);
        report
    }

    fn recalculate_digest(report: &mut Value) {
        report.as_object_mut().unwrap().remove("report_sha256");
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(report).unwrap()));
        report["report_sha256"] = json!(digest);
    }

    #[test]
    fn accepts_valid_empty_source_exploration_without_claiming_science_was_disproved() {
        let report = valid_report();
        let validated = validate_autonomous_research_report(
            &report.to_string(),
            "Does physical model X explain observation Y?",
            "physics"
        ).unwrap();
        assert_eq!(validated["status"], "RESEARCH_EXPLORATION_COMPLETED_NO_VERIFIED_SOURCE_FINDINGS");
        assert_eq!(validated["execution"]["source_count_discovered"], 0);
    }

    #[test]
    fn rejects_cloud_or_non_loopback_inference_endpoint() {
        for endpoint in ["https://api.example.com", "http://192.168.1.5:11434", "http://127.0.0.1:9000"] {
            let mut report = valid_report();
            report["model_runtime"]["endpoint"] = json!(endpoint);
            recalculate_digest(&mut report);
            let error = validate_autonomous_research_report(
                &report.to_string(),
                "Does physical model X explain observation Y?",
                "physics"
            ).unwrap_err();
            assert!(error.contains("loopback-only"), "unexpected error for {endpoint}: {error}");
        }
    }

    #[test]
    fn rejects_source_screening_count_mismatch() {
        let mut report = valid_report();
        report["execution"]["source_count_included"] = json!(1);
        recalculate_digest(&mut report);
        let error = validate_autonomous_research_report(
            &report.to_string(),
            "Does physical model X explain observation Y?",
            "physics"
        ).unwrap_err();
        assert!(error.contains("screening totals do not reconcile"));
    }

    #[test]
    fn rejects_retired_approval_state_in_autonomous_report() {
        let mut report = valid_report();
        report["execution"]["human_review_status"] = json!("PENDING");
        recalculate_digest(&mut report);
        let error = validate_autonomous_research_report(
            &report.to_string(),
            "Does physical model X explain observation Y?",
            "physics"
        ).unwrap_err();
        assert!(error.contains("retired approval field"));
    }

    #[test]
    fn rejects_findings_when_source_was_not_screened_included() {
        let mut report = valid_report();
        report["status"] = json!("RESEARCH_ANALYSIS_COMPLETED_WITH_SOURCE_EVIDENCE");
        report["execution"]["source_count_discovered"] = json!(1);
        report["execution"]["source_count_screened"] = json!(1);
        report["execution"]["source_count_unclear"] = json!(1);
        report["execution"]["extracted_finding_count"] = json!(1);
        report["sources"] = json!([{
            "source_id":"source-1",
            "url":"https://doi.org/10.1234/example",
            "screening":{"decision":"UNCLEAR","relevance_reason":"not enough evidence"},
            "analysis_text_sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "analysis_text_hash_scope":"EXACT_TRUNCATED_TEXT_SENT_TO_LOCAL_MODEL",
            "analysis_text_chars":100,
            "rights_verification":{"status":"ABSTRACT_OR_METADATA_ONLY"},
            "analysis_text_basis":"ABSTRACT_OR_METADATA_ONLY",
            "source_authentication_status":"NOT_INDEPENDENTLY_AUTHENTICATED_BY_MIZAN",
            "finding_ids":["finding-1"]
        }]);
        let quote = "Observed outcome changed in this cohort.";
        report["findings"] = json!([{
            "finding_id":"finding-1",
            "source_id":"source-1",
            "claim":"The outcome changed.",
            "quote":quote,
            "quote_sha256":format!("{:x}",Sha256::digest(quote.as_bytes())),
            "relation_to_question":"SUPPORTS"
        }]);
        recalculate_digest(&mut report);
        let error = validate_autonomous_research_report(
            &report.to_string(),
            "Does physical model X explain observation Y?",
            "physics"
        ).unwrap_err();
        assert!(error.contains("not screened INCLUDE"));
    }

    #[test]
    fn rejects_mislabelled_provider_provenance() {
        let mut report = valid_report();
        report["provider_provenance"] = json!([{
            "provider":"CROSSREF",
            "response_sha256":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "response_bytes":12,
            "provider_response_sha256_retained":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "provider_response_bytes_retained":12,
            "provider_response_artifact_path":".mizan/research-provider-responses/crossref-dddd.json"
        }]);
        recalculate_digest(&mut report);
        let error = validate_autonomous_research_report(
            &report.to_string(),
            "Does physical model X explain observation Y?",
            "physics"
        ).unwrap_err();
        assert!(error.contains("provider response digest was not retained consistently"));
    }
}

fn print_usage() {
    println!("MIZAN — offline-first formal reasoning engine\n\
      Commands:\n\
        mizan verify\n\
        mizan history [1..100]\n\
        mizan discover-sequence CSV\n\
        mizan discover-prove-sequence CSV\\n\\
        mizan explain-sequence CSV\n\
        mizan candidates [1..100]\n\
        mizan proofs [1..100]\n\
        mizan research-create DOSSIER_INPUT_JSON [SOURCE_REPORT_JSON]\n\
        mizan research-report DOSSIER_JSON|RESEARCH_CREATE_OUTPUT_JSON\n\
        mizan research-list [1..100]\n\
        mizan research-verify\n\
        mizan checkpoint-payload\n\
        mizan help");
    println!("        mizan research-sequence CSV ARTIFACT_JSON");
    println!("        mizan verify-sequence-artifact ARTIFACT_JSON");
    println!("        mizan reproduce-sequence-artifact ARTIFACT_JSON");
    println!("        mizan checkpoint-prefix-verify CHECKPOINT_JSON_FILE");
    println!("        mizan corpus-catalog [SCHOLAR_OR_WORK_QUERY]");
    println!("        mizan mathematics-catalog [SCHOLAR_OR_DOMAIN_QUERY]");
    println!("        mizan is-prime <U64>");
    println!("        mizan number-theory <POSITIVE_INTEGER_UP_TO_1E12>");
    println!("        mizan arithmetic-functions <POSITIVE_INTEGER_UP_TO_1E12>");
    println!("        mizan amicable-pairs <LIMIT_2_TO_1000000>");
    println!("        mizan aliquot-sequence <START_UP_TO_1E12> [MAX_TERMS_1_TO_1000]");
    println!("        mizan disease-targets [DISEASE_OR_TARGET_QUERY]");
    println!("        mizan disease-research-create DISEASE_ID");
    println!("        mizan drug-discovery-prioritize ASSAY_DATASET_JSON");
    println!("        mizan drug-discovery-integrate COMPUTATIONAL_REPORT_JSON");
    println!("        mizan clinical-evidence-assess RECORDS_JSON");
    println!("        mizan research-run QUESTION DOMAIN OUTPUT_JSON [PROVIDER] [MAX_SOURCES] [offline]");
    println!("        mizan clinical-source-discover PROVIDER QUERY OUTPUT_JSON [PAGE] [PAGE_SIZE]");
    println!("        mizan clinical-source-verify PACKET_JSON ORIGINAL_BYTES EXTRACTED_TEXT");
    println!("        mizan research-methodology RESEARCH_INPUT_JSON");
    println!("        mizan causal-review CAUSAL_MODEL_JSON");
    println!("        mizan clinical-appraisal-bind-verify <AUTO|ROB_2|ROBINS_I|GRADE> ASSESSMENT REGISTRY VERIFIED_SOURCE_REPORTS");
    println!("        mizan clinical-rob2-validate ASSESSMENT_JSON");
    println!("        mizan clinical-robins-i-validate ASSESSMENT_JSON REGISTRY_JSON");
    println!("        mizan clinical-grade-validate ASSESSMENT_JSON");
    println!("        mizan clinical-grade-derive ASSESSMENT_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan clinical-study-data-extraction-validate EXTRACTION_JSON SCREENING_RECONCILIATION_REPORT_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan clinical-research-pipeline BUNDLE_JSON VERIFIED_SOURCE_REPORTS_JSON OUTPUT_ARTIFACT_JSON");
    println!("        mizan clinical-research-workspace WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan systematic-review-prisma-validate REVIEW_FLOW_JSON");
    println!("        mizan systematic-review-reconciliation-validate RECONCILIATION_JSON");
    println!("        mizan systematic-review-decisions-validate DECISIONS_JSON");
    println!("        mizan clinical-research-workspace WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan corpus-import MANIFEST_JSON CHUNKS_JSONL");
    println!("        mizan corpus-search TEXT [LIMIT]");
    println!("        mizan corpus-stats");
    println!("        mizan assurance-bridge-sequence ARTIFACT_JSON");
    println!("        mizan assurance-bridge-clinical TOOL ASSESSMENT_JSON PACKET_JSON ORIGINAL_BYTES EXTRACTED_TEXT");
    println!("        mizan assurance-record CLAIM_JSON");
    println!("        mizan assurance-list [1..100]");
    println!("        mizan assurance-verify");
}
use crate::{
    capability_assurance::{
        AssuranceReport, CapabilityClaim, EvidenceRecord, EvidenceStatus, FormalizationStatus,
        HumanDisposition, Obligation, ASSURANCE_SCHEMA_VERSION,
    },
    clinical_evidence, clinical_evidence_binding,
    config::MizanConfig,
    sequence_artifact::SequenceResearchArtifact,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn verified_evidence(
    evidence_id: &str,
    obligation: Obligation,
    test_id: &str,
    artifact_sha256: &str,
    note: &str,
) -> EvidenceRecord {
    EvidenceRecord {
        evidence_id: evidence_id.into(),
        obligation,
        status: EvidenceStatus::Verified,
        test_id: Some(test_id.into()),
        artifact_sha256: Some(artifact_sha256.into()),
        environment_id: None,
        reproduced: true,
        notes: note.into(),
    }
}

fn unknown_evidence(evidence_id: &str, obligation: Obligation, note: &str) -> EvidenceRecord {
    EvidenceRecord {
        evidence_id: evidence_id.into(),
        obligation,
        status: EvidenceStatus::Unknown,
        test_id: None,
        artifact_sha256: None,
        environment_id: None,
        reproduced: false,
        notes: note.into(),
    }
}

/// Build a claim only after the sequence artifact integrity and full discovery/Lean
/// reproduction checks have run in this process. Runtime enforcement remains UNKNOWN.
pub fn sequence_claim_from_artifact(
    artifact_path: &Path,
    config: &MizanConfig,
    engine_dir: &Path,
) -> Result<CapabilityClaim, String> {
    let artifact = SequenceResearchArtifact::read_json(artifact_path)?;
    let reproduction = crate::sequence_artifact::reproduce(&artifact, config, engine_dir)?;
    if reproduction.status != "REPRODUCED" {
        return Err(format!(
            "sequence evidence bridge refused a divergent artifact: {:?}",
            reproduction.mismatches
        ));
    }
    if artifact.artifact_sha256.len() != 64
        || !artifact.artifact_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("sequence artifact has an invalid SHA-256 digest".into());
    }

    let mut evidence = vec![
        verified_evidence(
            "sequence-artifact-integrity",
            Obligation::ScopeBoundary,
            "sequence-artifact.verify-integrity.v1",
            &artifact.artifact_sha256,
            "Artifact schema, conjecture/proof identity, and payload digest verified.",
        ),
        verified_evidence(
            "sequence-discovery-and-proof-reproduction",
            Obligation::OperationalAcceptance,
            "sequence-artifact.reproduce.v1",
            &artifact.artifact_sha256,
            "Discovery output and formalization outputs were regenerated and matched.",
        ),
    ];

    let formalization_status = if artifact.proof.is_proven()
        && artifact.proof.generated_lean_sha256.len() == 64
        && artifact.proof.generated_lean_sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        evidence.push(verified_evidence(
            "sequence-lean-proof-artifact",
            Obligation::FormalizationBoundary,
            "sequence-lean.formalization-reproduced.v1",
            &artifact.proof.generated_lean_sha256,
            "The stored Lean proof status is FORMALLY_PROVEN and its generated source digest matches the reproduced proof report.",
        ));
        FormalizationStatus::Bounded
    } else {
        evidence.push(unknown_evidence(
            "sequence-lean-proof-artifact",
            Obligation::FormalizationBoundary,
            "Formal proof status or generated Lean source digest is not independently established.",
        ));
        FormalizationStatus::Unknown
    };

    evidence.push(unknown_evidence(
        "sequence-runtime-enforcement",
        Obligation::RuntimeEnforcement,
        "No capability-specific host/runtime enforcement probe is executed by this bridge.",
    ));

    Ok(CapabilityClaim {
        schema_version: ASSURANCE_SCHEMA_VERSION,
        capability_id: format!("math.sequence.{}", artifact.conjecture.conjecture_id),
        domain: "mathematics".into(),
        declared_scope: format!(
            "Bounded integer-sequence family: {}; {}",
            artifact.conjecture.selected_family, artifact.proof.scope_limit
        ),
        supported: true,
        formalization_status,
        required_obligations: Obligation::ALL.to_vec(),
        evidence,
        human_disposition: HumanDisposition::Pending,
    })
}

/// Verify a primary-source packet and bind a reviewer-entered clinical appraisal to
/// its exact source excerpts before creating a ledger claim. This is structural and
/// provenance validation, not an independent clinical judgement.
pub fn clinical_claim_from_source_and_appraisal(
    tool: &str,
    assessment_path: &Path,
    packet_path: &Path,
    original_source_path: &Path,
    extracted_text_path: &Path,
    registry_path: &Path,
) -> Result<CapabilityClaim, String> {
    let packet_raw = fs::read_to_string(packet_path)
        .map_err(|error| format!("cannot read clinical source packet: {error}"))?;
    let original_bytes = fs::read(original_source_path)
        .map_err(|error| format!("cannot read original clinical source bytes: {error}"))?;
    let extracted_text = fs::read_to_string(extracted_text_path)
        .map_err(|error| format!("cannot read extracted clinical text: {error}"))?;
    let assessment_raw = fs::read_to_string(assessment_path)
        .map_err(|error| format!("cannot read clinical assessment: {error}"))?;
    let registry_raw = fs::read_to_string(registry_path)
        .map_err(|error| format!("cannot read disease/target/source registry: {error}"))?;

    let source_report = clinical_evidence::verify_primary_source_packet_json(
        &packet_raw, &registry_raw, &original_bytes, &extracted_text,
    )?;
    if source_report.get("rights_basis").and_then(Value::as_str) == Some("SYNTHETIC_TEST_FIXTURE")
        || source_report.get("artifact_format").and_then(Value::as_str) == Some("SYNTHETIC_FIXTURE")
    {
        return Err("production clinical evidence bridge rejects synthetic source fixtures".into());
    }
    let reports_raw = serde_json::to_string(&json!([source_report]))
        .map_err(|error| format!("cannot serialize verified clinical source report: {error}"))?;
    let appraisal_report = clinical_evidence_binding::validate_and_bind_appraisal_json(
        tool, &assessment_raw, &registry_raw, &reports_raw, false,
    )?;
    if appraisal_report.get("source_excerpt_ids_resolved_against_verified_text").and_then(Value::as_bool) != Some(true) {
        return Err("clinical appraisal must resolve every cited excerpt against verified source text".into());
    }

    let report_digest = sha256_hex(appraisal_report.to_string().as_bytes());
    let source_digest = appraisal_report.pointer("/evidence_binding/resolved_references/0/source_artifact_sha256")
        .and_then(Value::as_str)
        .ok_or_else(|| "clinical appraisal binding has no verified source artifact digest".to_string())?;
    let assessment: Value = serde_json::from_str(&assessment_raw)
        .map_err(|error| format!("invalid clinical assessment JSON: {error}"))?;
    let disease_id = assessment.get("disease_id").and_then(Value::as_str)
        .ok_or_else(|| "clinical assessment is missing disease_id".to_string())?;
    let target_id = assessment.get("target_id").and_then(Value::as_str)
        .ok_or_else(|| "clinical assessment is missing target_id".to_string())?;
    let assessment_id = assessment.get("assessment_id").and_then(Value::as_str)
        .ok_or_else(|| "clinical assessment is missing assessment_id".to_string())?;
    let selected_tool = appraisal_report.get("selected_appraisal_tool")
        .and_then(Value::as_str).unwrap_or(tool);

    let evidence = vec![
        verified_evidence(
            "clinical-source-packet-integrity",
            Obligation::ScopeBoundary,
            "clinical-source-packet.verify-and-registry-bind.v1",
            source_digest,
            "Original source bytes, extracted text, packet metadata, registry identity, and exact excerpt anchoring were checked. Publisher authentication and extraction fidelity remain unverified.",
        ),
        verified_evidence(
            "clinical-appraisal-structure-and-source-binding",
            Obligation::OperationalAcceptance,
            "clinical-appraisal.validate-and-bind.v1",
            &report_digest,
            "The selected result-level appraisal schema was validated and every cited excerpt resolved to the verified source packet. Reviewer judgements were not independently recomputed.",
        ),
        verified_evidence(
            "clinical-formalization-boundary",
            Obligation::FormalizationBoundary,
            "clinical-formalization.boundary-declared.v1",
            &report_digest,
            "Formal theorem proving is not applicable to this clinical appraisal workflow; evidence synthesis and reviewer judgement are not represented as mathematical proof.",
        ),
        unknown_evidence(
            "clinical-runtime-enforcement",
            Obligation::RuntimeEnforcement,
            "No capability-specific host/runtime enforcement probe is executed by this bridge.",
        ),
    ];

    Ok(CapabilityClaim {
        schema_version: ASSURANCE_SCHEMA_VERSION,
        capability_id: format!("clinical.{}.{}.{}", disease_id, target_id, assessment_id),
        domain: "medicine".into(),
        declared_scope: format!(
            "{} result-level {} appraisal for disease {} and target {}; source packet integrity and excerpt binding only.",
            selected_tool, selected_tool, disease_id, target_id
        ),
        supported: true,
        formalization_status: FormalizationStatus::NotApplicable,
        required_obligations: Obligation::ALL.to_vec(),
        evidence,
        human_disposition: HumanDisposition::Pending,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability_assurance::{evaluate_claim, AssuranceStatus};

    #[test]
    fn sequence_and_clinical_claims_cannot_pass_without_runtime_probe() {
        let digest = "a".repeat(64);
        let mut evidence = vec![
            verified_evidence("scope", Obligation::ScopeBoundary, "test.scope", &digest, "fixture"),
            verified_evidence("operation", Obligation::OperationalAcceptance, "test.operation", &digest, "fixture"),
            verified_evidence("formalization", Obligation::FormalizationBoundary, "test.formalization", &digest, "fixture"),
        ];
        evidence.push(unknown_evidence("runtime", Obligation::RuntimeEnforcement, "not probed"));
        let claim = CapabilityClaim {
            schema_version: ASSURANCE_SCHEMA_VERSION,
            capability_id: "bridge.regression".into(),
            domain: "test".into(),
            declared_scope: "test-only bridge gate".into(),
            supported: true,
            formalization_status: FormalizationStatus::Bounded,
            required_obligations: Obligation::ALL.to_vec(),
            evidence,
            human_disposition: HumanDisposition::Pending,
        };
        assert_eq!(evaluate_claim(&claim).status, AssuranceStatus::Incomplete);
        assert_eq!(evaluate_claim(&claim).human_disposition, HumanDisposition::Pending);
    }

    #[test]
    fn production_clinical_bridge_rejects_synthetic_source_fixture() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let fixtures = root.join("tests/fixtures");
        let engine = root.join("corpus/disease_research_targets.json");
        let result = clinical_claim_from_source_and_appraisal(
            "ROB_2",
            &fixtures.join("rob2-polo-pfs-assessment.json"),
            &fixtures.join("clinical-source-packet.json"),
            &fixtures.join("clinical-source-artifact.fixture"),
            &fixtures.join("clinical-source-extract.txt"),
            &engine,
        );
        assert!(result.unwrap_err().contains("rejects synthetic source fixtures"));
    }
}

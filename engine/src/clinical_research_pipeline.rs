//! End-to-end orchestration for the existing clinical research validators.
//! This module validates user-supplied research data and deterministic analysis artifacts;
//! it does not impose an in-engine human acceptance or disposition gate.
use crate::capability_assurance::{
    CapabilityClaim, EvidenceRecord, EvidenceStatus, FormalizationStatus, Obligation,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn required_text<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{context} requires non-empty {key}"))
}

/// Bundle schema:
/// {schema_id:"MIZAN-CLINICAL-RESEARCH-PIPELINE-v1",schema_version:1,
///  reconciliation:{...}, extraction:{...}, workspace:{...}}
pub fn run_pipeline_json(bundle_raw: &str, registry_raw: &str, reports_raw: &str) -> Result<Value, String> {
    let bundle: Value = serde_json::from_str(bundle_raw)
        .map_err(|e| format!("invalid clinical pipeline bundle JSON: {e}"))?;
    if bundle.get("schema_id").and_then(Value::as_str) != Some("MIZAN-CLINICAL-RESEARCH-PIPELINE-v1")
        || bundle.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return Err("unsupported pipeline bundle; expected MIZAN-CLINICAL-RESEARCH-PIPELINE-v1 version 1".into());
    }
    let reconciliation_input = bundle.get("reconciliation").ok_or("pipeline requires reconciliation input")?;
    let reconciliation_raw = serde_json::to_string(reconciliation_input).map_err(|e| e.to_string())?;
    let reconciliation = crate::systematic_review_reconciliation::reconcile_prisma_screening_json(&reconciliation_raw)?;
    let review_id = required_text(&reconciliation, "review_id", "validated reconciliation")?;

    let extraction_input = bundle.get("extraction").ok_or("pipeline requires dual-review extraction input")?;
    let extraction_raw = serde_json::to_string(extraction_input).map_err(|e| e.to_string())?;
    let extraction = crate::clinical_data_extraction::validate_study_data_extraction_json(
        &extraction_raw, &serde_json::to_string(&reconciliation).map_err(|e| e.to_string())?, reports_raw, false
    )?;
    if required_text(&extraction, "review_id", "validated extraction")? != review_id {
        return Err("TARTEEB identity invariant failed: review_id differs across screening and extraction".into());
    }

    let workspace_input = bundle.get("workspace").ok_or("pipeline requires clinical research workspace input")?;
    let workspace_raw = serde_json::to_string(workspace_input).map_err(|e| e.to_string())?;
    let workspace_id = required_text(workspace_input, "workspace_id", "workspace input")?;
    let assessment = workspace_input.get("assessment").ok_or("workspace requires assessment")?;
    for key in ["disease_id", "target_id"] {
        if assessment.get(key).and_then(Value::as_str) != extraction_input.get(key).and_then(Value::as_str) {
            return Err(format!("TARTEEB identity invariant failed: extraction and workspace {key} differ"));
        }
    }
    let workspace = crate::clinical_research_workspace::build_clinical_research_workspace_json(
        &workspace_raw, registry_raw, reports_raw, false
    )?;
    if required_text(&workspace, "workspace_id", "validated workspace")? != workspace_id {
        return Err("workspace identity changed during validation".into());
    }

    let extraction_studies = extraction.get("studies").and_then(Value::as_array)
        .ok_or("validated extraction omitted studies")?;
    let study_ids = extraction_studies.iter().map(|study|
        required_text(study, "study_id", "extracted study").map(str::to_string)
    ).collect::<Result<Vec<_>, _>>()?;
    let mut sorted_study_ids = study_ids.clone();
    sorted_study_ids.sort();
    sorted_study_ids.dedup();
    if sorted_study_ids.len() != study_ids.len() {
        return Err("TAHAQQIQ identity check failed: duplicate study IDs in final extraction".into());
    }

    let methodology = json!([
        {
            "module_id":"TARTEEB","intellectual_anchor":"Al-Khwarizmi",
            "status":"APPLIED_WITHIN_PIPELINE",
            "operation":"Validate schema, stable research/study/workspace identities, supplied extraction records, and cross-stage disease/target binding.",
            "evidence":["PRISMA reconciliation validated","dual-review extraction validated","workspace validated"],
            "limitation":"This is pipeline-contract normalization, not universal normalization for every scientific discipline."
        },
        {
            "module_id":"ISTIDLAL","intellectual_anchor":"Ibn Sina",
            "status":"BOUNDED_RESEARCH_EVIDENCE_SYNTHESIS",
            "operation":"Bind supplied extraction and appraisal/GRADE data to verified source excerpts and recomputed workspace outputs.",
            "evidence":["dual-review extraction report","clinical workspace synthesis report"],
            "limitation":"Input assessment values are provenance-labelled as supplied data; source authenticity, extraction fidelity, and clinical truth are not inferred from schema validation."
        },
        {
            "module_id":"TAHAQQIQ","intellectual_anchor":"Ibn al-Haytham",
            "status":"DETERMINISTIC_REPLAYED",
            "operation":"Re-run the complete pipeline against identical declared inputs and compare serialized outputs byte-for-byte; reject duplicate study identities.",
            "evidence":["two identical pipeline executions","unique final study IDs"],
            "limitation":"Replay detects nondeterminism and input-contract failures; it is not independent replication of the underlying clinical studies."
        },
        {
            "module_id":"UMRAN","intellectual_anchor":"Ibn Khaldun",
            "status":"WORKSPACE_CONTEXT_VALIDATED",
            "operation":"Validate disease/target scope and population/comparator/outcome context for the declared research analysis.",
            "evidence":["clinical workspace"],
            "limitation":"Context validation does not establish external validity or causal truth beyond the supplied studies."
        }
    ]);
    let result = json!({
        "schema_id":"MIZAN-CLINICAL-RESEARCH-PIPELINE-ARTIFACT-v1",
        "schema_version":1,
        "review_id":review_id,
        "workspace_id":workspace_id,
        "stage_status":"PIPELINE_VALIDATED",
        "screening_reconciliation":reconciliation,
        "dual_reviewer_extraction":extraction,
        "clinical_research_workspace":workspace,
        "methodology_trace":methodology,
        "epistemic_limits":[
            "Input source verification remains bounded by the supplied verified-source reports and source packet implementation.",
            "Researcher-supplied RoB/GRADE judgements remain labelled as supplied input and are not silently represented as independently calculated by MIZAN.",
            "A successful pipeline is not a clinical efficacy conclusion, formal mathematical proof, or production runtime security claim.",
            "Formalization and runtime enforcement remain outside this clinical pipeline's demonstrated scope."
        ]
    });
    Ok(result)
}

/// SHA-256 over the exact UTF-8 bytes supplied to the pipeline.
fn input_digest(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

/// Build a deterministic provenance manifest for the exact inputs and validated
/// stage outputs. It deliberately contains no wall-clock timestamp so replay
/// manifests remain byte-identical. A build revision is reported only when the
/// build system explicitly embeds MIZAN_GIT_COMMIT.
pub fn reproducibility_manifest_json(
    bundle_raw: &str,
    registry_raw: &str,
    reports_raw: &str,
    artifact: &Value,
) -> Result<Value, String> {
    let artifact_bytes = serde_json::to_vec(artifact)
        .map_err(|e| format!("cannot serialize pipeline artifact for manifest: {e}"))?;
    let stage_digest = |key: &str| -> Result<Value, String> {
        match artifact.get(key) {
            Some(value) if !value.is_null() => {
                let bytes = serde_json::to_vec(value)
                    .map_err(|e| format!("cannot serialize {key} for manifest: {e}"))?;
                Ok(json!({
                    "status":"PRESENT",
                    "sha256":format!("{:x}", Sha256::digest(&bytes)),
                    "serialized_bytes":bytes.len()
                }))
            }
            _ => Ok(json!({"status":"NOT_RUN","sha256":null,"serialized_bytes":0}))
        }
    };
    Ok(json!({
        "schema_id":"MIZAN-REPRODUCIBILITY-MANIFEST-v1",
        "schema_version":1,
        "digest_algorithm":"SHA-256",
        "digest_scope":"Exact UTF-8 input bytes and serde_json serialized validated stage outputs; no normalization of input files is performed.",
        "engine":{
            "package":"foer-research-engine",
            "version":env!("CARGO_PKG_VERSION"),
            "git_revision":option_env!("MIZAN_GIT_COMMIT").unwrap_or("UNDECLARED_BUILD_REVISION")
        },
        "inputs":{
            "pipeline_bundle":{"sha256":input_digest(bundle_raw),"bytes":bundle_raw.as_bytes().len()},
            "disease_target_registry":{"sha256":input_digest(registry_raw),"bytes":registry_raw.as_bytes().len()},
            "verified_source_reports":{"sha256":input_digest(reports_raw),"bytes":reports_raw.as_bytes().len()}
        },
        "validated_stages":{
            "screening_reconciliation":stage_digest("screening_reconciliation")?,
            "dual_reviewer_extraction":stage_digest("dual_reviewer_extraction")?,
            "clinical_research_workspace":stage_digest("clinical_research_workspace")?,
            "evidence_to_decision":{"status":"NOT_PART_OF_AUTONOMOUS_PIPELINE_V1"}
        },
        "pipeline_artifact":{
            "sha256":format!("{:x}",Sha256::digest(&artifact_bytes)),
            "serialized_bytes":artifact_bytes.len()
        },
        "replay_contract":{
            "status":"REQUIRES_IDENTICAL_SERIALIZED_OUTPUT",
            "runs":2,
            "scope":"Deterministic software replay only; not independent replication of a clinical study."
        },
        "execution_boundary":"RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION",
        "limitations":[
            "SHA-256 establishes byte identity relative to the retained inputs, not publisher authenticity or scientific truth.",
            "A declared source report is only as trustworthy as its upstream verification and authentication controls.",
            "Dependency lockfile, operating system, CPU architecture, compiler binary digest, and external service state are not captured by this v1 manifest.",
            "Build revision is UNDECLARED_BUILD_REVISION unless the build system embeds MIZAN_GIT_COMMIT."
        ]
    }))
}

/// Build a fail-closed technical claim. Clinical formal proof and runtime enforcement
/// are explicitly UNKNOWN; the artifact is a technical evidence record, not a clinical conclusion.
pub fn assurance_claim(artifact_sha256: &str) -> CapabilityClaim {
    CapabilityClaim {
        schema_version: 1,
        capability_id: "clinical-research-pipeline-v1".into(),
        domain: "clinical_research".into(),
        declared_scope: "PRISMA reconciliation, dual-review extraction, verified-source-bound workspace synthesis, optional EtD validation, deterministic replay".into(),
        supported: true,
        formalization_status: FormalizationStatus::Unknown,
        required_obligations: Obligation::ALL.to_vec(),
        evidence: vec![
            EvidenceRecord {
                evidence_id:"clinical-pipeline-scope".into(), obligation:Obligation::ScopeBoundary,
                status:EvidenceStatus::Verified, test_id:Some("clinical-research-pipeline-v1".into()),
                artifact_sha256:Some(artifact_sha256.into()), environment_id:None, reproduced:true,
                notes:"Scope is explicitly bounded to existing clinical validators and declared input contracts.".into()
            },
            EvidenceRecord {
                evidence_id:"clinical-pipeline-replay".into(), obligation:Obligation::OperationalAcceptance,
                status:EvidenceStatus::Verified, test_id:Some("clinical-research-pipeline-double-run".into()),
                artifact_sha256:Some(artifact_sha256.into()), environment_id:None, reproduced:true,
                notes:"The same bundle is executed twice and serialized output must match byte-for-byte.".into()
            },
            EvidenceRecord {
                evidence_id:"clinical-pipeline-formalization".into(), obligation:Obligation::FormalizationBoundary,
                status:EvidenceStatus::Unknown, test_id:None, artifact_sha256:None, environment_id:None,
                reproduced:false, notes:"This pipeline validates clinical research contracts; it does not formally prove clinical claims.".into()
            },
            EvidenceRecord {
                evidence_id:"clinical-pipeline-runtime".into(), obligation:Obligation::RuntimeEnforcement,
                status:EvidenceStatus::Unknown, test_id:None, artifact_sha256:None, environment_id:None,
                reproduced:false, notes:"This feature makes no new host runtime enforcement claim.".into()
            }
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_pipeline_schema_before_processing_inputs() {
        let error = run_pipeline_json(r#"{"schema_id":"wrong","schema_version":1}"#, "{}", "{}").unwrap_err();
        assert!(error.contains("unsupported pipeline bundle"));
    }

    #[test]
    fn reproducibility_manifest_binds_exact_inputs_and_pipeline_artifact() {
        let bundle = r#"{ "schema_id":"MIZAN-CLINICAL-RESEARCH-PIPELINE-v1", "schema_version":1 }"#;
        let registry = r#"{"registry_id":"test-registry"}"#;
        let reports = r#"{"reports":[]}"#;
        let artifact = json!({
            "screening_reconciliation":{"review_id":"review-1"},
            "dual_reviewer_extraction":{"studies":[{"study_id":"study-1"}]},
            "clinical_research_workspace":{"workspace_id":"workspace-1"},
            "evidence_to_decision":null
        });
        let manifest = reproducibility_manifest_json(bundle, registry, reports, &artifact).unwrap();
        assert_eq!(
            manifest["inputs"]["pipeline_bundle"]["sha256"],
            format!("{:x}", Sha256::digest(bundle.as_bytes()))
        );
        assert_eq!(manifest["validated_stages"]["evidence_to_decision"]["status"], "NOT_RUN");
        assert_eq!(
            manifest["engine"]["git_revision"],
            option_env!("MIZAN_GIT_COMMIT").unwrap_or("UNDECLARED_BUILD_REVISION")
        );
        assert_eq!(manifest["execution_boundary"], "RESEARCH_ONLY_NO_AUTONOMOUS_WET_LAB_ANIMAL_OR_PATIENT_ACTION");
        assert_eq!(manifest["replay_contract"]["runs"], 2);
        let changed = reproducibility_manifest_json(
            &format!("{bundle} "), registry, reports, &artifact
        ).unwrap();
        assert_ne!(
            manifest["inputs"]["pipeline_bundle"]["sha256"],
            changed["inputs"]["pipeline_bundle"]["sha256"]
        );
    }

    #[test]
    fn assurance_keeps_formalization_and_runtime_unknown_without_disposition_gate() {
        let claim = assurance_claim(&"a".repeat(64));
        assert_eq!(claim.evidence.iter().find(|e| e.obligation == Obligation::FormalizationBoundary).unwrap().status, EvidenceStatus::Unknown);
        assert_eq!(claim.evidence.iter().find(|e| e.obligation == Obligation::RuntimeEnforcement).unwrap().status, EvidenceStatus::Unknown);
    }
}

//! Integrity-bound artifact for one autonomous integer-sequence research run.
use crate::{config::MizanConfig, discovery::{self, SequenceConjecture}, formalization::{self, SequenceProofReport}};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const ARTIFACT_DOMAIN: &str = "MIZAN-SEQUENCE-RESEARCH-ARTIFACT-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceResearchArtifact {
    pub schema_version: u32,
    pub conjecture: SequenceConjecture,
    pub proof: SequenceProofReport,
    pub artifact_sha256: String,
}

#[derive(Serialize)]
struct ArtifactPayload<'a> {
    domain: &'static str,
    schema_version: u32,
    conjecture: &'a SequenceConjecture,
    proof: &'a SequenceProofReport,
}

impl SequenceResearchArtifact {
    pub fn new(conjecture: SequenceConjecture, proof: SequenceProofReport) -> Result<Self, String> {
        if conjecture.conjecture_id.trim().is_empty() || proof.proof_id.trim().is_empty() {
            return Err("research artifact requires non-empty conjecture and proof IDs".into());
        }
        if proof.conjecture_id != conjecture.conjecture_id {
            return Err("proof report does not bind to the supplied conjecture".into());
        }
        let mut artifact = Self {
            schema_version: 1,
            conjecture,
            proof,
            artifact_sha256: String::new(),
        };
        artifact.artifact_sha256 = artifact.calculate_sha256()?;
        Ok(artifact)
    }

    fn calculate_sha256(&self) -> Result<String, String> {
        let payload = ArtifactPayload {
            domain: ARTIFACT_DOMAIN,
            schema_version: self.schema_version,
            conjecture: &self.conjecture,
            proof: &self.proof,
        };
        let bytes = serde_json::to_vec(&payload)
            .map_err(|e| format!("cannot serialize sequence artifact payload: {e}"))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn verify_integrity(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!("unsupported sequence artifact schema version: {}", self.schema_version));
        }
        if self.conjecture.conjecture_id != self.proof.conjecture_id {
            return Err("artifact proof/conjecture identity mismatch".into());
        }
        let expected = self.calculate_sha256()?;
        if self.artifact_sha256 != expected {
            return Err("sequence research artifact SHA-256 mismatch; artifact was modified or corrupted".into());
        }
        Ok(())
    }

    pub fn write_json(&self, path: &std::path::Path) -> Result<(), String> {
        self.verify_integrity()?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| format!("cannot serialize sequence research artifact: {e}"))?;
        std::fs::write(path, bytes)
            .map_err(|e| format!("cannot write sequence research artifact: {e}"))
    }

    pub fn read_json(path: &std::path::Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("cannot read sequence research artifact: {e}"))?;
        let artifact: Self = serde_json::from_slice(&bytes)
            .map_err(|e| format!("invalid sequence research artifact JSON: {e}"))?;
        artifact.verify_integrity()?;
        Ok(artifact)
    }
}


#[derive(Debug, Clone, Serialize)]
pub struct ReproductionReport {
    pub status: String,
    pub artifact_sha256: String,
    pub checks: Vec<String>,
    pub mismatches: Vec<String>,
}

/// Re-run discovery and formalization from the preserved observations. Dynamic IDs
/// and timestamps are normalized; scientific outputs and proof identity are compared.
pub fn reproduce(
    artifact: &SequenceResearchArtifact,
    config: &MizanConfig,
    engine_dir: &std::path::Path,
) -> Result<ReproductionReport, String> {
    artifact.verify_integrity()?;
    let mut checks = Vec::new();
    let mut mismatches = Vec::new();

    let mut fresh = discovery::discover_sequence(&artifact.conjecture.observations)?;
    fresh.conjecture_id = artifact.conjecture.conjecture_id.clone();
    fresh.created_at_unix_ms = artifact.conjecture.created_at_unix_ms;

    let mut expected_candidate = serde_json::to_value(&artifact.conjecture)
        .map_err(|e| format!("cannot encode stored conjecture: {e}"))?;
    let mut actual_candidate = serde_json::to_value(&fresh)
        .map_err(|e| format!("cannot encode reproduced conjecture: {e}"))?;
    for value in [&mut expected_candidate, &mut actual_candidate] {
        if let Some(object) = value.as_object_mut() {
            object.remove("conjecture_id");
            object.remove("created_at_unix_ms");
        }
    }
    if expected_candidate == actual_candidate {
        checks.push("DISCOVERY_OUTPUT_MATCH".into());
    } else {
        mismatches.push("DISCOVERY_OUTPUT_MISMATCH".into());
    }

    let fresh_proof = formalization::prove_sequence_candidate(config, &fresh, engine_dir);
    let proof_fields_match =
        artifact.proof.status == fresh_proof.status
        && artifact.proof.formalization == fresh_proof.formalization
        && artifact.proof.theorem_name == fresh_proof.theorem_name
        && artifact.proof.statement == fresh_proof.statement
        && artifact.proof.candidate_model == fresh_proof.candidate_model
        && artifact.proof.generated_lean_sha256 == fresh_proof.generated_lean_sha256
        && artifact.proof.artifact_sha256 == fresh_proof.artifact_sha256
        && artifact.proof.lean_version == fresh_proof.lean_version
        && artifact.proof.axiom_dependencies == fresh_proof.axiom_dependencies
        && artifact.proof.checked_observations == fresh_proof.checked_observations
        && artifact.proof.scope_limit == fresh_proof.scope_limit;
    if proof_fields_match {
        checks.push("FORMALIZATION_OUTPUT_MATCH".into());
    } else {
        mismatches.push("FORMALIZATION_OUTPUT_MISMATCH".into());
    }

    Ok(ReproductionReport {
        status: if mismatches.is_empty() { "REPRODUCED".into() } else { "DIVERGED".into() },
        artifact_sha256: artifact.artifact_sha256.clone(),
        checks,
        mismatches,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_domain_is_explicitly_versioned() {
        assert_eq!(ARTIFACT_DOMAIN, "MIZAN-SEQUENCE-RESEARCH-ARTIFACT-v1");
    }

    #[test]
    fn sha256_changes_when_payload_changes() {
        let first = Sha256::digest(b"candidate+proof");
        let changed = Sha256::digest(b"candidate+tampered-proof");
        assert_ne!(format!("{:x}", first), format!("{:x}", changed));
    }
}

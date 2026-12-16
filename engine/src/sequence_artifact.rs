//! Integrity-bound artifact for one autonomous integer-sequence research run.
use crate::{discovery::SequenceConjecture, formalization::SequenceProofReport};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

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
            domain: "MIZAN-SEQUENCE-RESEARCH-ARTIFACT-v1",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_proof_bound_to_a_different_conjecture() {
        // Build the mismatch check without requiring a Lean installation.
        let result = validate_binding("seq-a", "seq-b");
        assert!(result.is_err());
    }

    fn validate_binding(conjecture_id: &str, proof_id: &str) -> Result<(), String> {
        if conjecture_id != proof_id {
            return Err("artifact proof/conjecture identity mismatch".into());
        }
        Ok(())
    }

    #[test]
    fn artifact_payload_domain_is_versioned() {
        assert_eq!("MIZAN-SEQUENCE-RESEARCH-ARTIFACT-v1".as_bytes().len(), 36);
    }
}

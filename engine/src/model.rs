use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", content = "detail", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProofStatus {
    FormallyProven,
    ProofFailed(String),
    Unknown(String),
}

impl ProofStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::FormallyProven => "FORMALLY_PROVEN",
            Self::ProofFailed(_) => "PROOF_FAILED",
            Self::Unknown(_) => "UNKNOWN",
        }
    }
    pub fn is_proven(&self) -> bool { matches!(self, Self::FormallyProven) }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationReport {
    pub schema_version: u32,
    pub run_id: String,
    pub created_at_unix_ms: u64,
    pub project: String,
    pub module_name: String,
    pub theorem_name: String,
    #[serde(default)]
    pub expected_statement: String,
    pub status: ProofStatus,
    pub lean_version: String,
    // Digest of Rust source, Lean source, configuration and locked build inputs.
    pub source_sha256: String,
    #[serde(default)]
    pub config_sha256: String,
    #[serde(default)]
    pub statement_sha256: String,
    pub axiom_dependencies: Vec<String>,
    pub diagnostics: Vec<String>,
    pub human_action_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HumanDecision {
    pub run_id: String,
    pub decision: String,
    pub actor: String,
    pub rationale: String,
    pub created_at_unix_ms: u64,
    pub source_sha256: String,
    pub statement_sha256: String,
    pub report_sha256: String,
    pub signature_hex: String,
}

//! Evidence-gated capability assurance for the four MIZAN proof obligations.
//!
//! This module evaluates claims; it does not execute workloads, prove theorems,
//! or grant human acceptance. Evidence producers must supply independently
//! checkable artifacts and test/runtime identifiers.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const ASSURANCE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Obligation {
    ScopeBoundary,
    OperationalAcceptance,
    FormalizationBoundary,
    RuntimeEnforcement,
}

impl Obligation {
    pub const ALL: [Self; 4] = [
        Self::ScopeBoundary,
        Self::OperationalAcceptance,
        Self::FormalizationBoundary,
        Self::RuntimeEnforcement,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceStatus {
    Verified,
    Failed,
    Unknown,
    Incomplete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FormalizationStatus {
    FormallyProven,
    Bounded,
    Unsupported,
    Unknown,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HumanDisposition {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRecord {
    pub evidence_id: String,
    pub obligation: Obligation,
    pub status: EvidenceStatus,
    /// Stable test/probe identifier. Required for verified evidence.
    pub test_id: Option<String>,
    /// SHA-256 of the retained artifact. Required for verified evidence.
    pub artifact_sha256: Option<String>,
    /// Environment fingerprint for reproducibility and runtime evidence.
    pub environment_id: Option<String>,
    /// True only when the producer has replayed the evidence from declared inputs.
    pub reproduced: bool,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityClaim {
    pub schema_version: u32,
    pub capability_id: String,
    pub domain: String,
    pub declared_scope: String,
    pub supported: bool,
    pub formalization_status: FormalizationStatus,
    pub required_obligations: Vec<Obligation>,
    pub evidence: Vec<EvidenceRecord>,
    /// Human disposition is intentionally orthogonal to technical verification.
    pub human_disposition: HumanDisposition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssuranceStatus {
    Pass,
    Fail,
    Incomplete,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationResult {
    pub obligation: Obligation,
    pub status: AssuranceStatus,
    pub evidence_ids: Vec<String>,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssuranceReport {
    pub schema_version: u32,
    pub capability_id: String,
    pub status: AssuranceStatus,
    pub technical_verification: String,
    pub human_disposition: HumanDisposition,
    pub obligations: Vec<ObligationResult>,
    pub limitations: Vec<String>,
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn evaluate_obligation(
    obligation: Obligation,
    evidence: &[EvidenceRecord],
) -> ObligationResult {
    let matching: Vec<&EvidenceRecord> = evidence
        .iter()
        .filter(|record| record.obligation == obligation)
        .collect();
    let ids = matching.iter().map(|record| record.evidence_id.clone()).collect();

    if matching.is_empty() {
        return ObligationResult {
            obligation,
            status: AssuranceStatus::Incomplete,
            evidence_ids: ids,
            reasons: vec!["REQUIRED_EVIDENCE_MISSING".into()],
        };
    }

    let mut reasons = Vec::new();
    let mut saw_failure = false;
    let mut saw_unknown = false;
    let mut saw_incomplete = false;

    for record in &matching {
        if record.evidence_id.trim().is_empty() {
            reasons.push("EMPTY_EVIDENCE_ID".into());
            saw_incomplete = true;
        }
        match record.status {
            EvidenceStatus::Failed => {
                saw_failure = true;
                reasons.push(format!("EVIDENCE_FAILED:{}", record.evidence_id));
            }
            EvidenceStatus::Unknown => {
                saw_unknown = true;
                reasons.push(format!("EVIDENCE_UNKNOWN:{}", record.evidence_id));
            }
            EvidenceStatus::Incomplete => {
                saw_incomplete = true;
                reasons.push(format!("EVIDENCE_INCOMPLETE:{}", record.evidence_id));
            }
            EvidenceStatus::Verified => {
                if record.test_id.as_deref().unwrap_or("").trim().is_empty() {
                    saw_incomplete = true;
                    reasons.push(format!("TEST_ID_MISSING:{}", record.evidence_id));
                }
                if !record.artifact_sha256.as_deref().is_some_and(valid_sha256) {
                    saw_incomplete = true;
                    reasons.push(format!("ARTIFACT_DIGEST_INVALID:{}", record.evidence_id));
                }
                if !record.reproduced {
                    saw_incomplete = true;
                    reasons.push(format!("REPRODUCTION_NOT_CONFIRMED:{}", record.evidence_id));
                }
                if obligation == Obligation::RuntimeEnforcement
                    && record.environment_id.as_deref().unwrap_or("").trim().is_empty()
                {
                    saw_incomplete = true;
                    reasons.push(format!("RUNTIME_ENVIRONMENT_MISSING:{}", record.evidence_id));
                }
            }
        }
    }

    let status = if saw_failure {
        AssuranceStatus::Fail
    } else if saw_unknown {
        AssuranceStatus::Incomplete
    } else if saw_incomplete {
        AssuranceStatus::Incomplete
    } else {
        AssuranceStatus::Pass
    };

    ObligationResult { obligation, status, evidence_ids: ids, reasons }
}

/// Evaluate all four proof obligations. Missing obligations are always INCOMPLETE.
/// Unsupported capability claims are UNSUPPORTED, never PASS.
/// FORMALLY_PROVEN is not equivalent to human acceptance.
pub fn evaluate_claim(claim: &CapabilityClaim) -> AssuranceReport {
    let mut limitations = Vec::new();
    if claim.schema_version != ASSURANCE_SCHEMA_VERSION {
        limitations.push("SCHEMA_VERSION_UNSUPPORTED".into());
    }
    if claim.capability_id.trim().is_empty() || claim.domain.trim().is_empty() {
        limitations.push("CAPABILITY_ID_OR_DOMAIN_MISSING".into());
    }
    if claim.declared_scope.trim().is_empty() {
        limitations.push("DECLARED_SCOPE_MISSING".into());
    }

    let required: BTreeSet<Obligation> = claim.required_obligations.iter().copied().collect();
    let missing_from_contract: Vec<Obligation> = Obligation::ALL
        .into_iter()
        .filter(|obligation| !required.contains(obligation))
        .collect();
    if !missing_from_contract.is_empty() {
        limitations.push("CLAIM_MUST_ADDRESS_ALL_FOUR_OBLIGATIONS".into());
    }

    match claim.formalization_status {
        FormalizationStatus::Unsupported => limitations.push("FORMALIZATION_UNSUPPORTED".into()),
        FormalizationStatus::Unknown => limitations.push("FORMALIZATION_STATUS_UNKNOWN".into()),
        FormalizationStatus::Bounded => limitations.push("FORMALIZATION_IS_BOUNDED".into()),
        FormalizationStatus::NotApplicable => limitations.push("FORMALIZATION_NOT_APPLICABLE".into()),
        FormalizationStatus::FormallyProven => {}
    }

    let mut obligations = Vec::new();
    for obligation in Obligation::ALL {
        if required.contains(&obligation) {
            obligations.push(evaluate_obligation(obligation, &claim.evidence));
        } else {
            obligations.push(ObligationResult {
                obligation,
                status: AssuranceStatus::Incomplete,
                evidence_ids: Vec::new(),
                reasons: vec!["OBLIGATION_OMITTED_FROM_CLAIM".into()],
            });
        }
    }

    let status = if !claim.supported {
        AssuranceStatus::Unsupported
    } else if claim.schema_version != ASSURANCE_SCHEMA_VERSION
        || claim.capability_id.trim().is_empty()
        || claim.domain.trim().is_empty()
        || claim.declared_scope.trim().is_empty()
        || !missing_from_contract.is_empty()
    {
        AssuranceStatus::Incomplete
    } else if obligations.iter().any(|item| item.status == AssuranceStatus::Fail) {
        AssuranceStatus::Fail
    } else if obligations.iter().any(|item| item.status != AssuranceStatus::Pass)
        || matches!(claim.formalization_status, FormalizationStatus::Unsupported | FormalizationStatus::Unknown)
    {
        AssuranceStatus::Incomplete
    } else {
        AssuranceStatus::Pass
    };

    AssuranceReport {
        schema_version: ASSURANCE_SCHEMA_VERSION,
        capability_id: claim.capability_id.clone(),
        status,
        technical_verification: match status {
            AssuranceStatus::Pass => "FOUR_OBLIGATIONS_VERIFIED".into(),
            AssuranceStatus::Fail => "EVIDENCE_CONTRADICTION_OR_FAILURE".into(),
            AssuranceStatus::Incomplete => "INSUFFICIENT_OR_BOUNDED_EVIDENCE".into(),
            AssuranceStatus::Unsupported => "CAPABILITY_NOT_SUPPORTED".into(),
        },
        human_disposition: claim.human_disposition,
        obligations,
        limitations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(obligation: Obligation) -> EvidenceRecord {
        EvidenceRecord {
            evidence_id: format!("evidence-{obligation:?}"),
            obligation,
            status: EvidenceStatus::Verified,
            test_id: Some(format!("TEST-{obligation:?}")),
            artifact_sha256: Some("a".repeat(64)),
            environment_id: (obligation == Obligation::RuntimeEnforcement)
                .then(|| "linux-x86_64-cgroupv2-bwrap".into()),
            reproduced: true,
            notes: "test fixture only".into(),
        }
    }

    fn claim() -> CapabilityClaim {
        CapabilityClaim {
            schema_version: ASSURANCE_SCHEMA_VERSION,
            capability_id: "math.integer-sequence".into(),
            domain: "mathematics".into(),
            declared_scope: "bounded supported integer sequence families".into(),
            supported: true,
            formalization_status: FormalizationStatus::FormallyProven,
            required_obligations: Obligation::ALL.to_vec(),
            evidence: Obligation::ALL.into_iter().map(evidence).collect(),
            human_disposition: HumanDisposition::Pending,
        }
    }

    #[test]
    fn all_four_verified_obligations_pass_technical_gate_but_not_human_acceptance() {
        let report = evaluate_claim(&claim());
        assert_eq!(report.status, AssuranceStatus::Pass);
        assert_eq!(report.human_disposition, HumanDisposition::Pending);
        assert_eq!(report.technical_verification, "FOUR_OBLIGATIONS_VERIFIED");
    }

    #[test]
    fn missing_runtime_evidence_is_incomplete_not_pass() {
        let mut input = claim();
        input.evidence.retain(|item| item.obligation != Obligation::RuntimeEnforcement);
        let report = evaluate_claim(&input);
        assert_eq!(report.status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn unsupported_claim_cannot_pass() {
        let mut input = claim();
        input.supported = false;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Unsupported);
    }

    #[test]
    fn failed_evidence_fails_closed() {
        let mut input = claim();
        input.evidence[0].status = EvidenceStatus::Failed;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Fail);
    }

    #[test]
    fn malformed_digest_does_not_count_as_verified() {
        let mut input = claim();
        input.evidence[0].artifact_sha256 = Some("not-a-digest".into());
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn evidence_without_reproduction_is_incomplete() {
        let mut input = claim();
        input.evidence[1].reproduced = false;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn runtime_evidence_requires_environment_fingerprint() {
        let mut input = claim();
        let runtime = input.evidence.iter_mut()
            .find(|item| item.obligation == Obligation::RuntimeEnforcement).unwrap();
        runtime.environment_id = None;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn omitting_any_proof_obligation_is_incomplete() {
        let mut input = claim();
        input.required_obligations.pop();
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn formalization_unknown_is_not_a_proof() {
        let mut input = claim();
        input.formalization_status = FormalizationStatus::Unknown;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn unsupported_formalization_cannot_pass() {
        let mut input = claim();
        input.formalization_status = FormalizationStatus::Unsupported;
        assert_eq!(evaluate_claim(&input).status, AssuranceStatus::Incomplete);
    }

    #[test]
    fn bounded_formalization_passes_only_with_explicit_boundary() {
        let mut input = claim();
        input.formalization_status = FormalizationStatus::Bounded;
        let report = evaluate_claim(&input);
        assert_eq!(report.status, AssuranceStatus::Pass);
        assert!(report.limitations.iter().any(|item| item == "FORMALIZATION_IS_BOUNDED"));
    }

    #[test]
    fn human_rejection_does_not_rewrite_technical_evidence() {
        let mut input = claim();
        input.human_disposition = HumanDisposition::Rejected;
        let report = evaluate_claim(&input);
        assert_eq!(report.status, AssuranceStatus::Pass);
        assert_eq!(report.human_disposition, HumanDisposition::Rejected);
    }
}

// Medical provenance enforcement is versioned with the dossier schema below.
use crate::{authority, methodology::MethodologyStep};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchDossierInput {
    pub question: String,
    pub domain: Vec<String>,
    #[serde(default)]
    pub variables: Vec<ResearchVariable>,
    #[serde(default)]
    pub assumptions: Vec<String>,
    #[serde(default)]
    pub sources: Vec<ResearchSource>,
    #[serde(default)]
    pub hypotheses: Vec<ResearchHypothesis>,
    #[serde(default)]
    pub evidence: Vec<ResearchEvidence>,
    #[serde(default)]
    pub context: ResearchContext,
    #[serde(default)]
    pub drug_development: Option<DrugDevelopmentPlan>,
    #[serde(default)]
    pub accuracy_profile: Option<ResearchAccuracyProfile>,
    #[serde(default)]
    pub source_package: Option<String>,
    #[serde(default)]
    pub source_report_sha256: Option<String>,
    #[serde(default)]
    pub bridge_sha256: Option<String>,
    #[serde(default)]
    pub bridge_generated_at_utc: Option<String>,
    #[serde(default)]
    pub candidate_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchVariable {
    pub name: String,
    pub definition: String,
    #[serde(default)]
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchSource {
    pub source_id: String,
    pub citation: String,
    pub url: String,
    pub license: String,
    #[serde(default = "default_source_class")]
    pub source_class: String,
    pub epistemic_status: String,
    #[serde(default)]
    pub witness_id: Option<String>,
    #[serde(default)]
    pub page_or_folio: Option<String>,
    #[serde(default)]
    pub text_verification_status: Option<String>,
    #[serde(default)]
    pub iiif_manifest_url: Option<String>,
}

fn default_source_class() -> String { "UNCLASSIFIED".into() }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchHypothesis {
    pub hypothesis_id: String,
    pub statement: String,
    #[serde(default)]
    pub premises: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvidenceOutcome {
    Supports,
    Refutes,
    Inconclusive,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchEvidence {
    pub evidence_id: String,
    pub hypothesis_id: String,
    pub description: String,
    pub method: String,
    pub outcome: EvidenceOutcome,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub source_chunk_id: Option<String>,
    #[serde(default)]
    pub source_page_or_folio: Option<String>,
    #[serde(default)]
    pub source_chunk_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DrugDevelopmentPlan {
    pub target_disease: String,
    pub unmet_medical_need: String,
    pub candidate_id: String,
    pub candidate_name: String,
    pub candidate_identity_status: String,
    pub development_stage: String,
    pub human_use_status: String,
    pub formulation: DrugFormulation,
    #[serde(default)]
    pub dose_evidence: Vec<DoseEvidenceRecord>,
    #[serde(default)]
    pub safety_evidence: Vec<SafetyEvidenceRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DrugFormulation {
    pub dosage_form: String,
    pub route: String,
    pub formulation_status: String,
    pub components: Vec<FormulationComponent>,
    #[serde(default)]
    pub quality_attributes: Vec<FormulationQualityAttribute>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FormulationComponent {
    pub component_name: String,
    pub role: String,
    #[serde(default)]
    pub amount_value: Option<String>,
    #[serde(default)]
    pub amount_unit: Option<String>,
    pub amount_basis: String,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FormulationQualityAttribute {
    pub attribute_name: String,
    pub specification: String,
    pub test_method: String,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DoseEvidenceRecord {
    pub context: String,
    pub population_or_model: String,
    pub amount_value: String,
    pub amount_unit: String,
    pub route: String,
    pub schedule: String,
    pub duration: String,
    pub evidence_status: String,
    pub rationale: String,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SafetyEvidenceRecord {
    pub population_or_model: String,
    pub safety_endpoint: String,
    pub finding: String,
    pub evidence_status: String,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchContext {
    #[serde(default)]
    pub population: String,
    #[serde(default)]
    pub time_period: String,
    #[serde(default)]
    pub geography: String,
    #[serde(default)]
    pub causal_mechanism: String,
    #[serde(default)]
    pub confounders: Vec<String>,
    #[serde(default)]
    pub generalization_boundary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchAccuracyProfile {
    pub structure_or_identity: String,
    pub descriptors_or_calculations: String,
    pub biological_activity: String,
    pub human_dose: String,
    pub clinical_efficacy_safety: String,
    pub human_authority: String,
    pub use_boundary: String,
    pub researcher_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HypothesisAssessment {
    pub hypothesis_id: String,
    pub supporting_evidence: usize,
    pub refuting_evidence: usize,
    pub inconclusive_evidence: usize,
    pub disposition: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchAnalysis {
    pub hypothesis_assessments: Vec<HypothesisAssessment>,
    pub methodology_trace: Vec<MethodologyStep>,
    pub overall_status: String,
    pub epistemic_limit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchDossier {
    pub schema_version: u32,
    pub dossier_id: String,
    pub created_at_unix_ms: u64,
    pub question: String,
    pub domain: Vec<String>,
    pub variables: Vec<ResearchVariable>,
    pub assumptions: Vec<String>,
    pub sources: Vec<ResearchSource>,
    pub hypotheses: Vec<ResearchHypothesis>,
    pub evidence: Vec<ResearchEvidence>,
    pub context: ResearchContext,
    #[serde(default)]
    pub drug_development: Option<DrugDevelopmentPlan>,
    #[serde(default)]
    pub accuracy_profile: Option<ResearchAccuracyProfile>,
    #[serde(default)]
    pub source_package: Option<String>,
    #[serde(default)]
    pub source_report_sha256: Option<String>,
    #[serde(default)]
    pub bridge_sha256: Option<String>,
    #[serde(default)]
    pub bridge_generated_at_utc: Option<String>,
    #[serde(default)]
    pub candidate_count: Option<usize>,
    pub analysis: ResearchAnalysis,
    /// Legacy-compatible disposition label. It never blocks local exploration or research recording.
    pub human_review_status: String,
    /// Human authorization is not a prerequisite for scientific exploration.
    #[serde(default)]
    pub exploration_authorization_required: bool,
    /// Human disposition is optional for continued research and separate from technical verification.
    #[serde(default = "default_human_disposition_status")]
    pub human_disposition_status: String,
    /// Separate authorization may be required for high-consequence high-consequence external actions.
    #[serde(default = "default_high_consequence_action_authorization_required")]
    pub high_consequence_action_authorization_required: bool,
}

fn default_human_disposition_status() -> String {
    "PENDING_OPTIONAL_HUMAN_DISPOSITION".into()
}

fn default_high_consequence_action_authorization_required() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResearchHumanDecision {
    pub dossier_id: String,
    pub dossier_record_sha256: String,
    pub decision: String,
    pub actor: String,
    pub rationale: String,
    pub created_at_unix_ms: u64,
    pub signature_hex: String,
}

impl ResearchDossier {
    pub fn build(input: ResearchDossierInput) -> Result<Self, String> {
        let normalized = normalize(input)?;
        let analysis = analyze(&normalized);
        let created_at_unix_ms = authority::now_unix_ms();
        let identity_bytes = serde_json::to_vec(&normalized)
            .map_err(|e| format!("cannot canonicalize research input: {e}"))?;
        let mut identity = Sha256::new();
        identity.update(b"MIZAN-RESEARCH-DOSSIER-ID-v1\0");
        identity.update(&identity_bytes);
        identity.update(created_at_unix_ms.to_be_bytes());
        let digest = format!("{:x}", identity.finalize());
        Ok(Self {
            schema_version: 1,
            dossier_id: format!("dossier-{}", &digest[..24]),
            created_at_unix_ms,
            question: normalized.question,
            domain: normalized.domain,
            variables: normalized.variables,
            assumptions: normalized.assumptions,
            sources: normalized.sources,
            hypotheses: normalized.hypotheses,
            evidence: normalized.evidence,
            context: normalized.context,
            drug_development: normalized.drug_development,
            accuracy_profile: normalized.accuracy_profile,
            source_package: normalized.source_package,
            source_report_sha256: normalized.source_report_sha256,
            bridge_sha256: normalized.bridge_sha256,
            bridge_generated_at_utc: normalized.bridge_generated_at_utc,
            candidate_count: normalized.candidate_count,
            analysis,
            // Retained for existing consumers; this is a disposition state, not an exploration gate.
            human_review_status: "PENDING_HUMAN_REVIEW".into(),
            exploration_authorization_required: false,
            human_disposition_status: default_human_disposition_status(),
            high_consequence_action_authorization_required: true,
        })
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| format!("cannot serialize research dossier: {e}"))
    }
}

fn normalize(mut input: ResearchDossierInput) -> Result<ResearchDossierInput, String> {
    input.question = input.question.split_whitespace().collect::<Vec<_>>().join(" ");
    if input.question.is_empty() { return Err("research question is required".into()); }
    for value in &mut input.domain { *value = value.trim().to_ascii_lowercase(); }
    input.domain.retain(|value| !value.is_empty());
    input.domain.sort();
    input.domain.dedup();
    if input.domain.is_empty() { return Err("at least one research domain is required".into()); }

    let mut variable_names = BTreeSet::new();
    for variable in &mut input.variables {
        variable.name = variable.name.trim().to_string();
        variable.definition = variable.definition.trim().to_string();
        variable.unit = variable.unit.take().map(|unit| unit.trim().to_string()).filter(|unit| !unit.is_empty());
        if variable.name.is_empty() || variable.definition.is_empty() {
            return Err("every variable requires a name and definition".into());
        }
        if !variable_names.insert(variable.name.to_ascii_lowercase()) {
            return Err(format!("duplicate research variable: {}", variable.name));
        }
    }
    input.assumptions = input.assumptions.into_iter()
        .map(|value| value.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|value| !value.is_empty()).collect();

    let mut source_ids = BTreeSet::new();
    for source in &mut input.sources {
        source.source_id = source.source_id.trim().to_string();
        source.citation = source.citation.trim().to_string();
        source.url = source.url.trim().to_string();
        source.license = source.license.trim().to_string();
        source.source_class = source.source_class.trim().to_ascii_uppercase();
        source.epistemic_status = source.epistemic_status.trim().to_string();
        source.witness_id = source.witness_id.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        source.page_or_folio = source.page_or_folio.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        source.text_verification_status = source.text_verification_status.take().map(|value| value.trim().to_ascii_uppercase()).filter(|value| !value.is_empty());
        source.iiif_manifest_url = source.iiif_manifest_url.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        if source.iiif_manifest_url.as_deref().map(|url| !url.starts_with("https://")).unwrap_or(false) {
            return Err(format!("source {} has a non-HTTPS IIIF manifest URL", source.source_id));
        }
        let allowed_source_classes = ["QURAN", "HADITH", "TAFSIR", "CLASSICAL_MEDICAL_TEXT", "MANUSCRIPT_CATALOGUE", "HISTORICAL_ACCOUNT", "PRIMARY_EXPERIMENTAL_STUDY", "PRECLINICAL_STUDY", "CLINICAL_TRIAL", "SYSTEMATIC_REVIEW", "META_ANALYSIS", "GUIDELINE", "REGULATORY_DOCUMENT", "PHARMACOPEIA_STANDARD", "OTHER", "UNCLASSIFIED"];
        if !allowed_source_classes.contains(&source.source_class.as_str()) {
            return Err(format!("unsupported research source class: {}", source.source_class));
        }
        if source.source_id.is_empty() || source.citation.is_empty()
            || !source.url.starts_with("https://") || source.license.is_empty()
            || source.epistemic_status.is_empty() {
            return Err("each source requires an ID, citation, HTTPS URL, license, and epistemic status".into());
        }
        if source.source_class == "CLASSICAL_MEDICAL_TEXT" {
            if source.witness_id.is_none() || source.page_or_folio.is_none() || source.text_verification_status.is_none() {
                return Err(format!("classical medical source {} requires a manuscript witness, page/folio, and text verification status", source.source_id));
            }
            if !["IMAGE_ONLY_NOT_TRANSCRIBED", "OCR_UNVERIFIED", "TRANSCRIPTION_UNVERIFIED"].contains(&source.text_verification_status.as_deref().unwrap_or("")) {
                return Err(format!("classical medical source {} cannot claim specialist collation until a signed corpus collation review exists", source.source_id));
            }
        }
        if !source_ids.insert(source.source_id.clone()) {
            return Err(format!("duplicate research source ID: {}", source.source_id));
        }
    }

    let mut hypothesis_ids = BTreeSet::new();
    for hypothesis in &mut input.hypotheses {
        hypothesis.hypothesis_id = hypothesis.hypothesis_id.trim().to_string();
        hypothesis.statement = hypothesis.statement.trim().to_string();
        hypothesis.premises = hypothesis.premises.iter()
            .map(|value| value.trim().to_string()).filter(|value| !value.is_empty()).collect();
        if hypothesis.hypothesis_id.is_empty() || hypothesis.statement.is_empty() {
            return Err("each hypothesis requires an ID and statement".into());
        }
        if !hypothesis_ids.insert(hypothesis.hypothesis_id.clone()) {
            return Err(format!("duplicate hypothesis ID: {}", hypothesis.hypothesis_id));
        }
    }
    if input.hypotheses.is_empty() { return Err("at least one explicit hypothesis is required".into()); }

    let mut evidence_ids = BTreeSet::new();
    for evidence in &mut input.evidence {
        evidence.evidence_id = evidence.evidence_id.trim().to_string();
        evidence.hypothesis_id = evidence.hypothesis_id.trim().to_string();
        evidence.description = evidence.description.trim().to_string();
        evidence.method = evidence.method.trim().to_ascii_uppercase();
        evidence.source_chunk_id = evidence.source_chunk_id.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        evidence.source_page_or_folio = evidence.source_page_or_folio.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        evidence.source_chunk_sha256 = evidence.source_chunk_sha256.take().map(|value| value.trim().to_ascii_lowercase()).filter(|value| !value.is_empty());
        if evidence.evidence_id.is_empty() || evidence.description.is_empty() || evidence.method.is_empty() {
            return Err("each evidence item requires an ID, description, and method".into());
        }
        if !evidence_ids.insert(evidence.evidence_id.clone()) {
            return Err(format!("duplicate evidence ID: {}", evidence.evidence_id));
        }
        if !hypothesis_ids.contains(&evidence.hypothesis_id) {
            return Err(format!("evidence {} references an unknown hypothesis", evidence.evidence_id));
        }
        if let Some(source_id) = &evidence.source_id {
            if !source_ids.contains(source_id) {
                return Err(format!("evidence {} references an unknown source", evidence.evidence_id));
            }
            let source = input.sources.iter().find(|source| &source.source_id == source_id).unwrap();
            if source.source_class == "CLASSICAL_MEDICAL_TEXT" {
                if !evidence.source_chunk_id.as_deref().map(is_sha256_hex).unwrap_or(false)
                    || evidence.source_page_or_folio.is_none()
                    || !evidence.source_chunk_sha256.as_deref().map(is_sha256_hex).unwrap_or(false) {
                    return Err(format!("evidence {} cites a classical medical text without a SHA-256 chunk ID, page/folio, and chunk SHA-256", evidence.evidence_id));
                }
                if evidence.outcome != EvidenceOutcome::Inconclusive {
                    return Err(format!("evidence {} cannot support or refute a classical medical claim before a signed specialist collation review is implemented", evidence.evidence_id));
                }
            }
        }
    }

    if let Some(plan) = &mut input.drug_development {
        validate_drug_development_plan(plan, &input.sources)?;
    }

    input.context.population = input.context.population.trim().to_string();
    input.context.time_period = input.context.time_period.trim().to_string();
    input.context.geography = input.context.geography.trim().to_string();
    input.context.causal_mechanism = input.context.causal_mechanism.trim().to_string();
    input.context.generalization_boundary = input.context.generalization_boundary.trim().to_string();
    input.context.confounders = input.context.confounders.iter()
        .map(|value| value.trim().to_string()).filter(|value| !value.is_empty()).collect();

    let has_bridge_metadata = input.source_package.is_some()
        || input.source_report_sha256.is_some()
        || input.bridge_sha256.is_some()
        || input.bridge_generated_at_utc.is_some()
        || input.candidate_count.is_some();
    if let Some(profile) = &mut input.accuracy_profile {
        profile.structure_or_identity = profile.structure_or_identity.trim().to_ascii_uppercase();
        profile.descriptors_or_calculations = profile.descriptors_or_calculations.trim().to_ascii_uppercase();
        profile.biological_activity = profile.biological_activity.trim().to_ascii_uppercase();
        profile.human_dose = profile.human_dose.trim().to_ascii_uppercase();
        profile.clinical_efficacy_safety = profile.clinical_efficacy_safety.trim().to_ascii_uppercase();
        profile.human_authority = profile.human_authority.trim().to_ascii_uppercase();
        profile.use_boundary = profile.use_boundary.trim().to_ascii_uppercase();
        profile.researcher_note = profile.researcher_note.trim().to_string();
        if [
            &profile.structure_or_identity,
            &profile.descriptors_or_calculations,
            &profile.biological_activity,
            &profile.human_dose,
            &profile.clinical_efficacy_safety,
            &profile.human_authority,
            &profile.use_boundary,
            &profile.researcher_note,
        ].iter().any(|value| value.is_empty()) {
            return Err("medical accuracy profile requires every field to be explicit".into());
        }
        if !["PENDING_HUMAN_REVIEW", "PENDING_OPTIONAL_HUMAN_DISPOSITION"].contains(&profile.human_authority.as_str()) {
            return Err("medical dossier disposition must be PENDING_HUMAN_REVIEW (legacy) or PENDING_OPTIONAL_HUMAN_DISPOSITION".into());
        }
        if profile.use_boundary != "NOT_FOR_HUMAN_USE" {
            return Err("medical package bridge inputs must remain NOT_FOR_HUMAN_USE".into());
        }
    }
    if has_bridge_metadata {
        if input.accuracy_profile.is_none() {
            return Err("medical bridge provenance requires a persisted accuracy_profile".into());
        }
        let source_package = input.source_package.as_mut()
            .ok_or_else(|| "medical bridge provenance requires source_package".to_string())?;
        *source_package = source_package.trim().to_string();
        if source_package.is_empty() {
            return Err("medical bridge source_package must not be empty".into());
        }
        let source_digest = input.source_report_sha256.as_mut()
            .ok_or_else(|| "medical bridge provenance requires source_report_sha256".to_string())?;
        *source_digest = source_digest.trim().to_ascii_lowercase();
        if !is_sha256_hex(source_digest) {
            return Err("source_report_sha256 must be a 64-character SHA-256 hex digest".into());
        }
        let bridge_digest = input.bridge_sha256.as_mut()
            .ok_or_else(|| "medical bridge provenance requires bridge_sha256".to_string())?;
        *bridge_digest = bridge_digest.trim().to_ascii_lowercase();
        if !is_sha256_hex(bridge_digest) {
            return Err("bridge_sha256 must be a 64-character SHA-256 hex digest".into());
        }
        let generated_at = input.bridge_generated_at_utc.as_mut()
            .ok_or_else(|| "medical bridge provenance requires bridge_generated_at_utc".to_string())?;
        *generated_at = generated_at.trim().to_string();
        if generated_at.is_empty() {
            return Err("bridge_generated_at_utc must not be empty".into());
        }
        if input.candidate_count == Some(0) {
            return Err("candidate_count must be greater than zero when present".into());
        }
    }
    Ok(input)
}

/// Verify the canonical digest of a bridge-generated JSON envelope.
/// Legacy research input without bridge metadata remains backward-compatible.
pub fn verify_bridge_envelope_json(raw: &[u8]) -> Result<(), String> {
    let mut value: serde_json::Value = serde_json::from_slice(raw)
        .map_err(|error| format!("invalid bridge JSON envelope: {error}"))?;
    let object = value.as_object_mut()
        .ok_or_else(|| "bridge JSON envelope must be an object".to_string())?;
    let has_bridge_fields = [
        "source_package",
        "source_report_sha256",
        "bridge_sha256",
        "bridge_generated_at_utc",
        "candidate_count",
    ].iter().any(|field| object.contains_key(*field));
    if !has_bridge_fields {
        return Ok(());
    }
    let claimed = object.get("bridge_sha256")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "bridge provenance is incomplete: bridge_sha256 is required".to_string())?
        .to_ascii_lowercase();
    if !is_sha256_hex(&claimed) {
        return Err("bridge_sha256 must be a 64-character SHA-256 hex digest".into());
    }
    object.remove("bridge_sha256");
    object.remove("bridge_generated_at_utc");
    let canonical = serde_json::to_vec(&value)
        .map_err(|error| format!("cannot canonicalize bridge JSON envelope: {error}"))?;
    let actual = format!("{:x}", Sha256::digest(&canonical));
    if actual != claimed {
        return Err("bridge SHA-256 mismatch: bridge output was modified after generation".into());
    }
    Ok(())
}

fn validate_drug_development_plan(
    plan: &mut DrugDevelopmentPlan,
    sources: &[ResearchSource],
) -> Result<(), String> {
    plan.target_disease = plan.target_disease.trim().to_string();
    plan.unmet_medical_need = plan.unmet_medical_need.trim().to_string();
    plan.candidate_id = plan.candidate_id.trim().to_string();
    plan.candidate_name = plan.candidate_name.trim().to_string();
    plan.candidate_identity_status = plan.candidate_identity_status.trim().to_ascii_uppercase();
    plan.development_stage = plan.development_stage.trim().to_ascii_uppercase();
    plan.human_use_status = plan.human_use_status.trim().to_ascii_uppercase();
    if plan.target_disease.is_empty() || plan.unmet_medical_need.is_empty()
        || plan.candidate_id.is_empty() || plan.candidate_name.is_empty()
        || plan.candidate_identity_status.is_empty() {
        return Err("drug development plan requires disease, unmet need, candidate identity, and identity status".into());
    }

    let allowed_stages = ["TARGET_CONCEPT", "IN_VITRO", "ANIMAL_PRECLINICAL", "CLINICAL_PHASE_I",
        "CLINICAL_PHASE_II", "CLINICAL_PHASE_III", "REGULATORY_APPROVED", "POST_MARKET_SURVEILLANCE"];
    if !allowed_stages.contains(&plan.development_stage.as_str()) {
        return Err(format!("unsupported drug development stage: {}", plan.development_stage));
    }
    let required_human_status = match plan.development_stage.as_str() {
        "TARGET_CONCEPT" | "IN_VITRO" | "ANIMAL_PRECLINICAL" => "NOT_FOR_HUMAN_USE",
        "CLINICAL_PHASE_I" | "CLINICAL_PHASE_II" | "CLINICAL_PHASE_III" => "INVESTIGATIONAL_ONLY_CLINICAL_TRIAL",
        "REGULATORY_APPROVED" | "POST_MARKET_SURVEILLANCE" => "REGULATORY_LABEL_REFERENCE_ONLY",
        _ => unreachable!(),
    };
    if plan.human_use_status != required_human_status {
        return Err(format!("human-use status {} conflicts with development stage {}; expected {}",
            plan.human_use_status, plan.development_stage, required_human_status));
    }
    // Evidence must never claim a later development stage than the candidate has reached.
    let development_stage_rank = match plan.development_stage.as_str() {
        "TARGET_CONCEPT" => 0,
        "IN_VITRO" => 1,
        "ANIMAL_PRECLINICAL" => 2,
        "CLINICAL_PHASE_I" => 3,
        "CLINICAL_PHASE_II" => 4,
        "CLINICAL_PHASE_III" => 5,
        "REGULATORY_APPROVED" => 6,
        "POST_MARKET_SURVEILLANCE" => 7,
        _ => unreachable!(),
    };

    plan.formulation.dosage_form = plan.formulation.dosage_form.trim().to_ascii_uppercase();
    plan.formulation.route = plan.formulation.route.trim().to_ascii_uppercase();
    plan.formulation.formulation_status = plan.formulation.formulation_status.trim().to_ascii_uppercase();
    if plan.formulation.dosage_form.is_empty() || plan.formulation.route.is_empty()
        || plan.formulation.formulation_status.is_empty() || plan.formulation.components.is_empty() {
        return Err("drug formulation requires dosage form, route, status, and at least one component".into());
    }

    let allowed_roles = ["ACTIVE_INGREDIENT", "CARRIER", "EXCIPIENT", "SOLVENT",
        "RECONSTITUTION_VEHICLE", "STABILIZER", "BUFFER", "OTHER"];
    let allowed_amount_basis = ["SOURCE_REPORTED_VIAL_CONTENT", "SOURCE_REPORTED_RECONSTITUTION_INSTRUCTION",
        "COMPUTATIONAL_PROPOSAL", "NOT_ESTABLISHED"];
    for component in &mut plan.formulation.components {
        component.component_name = component.component_name.trim().to_string();
        component.role = component.role.trim().to_ascii_uppercase();
        component.amount_value = component.amount_value.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        component.amount_unit = component.amount_unit.take().map(|value| value.trim().to_string()).filter(|value| !value.is_empty());
        component.amount_basis = component.amount_basis.trim().to_ascii_uppercase();
        if component.component_name.is_empty() || !allowed_roles.contains(&component.role.as_str())
            || !allowed_amount_basis.contains(&component.amount_basis.as_str()) {
            return Err("invalid drug formulation component name, role, or amount basis".into());
        }
        match (&component.amount_value, &component.amount_unit) {
            (Some(value), Some(unit)) => {
                let parsed = value.parse::<f64>().map_err(|_| format!("formulation amount for {} is not numeric", component.component_name))?;
                if !parsed.is_finite() || parsed <= 0.0 || unit.is_empty() || component.amount_basis == "NOT_ESTABLISHED" {
                    return Err(format!("formulation amount for {} must be positive, finite, unit-qualified, and have an evidence basis", component.component_name));
                }
            }
            (None, None) => {
                if component.amount_basis != "NOT_ESTABLISHED" {
                    return Err(format!("formulation component {} has no amount but is not marked NOT_ESTABLISHED", component.component_name));
                }
            }
            _ => return Err(format!("formulation component {} must specify both amount and unit or neither", component.component_name)),
        }
        if let Some(source_id) = &component.source_id {
            if !sources.iter().any(|source| &source.source_id == source_id) {
                return Err(format!("formulation component {} references an unknown source", component.component_name));
            }
        }
        if matches!(component.amount_basis.as_str(), "COMPUTATIONAL_PROPOSAL" | "NOT_ESTABLISHED")
            && component.source_id.is_some() {
            return Err(format!(
                "formulation component {} with amount basis {} must not carry a source ID",
                component.component_name, component.amount_basis
            ));
        }
        if component.amount_basis.starts_with("SOURCE_REPORTED") {
            let source_id = component.source_id.as_deref()
                .ok_or_else(|| format!("source-reported formulation amount for {} requires a source ID", component.component_name))?;
            let source = sources.iter().find(|source| source.source_id == source_id)
                .ok_or_else(|| format!("formulation component {} references an unknown source", component.component_name))?;
            if !["REGULATORY_DOCUMENT", "PHARMACOPEIA_STANDARD", "PRIMARY_EXPERIMENTAL_STUDY"].contains(&source.source_class.as_str()) {
                return Err(format!("source-reported formulation amount for {} requires a regulatory, pharmacopeial, or experimental source; found {}", component.component_name, source.source_class));
            }
        }
    }

    for attribute in &mut plan.formulation.quality_attributes {
        attribute.attribute_name = attribute.attribute_name.trim().to_string();
        attribute.specification = attribute.specification.trim().to_string();
        attribute.test_method = attribute.test_method.trim().to_string();
        if attribute.attribute_name.is_empty() || attribute.specification.is_empty() || attribute.test_method.is_empty() {
            return Err("formulation quality attributes require name, specification, and test method".into());
        }
        if let Some(source_id) = &attribute.source_id {
            if !sources.iter().any(|source| &source.source_id == source_id) {
                return Err(format!("quality attribute {} references an unknown source", attribute.attribute_name));
            }
        }
    }

    for dose in &mut plan.dose_evidence {
        dose.context = dose.context.trim().to_ascii_uppercase();
        dose.population_or_model = dose.population_or_model.trim().to_string();
        dose.amount_value = dose.amount_value.trim().to_string();
        dose.amount_unit = dose.amount_unit.trim().to_string();
        dose.route = dose.route.trim().to_string();
        dose.schedule = dose.schedule.trim().to_string();
        dose.duration = dose.duration.trim().to_string();
        dose.evidence_status = dose.evidence_status.trim().to_ascii_uppercase();
        dose.rationale = dose.rationale.trim().to_string();
        let amount = dose.amount_value.parse::<f64>()
            .map_err(|_| "dose evidence amount must be numeric".to_string())?;
        if !amount.is_finite() || amount <= 0.0 || dose.amount_unit.is_empty()
            || dose.population_or_model.is_empty() || dose.route.is_empty()
            || dose.schedule.is_empty() || dose.duration.is_empty() {
            return Err("dose evidence requires a positive finite amount, unit, model/population, route, schedule, and duration".into());
        }
        if !["IN_VITRO", "ANIMAL_PRECLINICAL", "HUMAN_PHASE_I", "HUMAN_PHASE_II",
            "HUMAN_PHASE_III", "REGULATORY_LABEL"].contains(&dose.context.as_str()) {
            return Err(format!("unsupported dose evidence context: {}", dose.context));
        }
        let dose_stage_rank = match dose.context.as_str() {
            "IN_VITRO" => 1,
            "ANIMAL_PRECLINICAL" => 2,
            "HUMAN_PHASE_I" => 3,
            "HUMAN_PHASE_II" => 4,
            "HUMAN_PHASE_III" => 5,
            "REGULATORY_LABEL" => 6,
            _ => unreachable!(),
        };
        if dose_stage_rank > development_stage_rank {
            return Err(format!(
                "dose evidence context {} exceeds candidate development stage {}",
                dose.context, plan.development_stage
            ));
        }
        if !["REPORTED_IN_SOURCE", "COMPUTATIONAL_PROPOSAL"].contains(&dose.evidence_status.as_str()) {
            return Err(format!("unsupported dose evidence status: {}", dose.evidence_status));
        }
        if dose.evidence_status == "COMPUTATIONAL_PROPOSAL" {
            if !["IN_VITRO", "ANIMAL_PRECLINICAL"].contains(&dose.context.as_str()) {
                return Err("computationally proposed exposures are restricted to in-vitro or animal-preclinical research plans".into());
            }
            if dose.rationale.is_empty() {
                return Err("computationally proposed preclinical exposure requires a rationale".into());
            }
            if dose.source_id.is_some() {
                return Err("computationally proposed exposure must not masquerade as a source-reported dose".into());
            }
        } else {
            let source_id = dose.source_id.as_deref()
                .ok_or_else(|| "source-reported dose evidence requires a source ID".to_string())?;
            let source = sources.iter().find(|source| source.source_id == source_id)
                .ok_or_else(|| "dose evidence references an unknown source".to_string())?;
            let allowed = match dose.context.as_str() {
                "IN_VITRO" | "ANIMAL_PRECLINICAL" => ["PRIMARY_EXPERIMENTAL_STUDY", "PRECLINICAL_STUDY"].contains(&source.source_class.as_str()),
                "HUMAN_PHASE_I" | "HUMAN_PHASE_II" | "HUMAN_PHASE_III" => ["CLINICAL_TRIAL", "REGULATORY_DOCUMENT"].contains(&source.source_class.as_str()),
                "REGULATORY_LABEL" => source.source_class == "REGULATORY_DOCUMENT",
                _ => false,
            };
            if !allowed {
                return Err(format!("dose evidence context {} is incompatible with source class {}", dose.context, source.source_class));
            }
        }
    }

    let required_clinical_context = match plan.development_stage.as_str() {
        "CLINICAL_PHASE_I" => Some("HUMAN_PHASE_I"),
        "CLINICAL_PHASE_II" => Some("HUMAN_PHASE_II"),
        "CLINICAL_PHASE_III" => Some("HUMAN_PHASE_III"),
        _ => None,
    };
    if let Some(required_context) = required_clinical_context {
        let has_stage_trial_evidence = plan.dose_evidence.iter().any(|dose| {
            dose.context == required_context
                && dose.evidence_status == "REPORTED_IN_SOURCE"
                && dose.source_id.as_deref().and_then(|source_id| {
                    sources.iter().find(|source| source.source_id == source_id)
                }).map(|source| source.source_class == "CLINICAL_TRIAL").unwrap_or(false)
        });
        if !has_stage_trial_evidence {
            return Err(format!(
                "{} requires source-backed dose evidence from a matching clinical-trial phase",
                plan.development_stage
            ));
        }
    }

    if matches!(plan.development_stage.as_str(), "REGULATORY_APPROVED" | "POST_MARKET_SURVEILLANCE") {
        if ![
            "REGULATORY_REFERENCE_PRODUCT",
            "REGULATORY_APPROVED_REFERENCE_PRODUCT",
            "REGULATORY_APPROVED_PRODUCT",
        ].contains(&plan.candidate_identity_status.as_str()) {
            return Err(format!(
                "{} requires an explicit regulatory-approved product identity status",
                plan.development_stage
            ));
        }
        let has_regulatory_active_ingredient = plan.formulation.components.iter().any(|component| {
            component.role == "ACTIVE_INGREDIENT"
                && component.amount_value.is_some()
                && component.amount_basis.starts_with("SOURCE_REPORTED")
                && component.source_id.as_deref().and_then(|source_id| {
                    sources.iter().find(|source| source.source_id == source_id)
                }).map(|source| source.source_class == "REGULATORY_DOCUMENT").unwrap_or(false)
        });
        if !has_regulatory_active_ingredient {
            return Err(format!(
                "{} requires a candidate-linked regulatory label source for its active ingredient",
                plan.development_stage
            ));
        }
    }

    for safety in &mut plan.safety_evidence {
        safety.population_or_model = safety.population_or_model.trim().to_string();
        safety.safety_endpoint = safety.safety_endpoint.trim().to_string();
        safety.finding = safety.finding.trim().to_string();
        safety.evidence_status = safety.evidence_status.trim().to_ascii_uppercase();
        if safety.population_or_model.is_empty() || safety.safety_endpoint.is_empty()
            || safety.finding.is_empty() || !["REPORTED_IN_SOURCE", "UNDER_INVESTIGATION", "NOT_ASSESSED"].contains(&safety.evidence_status.as_str()) {
            return Err("safety evidence requires model/population, endpoint, finding, and valid evidence status".into());
        }
        if let Some(source_id) = &safety.source_id {
            if !sources.iter().any(|source| &source.source_id == source_id) {
                return Err("safety evidence references an unknown source".into());
            }
        }
        if safety.evidence_status == "REPORTED_IN_SOURCE" && safety.source_id.is_none() {
            return Err("reported safety evidence requires a source ID".into());
        }
    }
    Ok(())
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn analyze(input: &ResearchDossierInput) -> ResearchAnalysis {
    let mut assessments = Vec::with_capacity(input.hypotheses.len());
    for hypothesis in &input.hypotheses {
        let mut supporting = 0;
        let mut refuting = 0;
        let mut inconclusive = 0;
        for evidence in input.evidence.iter().filter(|item| item.hypothesis_id == hypothesis.hypothesis_id) {
            match evidence.outcome {
                EvidenceOutcome::Supports => supporting += 1,
                EvidenceOutcome::Refutes => refuting += 1,
                EvidenceOutcome::Inconclusive => inconclusive += 1,
            }
        }
        let disposition = if supporting > 0 && refuting > 0 {
            "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_RECORDED"
        } else if refuting > 0 {
            "REFUTING_EVIDENCE_RECORDED"
        } else if supporting > 0 {
            "SUPPORTED_BY_RECORDED_EVIDENCE"
        } else if inconclusive > 0 {
            "INCONCLUSIVE_EVIDENCE_ONLY"
        } else {
            "INSUFFICIENT_EVIDENCE"
        };
        assessments.push(HypothesisAssessment {
            hypothesis_id: hypothesis.hypothesis_id.clone(),
            supporting_evidence: supporting,
            refuting_evidence: refuting,
            inconclusive_evidence: inconclusive,
            disposition: disposition.into(),
        });
    }
    assessments.sort_by(|a, b| a.hypothesis_id.cmp(&b.hypothesis_id));

    let falsification_attempts = input.evidence.iter().filter(|item| {
        matches!(item.method.as_str(), "COUNTEREXAMPLE" | "ADVERSARIAL_TEST" | "REPLICATION" | "EXPERIMENT")
    }).count();
    let source_coverage = input.evidence.iter().filter(|item| item.source_id.is_some()).count();
    let context_complete = !input.context.population.is_empty()
        && !input.context.time_period.is_empty()
        && !input.context.geography.is_empty()
        && !input.context.generalization_boundary.is_empty();
    let causal_context_present = !input.context.causal_mechanism.is_empty()
        && !input.context.confounders.is_empty();

    let overall_status = if input.evidence.is_empty() {
        "HYPOTHESES_RECORDED_NO_EVIDENCE"
    } else if assessments.iter().all(|item| item.refuting_evidence > 0 && item.supporting_evidence == 0) {
        "REFUTING_EVIDENCE_RECORDED_FOR_ALL_HYPOTHESES"
    } else if assessments.iter().any(|item| item.refuting_evidence > 0 && item.supporting_evidence > 0) {
        "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_RECORDED"
    } else {
        "EVIDENCE_RECORDED_PENDING_INDEPENDENT_VALIDATION"
    };

    let methodology_trace = vec![
        MethodologyStep {
            module_id: "TARTEEB".into(),
            intellectual_anchor: "Al-Khwarizmi".into(),
            operation: "Normalize the research question, domain, variables, assumptions, identifiers, units, and source references into a canonical dossier.".into(),
            evidence_basis: format!("question_present=true; domains={}; variables={}; assumptions={}; sources={}", input.domain.len(), input.variables.len(), input.assumptions.len(), input.sources.len()),
            status: "NORMALIZED_AND_VALIDATED".into(),
            epistemic_limit: "Normalization improves explicitness and reproducibility; it does not establish that input claims or sources are true.".into(),
        },
        MethodologyStep {
            module_id: "ISTIDLAL".into(),
            intellectual_anchor: "Ibn Sina".into(),
            operation: "Compare explicit hypotheses against linked supporting, refuting, and inconclusive evidence without inventing probabilities.".into(),
            evidence_basis: format!("hypotheses={}; evidence_items={}; source_linked_evidence={}", input.hypotheses.len(), input.evidence.len(), source_coverage),
            status: "EVIDENCE_LINKED_HYPOTHESIS_COMPARISON".into(),
            epistemic_limit: "Evidence counts are not calibrated confidence scores; evidence quality, dependence, and study design must be assessed independently. Continued exploration does not require academic credentials.".into(),
        },
        MethodologyStep {
            module_id: "TAHAQQIQ".into(),
            intellectual_anchor: "Ibn al-Haytham".into(),
            operation: "Require explicit adversarial tests, counterexamples, replication, or experiments to register a falsification attempt.".into(),
            evidence_basis: format!("falsification_or_experiment_records={falsification_attempts}; total_evidence_items={}", input.evidence.len()),
            status: if falsification_attempts > 0 { "FALSIFICATION_ATTEMPT_RECORDED" } else { "FALSIFICATION_NOT_PERFORMED" }.into(),
            epistemic_limit: "A recorded test is not proof of exhaustive falsification; protocol quality and reproducibility remain open independent-verification obligations.".into(),
        },
        MethodologyStep {
            module_id: "UMRAN".into(),
            intellectual_anchor: "Ibn Khaldun".into(),
            operation: "Audit population, time, geography, causal mechanism, confounders, and the boundary of generalization.".into(),
            evidence_basis: format!("context_complete={context_complete}; causal_mechanism_and_confounders_present={causal_context_present}"),
            status: if context_complete && causal_context_present { "CONTEXT_AND_CAUSAL_MODEL_RECORDED" } else { "CONTEXT_INCOMPLETE_CAUSAL_VALIDATION_NOT_PERFORMED" }.into(),
            epistemic_limit: "Recording context does not prove causality; confounding, selection effects, source criticism, and external validity remain open analytical obligations, not an exploration gate.".into(),
        },
    ];
    ResearchAnalysis {
        hypothesis_assessments: assessments,
        methodology_trace,
        overall_status: overall_status.into(),
        epistemic_limit: "This dossier records research exploration and evidence-linked hypothesis assessment; it is not an autonomous declaration of scientific truth. Human authorization is not required to continue exploration or record findings. Independent verification remains separate, and human authority applies to high-consequence external actions that require human responsibility or authorization.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> ResearchDossierInput {
        ResearchDossierInput {
            question: "  Does intervention   X change outcome Y? ".into(),
            domain: vec!["Biology".into(), " biology ".into()],
            variables: vec![ResearchVariable { name: "Y".into(), definition: "Measured outcome".into(), unit: Some("mg/L".into()) }],
            assumptions: vec!["  Stable measurement protocol ".into()],
            sources: vec![ResearchSource { source_id: "s1".into(), citation: "Study 1".into(), url: "https://example.org/study".into(), license: "CC-BY-4.0".into(), source_class: "CLINICAL_TRIAL".into(), epistemic_status: "UNVERIFIED".into(), witness_id: None, page_or_folio: None, text_verification_status: None, iiif_manifest_url: None }],
            hypotheses: vec![
                ResearchHypothesis { hypothesis_id: "h1".into(), statement: "X increases Y".into(), premises: vec!["Premise A".into()] },
                ResearchHypothesis { hypothesis_id: "h2".into(), statement: "X has no effect on Y".into(), premises: vec![] },
            ],
            evidence: vec![
                ResearchEvidence { evidence_id: "e1".into(), hypothesis_id: "h1".into(), description: "Controlled test".into(), method: "EXPERIMENT".into(), outcome: EvidenceOutcome::Supports, source_id: Some("s1".into()), source_chunk_id: None, source_page_or_folio: None, source_chunk_sha256: None },
                ResearchEvidence { evidence_id: "e2".into(), hypothesis_id: "h2".into(), description: "Counterexample".into(), method: "COUNTEREXAMPLE".into(), outcome: EvidenceOutcome::Refutes, source_id: None, source_chunk_id: None, source_page_or_folio: None, source_chunk_sha256: None },
            ],
            context: ResearchContext { population: "P".into(), time_period: "2025".into(), geography: "Region A".into(), causal_mechanism: "Mechanism M".into(), confounders: vec!["C".into()], generalization_boundary: "Population P only".into() },
            drug_development: None,
            accuracy_profile: None,
            source_package: None,
            source_report_sha256: None,
            bridge_sha256: None,
            bridge_generated_at_utc: None,
            candidate_count: None,
        }
    }

    fn base_drug_plan() -> DrugDevelopmentPlan {
        DrugDevelopmentPlan {
            target_disease: "Research target".into(),
            unmet_medical_need: "Unmet need requiring evidence review".into(),
            candidate_id: "candidate-test".into(),
            candidate_name: "Unvalidated candidate".into(),
            candidate_identity_status: "HYPOTHETICAL".into(),
            development_stage: "TARGET_CONCEPT".into(),
            human_use_status: "NOT_FOR_HUMAN_USE".into(),
            formulation: DrugFormulation {
                dosage_form: "RESEARCH_CONCEPT".into(),
                route: "NOT_ESTABLISHED".into(),
                formulation_status: "COMPUTATIONAL_PROPOSAL".into(),
                components: vec![FormulationComponent {
                    component_name: "Candidate compound".into(),
                    role: "ACTIVE_INGREDIENT".into(),
                    amount_value: None,
                    amount_unit: None,
                    amount_basis: "NOT_ESTABLISHED".into(),
                    source_id: None,
                }],
                quality_attributes: vec![],
            },
            dose_evidence: vec![],
            safety_evidence: vec![],
        }
    }

    #[test]
    fn preclinical_candidate_rejects_human_phase_dose_evidence() {
        let mut value = input();
        let mut plan = base_drug_plan();
        plan.dose_evidence.push(DoseEvidenceRecord {
            context: "HUMAN_PHASE_I".into(),
            population_or_model: "Phase I trial participants".into(),
            amount_value: "1".into(),
            amount_unit: "mg/kg".into(),
            route: "intravenous".into(),
            schedule: "single dose".into(),
            duration: "one day".into(),
            evidence_status: "REPORTED_IN_SOURCE".into(),
            rationale: "Reported in a clinical trial".into(),
            source_id: Some("s1".into()),
        });
        value.drug_development = Some(plan);
        let error = ResearchDossier::build(value).unwrap_err();
        assert!(error.contains(
            "dose evidence context HUMAN_PHASE_I exceeds candidate development stage TARGET_CONCEPT"
        ));
    }

    #[test]
    fn clinical_phase_requires_matching_source_backed_trial_evidence() {
        let mut value = input();
        let mut plan = base_drug_plan();
        plan.development_stage = "CLINICAL_PHASE_I".into();
        plan.human_use_status = "INVESTIGATIONAL_ONLY_CLINICAL_TRIAL".into();
        plan.dose_evidence.push(DoseEvidenceRecord {
            context: "HUMAN_PHASE_I".into(),
            population_or_model: "Phase I trial participants".into(),
            amount_value: "1".into(),
            amount_unit: "mg/kg".into(),
            route: "intravenous".into(),
            schedule: "single dose".into(),
            duration: "one day".into(),
            evidence_status: "REPORTED_IN_SOURCE".into(),
            rationale: "Phase I study exposure".into(),
            source_id: Some("s1".into()),
        });
        value.drug_development = Some(plan);
        let dossier = ResearchDossier::build(value).unwrap();
        assert_eq!(
            dossier.drug_development.as_ref().unwrap().development_stage,
            "CLINICAL_PHASE_I"
        );
    }

    #[test]
    fn approved_candidate_requires_candidate_linked_regulatory_active_ingredient() {
        let mut value = input();
        value.sources.push(ResearchSource {
            source_id: "unlinked-regulatory-source".into(),
            citation: "Unlinked regulatory document".into(),
            url: "https://example.org/regulatory".into(),
            license: "PUBLIC-DOMAIN".into(),
            source_class: "REGULATORY_DOCUMENT".into(),
            epistemic_status: "UNVERIFIED".into(),
            witness_id: None,
            page_or_folio: None,
            text_verification_status: None,
            iiif_manifest_url: None,
        });
        let mut plan = base_drug_plan();
        plan.candidate_identity_status = "REGULATORY_APPROVED_REFERENCE_PRODUCT".into();
        plan.development_stage = "REGULATORY_APPROVED".into();
        plan.human_use_status = "REGULATORY_LABEL_REFERENCE_ONLY".into();
        value.drug_development = Some(plan);
        let error = ResearchDossier::build(value).unwrap_err();
        assert!(error.contains(
            "REGULATORY_APPROVED requires a candidate-linked regulatory label source for its active ingredient"
        ));
    }

    #[test]
    fn computational_formulation_amount_cannot_claim_a_source_id() {
        let mut value = input();
        let mut plan = base_drug_plan();
        let component = &mut plan.formulation.components[0];
        component.amount_value = Some("2.5".into());
        component.amount_unit = Some("mg".into());
        component.amount_basis = "COMPUTATIONAL_PROPOSAL".into();
        component.source_id = Some("s1".into());
        value.drug_development = Some(plan);
        let error = ResearchDossier::build(value).unwrap_err();
        assert!(error.contains(
            "formulation component Candidate compound with amount basis COMPUTATIONAL_PROPOSAL must not carry a source ID"
        ));
    }

    #[test]
    fn dossier_runs_all_four_methods_and_remains_pending_human_review() {
        let dossier = ResearchDossier::build(input()).unwrap();
        assert_eq!(dossier.domain, vec!["biology"]);
        assert_eq!(dossier.human_review_status, "PENDING_HUMAN_REVIEW");
        assert!(!dossier.exploration_authorization_required);
        assert_eq!(dossier.human_disposition_status, "PENDING_OPTIONAL_HUMAN_DISPOSITION");
        assert!(dossier.high_consequence_action_authorization_required);
        assert_eq!(dossier.analysis.methodology_trace.iter().map(|step| step.module_id.as_str()).collect::<Vec<_>>(),
            vec!["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"]);
        assert_eq!(dossier.analysis.methodology_trace[0].status, "NORMALIZED_AND_VALIDATED");
        assert_eq!(dossier.analysis.methodology_trace[2].status, "FALSIFICATION_ATTEMPT_RECORDED");
        assert_eq!(dossier.analysis.methodology_trace[3].status, "CONTEXT_AND_CAUSAL_MODEL_RECORDED");
        assert_eq!(dossier.analysis.hypothesis_assessments[0].disposition, "SUPPORTED_BY_RECORDED_EVIDENCE");
        assert_eq!(dossier.analysis.hypothesis_assessments[1].disposition, "REFUTING_EVIDENCE_RECORDED");
    }

    #[test]
    fn source_classes_are_validated_and_legacy_inputs_default_to_unclassified() {
        let mut value = input();
        value.sources[0].source_class = "NOT_A_SOURCE_CLASS".into();
        assert!(ResearchDossier::build(value).unwrap_err().contains("unsupported research source class"));
        let mut legacy = input();
        legacy.sources[0].source_class = default_source_class();
        assert_eq!(ResearchDossier::build(legacy).unwrap().sources[0].source_class, "UNCLASSIFIED");
    }

    #[test]
    fn drug_development_formulation_is_source_bound_and_stage_gated() {
        let mut value = input();
        value.sources[0].source_class = "REGULATORY_DOCUMENT".into();
        value.drug_development = Some(DrugDevelopmentPlan {
            target_disease: "Reference oncology indication".into(),
            unmet_medical_need: "Reference formulation only; not a new therapeutic claim".into(),
            candidate_id: "candidate-reference".into(),
            candidate_name: "Reference protein-bound formulation".into(),
            candidate_identity_status: "REGULATORY_REFERENCE_PRODUCT".into(),
            development_stage: "REGULATORY_APPROVED".into(),
            human_use_status: "REGULATORY_LABEL_REFERENCE_ONLY".into(),
            formulation: DrugFormulation {
                dosage_form: "STERILE_LYOPHILIZED_POWDER_FOR_RECONSTITUTION".into(),
                route: "INTRAVENOUS_INFUSION".into(),
                formulation_status: "REFERENCE_PRODUCT_LABEL".into(),
                components: vec![
                    FormulationComponent { component_name: "Active compound".into(), role: "ACTIVE_INGREDIENT".into(),
                        amount_value: Some("100".into()), amount_unit: Some("mg per vial".into()),
                        amount_basis: "SOURCE_REPORTED_VIAL_CONTENT".into(), source_id: Some("s1".into()) },
                    FormulationComponent { component_name: "Carrier".into(), role: "CARRIER".into(),
                        amount_value: None, amount_unit: None, amount_basis: "NOT_ESTABLISHED".into(), source_id: None },
                ],
                quality_attributes: vec![],
            },
            dose_evidence: vec![],
            safety_evidence: vec![],
        });
        let dossier = ResearchDossier::build(value.clone()).unwrap();
        assert_eq!(dossier.drug_development.as_ref().unwrap().human_use_status, "REGULATORY_LABEL_REFERENCE_ONLY");
        assert_eq!(dossier.drug_development.as_ref().unwrap().formulation.components[0].amount_value.as_deref(), Some("100"));

        let plan = value.drug_development.as_mut().unwrap();
        plan.human_use_status = "NOT_FOR_HUMAN_USE".into();
        assert!(ResearchDossier::build(value).unwrap_err().contains("conflicts with development stage"));
    }

    #[test]
    fn drug_formulation_rejects_unreferenced_source_reported_amounts() {
        let mut value = input();
        value.drug_development = Some(DrugDevelopmentPlan {
            target_disease: "Research target".into(),
            unmet_medical_need: "Unmet need".into(),
            candidate_id: "candidate-1".into(),
            candidate_name: "Unvalidated candidate".into(),
            candidate_identity_status: "HYPOTHETICAL".into(),
            development_stage: "TARGET_CONCEPT".into(),
            human_use_status: "NOT_FOR_HUMAN_USE".into(),
            formulation: DrugFormulation {
                dosage_form: "RESEARCH_CONCEPT".into(),
                route: "NOT_ESTABLISHED".into(),
                formulation_status: "COMPUTATIONAL_PROPOSAL".into(),
                components: vec![FormulationComponent {
                    component_name: "Candidate compound".into(), role: "ACTIVE_INGREDIENT".into(),
                    amount_value: Some("2.5".into()), amount_unit: Some("mg".into()),
                    amount_basis: "SOURCE_REPORTED_VIAL_CONTENT".into(), source_id: None,
                }],
                quality_attributes: vec![],
            },
            dose_evidence: vec![],
            safety_evidence: vec![],
        });
        assert!(ResearchDossier::build(value).unwrap_err().contains("requires a source ID"));
    }

    #[test]
    fn classical_medical_text_evidence_requires_witness_page_and_chunk_hash() {
        let mut value = input();
        value.sources.push(ResearchSource {
            source_id: "historical-ms".into(),
            citation: "Manuscript witness".into(),
            url: "https://example.org/iiif/manifest".into(),
            license: "PUBLIC-DOMAIN".into(),
            source_class: "CLASSICAL_MEDICAL_TEXT".into(),
            epistemic_status: "IMAGE_ONLY_NOT_TRANSCRIBED".into(),
            witness_id: Some("BL Or 9128".into()),
            page_or_folio: Some("87v".into()),
            text_verification_status: Some("IMAGE_ONLY_NOT_TRANSCRIBED".into()),
            iiif_manifest_url: Some("https://www.qdl.qa/en/iiif/81055/vdc_100048155982.0x000001/manifest".into()),
        });
        value.evidence[0].source_id = Some("historical-ms".into());
        assert!(ResearchDossier::build(value.clone()).unwrap_err().contains("without a SHA-256 chunk ID, page/folio, and chunk SHA-256"));
        value.evidence[0].source_chunk_id = Some("b".repeat(64));
        value.evidence[0].source_page_or_folio = Some("87v".into());
        value.evidence[0].source_chunk_sha256 = Some("a".repeat(64));
        assert!(ResearchDossier::build(value.clone()).unwrap_err().contains("before a signed specialist collation review"));
        value.evidence[0].outcome = EvidenceOutcome::Inconclusive;
        assert!(ResearchDossier::build(value).is_ok());
    }

    #[test]
    fn rejects_dangling_evidence_source_and_duplicate_ids() {
        let mut bad = input();
        bad.evidence[0].source_id = Some("missing".into());
        assert!(ResearchDossier::build(bad).unwrap_err().contains("unknown source"));
        let mut bad = input();
        bad.hypotheses.push(bad.hypotheses[0].clone());
        assert!(ResearchDossier::build(bad).unwrap_err().contains("duplicate hypothesis"));
    }

    
    #[test]
    fn mixed_supporting_and_refuting_evidence_is_not_misclassified_as_refuted() {
        let mut value = input();
        value.evidence.push(ResearchEvidence {
            evidence_id: "e3".into(),
            hypothesis_id: "h1".into(),
            description: "Independent replication disagrees with the first experiment".into(),
            method: "REPLICATION".into(),
            outcome: EvidenceOutcome::Refutes,
            source_id: Some("s1".into()),
            source_chunk_id: None,
            source_page_or_folio: None,
            source_chunk_sha256: None,
        });
        let dossier = ResearchDossier::build(value).unwrap();
        let h1 = dossier.analysis.hypothesis_assessments.iter()
            .find(|item| item.hypothesis_id == "h1").unwrap();
        assert_eq!(h1.supporting_evidence, 1);
        assert_eq!(h1.refuting_evidence, 1);
        assert_eq!(h1.disposition, "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_RECORDED");
        assert_eq!(dossier.analysis.overall_status, "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_RECORDED");
        assert_eq!(dossier.human_review_status, "PENDING_HUMAN_REVIEW");
        assert!(!dossier.exploration_authorization_required);
        assert_eq!(dossier.human_disposition_status, "PENDING_OPTIONAL_HUMAN_DISPOSITION");
    }

    #[test]
    fn inconclusive_only_evidence_is_distinguished_from_missing_evidence() {
        let mut value = input();
        value.evidence = vec![ResearchEvidence {
            evidence_id: "e4".into(),
            hypothesis_id: "h1".into(),
            description: "Study is underpowered".into(),
            method: "OBSERVATIONAL_STUDY".into(),
            outcome: EvidenceOutcome::Inconclusive,
            source_id: Some("s1".into()),
            source_chunk_id: None,
            source_page_or_folio: None,
            source_chunk_sha256: None,
        }];
        let dossier = ResearchDossier::build(value).unwrap();
        let h1 = dossier.analysis.hypothesis_assessments.iter()
            .find(|item| item.hypothesis_id == "h1").unwrap();
        let h2 = dossier.analysis.hypothesis_assessments.iter()
            .find(|item| item.hypothesis_id == "h2").unwrap();
        assert_eq!(h1.disposition, "INCONCLUSIVE_EVIDENCE_ONLY");
        assert_eq!(h2.disposition, "INSUFFICIENT_EVIDENCE");
    }

    #[test]
    fn absence_of_adversarial_evidence_is_not_reported_as_falsification() {
        let mut value = input();
        value.evidence.clear();
        let dossier = ResearchDossier::build(value).unwrap();
        assert_eq!(dossier.analysis.methodology_trace[2].status, "FALSIFICATION_NOT_PERFORMED");
        assert_eq!(dossier.analysis.overall_status, "HYPOTHESES_RECORDED_NO_EVIDENCE");
    }

    #[test]
    fn medical_accuracy_and_bridge_provenance_survive_dossier_build() {
        let mut value = input();
        let source_digest = "a".repeat(64);
        let bridge_digest = "b".repeat(64);
        value.accuracy_profile = Some(ResearchAccuracyProfile {
            structure_or_identity: "DETERMINISTIC".into(),
            descriptors_or_calculations: "NOT_APPLICABLE".into(),
            biological_activity: "NOT_CLAIMED".into(),
            human_dose: "NOT_PROVIDED".into(),
            clinical_efficacy_safety: "NOT_CLAIMED".into(),
            human_authority: "PENDING_OPTIONAL_HUMAN_DISPOSITION".into(),
            use_boundary: "NOT_FOR_HUMAN_USE".into(),
            researcher_note: "Research organisation only; no clinical claim.".into(),
        });
        value.source_package = Some("MIZAN-RARE-DISEASE-RESEARCH-DOSSIER-v1".into());
        value.source_report_sha256 = Some(source_digest.clone());
        value.bridge_sha256 = Some(bridge_digest.clone());
        value.bridge_generated_at_utc = Some("2026-12-19T15:00:00+00:00".into());
        value.evidence.clear();
        let dossier = ResearchDossier::build(value).unwrap();
        let profile = dossier.accuracy_profile.as_ref().unwrap();
        assert_eq!(profile.biological_activity, "NOT_CLAIMED");
        assert_eq!(profile.human_authority, "PENDING_OPTIONAL_HUMAN_DISPOSITION");
        assert_eq!(profile.use_boundary, "NOT_FOR_HUMAN_USE");
        assert_eq!(dossier.source_package.as_deref(), Some("MIZAN-RARE-DISEASE-RESEARCH-DOSSIER-v1"));
        assert_eq!(dossier.source_report_sha256.as_deref(), Some(source_digest.as_str()));
        assert_eq!(dossier.bridge_sha256.as_deref(), Some(bridge_digest.as_str()));
        assert_eq!(dossier.analysis.overall_status, "HYPOTHESES_RECORDED_NO_EVIDENCE");
    }

    #[test]
    fn medical_bridge_provenance_without_accuracy_profile_is_rejected() {
        let mut value = input();
        value.source_package = Some("package.json".into());
        value.source_report_sha256 = Some("a".repeat(64));
        value.bridge_sha256 = Some("b".repeat(64));
        value.bridge_generated_at_utc = Some("2026-12-19T15:00:00+00:00".into());
        let error = ResearchDossier::build(value).unwrap_err();
        assert!(error.contains("requires a persisted accuracy_profile"));
    }

    #[test]
    fn bridge_envelope_digest_is_verified_and_tampering_is_rejected() {
        let mut envelope = serde_json::json!({
            "question": "A traceable test question",
            "domain": ["medicine"],
            "source_package": "test-package",
            "source_report_sha256": "a".repeat(64),
            "bridge_generated_at_utc": "2026-12-19T15:00:00+00:00"
        });
        let mut digest_view = envelope.clone();
        digest_view.as_object_mut().unwrap().remove("bridge_generated_at_utc");
        let canonical = serde_json::to_vec(&digest_view).unwrap();
        let digest = format!("{:x}", Sha256::digest(&canonical));
        envelope["bridge_sha256"] = serde_json::Value::String(digest);
        let raw = serde_json::to_vec(&envelope).unwrap();
        assert!(verify_bridge_envelope_json(&raw).is_ok());
        envelope["question"] = serde_json::Value::String("tampered".into());
        let tampered = serde_json::to_vec(&envelope).unwrap();
        assert!(verify_bridge_envelope_json(&tampered).unwrap_err().contains("bridge SHA-256 mismatch"));
    }

    #[test]
    fn persisted_dossier_chain_is_append_only_and_does_not_expand_legacy_v3_scope() {
        use crate::ledger::Ledger;
        use std::time::{SystemTime, UNIX_EPOCH};
        let path = std::env::temp_dir().join(format!(
            "mizan-research-dossier-{}-{}.sqlite3",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
        ));
        let dossier = ResearchDossier::build(input()).unwrap();
        {
            let mut ledger = Ledger::open(&path).unwrap();
            let legacy_anchor = ledger.checkpoint().unwrap();
            let digest = ledger.record_research_dossier(&dossier).unwrap();
            assert_eq!(digest.len(), 64);
            assert_eq!(ledger.verify_research_dossier_chain().unwrap(), 1);
            assert!(ledger.matches_checkpoint_prefix(&legacy_anchor).unwrap(),
                "a dossier append must not silently invalidate or extend a legacy v3 checkpoint");
            let restored = ledger.research_dossiers(10).unwrap();
            assert_eq!(restored.len(), 1);
            assert_eq!(restored[0], dossier);
        }
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            assert!(connection.execute(
                "UPDATE research_dossiers SET dossier_json='{}' WHERE dossier_id=?1",
                [&dossier.dossier_id]
            ).is_err(), "dossier rows must reject updates");
            assert!(connection.execute(
                "DELETE FROM research_dossiers WHERE dossier_id=?1",
                [&dossier.dossier_id]
            ).is_err(), "dossier rows must reject deletion");
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }
}

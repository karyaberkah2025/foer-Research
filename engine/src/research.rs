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
    pub analysis: ResearchAnalysis,
    pub human_review_status: String,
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
            analysis,
            human_review_status: "PENDING_HUMAN_REVIEW".into(),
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
        let allowed_source_classes = ["QURAN", "HADITH", "TAFSIR", "CLASSICAL_MEDICAL_TEXT", "HISTORICAL_ACCOUNT", "PRIMARY_EXPERIMENTAL_STUDY", "CLINICAL_TRIAL", "SYSTEMATIC_REVIEW", "META_ANALYSIS", "GUIDELINE", "REGULATORY_DOCUMENT", "OTHER", "UNCLASSIFIED"];
        if !allowed_source_classes.contains(&source.source_class.as_str()) {
            return Err(format!("unsupported research source class: {}", source.source_class));
        }
        if source.source_id.is_empty() || source.citation.is_empty()
            || !source.url.starts_with("https://") || source.license.is_empty()
            || source.epistemic_status.is_empty() {
            return Err("each source requires an ID, citation, HTTPS URL, license, and epistemic status".into());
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
        }
    }

    input.context.population = input.context.population.trim().to_string();
    input.context.time_period = input.context.time_period.trim().to_string();
    input.context.geography = input.context.geography.trim().to_string();
    input.context.causal_mechanism = input.context.causal_mechanism.trim().to_string();
    input.context.generalization_boundary = input.context.generalization_boundary.trim().to_string();
    input.context.confounders = input.context.confounders.iter()
        .map(|value| value.trim().to_string()).filter(|value| !value.is_empty()).collect();
    Ok(input)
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
            "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_REQUIRES_HUMAN_REVIEW"
        } else if refuting > 0 {
            "REFUTING_EVIDENCE_RECORDED_REQUIRES_HUMAN_REVIEW"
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
        "REFUTING_EVIDENCE_RECORDED_FOR_ALL_HYPOTHESES_REQUIRES_HUMAN_REVIEW"
    } else if assessments.iter().any(|item| item.refuting_evidence > 0 && item.supporting_evidence > 0) {
        "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_REQUIRES_HUMAN_REVIEW"
    } else {
        "EVIDENCE_RECORDED_REQUIRES_HUMAN_INTERPRETATION"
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
            epistemic_limit: "Evidence counts are not calibrated confidence scores; evidence quality, dependence, and study design still require expert appraisal.".into(),
        },
        MethodologyStep {
            module_id: "TAHAQQIQ".into(),
            intellectual_anchor: "Ibn al-Haytham".into(),
            operation: "Require explicit adversarial tests, counterexamples, replication, or experiments to register a falsification attempt.".into(),
            evidence_basis: format!("falsification_or_experiment_records={falsification_attempts}; total_evidence_items={}", input.evidence.len()),
            status: if falsification_attempts > 0 { "FALSIFICATION_ATTEMPT_RECORDED" } else { "FALSIFICATION_NOT_PERFORMED" }.into(),
            epistemic_limit: "A recorded test is not proof of exhaustive falsification; protocol quality and reproducibility must be reviewed.".into(),
        },
        MethodologyStep {
            module_id: "UMRAN".into(),
            intellectual_anchor: "Ibn Khaldun".into(),
            operation: "Audit population, time, geography, causal mechanism, confounders, and the boundary of generalization.".into(),
            evidence_basis: format!("context_complete={context_complete}; causal_mechanism_and_confounders_present={causal_context_present}"),
            status: if context_complete && causal_context_present { "CONTEXT_AND_CAUSAL_MODEL_RECORDED_REQUIRES_REVIEW" } else { "CONTEXT_INCOMPLETE_CAUSAL_VALIDATION_NOT_PERFORMED" }.into(),
            epistemic_limit: "Recording context does not prove causality; confounding, selection effects, source criticism, and external validity remain review obligations.".into(),
        },
    ];
    ResearchAnalysis {
        hypothesis_assessments: assessments,
        methodology_trace,
        overall_status: overall_status.into(),
        epistemic_limit: "This dossier is an evidence-organizing and hypothesis-auditing result, not an autonomous declaration of scientific truth. Human review is mandatory.".into(),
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
            sources: vec![ResearchSource { source_id: "s1".into(), citation: "Study 1".into(), url: "https://example.org/study".into(), license: "CC-BY-4.0".into(), source_class: "CLINICAL_TRIAL".into(), epistemic_status: "UNVERIFIED".into() }],
            hypotheses: vec![
                ResearchHypothesis { hypothesis_id: "h1".into(), statement: "X increases Y".into(), premises: vec!["Premise A".into()] },
                ResearchHypothesis { hypothesis_id: "h2".into(), statement: "X has no effect on Y".into(), premises: vec![] },
            ],
            evidence: vec![
                ResearchEvidence { evidence_id: "e1".into(), hypothesis_id: "h1".into(), description: "Controlled test".into(), method: "EXPERIMENT".into(), outcome: EvidenceOutcome::Supports, source_id: Some("s1".into()) },
                ResearchEvidence { evidence_id: "e2".into(), hypothesis_id: "h2".into(), description: "Counterexample".into(), method: "COUNTEREXAMPLE".into(), outcome: EvidenceOutcome::Refutes, source_id: None },
            ],
            context: ResearchContext { population: "P".into(), time_period: "2025".into(), geography: "Region A".into(), causal_mechanism: "Mechanism M".into(), confounders: vec!["C".into()], generalization_boundary: "Population P only".into() },
        }
    }

    #[test]
    fn dossier_runs_all_four_methods_and_remains_pending_human_review() {
        let dossier = ResearchDossier::build(input()).unwrap();
        assert_eq!(dossier.domain, vec!["biology"]);
        assert_eq!(dossier.human_review_status, "PENDING_HUMAN_REVIEW");
        assert_eq!(dossier.analysis.methodology_trace.iter().map(|step| step.module_id.as_str()).collect::<Vec<_>>(),
            vec!["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"]);
        assert_eq!(dossier.analysis.methodology_trace[0].status, "NORMALIZED_AND_VALIDATED");
        assert_eq!(dossier.analysis.methodology_trace[2].status, "FALSIFICATION_ATTEMPT_RECORDED");
        assert_eq!(dossier.analysis.methodology_trace[3].status, "CONTEXT_AND_CAUSAL_MODEL_RECORDED_REQUIRES_REVIEW");
        assert_eq!(dossier.analysis.hypothesis_assessments[0].disposition, "SUPPORTED_BY_RECORDED_EVIDENCE");
        assert_eq!(dossier.analysis.hypothesis_assessments[1].disposition, "REFUTING_EVIDENCE_RECORDED_REQUIRES_HUMAN_REVIEW");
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
        });
        let dossier = ResearchDossier::build(value).unwrap();
        let h1 = dossier.analysis.hypothesis_assessments.iter()
            .find(|item| item.hypothesis_id == "h1").unwrap();
        assert_eq!(h1.supporting_evidence, 1);
        assert_eq!(h1.refuting_evidence, 1);
        assert_eq!(h1.disposition, "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_REQUIRES_HUMAN_REVIEW");
        assert_eq!(dossier.analysis.overall_status, "MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_REQUIRES_HUMAN_REVIEW");
        assert_eq!(dossier.human_review_status, "PENDING_HUMAN_REVIEW");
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

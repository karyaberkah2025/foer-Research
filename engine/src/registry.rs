use serde_json::{json, Value};
use crate::research::{ResearchContext, ResearchDossierInput, ResearchHypothesis, ResearchSource, ResearchVariable};

fn parse_registry(raw: &str, expected_id: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(raw).map_err(|error| format!("invalid registry JSON: {error}"))?;
    if value.get("schema_version").and_then(Value::as_u64) != Some(1) || value.get("registry_id").and_then(Value::as_str) != Some(expected_id) {
        return Err(format!("unsupported registry identity or schema version: {expected_id}"));
    }
    Ok(value)
}
fn required_array<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value.get(key).and_then(Value::as_array).ok_or_else(|| format!("registry field {key} must be an array"))
}
fn unique_ids(items: &[Value], id_field: &str, label: &str) -> Result<(), String> {
    let mut ids = std::collections::BTreeSet::new();
    for item in items {
        let id = item.get(id_field).and_then(Value::as_str).ok_or_else(|| format!("{label} entry is missing {id_field}"))?;
        if id.trim().is_empty() || !ids.insert(id.to_string()) { return Err(format!("{label} contains an empty or duplicate {id_field}: {id}")); }
    }
    Ok(())
}
fn validate_sources(value: &Value) -> Result<(), String> {
    let sources = required_array(value, "sources")?;
    unique_ids(sources, "source_id", "sources")?;
    for source in sources {
        if !source.get("url").and_then(Value::as_str).unwrap_or("").starts_with("https://") {
            return Err("every registry source must have an HTTPS URL".into());
        }
    }
    Ok(())
}
fn value_matches(value: &Value, query: &str) -> bool { value.to_string().to_lowercase().contains(query) }

pub fn filter_mathematics_catalog_json(raw: &str, query: Option<&str>) -> Result<Value, String> {
    let catalog = parse_registry(raw, "MIZAN-MATHEMATICS-RESEARCH-REGISTRY-v1")?;
    let scholars=required_array(&catalog,"scholars")?;
    let contributions=required_array(&catalog,"contributions")?;
    let capabilities=required_array(&catalog,"capability_domains")?;
    let sources=required_array(&catalog,"sources")?;
    unique_ids(scholars,"scholar_id","scholars")?;
    unique_ids(contributions,"contribution_id","contributions")?;
    unique_ids(capabilities,"domain_id","capability domains")?;
    validate_sources(&catalog)?;
    let known_scholars=scholars.iter().filter_map(|v|v.get("scholar_id").and_then(Value::as_str)).collect::<std::collections::BTreeSet<_>>();
    let known_sources=sources.iter().filter_map(|v|v.get("source_id").and_then(Value::as_str)).collect::<std::collections::BTreeSet<_>>();
    for item in contributions {
        let scholar_id=item.get("scholar_id").and_then(Value::as_str).ok_or_else(||"contribution is missing scholar_id".to_string())?;
        if !known_scholars.contains(scholar_id) { return Err(format!("contribution references unknown scholar {scholar_id}")); }
        for source_id in item.get("source_ids").and_then(Value::as_array).ok_or_else(||"contribution is missing source_ids".to_string())? {
            let id=source_id.as_str().ok_or_else(||"contribution source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("contribution references unknown source {id}")); }
        }
    }
    for scholar in scholars {
        for source_id in scholar.get("source_ids").and_then(Value::as_array).ok_or_else(||"scholar is missing source_ids".to_string())? {
            let id=source_id.as_str().ok_or_else(||"scholar source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("scholar references unknown source {id}")); }
        }
    }
    let q=query.unwrap_or("").trim().to_lowercase();
    let mut selected_scholars=std::collections::BTreeSet::new();
    for row in scholars { if q.is_empty() || value_matches(row,&q) { selected_scholars.insert(row["scholar_id"].as_str().unwrap().to_string()); } }
    let mut selected_contributions=Vec::new();
    for row in contributions {
        let sid=row["scholar_id"].as_str().unwrap();
        if q.is_empty() || selected_scholars.contains(sid) || value_matches(row,&q) {
            selected_scholars.insert(sid.to_string()); selected_contributions.push(row.clone());
        }
    }
    let selected_scholar_rows=scholars.iter().filter(|row|selected_scholars.contains(row["scholar_id"].as_str().unwrap())).cloned().collect::<Vec<_>>();
    let selected_capabilities=capabilities.iter().filter(|row|q.is_empty() || value_matches(row,&q)).cloned().collect::<Vec<_>>();
    let mut used_sources=std::collections::BTreeSet::new();
    for row in &selected_scholar_rows { if let Some(ids)=row.get("source_ids").and_then(Value::as_array) { for id in ids { if let Some(id)=id.as_str(){used_sources.insert(id.to_string());} } } }
    let selected_sources=sources.iter().filter(|row|q.is_empty() || used_sources.contains(row["source_id"].as_str().unwrap()) || value_matches(row,&q)).cloned().collect::<Vec<_>>();
    Ok(json!({"registry_id":"MIZAN-MATHEMATICS-RESEARCH-REGISTRY-v1","registry_status":catalog["registry_status"],"snapshot_date":catalog["snapshot_date"],"scholar_count":selected_scholar_rows.len(),"contribution_count":selected_contributions.len(),"capability_domain_count":selected_capabilities.len(),"source_count":selected_sources.len(),"scholars":selected_scholar_rows,"contributions":selected_contributions,"capability_domains":selected_capabilities,"sources":selected_sources,"warning":"Historical summaries are not primary-text collation or formal proofs; capability labels reflect bounded repository evidence only."}))
}

pub fn filter_disease_target_registry_json(raw: &str, query: Option<&str>) -> Result<Value, String> {
    let registry=parse_registry(raw,"MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1")?;
    let diseases=required_array(&registry,"diseases")?;
    let targets=required_array(&registry,"targets")?;
    let sources=required_array(&registry,"sources")?;
    unique_ids(diseases,"disease_id","diseases")?;
    unique_ids(targets,"target_id","targets")?;
    validate_sources(&registry)?;
    let known_diseases=diseases.iter().filter_map(|v|v.get("disease_id").and_then(Value::as_str)).collect::<std::collections::BTreeSet<_>>();
    let known_sources=sources.iter().filter_map(|v|v.get("source_id").and_then(Value::as_str)).collect::<std::collections::BTreeSet<_>>();
    for source in sources {
        for field in ["title","publisher","published_or_updated","source_type","accessed_on"] {
            if source.get(field).and_then(Value::as_str).map(str::trim).filter(|value|!value.is_empty()).is_none() {
                return Err(format!("medical source is missing non-empty {field}"));
            }
        }
        let source_type=source["source_type"].as_str().unwrap();
        if !["GOVERNMENT_CLINICAL_EVIDENCE","PROFESSIONAL_GUIDELINE","GOVERNMENT_CLINICAL_INFORMATION",
            "SPECIALIST_RESEARCH_FOUNDATION_REVIEW","REGULATORY_LABEL","REGULATORY_ANNOUNCEMENT",
            "REGULATORY_APPROVAL","PRIMARY_CLINICAL_STUDY","SYSTEMATIC_REVIEW","META_ANALYSIS",
            "CLINICAL_TRIAL_REGISTRY","PRIMARY_PRECLINICAL_STUDY"].contains(&source_type) {
            return Err(format!("unsupported medical source type: {source_type}"));
        }
    }
    let mut disease_source_sets=std::collections::BTreeMap::<&str,std::collections::BTreeSet<&str>>::new();
    for disease in diseases {
        let did=disease.get("disease_id").and_then(Value::as_str).ok_or_else(||"disease is missing disease_id".to_string())?;
        for field in ["disease_name","subtype","unmet_need","known_care_summary","research_focus","source_validation_status"] {
            if disease.get(field).and_then(Value::as_str).map(str::trim).filter(|value|!value.is_empty()).is_none() {
                return Err(format!("disease {did} is missing non-empty {field}"));
            }
        }
        let ids=disease.get("source_ids").and_then(Value::as_array).ok_or_else(||format!("disease {did} is missing source_ids"))?;
        if ids.is_empty() { return Err(format!("disease {did} must cite at least one source")); }
        let mut linked=std::collections::BTreeSet::new();
        for source_id in ids {
            let id=source_id.as_str().ok_or_else(||"disease source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("disease {did} references unknown source {id}")); }
            if !linked.insert(id) { return Err(format!("disease {did} repeats source {id}")); }
        }
        disease_source_sets.insert(did,linked);
    }
    for target in targets {
        let tid=target.get("target_id").and_then(Value::as_str).unwrap();
        let did=target.get("disease_id").and_then(Value::as_str).ok_or_else(||"target is missing disease_id".to_string())?;
        if !known_diseases.contains(did) { return Err(format!("target references unknown disease {did}")); }
        for field in ["target_symbol","target_role","evidence_state","research_status","rationale","safety_boundary"] {
            if target.get(field).and_then(Value::as_str).map(str::trim).filter(|value|!value.is_empty()).is_none() {
                return Err(format!("target {tid} is missing non-empty {field}"));
            }
        }
        let ids=target.get("source_ids").and_then(Value::as_array).ok_or_else(||format!("target {tid} is missing source_ids"))?;
        if ids.is_empty() { return Err(format!("target {tid} must cite at least one source")); }
        let disease_sources=disease_source_sets.get(did).ok_or_else(||format!("target {tid} has no disease source set"))?;
        let mut linked=std::collections::BTreeSet::new();
        for source_id in ids {
            let id=source_id.as_str().ok_or_else(||"target source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("target {tid} references unknown source {id}")); }
            if !disease_sources.contains(id) { return Err(format!("target {tid} cites source {id} that is not linked to disease {did}")); }
            if !linked.insert(id) { return Err(format!("target {tid} repeats source {id}")); }
        }
    }
    let q=query.unwrap_or("").trim().to_lowercase();
    let mut selected_diseases=std::collections::BTreeSet::new();
    for row in diseases { if q.is_empty() || value_matches(row,&q) { selected_diseases.insert(row["disease_id"].as_str().unwrap().to_string()); } }
    let mut selected_targets=Vec::new();
    for row in targets {
        let did=row["disease_id"].as_str().unwrap();
        if q.is_empty() || selected_diseases.contains(did) || value_matches(row,&q) { selected_diseases.insert(did.to_string()); selected_targets.push(row.clone()); }
    }
    let selected_disease_rows=diseases.iter().filter(|row|selected_diseases.contains(row["disease_id"].as_str().unwrap())).cloned().collect::<Vec<_>>();
    let mut used_sources=std::collections::BTreeSet::new();
    for row in &selected_disease_rows { if let Some(ids)=row.get("source_ids").and_then(Value::as_array) { for id in ids { if let Some(id)=id.as_str(){used_sources.insert(id.to_string());} } } }
    let selected_sources=sources.iter().filter(|row|q.is_empty() || used_sources.contains(row["source_id"].as_str().unwrap()) || value_matches(row,&q)).cloned().collect::<Vec<_>>();
    Ok(json!({"registry_id":"MIZAN-DISEASE-RESEARCH-TARGET-REGISTRY-v1","registry_status":registry["registry_status"],"snapshot_date":registry["snapshot_date"],"disease_count":selected_disease_rows.len(),"target_count":selected_targets.len(),"source_count":selected_sources.len(),"diseases":selected_disease_rows,"targets":selected_targets,"sources":selected_sources,"translation_pipeline":registry["policy"]["translation_pipeline"],"experimental_status":registry["policy"]["current_mizan_experimental_status"],"warning":"This is a source-bounded research registry, not a treatment recommendation or MIZAN drug-discovery result. No MIZAN wet-lab or animal experiment is recorded."}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mathematics_registry_validates_full_catalog_and_queries_scholar_and_domain() {
        let raw=include_str!("../corpus/mathematics_research_registry.json");
        let all=filter_mathematics_catalog_json(raw,None).unwrap();
        assert_eq!(all["scholar_count"],10); assert_eq!(all["contribution_count"],10); assert_eq!(all["capability_domain_count"],18);
        let scholar=filter_mathematics_catalog_json(raw,Some("al-Samawal")).unwrap();
        assert_eq!(scholar["scholar_count"],1); assert_eq!(scholar["contributions"][0]["contribution_id"],"samawal-polynomial-arithmetic");
        let capability=filter_mathematics_catalog_json(raw,Some("spherical_trigonometry")).unwrap();
        assert!(capability["capability_domains"].as_array().unwrap().iter().any(|row|row["domain_id"]=="spherical_trigonometry"));
    }
    #[test]
    fn medical_registry_validates_disease_target_links_and_queries() {
        let raw=include_str!("../corpus/disease_research_targets.json");
        let all=filter_disease_target_registry_json(raw,None).unwrap();
        assert_eq!(all["disease_count"],15); assert_eq!(all["target_count"],21);
        assert_eq!(all["diseases"].as_array().unwrap().iter().filter(|row|row["source_validation_status"]=="SOURCE_CLAIMS_NOT_INDEPENDENTLY_AUTHENTICATED").count(),6);
        let target=filter_disease_target_registry_json(raw,Some("GFAP")).unwrap();
        assert_eq!(target["disease_count"],1); assert_eq!(target["target_count"],1); assert_eq!(target["targets"][0]["target_id"],"alexander-gfap");
        let recent=filter_disease_target_registry_json(raw,Some("2026-12-11")).unwrap();
        assert_eq!(recent["disease_count"],1); assert_eq!(recent["diseases"][0]["disease_id"],"primary-pyruvate-dehydrogenase-complex-deficiency");
    }
    #[test]
    fn medical_registry_rejects_target_source_not_linked_to_its_disease() {
        let raw=include_str!("../corpus/disease_research_targets.json");
        let mut value:Value=serde_json::from_str(raw).unwrap();
        let target=value["targets"].as_array_mut().unwrap().iter_mut()
            .find(|row|row["target_id"]=="alexander-gfap").unwrap();
        target["source_ids"]=json!(["med-pancreas-fda"]);
        assert!(filter_disease_target_registry_json(&value.to_string(),None).unwrap_err().contains("not linked to disease"));
    }
    #[test]
    fn medical_registry_rejects_empty_target_rationale_and_missing_source_metadata() {
        let raw=include_str!("../corpus/disease_research_targets.json");
        let value:Value=serde_json::from_str(raw).unwrap();
        let mut empty_rationale=value.clone();
        empty_rationale["targets"][0]["rationale"]=json!(" ");
        assert!(filter_disease_target_registry_json(&empty_rationale.to_string(),None).is_err());
        let mut missing_publisher=value;
        missing_publisher["sources"][0]["publisher"]=json!("");
        assert!(filter_disease_target_registry_json(&missing_publisher.to_string(),None).is_err());
    }
    #[test]
    fn registries_reject_broken_foreign_keys_and_non_https_sources() {
        let raw=include_str!("../corpus/disease_research_targets.json");
        let value:Value=serde_json::from_str(raw).unwrap();
        let mut broken=value.clone(); broken["targets"][0]["disease_id"]=json!("does-not-exist");
        assert!(filter_disease_target_registry_json(&broken.to_string(),None).is_err());
        let mut bad_url=value; bad_url["sources"][0]["url"]=json!("http://example.org/source");
        assert!(filter_disease_target_registry_json(&bad_url.to_string(),None).is_err());
    }
}


/// Create a source-linked, evidence-empty research starter for a registered disease.
/// It deliberately creates hypotheses, not treatment advice or a claim of efficacy.
pub fn build_disease_research_input(raw: &str, disease_id: &str) -> Result<ResearchDossierInput, String> {
    let filtered = filter_disease_target_registry_json(raw, Some(disease_id))?;
    let diseases = required_array(&filtered, "diseases")?;
    let disease = diseases.iter()
        .find(|row| row.get("disease_id").and_then(Value::as_str) == Some(disease_id))
        .ok_or_else(|| format!("unknown disease registry ID: {disease_id}"))?;
    let targets = required_array(&filtered, "targets")?;
    let sources = required_array(&filtered, "sources")?;

    let disease_name = disease.get("disease_name").and_then(Value::as_str)
        .ok_or_else(|| "disease entry is missing disease_name".to_string())?;
    let subtype = disease.get("subtype").and_then(Value::as_str).unwrap_or("subtype not specified");
    let research_focus = disease.get("research_focus").and_then(Value::as_str).unwrap_or("");
    let snapshot_date = filtered.get("snapshot_date").and_then(Value::as_str).unwrap_or("date not recorded");

    let mut hypotheses = Vec::new();
    let mut source_ids = std::collections::BTreeSet::new();
    for source_id in disease.get("source_ids").and_then(Value::as_array)
        .ok_or_else(|| "disease entry is missing source_ids".to_string())? {
        source_ids.insert(source_id.as_str()
            .ok_or_else(|| "disease source ID must be a string".to_string())?.to_string());
    }

    let mut target_symbols = Vec::new();
    let mut mechanism_notes = Vec::new();
    for target in targets {
        let target_id = target.get("target_id").and_then(Value::as_str)
            .ok_or_else(|| "target entry is missing target_id".to_string())?;
        let symbol = target.get("target_symbol").and_then(Value::as_str)
            .ok_or_else(|| format!("target {target_id} is missing target_symbol"))?;
        let role = target.get("target_role").and_then(Value::as_str).unwrap_or("ROLE_NOT_CLASSIFIED");
        let rationale = target.get("rationale").and_then(Value::as_str).unwrap_or("No rationale registered.");
        let evidence_state = target.get("evidence_state").and_then(Value::as_str).unwrap_or("EVIDENCE_STATE_NOT_CLASSIFIED");

        target_symbols.push(symbol.to_string());
        mechanism_notes.push(format!("{symbol}: {rationale}"));

        for source_id in target.get("source_ids").and_then(Value::as_array)
            .ok_or_else(|| format!("target {target_id} is missing source_ids"))? {
            source_ids.insert(source_id.as_str()
                .ok_or_else(|| format!("target {target_id} source ID must be a string"))?.to_string());
        }

        let hypothesis_id = format!("H-{}", target_id.to_ascii_uppercase().replace('-', "_"));
        hypotheses.push(ResearchHypothesis {
            hypothesis_id,
            statement: format!(
                "For the registered {disease_name} subgroup, {symbol} ({role}) is a relevant biological mechanism, biomarker, or research target that warrants independent evaluation; this is a testable research hypothesis, not a treatment recommendation."
            ),
            premises: vec![
                format!("Registry evidence state: {evidence_state}."),
                rationale.to_string(),
                format!("Disease-level research focus: {research_focus}."),
                format!("Registry subgroup context: {subtype}."),
            ],
        });
    }

    if hypotheses.is_empty() {
        return Err(format!("disease {disease_id} has no registered research targets; a starter dossier cannot be generated"));
    }

    let mut research_sources = Vec::new();
    for source in sources {
        let source_id = source.get("source_id").and_then(Value::as_str)
            .ok_or_else(|| "source entry is missing source_id".to_string())?;
        if !source_ids.contains(source_id) {
            continue;
        }
        let source_type = source.get("source_type").and_then(Value::as_str).unwrap_or("OTHER");
        let source_class = match source_type {
            "REGULATORY_ANNOUNCEMENT" | "REGULATORY_APPROVAL" | "REGULATORY_LABEL" => "REGULATORY_DOCUMENT",
            "PROFESSIONAL_GUIDELINE" => "GUIDELINE",
            _ => "OTHER",
        };
        research_sources.push(ResearchSource {
            source_id: source_id.to_string(),
            citation: source.get("title").and_then(Value::as_str).unwrap_or(source_id).to_string(),
            url: source.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
            license: "REFERENCE_LINK_ONLY_RIGHTS_NOT_REVIEWED".into(),
            source_class: source_class.into(),
            epistemic_status: "SOURCE_REGISTERED_NOT_INDEPENDENTLY_APPRAISED".into(),
            witness_id: None,
            page_or_folio: None,
            text_verification_status: None,
            iiif_manifest_url: None,
        });
    }
    if research_sources.len() != source_ids.len() {
        return Err("disease or target references a source missing from the registry response".into());
    }

    let variables = vec![
        ResearchVariable {
            name: "disease".into(),
            definition: format!("{disease_name}; registry ID {disease_id}; subtype: {subtype}"),
            unit: None,
        },
        ResearchVariable {
            name: "registered_target_set".into(),
            definition: target_symbols.join("; "),
            unit: None,
        },
    ];
    let assumptions = vec![
        "This starter is generated from a source-bounded registry snapshot; sources have not been independently appraised by MIZAN.".into(),
        "Every target statement is a research hypothesis or biomarker classification, not a clinical recommendation.".into(),
        "No experimental, preclinical, animal, or clinical result has been generated by MIZAN for this dossier.".into(),
        "United States regulatory status must not be generalized to Indonesia or another jurisdiction.".into(),
        "No human dose, treatment schedule, or patient-specific prescribing instruction may be inferred from this dossier.".into(),
    ];
    let causal_mechanism = mechanism_notes.join(" ");
    let context = ResearchContext {
        population: subtype.to_string(),
        time_period: snapshot_date.to_string(),
        geography: "Source jurisdictions vary; FDA approvals refer to the United States. Indonesian approval, availability, reimbursement, and local practice have not been assessed.".into(),
        causal_mechanism,
        confounders: vec![
            "Disease and molecular-subtype heterogeneity".into(),
            "Age, stage, disease severity, and comorbidities".into(),
            "Prior and concurrent treatments".into(),
            "Evidence-source date, study design, selection bias, and endpoint choice".into(),
            "Regulatory jurisdiction and access differences".into(),
        ],
        generalization_boundary: "Research starter only. No efficacy, safety, dose, diagnosis, or treatment conclusion is established. Each hypothesis requires primary-source review, quality appraisal, adversarial evaluation, and explicit human authorization.".into(),
    };

    Ok(ResearchDossierInput {
        question: format!(
            "Which source-backed biological mechanisms, biomarkers, and research targets should be prioritized for further independent investigation in {disease_name} ({subtype})? This dossier does not request patient treatment advice or human dosing."
        ),
        domain: vec!["medicine".into(), "molecular_biology".into(), "disease_research".into()],
        variables,
        assumptions,
        sources: research_sources,
        hypotheses,
        evidence: Vec::new(),
        context,
        drug_development: None,
        accuracy_profile: None,
        source_package: None,
        source_report_sha256: None,
        bridge_sha256: None,
        bridge_generated_at_utc: None,
        candidate_count: None,
    })
}

#[cfg(test)]
mod disease_starter_tests {
    use super::*;

    #[test]
    fn disease_research_starter_is_source_linked_empty_of_evidence() {
        use crate::research::ResearchDossier;
        let raw=include_str!("../corpus/disease_research_targets.json");
        let input=build_disease_research_input(raw,"primary-pyruvate-dehydrogenase-complex-deficiency").unwrap();
        assert!(!input.sources.is_empty());
        assert!(!input.hypotheses.is_empty());
        assert!(input.evidence.is_empty());
        assert!(input.drug_development.is_none());
        assert!(input.sources.iter().any(|source|source.source_id=="med-pdcd-fda" && source.source_class=="REGULATORY_DOCUMENT"));
        let dossier=ResearchDossier::build(input).unwrap();
        assert_eq!(dossier.human_source_validation_status,"PENDING_HUMAN_REVIEW");
        assert_eq!(dossier.analysis.overall_status,"HYPOTHESES_RECORDED_NO_EVIDENCE");
        assert_eq!(dossier.analysis.methodology_trace.len(),4);
        assert!(dossier.analysis.methodology_trace.iter().any(|step|step.module_id=="TAHAQQIQ" && step.status=="FALSIFICATION_NOT_PERFORMED"));
        assert!(dossier.hypotheses.iter().all(|hypothesis|hypothesis.premises.iter().any(|premise|premise.starts_with("Disease-level research focus:"))));
    }

    #[test]
    fn disease_research_starter_rejects_unknown_disease() {
        let raw=include_str!("../corpus/disease_research_targets.json");
        assert!(build_disease_research_input(raw,"unknown-disease").is_err());
    }

}

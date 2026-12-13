use serde_json::{json, Value};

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
    for target in targets {
        let did=target.get("disease_id").and_then(Value::as_str).ok_or_else(||"target is missing disease_id".to_string())?;
        if !known_diseases.contains(did) { return Err(format!("target references unknown disease {did}")); }
        for source_id in target.get("source_ids").and_then(Value::as_array).ok_or_else(||"target is missing source_ids".to_string())? {
            let id=source_id.as_str().ok_or_else(||"target source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("target references unknown source {id}")); }
        }
    }
    for disease in diseases {
        for source_id in disease.get("source_ids").and_then(Value::as_array).ok_or_else(||"disease is missing source_ids".to_string())? {
            let id=source_id.as_str().ok_or_else(||"disease source_ids must contain strings".to_string())?;
            if !known_sources.contains(id) { return Err(format!("disease references unknown source {id}")); }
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
        assert_eq!(all["disease_count"],9); assert_eq!(all["target_count"],15);
        let target=filter_disease_target_registry_json(raw,Some("GFAP")).unwrap();
        assert_eq!(target["disease_count"],1); assert_eq!(target["target_count"],1); assert_eq!(target["targets"][0]["target_id"],"alexander-gfap");
        let recent=filter_disease_target_registry_json(raw,Some("2026-12-11")).unwrap();
        assert_eq!(recent["disease_count"],1); assert_eq!(recent["diseases"][0]["disease_id"],"primary-pyruvate-dehydrogenase-complex-deficiency");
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

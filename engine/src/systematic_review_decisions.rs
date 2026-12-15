use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
const SCHEMA: &str = "MIZAN-SYSTEMATIC-REVIEW-DECISION-LEDGER-v1";

fn req<'a>(v: &'a Value, k: &str, c: &str) -> Result<&'a str, String> {
    v.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{c} requires non-empty {k}"))
}
fn arr<'a>(v: &'a Value, k: &str, c: &str) -> Result<&'a [Value], String> {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice)
        .ok_or_else(|| format!("{c} requires {k} array"))
}
fn reviewers(v: &Value, key: &str) -> Result<BTreeSet<String>, String> {
    let mut out = BTreeSet::new();
    for row in arr(v,key,"reviewer configuration")? {
        let id=row.as_str().map(str::trim).filter(|s| !s.is_empty())
            .ok_or_else(|| format!("{key} reviewer IDs must be non-empty strings"))?;
        if !out.insert(id.to_lowercase()) { return Err(format!("{key} contains duplicate reviewer {id}")); }
    }
    if out.is_empty() { return Err(format!("{key} must contain at least one reviewer")); }
    Ok(out)
}
fn valid_sha(s: &str) -> bool { s.len()==64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }
fn choice<'a>(s: &'a str, who: &str) -> Result<&'a str,String> {
    match s { "INCLUDE"|"EXCLUDE"|"UNCERTAIN"=>Ok(s), _=>Err(format!("{who} decision must be INCLUDE, EXCLUDE, or UNCERTAIN")) }
}
fn stage_result(
    record: &str, stage: &str, expected: &BTreeSet<String>, decisions: &[Value],
    resolutions: &BTreeMap<(String,String),&Value>, used: &mut BTreeSet<(String,String)>
) -> Result<(String,Vec<Value>,bool),String> {
    let mut votes=BTreeMap::<String,String>::new();
    let mut trail=Vec::new();
    for d in decisions {
        if req(d,"record_id","decision")? != record || req(d,"stage","decision")? != stage { continue; }
        let reviewer=req(d,"reviewer_id","decision")?;
        let key=reviewer.to_lowercase();
        if !expected.contains(&key) { return Err(format!("{record} {stage} uses unconfigured reviewer {reviewer}")); }
        if votes.contains_key(&key) { return Err(format!("duplicate {stage} decision by reviewer {reviewer} for {record}")); }
        let vote=choice(req(d,"decision","decision")?,"reviewer")?;
        req(d,"decision_id","decision")?; req(d,"rationale","decision")?; req(d,"decided_at","decision")?;
        votes.insert(key,vote.to_string()); trail.push(d.clone());
    }
    if votes.len()!=expected.len() {
        return Err(format!("{record} {stage} requires one decision from each configured reviewer: expected {}, received {}",expected.len(),votes.len()));
    }
    let distinct:BTreeSet<String>=votes.values().cloned().collect();
    let conflict=distinct.len()>1 || distinct.contains("UNCERTAIN");
    let key=(record.to_string(),stage.to_string());
    let final_vote=if conflict {
        let r=resolutions.get(&key).ok_or_else(||format!("{record} {stage} disagreement requires an explicit adjudication"))?;
        used.insert(key);
        let adjudicator=req(r,"adjudicator_id","conflict resolution")?;
        if expected.contains(&adjudicator.to_lowercase()) { return Err(format!("{record} {stage} adjudicator must be independent of initial reviewers")); }
        let vote=choice(req(r,"final_decision","conflict resolution")?,"adjudication")?;
        if vote=="UNCERTAIN" { return Err("adjudication must resolve to INCLUDE or EXCLUDE".into()); }
        req(r,"resolution_id","conflict resolution")?; req(r,"rationale","conflict resolution")?; req(r,"resolved_at","conflict resolution")?;
        vote.to_string()
    } else { distinct.iter().next().cloned().ok_or("no reviewer decision")? };
    Ok((final_vote,trail,conflict))
}

/// Validates recorded reviewer decisions and adjudications; never decides eligibility.
pub fn validate_systematic_review_decisions_json(raw: &str) -> Result<Value,String> {
    let input:Value=serde_json::from_str(raw).map_err(|e|format!("invalid decision ledger JSON: {e}"))?;
    if input["schema_id"].as_str()!=Some(SCHEMA)||input["schema_version"].as_u64()!=Some(1) {
        return Err(format!("unsupported decision ledger schema; expected {SCHEMA} version 1"));
    }
    let review_id=req(&input,"review_id","decision ledger")?;
    let title_reviewers=reviewers(&input["reviewers"],"title_abstract")?;
    let full_reviewers=reviewers(&input["reviewers"],"full_text")?;
    let mut docs=BTreeMap::<String,Value>::new();
    for d in arr(&input,"source_documents","decision ledger")? {
        let id=req(d,"document_id","source document")?.to_string();
        req(d,"source_id",&id)?; req(d,"locator",&id)?;
        if !valid_sha(req(d,"sha256",&id)?) { return Err(format!("source document {id} sha256 must be 64 hexadecimal characters")); }
        if docs.insert(id.clone(),d.clone()).is_some() { return Err(format!("duplicate source document_id {id}")); }
    }
    if docs.is_empty() { return Err("at least one source document is required".into()); }
    let mut records=BTreeMap::<String,Value>::new();
    for r in arr(&input,"records","decision ledger")? {
        let id=req(r,"record_id","record")?.to_string();
        let doc=req(r,"source_document_id",&id)?;
        if !docs.contains_key(doc) { return Err(format!("record {id} references unknown source document {doc}")); }
        if records.insert(id.clone(),r.clone()).is_some() { return Err(format!("duplicate record_id {id}")); }
    }
    if records.is_empty() { return Err("at least one screened record is required".into()); }
    let removal_rows=input.get("pre_screening_removals").map(|v|v.as_array()
        .ok_or("pre_screening_removals must be an array")).transpose()?.cloned().unwrap_or_default();
    let mut pre_screening_removals=BTreeMap::<String,Value>::new();
    for row in &removal_rows {
        let id=req(row,"record_id","pre-screening removal")?.to_string();
        let doc=req(row,"source_document_id",&id)?;
        if !docs.contains_key(doc) { return Err(format!("pre-screening removal {id} references unknown source document {doc}")); }
        if records.contains_key(&id) { return Err(format!("record {id} cannot be both screened and removed before screening")); }
        let kind=req(row,"removal_type",&id)?;
        if kind!="DUPLICATE" && kind!="AUTOMATION_INELIGIBLE" && kind!="OTHER" {
            return Err(format!("{id} removal_type must be DUPLICATE, AUTOMATION_INELIGIBLE, or OTHER"));
        }
        req(row,"rationale",&id)?;
        if kind=="AUTOMATION_INELIGIBLE" { req(row,"tool_name",&id)?; req(row,"decided_at",&id)?; }
        if pre_screening_removals.insert(id.clone(),row.clone()).is_some() { return Err(format!("duplicate pre-screening removal for {id}")); }
    }
    let decisions=arr(&input,"decisions","decision ledger")?;
    let mut decision_ids=BTreeSet::new();
    for d in decisions {
        let id=req(d,"decision_id","decision")?;
        if !decision_ids.insert(id.to_string()) { return Err(format!("duplicate decision_id {id}")); }
        let record=req(d,"record_id","decision")?;
        if !records.contains_key(record) { return Err(format!("decision {id} references unknown record {record}")); }
        let record_doc=req(&records[record],"source_document_id",record)?;
        let evidence_doc=req(d,"source_document_id","decision")?;
        if evidence_doc!=record_doc||!docs.contains_key(evidence_doc) { return Err(format!("decision {id} source document does not match its record provenance")); }
        let stage=req(d,"stage","decision")?;
        if stage!="TITLE_ABSTRACT"&&stage!="FULL_TEXT" { return Err(format!("decision {id} has unsupported stage {stage}")); }
    }
    let mut resolution_map=BTreeMap::<(String,String),&Value>::new();
    for r in arr(&input,"conflict_resolutions","decision ledger")? {
        let record=req(r,"record_id","conflict resolution")?;
        if !records.contains_key(record) { return Err(format!("conflict resolution references unknown record {record}")); }
        let stage=req(r,"stage","conflict resolution")?;
        if stage!="TITLE_ABSTRACT"&&stage!="FULL_TEXT" { return Err(format!("conflict resolution has unsupported stage {stage}")); }
        if resolution_map.insert((record.to_string(),stage.to_string()),r).is_some() { return Err(format!("duplicate conflict resolution for {record} {stage}")); }
    }
    let automation_rows = input.get("automation_exclusions").map(|v| v.as_array()
        .ok_or("automation_exclusions must be an array")).transpose()?.cloned().unwrap_or_default();
    let mut automation_by_record=BTreeMap::<String,Value>::new();
    for row in &automation_rows {
        let id=req(row,"record_id","automation exclusion")?.to_string();
        if !records.contains_key(&id) { return Err(format!("automation exclusion references unknown record {id}")); }
        req(row,"tool_name","automation exclusion")?;
        req(row,"rationale","automation exclusion")?;
        req(row,"decided_at","automation exclusion")?;
        if automation_by_record.insert(id.clone(),row.clone()).is_some() { return Err(format!("duplicate automation exclusion for {id}")); }
    }
    let not_retrieved_rows = input.get("not_retrieved_reports").map(|v| v.as_array()
        .ok_or("not_retrieved_reports must be an array")).transpose()?.cloned().unwrap_or_default();
    let mut not_retrieved_by_record=BTreeMap::<String,Value>::new();
    for row in &not_retrieved_rows {
        let id=req(row,"record_id","not-retrieved report")?.to_string();
        if !records.contains_key(&id) { return Err(format!("not-retrieved report references unknown record {id}")); }
        if automation_by_record.contains_key(&id) { return Err(format!("{id} cannot be both automation-excluded and not retrieved")); }
        req(row,"report_id","not-retrieved report")?;
        req(row,"rationale","not-retrieved report")?;
        if not_retrieved_by_record.insert(id.clone(),row.clone()).is_some() { return Err(format!("duplicate not-retrieved report for {id}")); }
    }
    let mut used=BTreeSet::new();
    let(mut title_excluded,mut other_title_excluded,mut full_assessed,mut full_excluded,mut included)=(0_u64,0_u64,0_u64,0_u64,0_u64);
    let(mut automation_excluded,mut not_retrieved,mut other_sought,mut other_assessed,mut other_not_retrieved,mut other_excluded,mut other_included)=(0_u64,0_u64,0_u64,0_u64,0_u64,0_u64,0_u64);
    let mut database_screened=0_u64;
    let mut output=Vec::new();
    for (id,record) in &records {
        let path=record.get("identification_path").and_then(Value::as_str).unwrap_or("DATABASES_REGISTERS");
        if path!="DATABASES_REGISTERS" && path!="OTHER_METHODS" { return Err(format!("{id} identification_path must be DATABASES_REGISTERS or OTHER_METHODS")); }
        if path=="DATABASES_REGISTERS" { database_screened+=1; }
        let automation=automation_by_record.get(id);
        if automation.is_some() {
            if path!="DATABASES_REGISTERS" { return Err(format!("{id} automation exclusion is only supported for DATABASES_REGISTERS")); }
            if decisions.iter().any(|d|d["record_id"].as_str()==Some(id.as_str())) { return Err(format!("{id} automation-excluded record must not have reviewer decisions")); }
            automation_excluded+=1;
            output.push(json!({"record_id":id,"source_document_id":record["source_document_id"],"identification_path":path,
                "title_abstract":Value::Null,"full_text":Value::Null,"automation_exclusion":automation,"final_disposition":"EXCLUDED_BY_AUTOMATION"}));
            continue;
        }
        let (title_vote,title_trail,title_conflict)=stage_result(id,"TITLE_ABSTRACT",&title_reviewers,decisions,&resolution_map,&mut used)?;
        let mut full_trail=Vec::new(); let mut full_conflict=false;
        let disposition=if title_vote=="EXCLUDE" {
            if path=="DATABASES_REGISTERS" { title_excluded+=1; } else { other_title_excluded+=1; }
            if not_retrieved_by_record.contains_key(id) { return Err(format!("{id} title-excluded record cannot be marked not retrieved")); }
            if decisions.iter().any(|d|d["record_id"].as_str()==Some(id.as_str())&&d["stage"].as_str()==Some("FULL_TEXT")) {
                return Err(format!("{id} excluded at title/abstract but has full-text decisions"));
            }
            "EXCLUDED_TITLE_ABSTRACT"
        } else if let Some(retrieval)=not_retrieved_by_record.get(id) {
            if decisions.iter().any(|d|d["record_id"].as_str()==Some(id.as_str())&&d["stage"].as_str()==Some("FULL_TEXT")) {
                return Err(format!("{id} not-retrieved report must not have full-text decisions"));
            }
            if path=="DATABASES_REGISTERS" { not_retrieved+=1; } else { other_sought+=1; other_not_retrieved+=1; }
            let _=retrieval;
            "NOT_RETRIEVED"
        } else {
            if path=="DATABASES_REGISTERS" { full_assessed+=1; } else { other_sought+=1; other_assessed+=1; }
            let (vote,trail,conflict)=stage_result(id,"FULL_TEXT",&full_reviewers,decisions,&resolution_map,&mut used)?;
            full_trail=trail; full_conflict=conflict;
            if vote=="INCLUDE" { if path=="DATABASES_REGISTERS" { included+=1; } else { other_included+=1; } "INCLUDED" }
            else { if path=="DATABASES_REGISTERS" { full_excluded+=1; } else { other_excluded+=1; } "EXCLUDED_FULL_TEXT" }
        };
        output.push(json!({
            "record_id":id,"source_document_id":record["source_document_id"],"identification_path":path,
            "title_abstract":{"consensus_or_adjudicated_decision":title_vote,"conflict_adjudicated":title_conflict,"reviewer_decisions":title_trail},
            "full_text":if full_trail.is_empty(){Value::Null}else{json!({"conflict_adjudicated":full_conflict,"reviewer_decisions":full_trail})},
            "not_retrieved_report":not_retrieved_by_record.get(id),
            "final_disposition":disposition
        }));
    }
    if used.len()!=resolution_map.len() { return Err("one or more conflict resolutions do not correspond to an actual reviewer disagreement".into()); }
    Ok(json!({
        "report_status":"PER_RECORD_SCREENING_AUDIT_VALIDATED_HUMAN_REPORTED","review_id":review_id,
        "counts":{"records_screened_title_abstract":database_screened,"records_excluded_title_abstract":title_excluded,
            "records_excluded_automation":automation_excluded,"reports_sought_for_retrieval":database_screened-title_excluded-automation_excluded,"reports_not_retrieved":not_retrieved,
            "reports_assessed_full_text":full_assessed,"reports_excluded_full_text":full_excluded,"reports_included":included,
            "other_methods_records_identified":records.values().filter(|r|r.get("identification_path").and_then(Value::as_str)==Some("OTHER_METHODS")).count(),
            "other_methods_records_excluded_at_triage":other_title_excluded,"other_methods_reports_sought_for_retrieval":other_sought,"other_methods_reports_not_retrieved":other_not_retrieved,
            "other_methods_reports_assessed_full_text":other_assessed,"other_methods_reports_excluded_full_text":other_excluded,
            "other_methods_reports_included":other_included,
            "pre_screening_duplicates":pre_screening_removals.values().filter(|r|r["removal_type"]=="DUPLICATE").count(),
            "pre_screening_automation_ineligible":pre_screening_removals.values().filter(|r|r["removal_type"]=="AUTOMATION_INELIGIBLE").count(),
            "pre_screening_other_removals":pre_screening_removals.values().filter(|r|r["removal_type"]=="OTHER").count()},
        "records":output,"pre_screening_removals":pre_screening_removals.values().cloned().collect::<Vec<_>>(),"conflict_resolution_count":used.len(),
        "human_authority":{"reviewer_identity_authenticated":false,"eligibility_decision_inferred_by_mizan":false,
            "final_selection_authorized_by_mizan":false,"human_review_required":true},
        "limitations":[
            "Validates researcher-entered decisions, adjudications, explicit automation exclusions, and retrieval outcomes; it does not screen records or determine eligibility.",
            "Other-methods records use the same recorded reviewer-decision stages in this ledger; PRISMA reconciliation must map them to the separate other-methods pathway.",
            "Locators and SHA-256 values are supplied metadata; this validator does not fetch documents or independently recompute/authenticate digests.",
            "The report is not proof of reviewer identity, protocol compliance, search completeness, or scientific validity."
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture()->Value {
        let digest="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let mut decisions=Vec::new();
        for (record,doc,stage,reviewer,vote,n) in [
            ("r1","d1","TITLE_ABSTRACT","A","INCLUDE",1),("r1","d1","TITLE_ABSTRACT","B","INCLUDE",2),
            ("r1","d1","FULL_TEXT","A","INCLUDE",3),("r1","d1","FULL_TEXT","B","INCLUDE",4),
            ("r2","d2","TITLE_ABSTRACT","A","EXCLUDE",5),("r2","d2","TITLE_ABSTRACT","B","INCLUDE",6),
            ("r2","d2","FULL_TEXT","A","EXCLUDE",7),("r2","d2","FULL_TEXT","B","INCLUDE",8),
            ("r3","d3","TITLE_ABSTRACT","A","EXCLUDE",9),("r3","d3","TITLE_ABSTRACT","B","EXCLUDE",10)
        ] { decisions.push(json!({"decision_id":format!("decision-{n}"),"record_id":record,"source_document_id":doc,
            "stage":stage,"reviewer_id":reviewer,"decision":vote,"rationale":"Recorded against reviewed source.",
            "decided_at":"2026-12-15T00:00:00Z"})); }
        json!({"schema_id":SCHEMA,"schema_version":1,"review_id":"review-test-001",
            "reviewers":{"title_abstract":["A","B"],"full_text":["A","B"]},
            "source_documents":[
                {"document_id":"d1","source_id":"db-a","locator":"https://example.org/r1","sha256":digest},
                {"document_id":"d2","source_id":"db-b","locator":"https://example.org/r2","sha256":digest},
                {"document_id":"d3","source_id":"db-c","locator":"https://example.org/r3","sha256":digest}],
            "records":[{"record_id":"r1","source_document_id":"d1"},{"record_id":"r2","source_document_id":"d2"},{"record_id":"r3","source_document_id":"d3"}],
            "decisions":decisions,"conflict_resolutions":[
                {"resolution_id":"resolve-1","record_id":"r2","stage":"TITLE_ABSTRACT","adjudicator_id":"C","final_decision":"INCLUDE","rationale":"Adjudicator reviewed record.","resolved_at":"2026-12-15T00:05:00Z"},
                {"resolution_id":"resolve-2","record_id":"r2","stage":"FULL_TEXT","adjudicator_id":"C","final_decision":"EXCLUDE","rationale":"Full text failed criteria.","resolved_at":"2026-12-15T00:10:00Z"}]})
    }
    #[test] fn validates_record_decisions_conflicts_and_traceability() {
        let r=validate_systematic_review_decisions_json(&fixture().to_string()).unwrap();
        assert_eq!(r["report_status"],"PER_RECORD_SCREENING_AUDIT_VALIDATED_HUMAN_REPORTED");
        assert_eq!(r["counts"]["records_screened_title_abstract"],3);
        assert_eq!(r["counts"]["records_excluded_title_abstract"],1);
        assert_eq!(r["counts"]["reports_assessed_full_text"],2);
        assert_eq!(r["counts"]["reports_excluded_full_text"],1);
        assert_eq!(r["counts"]["reports_included"],1);
        assert_eq!(r["conflict_resolution_count"],2);
    }
    #[test] fn rejects_missing_conflict_adjudication() {
        let mut v=fixture(); v["conflict_resolutions"].as_array_mut().unwrap().pop();
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("requires an explicit adjudication"));
    }
    #[test] fn rejects_unnecessary_conflict_adjudication() {
        let mut v=fixture(); v["conflict_resolutions"].as_array_mut().unwrap().push(json!({"resolution_id":"spurious","record_id":"r1",
            "stage":"TITLE_ABSTRACT","adjudicator_id":"C","final_decision":"INCLUDE","rationale":"No disagreement.","resolved_at":"2026-12-15T00:15:00Z"}));
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("do not correspond"));
    }
    #[test] fn rejects_duplicate_decisions_and_unregistered_reviewers() {
        let mut v=fixture(); let d=v["decisions"][0].clone(); v["decisions"].as_array_mut().unwrap().push(d);
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("duplicate decision_id"));
        let mut v=fixture(); v["decisions"][0]["reviewer_id"]=json!("UNKNOWN");
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("unconfigured reviewer"));
    }
    #[test] fn rejects_dangling_source_and_mismatched_provenance() {
        let mut v=fixture(); v["records"][0]["source_document_id"]=json!("missing");
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("unknown source document"));
        let mut v=fixture(); v["decisions"][0]["source_document_id"]=json!("d2");
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("does not match"));
    }

    #[test] fn supports_report_not_retrieved_without_full_text_decisions() {
        let mut v=fixture();
        for decision in v["decisions"].as_array_mut().unwrap() {
            if decision["record_id"]=="r3" && decision["stage"]=="TITLE_ABSTRACT" {
                decision["decision"]=json!("INCLUDE");
            }
        }
        v["decisions"].as_array_mut().unwrap().retain(|d| !(d["record_id"]=="r3" && d["stage"]=="FULL_TEXT"));
        v["not_retrieved_reports"]=json!([{"record_id":"r3","report_id":"report-r3","rationale":"Full text unavailable after documented attempts."}]);
        let r=validate_systematic_review_decisions_json(&v.to_string()).unwrap();
        assert_eq!(r["counts"]["reports_sought_for_retrieval"],3);
        assert_eq!(r["counts"]["reports_not_retrieved"],1);
        assert_eq!(r["counts"]["reports_assessed_full_text"],2);
        assert_eq!(r["records"][2]["final_disposition"],"NOT_RETRIEVED");
    }
    #[test] fn supports_explicit_automation_exclusion_without_human_votes() {
        let mut v=fixture();
        v["decisions"].as_array_mut().unwrap().retain(|d| d["record_id"]!="r1");
        v["automation_exclusions"]=json!([{"record_id":"r1","tool_name":"deduplication software","rationale":"Duplicate detected by configured rule.","decided_at":"2026-12-15T00:20:00Z"}]);
        let r=validate_systematic_review_decisions_json(&v.to_string()).unwrap();
        assert_eq!(r["counts"]["records_excluded_automation"],1);
        assert_eq!(r["counts"]["records_screened_title_abstract"],3);
        assert_eq!(r["records"][0]["final_disposition"],"EXCLUDED_BY_AUTOMATION");
    }
    #[test] fn separates_other_methods_pathway_counts() {
        let mut v=fixture();
        v["records"][2]["identification_path"]=json!("OTHER_METHODS");
        for decision in v["decisions"].as_array_mut().unwrap() {
            if decision["record_id"]=="r3" && decision["stage"]=="TITLE_ABSTRACT" {
                decision["decision"]=json!("INCLUDE");
            }
        }
        for (reviewer, decision_id) in [("A","decision-11"),("B","decision-12")] {
            v["decisions"].as_array_mut().unwrap().push(json!({
                "decision_id":decision_id,"record_id":"r3","source_document_id":"d3",
                "stage":"FULL_TEXT","reviewer_id":reviewer,"decision":"INCLUDE",
                "rationale":"Other-methods report meets the review criteria.",
                "decided_at":"2026-12-15T00:25:00Z"
            }));
        }
        let r=validate_systematic_review_decisions_json(&v.to_string()).unwrap();
        assert_eq!(r["counts"]["records_screened_title_abstract"],2);
        assert_eq!(r["counts"]["other_methods_records_identified"],1);
        assert_eq!(r["counts"]["other_methods_reports_sought_for_retrieval"],1);
        assert_eq!(r["counts"]["other_methods_reports_assessed_full_text"],1);
        assert_eq!(r["counts"]["other_methods_reports_included"],1);
    }
    #[test] fn records_pre_screening_removals_with_source_provenance() {
        let mut v=fixture();
        v["source_documents"].as_array_mut().unwrap().push(json!({"document_id":"d4","source_id":"db-a","locator":"https://example.org/duplicate","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}));
        v["pre_screening_removals"]=json!([{"record_id":"r0","source_document_id":"d4","removal_type":"DUPLICATE","rationale":"Duplicate identified before reviewer screening."}]);
        let r=validate_systematic_review_decisions_json(&v.to_string()).unwrap();
        assert_eq!(r["counts"]["pre_screening_duplicates"],1);
        assert_eq!(r["pre_screening_removals"][0]["record_id"],"r0");
    }
    #[test] fn rejects_record_marked_both_screened_and_pre_screening_removed() {
        let mut v=fixture();
        v["pre_screening_removals"]=json!([{"record_id":"r1","source_document_id":"d1","removal_type":"DUPLICATE","rationale":"Conflicting status."}]);
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("both screened and removed"));
    }
    #[test] fn rejects_invalid_digest_and_uncertain_vote_without_adjudication() {
        let mut v=fixture(); v["source_documents"][0]["sha256"]=json!("not-a-digest");
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("64 hexadecimal"));
        let mut v=fixture(); v["decisions"][0]["decision"]=json!("UNCERTAIN");
        v["conflict_resolutions"].as_array_mut().unwrap().retain(|r|r["record_id"]!="r1");
        assert!(validate_systematic_review_decisions_json(&v.to_string()).unwrap_err().contains("requires an explicit adjudication"));
    }
}

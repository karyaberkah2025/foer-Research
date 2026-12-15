use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
const SCHEMA: &str = "MIZAN-PRISMA-SCREENING-RECONCILIATION-v1";
fn req<'a>(v: &'a Value, k: &str, c: &str) -> Result<&'a str,String> {
 v.get(k).and_then(Value::as_str).map(str::trim).filter(|s|!s.is_empty()).ok_or_else(||format!("{c} requires non-empty {k}"))
}
fn num(v:&Value,k:&str,c:&str)->Result<u64,String>{
 v.get(k).and_then(Value::as_u64).ok_or_else(||format!("{c} requires non-negative integer {k}"))
}
fn reasons(v:&Value)->Result<BTreeMap<String,u64>,String>{
 let rows=v.get("reasons").and_then(Value::as_array).ok_or("PRISMA exclusion reasons array is required")?;
 let mut out=BTreeMap::new();
 for row in rows { let r=req(row,"reason","PRISMA exclusion reason")?.to_lowercase(); let n=num(row,"count",&r)?;
  if n==0||out.insert(r.clone(),n).is_some(){return Err(format!("zero or duplicate PRISMA exclusion reason {r}"));}
 }
 Ok(out)
}
/// Reconciles database/register PRISMA counts against record-level decisions.
/// v1 rejects automation exclusions, non-retrievals, and other-methods records,
/// which the current decision ledger cannot represent.
pub fn reconcile_prisma_screening_json(raw:&str)->Result<Value,String>{
 let input:Value=serde_json::from_str(raw).map_err(|e|format!("invalid reconciliation JSON: {e}"))?;
 if input["schema_id"].as_str()!=Some(SCHEMA)||input["schema_version"].as_u64()!=Some(1){return Err(format!("unsupported reconciliation schema; expected {SCHEMA} version 1"));}
 let review=req(&input,"review_id","reconciliation")?;
 let prisma=crate::systematic_review_prisma::validate_prisma_2020_flow_json(&input.get("prisma_flow").ok_or("prisma_flow is required")?.to_string())?;
 let ledger=crate::systematic_review_decisions::validate_systematic_review_decisions_json(&input.get("decision_ledger").ok_or("decision_ledger is required")?.to_string())?;
 if req(&prisma,"review_id","PRISMA")?!=review||req(&ledger,"review_id","decision ledger")?!=review{return Err("review_id must match reconciliation, PRISMA flow, and decision ledger".into());}
 let db=&prisma["identification_via_databases_and_registers"];
 let other=&prisma["identification_via_other_methods"];
 if num(other,"records_identified","other methods")?!=0||num(other,"reports_sought_for_retrieval","other methods")?!=0||other["included_reports"].as_array().map_or(true,|a|!a.is_empty()){
  return Err("v1 supports database/register pathway only; other-methods records must be zero".into());
 }
 let auto=num(&db["records_excluded"],"automation","screening exclusions")?;
 if auto!=0{return Err("v1 cannot map automation-excluded records to reviewer decisions".into());}
 if num(db,"reports_not_retrieved","database pathway")?!=0{return Err("v1 requires zero reports_not_retrieved; ledger has no NOT_RETRIEVED disposition".into());}
 let lc=&ledger["counts"];
 let pairs=[
 ("records_screened_title_abstract",num(lc,"records_screened_title_abstract","ledger")?,num(db,"records_screened","PRISMA")?),
 ("records_excluded_title_abstract",num(lc,"records_excluded_title_abstract","ledger")?,num(&db["records_excluded"],"human","PRISMA")?),
 ("reports_assessed_full_text",num(lc,"reports_assessed_full_text","ledger")?,num(db,"reports_sought_for_retrieval","PRISMA")?),
 ("reports_assessed_full_text",num(lc,"reports_assessed_full_text","ledger")?,num(db,"reports_assessed_for_eligibility","PRISMA")?),
 ("reports_excluded_full_text",num(lc,"reports_excluded_full_text","ledger")?,num(&db["reports_excluded"],"count","PRISMA")?),
 ("reports_included",num(lc,"reports_included","ledger")?,num(db,"reports_included","PRISMA")?)
 ];
 for (name,a,b) in pairs{if a!=b{return Err(format!("reconciliation mismatch for {name}: ledger={a}, PRISMA={b}"));}}
 let links=input.get("record_report_links").and_then(Value::as_array).ok_or("record_report_links array is required")?;
 let records=ledger["records"].as_array().ok_or("validated ledger records missing")?;
 if links.len()!=records.len(){return Err(format!("record_report_links must contain exactly one row per ledger record: expected {}, received {}",records.len(),links.len()));}
 let mut dispositions=BTreeMap::new();
 for r in records{dispositions.insert(req(r,"record_id","ledger record")?.to_string(),req(r,"final_disposition","ledger record")?.to_string());}
 let(mut seen_records,mut seen_reports)=(BTreeSet::new(),BTreeSet::new());
 let(mut excluded_reasons,mut included_map)=(BTreeMap::<String,u64>::new(),BTreeMap::<String,String>::new());
 let mut normalized=Vec::new();
 for link in links{
  let id=req(link,"record_id","record_report_link")?;
  if !seen_records.insert(id.to_string()){return Err(format!("duplicate record_report_link for {id}"));}
  let disposition=dispositions.get(id).ok_or_else(||format!("link references unknown record {id}"))?;
  match disposition.as_str(){
   "EXCLUDED_TITLE_ABSTRACT"=>{if link.get("report_id").is_some()||link.get("study_id").is_some()||link.get("exclusion_reason").is_some(){return Err(format!("{id} title-excluded record must not carry full-text metadata"));} normalized.push(json!({"record_id":id,"final_disposition":disposition}));}
   "EXCLUDED_FULL_TEXT"=>{let rid=req(link,"report_id",id)?;let reason=req(link,"exclusion_reason",id)?.to_lowercase();if link.get("study_id").is_some(){return Err(format!("{id} excluded report cannot have study_id"));}if !seen_reports.insert(rid.to_string()){return Err(format!("duplicate report_id {rid}"));}*excluded_reasons.entry(reason.clone()).or_insert(0)+=1;normalized.push(json!({"record_id":id,"report_id":rid,"final_disposition":disposition,"exclusion_reason":reason}));}
   "INCLUDED"=>{let rid=req(link,"report_id",id)?;let sid=req(link,"study_id",id)?;if link.get("exclusion_reason").is_some(){return Err(format!("{id} included report cannot have exclusion_reason"));}if !seen_reports.insert(rid.to_string()){return Err(format!("duplicate report_id {rid}"));}included_map.insert(rid.to_string(),sid.to_string());normalized.push(json!({"record_id":id,"report_id":rid,"study_id":sid,"final_disposition":disposition}));}
   _=>return Err(format!("unsupported disposition for {id}: {disposition}"))
  }
 }
 if seen_records.len()!=dispositions.len(){return Err("record_report_links omit ledger records".into());}
 if excluded_reasons!=reasons(&db["reports_excluded"])?{return Err(format!("full-text exclusion reason mismatch: ledger={excluded_reasons:?}, PRISMA={:?}",reasons(&db["reports_excluded"])?));}
 let mut prisma_included=BTreeMap::new();
 for r in db["included_reports"].as_array().ok_or("PRISMA included_reports missing")?{
  let id=req(r,"report_id","PRISMA included report")?;let study=req(r,"study_id",id)?;
  if prisma_included.insert(id.to_string(),study.to_string()).is_some(){return Err(format!("duplicate PRISMA report_id {id}"));}
 }
 if included_map!=prisma_included{return Err("included report_id/study_id mapping differs between ledger crosswalk and PRISMA".into());}
 Ok(json!({"report_status":"PRISMA_SCREENING_DECISION_RECONCILIATION_VALIDATED_HUMAN_REPORTED","review_id":review,
  "reconciled_counts":{"records_screened_title_abstract":pairs[0].1,"records_excluded_title_abstract":pairs[1].1,"reports_assessed_full_text":pairs[2].1,"reports_excluded_full_text":pairs[4].1,"reports_included":pairs[5].1},
  "record_report_links":normalized,"cross_checks":{"review_ids_match":true,"aggregate_counts_match":true,"full_text_exclusion_reasons_match":true,"included_report_study_mapping_matches":true,"all_ledger_records_linked_exactly_once":true},
  "human_authority":{"selection_decisions_authenticated":false,"eligibility_decisions_inferred_by_mizan":false,"human_review_required":true},
  "limitations":["Reconciles researcher-entered records and identifiers; it does not search, screen, retrieve, or assess eligibility.","v1 covers database/register records only and requires zero automation exclusions, zero reports not retrieved, and zero other-methods records.","Crosswalk identifiers and exclusion reasons are researcher-supplied metadata, not independently authenticated.","Structural consistency is not PRISMA compliance certification or evidence-quality assessment."]}))
}
#[cfg(test)]
mod tests{
 use super::*;use serde_json::json;
 fn fixture()->Value{
  let sha="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
  let mut decisions=Vec::new();
  for (r,d,s,v,x,n) in [("r1","d1","TITLE_ABSTRACT","A","EXCLUDE",1),("r1","d1","TITLE_ABSTRACT","B","EXCLUDE",2),("r2","d2","TITLE_ABSTRACT","A","INCLUDE",3),("r2","d2","TITLE_ABSTRACT","B","INCLUDE",4),("r2","d2","FULL_TEXT","A","EXCLUDE",5),("r2","d2","FULL_TEXT","B","EXCLUDE",6),("r3","d3","TITLE_ABSTRACT","A","INCLUDE",7),("r3","d3","TITLE_ABSTRACT","B","INCLUDE",8),("r3","d3","FULL_TEXT","A","INCLUDE",9),("r3","d3","FULL_TEXT","B","INCLUDE",10)]{
   decisions.push(json!({"decision_id":format!("dec-{n}"),"record_id":r,"source_document_id":d,"stage":s,"reviewer_id":v,"decision":x,"rationale":"Human decision","decided_at":"2026-12-15T00:00:00Z"}));
  }
  let ledger=json!({"schema_id":"MIZAN-SYSTEMATIC-REVIEW-DECISION-LEDGER-v1","schema_version":1,"review_id":"review-x","reviewers":{"title_abstract":["A","B"],"full_text":["A","B"]},"source_documents":[{"document_id":"d1","source_id":"db","locator":"https://example.org/1","sha256":sha},{"document_id":"d2","source_id":"db","locator":"https://example.org/2","sha256":sha},{"document_id":"d3","source_id":"db","locator":"https://example.org/3","sha256":sha}],"records":[{"record_id":"r1","source_document_id":"d1"},{"record_id":"r2","source_document_id":"d2"},{"record_id":"r3","source_document_id":"d3"}],"decisions":decisions,"conflict_resolutions":[]});
  let prisma=json!({"schema_id":"MIZAN-SYSTEMATIC-REVIEW-PRISMA-2020-v1","schema_version":1,"review_id":"review-x","review_title":"Fixture","protocol_registration":{"status":"NOT_REGISTERED","rationale":"Fixture protocol"},"screening_process":{"title_abstract_reviewers":["A","B"],"full_text_reviewers":["A","B"],"independent_screening":true,"conflict_resolution":"Consensus","automation_tools":[]},"databases_registers":{"databases":[{"name":"Database","records_identified":3}],"registers":[],"duplicate_records_removed":0,"automation_ineligible_before_screening":0,"other_records_removed_before_screening":0,"records_excluded_by_human":1,"records_excluded_by_automation":0,"reports_not_retrieved":0,"reports_excluded":[{"reason":"Ineligible population","count":1}],"included_reports":[{"report_id":"report-3","study_id":"study-3"}]},"other_methods":{"sources":[],"reports_sought_for_retrieval":0,"reports_not_retrieved":0,"reports_excluded":[],"included_reports":[]}});
  json!({"schema_id":SCHEMA,"schema_version":1,"review_id":"review-x","prisma_flow":prisma,"decision_ledger":ledger,"record_report_links":[{"record_id":"r1"},{"record_id":"r2","report_id":"report-2","exclusion_reason":"Ineligible population"},{"record_id":"r3","report_id":"report-3","study_id":"study-3"}]})
 }
 #[test]fn reconciles_counts_reasons_and_report_study_identity(){let r=reconcile_prisma_screening_json(&fixture().to_string()).unwrap();assert_eq!(r["report_status"],"PRISMA_SCREENING_DECISION_RECONCILIATION_VALIDATED_HUMAN_REPORTED");assert_eq!(r["reconciled_counts"]["reports_included"],1);}
 #[test]fn rejects_aggregate_count_mismatch(){let mut v=fixture();v["prisma_flow"]["databases_registers"]["records_excluded_by_human"]=json!(2);v["prisma_flow"]["databases_registers"]["reports_excluded"]=json!([]);assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("reconciliation mismatch"));}
 #[test]fn rejects_included_report_mapping_mismatch(){let mut v=fixture();v["record_report_links"][2]["study_id"]=json!("wrong");assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("included report_id/study_id mapping differs"));}
 #[test]fn rejects_reason_mismatch_and_unrepresented_not_retrieved(){let mut v=fixture();v["record_report_links"][1]["exclusion_reason"]=json!("Wrong");assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("reason mismatch"));let mut v=fixture();v["prisma_flow"]["databases_registers"]["reports_not_retrieved"]=json!(1);v["prisma_flow"]["databases_registers"]["reports_excluded"]=json!([]);v["prisma_flow"]["databases_registers"]["included_reports"]=json!([]);assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("zero reports_not_retrieved"));}
 #[test]fn rejects_duplicate_or_missing_links(){let mut v=fixture();v["record_report_links"][2]["record_id"]=json!("r2");assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("duplicate record_report_link"));let mut v=fixture();v["record_report_links"].as_array_mut().unwrap().pop();assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("exactly one row per ledger record"));}
}

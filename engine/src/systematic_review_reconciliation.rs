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
 let lc=&ledger["counts"];
 let records=ledger["records"].as_array().ok_or("validated ledger records missing")?;
 let removals=ledger["pre_screening_removals"].as_array().ok_or("validated ledger pre_screening_removals missing")?;
 let db_records=records.iter().filter(|r|r.get("identification_path").and_then(Value::as_str).unwrap_or("DATABASES_REGISTERS")=="DATABASES_REGISTERS").count() as u64;
 let removal_count=|kind:&str| removals.iter().filter(|r|r["removal_type"]==kind).count() as u64;
 let pre_duplicates=removal_count("DUPLICATE");
 let pre_automation=removal_count("AUTOMATION_INELIGIBLE");
 let pre_other=removal_count("OTHER");
 let identified_db=db_records+pre_duplicates+pre_automation+pre_other;
 let removed=&db["records_removed_before_screening"];
 let pairs=[
  ("database records identified",identified_db,num(db,"records_identified","PRISMA databases/registers")?),
  ("pre-screening duplicate removals",num(lc,"pre_screening_duplicates","ledger")?,num(removed,"duplicates","PRISMA pre-screening removals")?),
  ("pre-screening automation removals",num(lc,"pre_screening_automation_ineligible","ledger")?,num(removed,"automation_ineligible","PRISMA pre-screening removals")?),
  ("other pre-screening removals",num(lc,"pre_screening_other_removals","ledger")?,num(removed,"other_reasons","PRISMA pre-screening removals")?),
  ("database records screened",db_records,num(db,"records_screened","PRISMA databases/registers")?),
  ("database human title/abstract exclusions",num(lc,"records_excluded_title_abstract","ledger")?,num(&db["records_excluded"],"human","PRISMA")?),
  ("database automation exclusions",num(lc,"records_excluded_automation","ledger")?,num(&db["records_excluded"],"automation","PRISMA")?),
  ("database reports sought",num(lc,"reports_sought_for_retrieval","ledger")?,num(db,"reports_sought_for_retrieval","PRISMA")?),
  ("database reports not retrieved",num(lc,"reports_not_retrieved","ledger")?,num(db,"reports_not_retrieved","PRISMA")?),
  ("database reports assessed",num(lc,"reports_assessed_full_text","ledger")?,num(db,"reports_assessed_for_eligibility","PRISMA")?),
  ("database reports excluded",num(lc,"reports_excluded_full_text","ledger")?,num(&db["reports_excluded"],"count","PRISMA")?),
  ("database reports included",num(lc,"reports_included","ledger")?,num(db,"reports_included","PRISMA")?),
  ("other-methods records identified",num(lc,"other_methods_records_identified","ledger")?,num(other,"records_identified","PRISMA other methods")?),
  ("other-methods reports sought",num(lc,"other_methods_reports_sought_for_retrieval","ledger")?,num(other,"reports_sought_for_retrieval","PRISMA other methods")?),
  ("other-methods reports not retrieved",num(lc,"other_methods_reports_not_retrieved","ledger")?,num(other,"reports_not_retrieved","PRISMA other methods")?),
  ("other-methods reports assessed",num(lc,"other_methods_reports_assessed_full_text","ledger")?,num(other,"reports_assessed_for_eligibility","PRISMA other methods")?),
  ("other-methods reports excluded",num(lc,"other_methods_reports_excluded_full_text","ledger")?,num(&other["reports_excluded"],"count","PRISMA other methods")?),
  ("other-methods reports included",num(lc,"other_methods_reports_included","ledger")?,num(other,"reports_included","PRISMA other methods")?)
 ];
 for (name,a,b) in pairs{if a!=b{return Err(format!("reconciliation mismatch for {name}: ledger={a}, PRISMA={b}"));}}
 let tools=prisma["screening_process"]["automation_tools"].as_array().ok_or("validated PRISMA automation_tools missing")?;
 let links=input.get("record_report_links").and_then(Value::as_array).ok_or("record_report_links array is required")?;
 let expected_links=records.len()+removals.len();
 if links.len()!=expected_links{return Err(format!("record_report_links must contain exactly one row per screened or pre-screening-removed record: expected {}, received {}",expected_links,links.len()));}
 let mut record_info=BTreeMap::new();
 for r in records{
  let id=req(r,"record_id","ledger record")?.to_string();
  let path=r.get("identification_path").and_then(Value::as_str).unwrap_or("DATABASES_REGISTERS");
  let disposition=req(r,"final_disposition","ledger record")?.to_string();
  record_info.insert(id,(path.to_string(),disposition,r));
 }
 for r in removals{
  let id=req(r,"record_id","pre-screening removal")?.to_string();
  if record_info.insert(id.clone(),("DATABASES_REGISTERS".to_string(),"REMOVED_BEFORE_SCREENING".to_string(),r)).is_some(){
   return Err(format!("duplicate record_id {id} across screened and pre-screening records"));
  }
 }
 let(mut seen_records,mut seen_reports)=(BTreeSet::new(),BTreeSet::new());
 let(mut db_reasons,mut other_reasons)=(BTreeMap::<String,u64>::new(),BTreeMap::<String,u64>::new());
 let(mut db_included,mut other_included)=(BTreeMap::<String,String>::new(),BTreeMap::<String,String>::new());
 let mut normalized=Vec::new();
 for link in links{
  let id=req(link,"record_id","record_report_link")?;
  if !seen_records.insert(id.to_string()){return Err(format!("duplicate record_report_link for {id}"));}
  let(path,disposition,record)=record_info.get(id).ok_or_else(||format!("link references unknown record {id}"))?;
  let automation=record.get("automation_exclusion");
  match disposition.as_str(){
   "REMOVED_BEFORE_SCREENING"=>{
    if link.get("report_id").is_some()||link.get("study_id").is_some()||link.get("exclusion_reason").is_some(){return Err(format!("{id} pre-screening removal must not carry report metadata"));}
    let kind=req(record,"removal_type",id)?;
    if link.get("removal_type").and_then(Value::as_str)!=Some(kind){return Err(format!("{id} crosswalk removal_type does not match ledger"));}
    if kind=="AUTOMATION_INELIGIBLE"{
     let tool=req(record,"tool_name",id)?;
     if !tools.iter().any(|t|t.as_str().map(|v|v.eq_ignore_ascii_case(tool)).unwrap_or(false)){return Err(format!("{id} pre-screening automation tool {tool} is not declared in PRISMA screening_process"));}
    }
    normalized.push(json!({"record_id":id,"identification_path":path,"final_disposition":disposition,"removal_type":kind}));
   },
   "EXCLUDED_TITLE_ABSTRACT"=>{
    if link.get("report_id").is_some()||link.get("study_id").is_some()||link.get("exclusion_reason").is_some(){return Err(format!("{id} title-excluded record must not carry full-text metadata"));}
    normalized.push(json!({"record_id":id,"identification_path":path,"final_disposition":disposition}));
   },
   "EXCLUDED_BY_AUTOMATION"=>{
    if link.get("report_id").is_some()||link.get("study_id").is_some()||link.get("exclusion_reason").is_some(){return Err(format!("{id} automation-excluded record must not carry report metadata"));}
    let tool=req(automation.ok_or_else(||format!("{id} automation metadata missing"))?,"tool_name",id)?;
    if !tools.iter().any(|t|t.as_str().map(|v|v.eq_ignore_ascii_case(tool)).unwrap_or(false)){return Err(format!("{id} automation tool {tool} is not declared in PRISMA screening_process"));}
    normalized.push(json!({"record_id":id,"identification_path":path,"final_disposition":disposition,"automation_exclusion":automation}));
   },
   "NOT_RETRIEVED"=>{
    let rid=req(link,"report_id",id)?;
    let ledger_report=req(record.get("not_retrieved_report").ok_or_else(||format!("{id} not-retrieved metadata missing"))?,"report_id",id)?;
    if rid!=ledger_report{return Err(format!("{id} crosswalk report_id does not match the ledger retrieval outcome"));}
    if link.get("study_id").is_some()||link.get("exclusion_reason").is_some(){return Err(format!("{id} not-retrieved report cannot have study_id or exclusion_reason"));}
    if !seen_reports.insert(rid.to_string()){return Err(format!("duplicate report_id {rid}"));}
    normalized.push(json!({"record_id":id,"report_id":rid,"identification_path":path,"final_disposition":disposition}));
   },
   "EXCLUDED_FULL_TEXT"=>{
    let rid=req(link,"report_id",id)?;let reason=req(link,"exclusion_reason",id)?.to_lowercase();
    if link.get("study_id").is_some(){return Err(format!("{id} excluded report cannot have study_id"));}
    if !seen_reports.insert(rid.to_string()){return Err(format!("duplicate report_id {rid}"));}
    let target=if path=="OTHER_METHODS"{&mut other_reasons}else{&mut db_reasons};
    *target.entry(reason.clone()).or_insert(0)+=1;
    normalized.push(json!({"record_id":id,"report_id":rid,"identification_path":path,"final_disposition":disposition,"exclusion_reason":reason}));
   },
   "INCLUDED"=>{
    let rid=req(link,"report_id",id)?;let sid=req(link,"study_id",id)?;
    if link.get("exclusion_reason").is_some(){return Err(format!("{id} included report cannot have exclusion_reason"));}
    if !seen_reports.insert(rid.to_string()){return Err(format!("duplicate report_id {rid}"));}
    let target=if path=="OTHER_METHODS"{&mut other_included}else{&mut db_included};
    target.insert(rid.to_string(),sid.to_string());
    normalized.push(json!({"record_id":id,"report_id":rid,"study_id":sid,"identification_path":path,"final_disposition":disposition}));
   },
   _=>return Err(format!("unsupported disposition for {id}: {disposition}"))
  }
 }
 if seen_records.len()!=record_info.len(){return Err("record_report_links omit ledger records".into());}
 if db_reasons!=reasons(&db["reports_excluded"])?{return Err(format!("database full-text exclusion reason mismatch: ledger={db_reasons:?}, PRISMA={:?}",reasons(&db["reports_excluded"])?));}
 if other_reasons!=reasons(&other["reports_excluded"])?{return Err(format!("other-methods full-text exclusion reason mismatch: ledger={other_reasons:?}, PRISMA={:?}",reasons(&other["reports_excluded"])?));}
 let included_map=|rows:&Value,context:&str|->Result<BTreeMap<String,String>,String>{
  let mut out=BTreeMap::new();
  for r in rows.as_array().ok_or_else(||format!("{context} included_reports missing"))?{
   let id=req(r,"report_id",context)?;let study=req(r,"study_id",id)?;
   if out.insert(id.to_string(),study.to_string()).is_some(){return Err(format!("duplicate {context} report_id {id}"));}
  }
  Ok(out)
 };
 if db_included!=included_map(&db["included_reports"],"PRISMA database")?{return Err("database included report_id/study_id mapping differs between ledger crosswalk and PRISMA".into());}
 if other_included!=included_map(&other["included_reports"],"PRISMA other methods")?{return Err("other-methods included report_id/study_id mapping differs between ledger crosswalk and PRISMA".into());}
 Ok(json!({"report_status":"PRISMA_SCREENING_DECISION_RECONCILIATION_VALIDATED_HUMAN_REPORTED","review_id":review,
  "reconciled_counts":{"database_records_identified":pairs[0].1,"pre_screening_duplicates":pairs[1].1,
   "pre_screening_automation_ineligible":pairs[2].1,"pre_screening_other_removals":pairs[3].1,
   "records_screened_title_abstract":pairs[4].1,"records_excluded_title_abstract":pairs[5].1,"records_excluded_automation":pairs[6].1,
   "reports_sought_for_retrieval":pairs[7].1,"reports_not_retrieved":pairs[8].1,"reports_assessed_full_text":pairs[9].1,
   "reports_excluded_full_text":pairs[10].1,"reports_included":pairs[11].1,
   "other_methods_records_identified":pairs[12].1,"other_methods_reports_sought_for_retrieval":pairs[13].1,
   "other_methods_reports_not_retrieved":pairs[14].1,"other_methods_reports_assessed_full_text":pairs[15].1,
   "other_methods_reports_excluded_full_text":pairs[16].1,"other_methods_reports_included":pairs[17].1},
  "record_report_links":normalized,"cross_checks":{"review_ids_match":true,"aggregate_counts_match":true,
   "database_and_other_methods_exclusion_reasons_match":true,"included_report_study_mappings_match":true,
   "all_ledger_records_linked_exactly_once":true,"automation_tools_declared":true},
  "human_authority":{"selection_decisions_authenticated":false,"eligibility_decisions_inferred_by_mizan":false,"human_review_required":true},
  "limitations":["Reconciles researcher-entered records and identifiers; it does not search, screen, retrieve, or assess eligibility.",
   "Other-methods records are represented with the ledger's documented reviewer stages and reconciled against the separate PRISMA other-methods pathway.",
   "Crosswalk identifiers, automation outcomes, and exclusion reasons are researcher-supplied metadata, not independently authenticated.",
   "Structural consistency is not PRISMA compliance certification or evidence-quality assessment."]}))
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
 #[test]fn rejects_reason_mismatch_and_reconciles_not_retrieved(){let mut v=fixture();v["record_report_links"][1]["exclusion_reason"]=json!("Wrong");assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("reason mismatch"));let mut v=fixture();v["decision_ledger"]["decisions"].as_array_mut().unwrap().retain(|d| !(d["record_id"]=="r3" && d["stage"]=="FULL_TEXT"));v["decision_ledger"]["not_retrieved_reports"]=json!([{"record_id":"r3","report_id":"report-3","rationale":"Full text unavailable after documented attempts."}]);v["prisma_flow"]["databases_registers"]["reports_not_retrieved"]=json!(1);v["prisma_flow"]["databases_registers"]["included_reports"]=json!([]);v["record_report_links"][2]=json!({"record_id":"r3","report_id":"report-3"});let result=reconcile_prisma_screening_json(&v.to_string()).unwrap();assert_eq!(result["reconciled_counts"]["reports_not_retrieved"],1);assert_eq!(result["reconciled_counts"]["reports_included"],0);}
 #[test]fn rejects_not_retrieved_crosswalk_report_id_mismatch(){let mut v=fixture();v["decision_ledger"]["decisions"].as_array_mut().unwrap().retain(|d| !(d["record_id"]=="r3" && d["stage"]=="FULL_TEXT"));v["decision_ledger"]["not_retrieved_reports"]=json!([{"record_id":"r3","report_id":"ledger-report","rationale":"Unavailable."}]);v["prisma_flow"]["databases_registers"]["reports_not_retrieved"]=json!(1);v["prisma_flow"]["databases_registers"]["included_reports"]=json!([]);v["record_report_links"][2]=json!({"record_id":"r3","report_id":"different-report"});assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("crosswalk report_id does not match"));}
 #[test]fn reconciles_automation_exclusions_as_separate_non_human_decisions(){let mut v=fixture();v["decision_ledger"]["decisions"].as_array_mut().unwrap().retain(|d|d["record_id"]!="r1");v["decision_ledger"]["automation_exclusions"]=json!([{"record_id":"r1","tool_name":"deduplication software","rationale":"Configured automated exclusion rule.","decided_at":"2026-12-15T00:20:00Z"}]);v["prisma_flow"]["screening_process"]["automation_tools"]=json!(["deduplication software"]);v["prisma_flow"]["databases_registers"]["records_excluded_by_human"]=json!(0);v["prisma_flow"]["databases_registers"]["records_excluded_by_automation"]=json!(1);let result=reconcile_prisma_screening_json(&v.to_string()).unwrap();assert_eq!(result["reconciled_counts"]["records_excluded_automation"],1);assert_eq!(result["cross_checks"]["automation_tools_declared"],true);}
 #[test]fn reconciles_other_methods_as_a_separate_identification_path(){let mut v=fixture();v["decision_ledger"]["records"][2]["identification_path"]=json!("OTHER_METHODS");v["prisma_flow"]["databases_registers"]["databases"][0]["records_identified"]=json!(2);v["prisma_flow"]["databases_registers"]["included_reports"]=json!([]);v["prisma_flow"]["other_methods"]["sources"]=json!([{"name":"Citation searching","records_identified":1}]);v["prisma_flow"]["other_methods"]["reports_sought_for_retrieval"]=json!(1);v["prisma_flow"]["other_methods"]["included_reports"]=json!([{"report_id":"report-3","study_id":"study-3"}]);let result=reconcile_prisma_screening_json(&v.to_string()).unwrap();assert_eq!(result["reconciled_counts"]["other_methods_records_identified"],1);assert_eq!(result["reconciled_counts"]["other_methods_reports_included"],1);}
 #[test]fn reconciles_pre_screening_duplicate_and_automation_removals(){let mut v=fixture();v["decision_ledger"]["source_documents"].as_array_mut().unwrap().push(json!({"document_id":"d4","source_id":"db","locator":"https://example.org/duplicate","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}));v["decision_ledger"]["source_documents"].as_array_mut().unwrap().push(json!({"document_id":"d5","source_id":"db","locator":"https://example.org/automated","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}));v["decision_ledger"]["pre_screening_removals"]=json!([{"record_id":"r0","source_document_id":"d4","removal_type":"DUPLICATE","rationale":"Duplicate record identified before screening."},{"record_id":"r-auto","source_document_id":"d5","removal_type":"AUTOMATION_INELIGIBLE","tool_name":"deduplication software","rationale":"Excluded by a documented pre-screening rule.","decided_at":"2026-12-15T00:30:00Z"}]);v["prisma_flow"]["databases_registers"]["databases"][0]["records_identified"]=json!(5);v["prisma_flow"]["databases_registers"]["duplicate_records_removed"]=json!(1);v["prisma_flow"]["databases_registers"]["automation_ineligible_before_screening"]=json!(1);v["prisma_flow"]["screening_process"]["automation_tools"]=json!(["deduplication software"]);v["record_report_links"].as_array_mut().unwrap().push(json!({"record_id":"r0","removal_type":"DUPLICATE"}));v["record_report_links"].as_array_mut().unwrap().push(json!({"record_id":"r-auto","removal_type":"AUTOMATION_INELIGIBLE"}));let result=reconcile_prisma_screening_json(&v.to_string()).unwrap();assert_eq!(result["reconciled_counts"]["pre_screening_duplicates"],1);assert_eq!(result["reconciled_counts"]["pre_screening_automation_ineligible"],1);}
 #[test]fn rejects_duplicate_or_missing_links(){let mut v=fixture();v["record_report_links"][2]["record_id"]=json!("r2");assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("duplicate record_report_link"));let mut v=fixture();v["record_report_links"].as_array_mut().unwrap().pop();assert!(reconcile_prisma_screening_json(&v.to_string()).unwrap_err().contains("exactly one row per screened or pre-screening-removed record"));}
}

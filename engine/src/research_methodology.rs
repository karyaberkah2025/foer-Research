//! Executable four-stage research-methodology contract.
//! TARTEEB normalizes typed inputs; ISTIDLAL compares explicit hypotheses;
//! TAHAQQIQ evaluates predeclared tests; UMRAN records context and optionally
//! validates a declared causal graph. This module never upgrades evidence refs
//! into verified sources or a surviving test into proof.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Variable { pub variable_id:String, pub definition:String, pub unit:String, pub role:String }
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Hypothesis {
    pub hypothesis_id:String, pub statement:String, pub mechanism:String,
    pub premises:Vec<String>, pub evidence_for:Vec<String>, pub evidence_against:Vec<String>
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct FalsificationTest {
    pub test_id:String, pub hypothesis_id:String, pub predeclared_condition:String,
    pub observed_result:String, pub observed_value:Option<f64>, pub comparator:String,
    pub threshold:f64, pub falsifies_if:String, pub evidence_refs:Vec<String>
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct ResearchInput {
    pub schema_id:String, pub schema_version:u32, pub research_id:String, pub domain:String,
    pub question:String, pub population:String, pub setting:String, pub time_horizon:String,
    pub variables:Vec<Variable>, pub hypotheses:Vec<Hypothesis>,
    pub falsification_tests:Vec<FalsificationTest>, pub causal_model:Option<Value>
}
fn required(v:&str,label:&str)->Result<(),String>{if v.trim().is_empty(){Err(format!("{label} must not be empty"))}else{Ok(())}}
fn token(v:&str)->String{
    let mut out=String::new(); let mut underscore=false;
    for c in v.trim().to_lowercase().chars(){
        if c.is_ascii_alphanumeric(){out.push(c);underscore=false;}
        else if !underscore&&!out.is_empty(){out.push('_');underscore=true;}
    }
    out.trim_end_matches('_').to_string()
}
pub fn evaluate_research_methodology_json(raw:&str)->Result<Value,String>{
    let x:ResearchInput=serde_json::from_str(raw).map_err(|e|format!("invalid research methodology input: {e}"))?;
    if x.schema_id!="MIZAN-RESEARCH-METHODOLOGY-v1"||x.schema_version!=1{return Err("unsupported research methodology schema".into());}
    for (k,v) in [("research_id",x.research_id.as_str()),("domain",x.domain.as_str()),("question",x.question.as_str()),("population",x.population.as_str()),("setting",x.setting.as_str()),("time_horizon",x.time_horizon.as_str())]{required(v,k)?;}
    if x.variables.is_empty()||x.hypotheses.is_empty(){return Err("TARTEEB requires variables and ISTIDLAL requires at least one hypothesis".into());}
    let mut normalized=BTreeMap::new();
    let mut original_to_normalized=BTreeMap::new();
    for v in &x.variables{
        required(&v.variable_id,"variable_id")?;required(&v.definition,"variable definition")?;
        required(&v.unit,"variable unit (use NOT_APPLICABLE when appropriate)")?;required(&v.role,"variable role")?;
        let id=token(&v.variable_id); if id.is_empty(){return Err("variable identifier cannot normalize to an empty token".into());}
        if normalized.insert(id.clone(),v).is_some(){return Err(format!("TARTEEB normalization collision for variable {id}"));}
        original_to_normalized.insert(v.variable_id.clone(),id);
    }
    let mut hypothesis_ids=BTreeSet::new();
    for h in &x.hypotheses{
        required(&h.hypothesis_id,"hypothesis_id")?;required(&h.statement,"hypothesis statement")?;required(&h.mechanism,"hypothesis mechanism")?;
        if !hypothesis_ids.insert(h.hypothesis_id.clone()){return Err(format!("duplicate hypothesis_id {}",h.hypothesis_id));}
        if h.premises.is_empty()||h.premises.iter().any(|p|p.trim().is_empty()){return Err(format!("hypothesis {} requires explicit non-empty premises",h.hypothesis_id));}
    }
    let mut tests_by_hypothesis:BTreeMap<String,Vec<Value>>=BTreeMap::new();
    let mut test_ids=BTreeSet::new();
    for t in &x.falsification_tests{
        required(&t.test_id,"test_id")?;required(&t.predeclared_condition,"predeclared falsification condition")?;
        required(&t.observed_result,"observed test result")?;
        if !test_ids.insert(t.test_id.clone()){return Err(format!("duplicate falsification test {}",t.test_id));}
        if !hypothesis_ids.contains(&t.hypothesis_id){return Err(format!("test {} references unknown hypothesis {}",t.test_id,t.hypothesis_id));}
        if !t.threshold.is_finite() || t.observed_value.is_some_and(|v| !v.is_finite()) {
            return Err(format!("test {} contains a non-finite numeric value",t.test_id));
        }
        if !matches!(t.comparator.as_str(),"GT"|"GTE"|"LT"|"LTE"|"EQ"|"NE") {
            return Err(format!("test {} comparator must be GT, GTE, LT, LTE, EQ, or NE",t.test_id));
        }
        if !matches!(t.falsifies_if.as_str(),"TRUE"|"FALSE") {
            return Err(format!("test {} falsifies_if must be TRUE or FALSE",t.test_id));
        }
        let condition = t.observed_value.map(|value| match t.comparator.as_str() {
            "GT" => value > t.threshold, "GTE" => value >= t.threshold,
            "LT" => value < t.threshold, "LTE" => value <= t.threshold,
            "EQ" => value == t.threshold, "NE" => value != t.threshold, _ => false
        });
        let outcome = match condition {
            None => "INCONCLUSIVE",
            Some(actual) if actual == (t.falsifies_if == "TRUE") => "REFUTED",
            Some(_) => "SURVIVED"
        };
        if outcome != "INCONCLUSIVE" && t.evidence_refs.is_empty() {
            return Err(format!("conclusive test {} requires evidence references",t.test_id));
        }
        tests_by_hypothesis.entry(t.hypothesis_id.clone()).or_default().push(serde_json::json!({
            "test_id":t.test_id,"hypothesis_id":t.hypothesis_id,"predeclared_condition":t.predeclared_condition,
            "observed_result":t.observed_result,"observed_value":t.observed_value,"comparator":t.comparator,
            "threshold":t.threshold,"falsifies_if":t.falsifies_if,"derived_outcome":outcome,
            "evidence_refs":t.evidence_refs
        }));
    }
    let mut comparisons=Vec::new();
    for h in &x.hypotheses{
        let tests=tests_by_hypothesis.get(&h.hypothesis_id).cloned().unwrap_or_default();
        let refuted=tests.iter().filter(|t|t["derived_outcome"]=="REFUTED").count();
        let survived=tests.iter().filter(|t|t["derived_outcome"]=="SURVIVED").count();
        let inconclusive=tests.iter().filter(|t|t["derived_outcome"]=="INCONCLUSIVE").count();
        let disposition=if refuted>0{"REFUTED_BY_PREDECLARED_TEST"}else if survived>0&&inconclusive==0{"SURVIVED_DECLARED_TESTS_NOT_PROOF"}else{"INSUFFICIENT_OR_INCONCLUSIVE_TESTING"};
        comparisons.push(serde_json::json!({
            "hypothesis_id":h.hypothesis_id,"statement":h.statement,"mechanism":h.mechanism,
            "premise_count":h.premises.len(),"reviewer_declared_evidence_for_refs":h.evidence_for.len(),
            "reviewer_declared_evidence_against_refs":h.evidence_against.len(),
            "test_count":tests.len(),"refuted_test_count":refuted,"survived_test_count":survived,
            "inconclusive_test_count":inconclusive,"disposition":disposition
        }));
    }
    let causal=match x.causal_model.as_ref(){
        Some(model)=>Some(crate::causal_review::review_causal_structure_json(&model.to_string())?),
        None=>None
    };
    let normalized_variables=x.variables.iter().map(|v|serde_json::json!({
        "original_variable_id":v.variable_id,"normalized_variable_id":original_to_normalized[&v.variable_id],
        "definition":v.definition,"unit":v.unit,"role":v.role
    })).collect::<Vec<_>>();
    Ok(serde_json::json!({
        "schema_id":"MIZAN-RESEARCH-METHODOLOGY-REPORT-v1","research_id":x.research_id,
        "tarteeb":{"status":"INPUTS_NORMALIZED_AND_COLLISION_CHECKED","domain":x.domain,
            "question_original":x.question,"question_normalized":x.question.trim(),
            "variables":normalized_variables,"population":x.population,"setting":x.setting,"time_horizon":x.time_horizon},
        "istidlal":{"status":"EXPLICIT_HYPOTHESES_COMPARED_WITHOUT_PROBABILITY_CLAIMS","hypothesis_count":comparisons.len(),
            "comparisons":comparisons,"ranking_policy":"No probability or evidence quality score is inferred; declared reference counts are descriptive only."},
        "tahaqqiq":{"status":"PREDECLARED_NUMERIC_TESTS_EVALUATED","tests":tests_by_hypothesis.values().flatten().collect::<Vec<_>>(),
            "rule":"The outcome is computed from observed_value, comparator, threshold, and declared falsifies_if; it is not accepted as a caller-supplied status. The input does not independently timestamp preregistration. SURVIVED is not proof."},
        "umran":{"status":if causal.is_some(){"CAUSAL_STRUCTURE_REVIEWED"}else{"CONTEXT_RECORDED_CAUSAL_REVIEW_UNKNOWN"},
            "causal_review":causal,"causal_claim_authorized":false},
        "evidence_provenance":"Evidence references are researcher-supplied identifiers in this report; this command does not authenticate source packets or publisher identity.",
        "human_disposition":"PENDING",
        "epistemic_limitations":["This is a bounded structured research workflow, not universal scientific reasoning.","A declared DAG does not establish causal truth.","A surviving hypothesis is not formally proven.","The declared falsification condition is not independently timestamped; preregistration before data inspection is not established by this command.","Human review is required before acceptance or knowledge promotion."]
    }))
}
#[cfg(test)] mod tests{
use super::*;
fn valid()->Value{serde_json::json!({"schema_id":"MIZAN-RESEARCH-METHODOLOGY-v1","schema_version":1,"research_id":"trial-001","domain":"clinical_research","question":"Does intervention X reduce outcome Y?","population":"adults","setting":"multicenter trial","time_horizon":"12 months","variables":[{"variable_id":"Treatment Arm","definition":"randomized intervention assignment","unit":"binary","role":"EXPOSURE"},{"variable_id":"Outcome Y","definition":"prespecified clinical outcome","unit":"events per 1000 person-years","role":"OUTCOME"}],"hypotheses":[{"hypothesis_id":"h1","statement":"Intervention reduces outcome","mechanism":"mechanism A","premises":["random allocation","adherence is measured"],"evidence_for":["source:trial-1:excerpt-1"],"evidence_against":[]}],"falsification_tests":[{"test_id":"t1","hypothesis_id":"h1","predeclared_condition":"risk ratio lower bound exceeds 1.0","observed_result":"risk ratio above null threshold","observed_value":1.02,"comparator":"GTE","threshold":1.0,"falsifies_if":"TRUE","evidence_refs":["source:trial-1:excerpt-9"]}],"causal_model":null})}
#[test]fn executes_four_stages_and_keeps_human_pending(){let r=evaluate_research_methodology_json(&valid().to_string()).unwrap();assert_eq!(r["tarteeb"]["status"],"INPUTS_NORMALIZED_AND_COLLISION_CHECKED");assert_eq!(r["istidlal"]["comparisons"][0]["disposition"],"REFUTED_BY_PREDECLARED_TEST");assert_eq!(r["tahaqqiq"]["status"],"PREDECLARED_NUMERIC_TESTS_EVALUATED");assert_eq!(r["umran"]["status"],"CONTEXT_RECORDED_CAUSAL_REVIEW_UNKNOWN");assert_eq!(r["human_disposition"],"PENDING");}
#[test]fn rejects_normalization_collisions(){let mut v=valid();v["variables"].as_array_mut().unwrap().push(serde_json::json!({"variable_id":"treatment-arm","definition":"duplicate alias","unit":"binary","role":"EXPOSURE"}));assert!(evaluate_research_methodology_json(&v.to_string()).unwrap_err().contains("collision"));}
#[test]fn refuses_conclusive_test_without_evidence(){let mut v=valid();v["falsification_tests"][0]["evidence_refs"]=serde_json::json!([]);assert!(evaluate_research_methodology_json(&v.to_string()).unwrap_err().contains("evidence references"));}
}

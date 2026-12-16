//! Structured causal-model review for UMRAN. Validates a declared graph and
//! adjustment plan; it does not estimate effects or establish causal truth.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalNode { pub variable_id:String, pub role:String }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalEdge { pub cause:String, pub effect:String }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfounderPlan { pub variable_id:String, pub adjustment_strategy:String, pub evidence_refs:Vec<String> }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CausalReviewInput {
    pub schema_id:String, pub schema_version:u32, pub model_id:String,
    pub nodes:Vec<CausalNode>, pub edges:Vec<CausalEdge>, pub exposure_id:String, pub outcome_id:String,
    pub confounders:Vec<ConfounderPlan>, pub alternative_mechanisms:Vec<String>,
    pub population:String, pub setting:String, pub time_horizon:String
}
fn nonempty(s:&str)->bool { !s.trim().is_empty() }
fn has_path(adjacency:&BTreeMap<String,Vec<String>>, start:&str, target:&str)->bool {
    let mut pending=vec![start.to_string()];
    let mut visited=BTreeSet::new();
    while let Some(current)=pending.pop(){
        if current==target{return true;}
        if !visited.insert(current.clone()){continue;}
        pending.extend(adjacency.get(&current).into_iter().flatten().cloned());
    }
    false
}

pub fn review_causal_structure_json(raw:&str)->Result<Value,String>{
    let x:CausalReviewInput=serde_json::from_str(raw).map_err(|e|format!("invalid causal review input: {e}"))?;
    if x.schema_id!="MIZAN-CAUSAL-STRUCTURE-REVIEW-v1"||x.schema_version!=1{return Err("unsupported causal review schema".into());}
    for (k,v) in [("model_id",x.model_id.as_str()),("population",x.population.as_str()),("setting",x.setting.as_str()),("time_horizon",x.time_horizon.as_str()),("exposure_id",x.exposure_id.as_str()),("outcome_id",x.outcome_id.as_str())]{
        if !nonempty(v){return Err(format!("causal review requires non-empty {k}"));}
    }
    let mut nodes=BTreeMap::new();
    for n in &x.nodes{
        if !nonempty(&n.variable_id)||!nonempty(&n.role){return Err("causal graph nodes require variable_id and role".into());}
        if nodes.insert(n.variable_id.clone(),n.role.clone()).is_some(){return Err(format!("duplicate causal variable {}",n.variable_id));}
    }
    if !nodes.contains_key(&x.exposure_id)||!nodes.contains_key(&x.outcome_id){return Err("causal graph must declare exposure and outcome nodes".into());}
    if x.exposure_id==x.outcome_id{return Err("causal exposure and outcome must be distinct".into());}
    if nodes.get(&x.exposure_id).map(String::as_str)!=Some("EXPOSURE")
        || nodes.get(&x.outcome_id).map(String::as_str)!=Some("OUTCOME") {
        return Err("exposure and outcome node roles must be declared as EXPOSURE and OUTCOME".into());
    }
    let mut adj:BTreeMap<String,Vec<String>>=BTreeMap::new();
    let mut indegree:BTreeMap<String,usize>=nodes.keys().map(|k|(k.clone(),0)).collect();
    let mut edges=BTreeSet::new();
    for e in &x.edges{
        if !nodes.contains_key(&e.cause)||!nodes.contains_key(&e.effect){return Err(format!("causal edge {} -> {} references undeclared node",e.cause,e.effect));}
        if e.cause==e.effect||!edges.insert((e.cause.clone(),e.effect.clone())){return Err("causal graph contains self-loop or duplicate edge".into());}
        adj.entry(e.cause.clone()).or_default().push(e.effect.clone()); *indegree.get_mut(&e.effect).unwrap()+=1;
    }
    let mut ready=indegree.iter().filter(|(_,d)|**d==0).map(|(k,_)|k.clone()).collect::<Vec<_>>();
    let mut visited=0;
    while let Some(node)=ready.pop(){visited+=1;for next in adj.get(&node).into_iter().flatten(){let d=indegree.get_mut(next).unwrap();*d-=1;if *d==0{ready.push(next.clone());}}}
    if visited!=nodes.len(){return Err("causal graph contains a directed cycle".into());}
    if !has_path(&adj,&x.exposure_id,&x.outcome_id) {
        return Err("causal graph has no directed path from exposure to outcome".into());
    }
    let mut confounders=BTreeSet::new();
    for c in &x.confounders{
        if !nodes.contains_key(&c.variable_id){return Err(format!("confounder {} is undeclared",c.variable_id));}
        if c.variable_id==x.exposure_id||c.variable_id==x.outcome_id{return Err("exposure/outcome cannot be declared as confounder".into());}
        if nodes.get(&c.variable_id).map(String::as_str)!=Some("CONFOUNDER")
            || !has_path(&adj,&c.variable_id,&x.exposure_id)
            || !has_path(&adj,&c.variable_id,&x.outcome_id) {
            return Err(format!("confounder {} must be typed CONFOUNDER and have directed paths to exposure and outcome",c.variable_id));
        }
        if !nonempty(&c.adjustment_strategy)||c.evidence_refs.is_empty()||c.evidence_refs.iter().any(|r|!nonempty(r)){return Err(format!("confounder {} requires adjustment strategy and evidence references",c.variable_id));}
        if !confounders.insert(c.variable_id.clone()){return Err(format!("duplicate confounder plan for {}",c.variable_id));}
    }
    if x.alternative_mechanisms.is_empty()||x.alternative_mechanisms.iter().any(|v|!nonempty(v)){return Err("UMRAN review requires explicit alternative mechanisms".into());}
    if !nodes.iter().any(|(id,role)|role=="ALTERNATIVE_CAUSE" && has_path(&adj,id,&x.outcome_id)) {
        return Err("UMRAN alternative mechanisms require an ALTERNATIVE_CAUSE node with a path to outcome".into());
    }
    Ok(serde_json::json!({
        "schema_id":"MIZAN-CAUSAL-STRUCTURE-REVIEW-REPORT-v1","model_id":x.model_id,
        "status":"STRUCTURE_VALIDATED_CAUSAL_EFFECT_NOT_ESTABLISHED",
        "graph":{"node_count":nodes.len(),"edge_count":edges.len(),"acyclic":true,"exposure_id":x.exposure_id,"outcome_id":x.outcome_id},
        "umran":{"status":"CONTEXT_AND_ALTERNATIVE_CAUSES_RECORDED","population":x.population,"setting":x.setting,"time_horizon":x.time_horizon,"confounders_with_adjustment_plans":confounders,"alternative_mechanisms":x.alternative_mechanisms},
        "epistemic_limits":["A valid DAG is a declared model, not proof its arrows are true.","Adjustment plans are not estimates; no causal effect was computed.","Unmeasured confounding, selection bias, measurement error, reverse causation and model misspecification remain possible.","Human domain review and an empirical identification strategy are required before causal claims."],
        "human_review":"PENDING"
    }))
}
#[cfg(test)] mod tests{
use super::*;
fn valid()->Value{serde_json::json!({"schema_id":"MIZAN-CAUSAL-STRUCTURE-REVIEW-v1","schema_version":1,"model_id":"smoking-lung-cancer-v1","nodes":[{"variable_id":"smoking","role":"EXPOSURE"},{"variable_id":"cancer","role":"OUTCOME"},{"variable_id":"age","role":"CONFOUNDER"},{"variable_id":"occupation","role":"ALTERNATIVE_CAUSE"}],"edges":[{"cause":"smoking","effect":"cancer"},{"cause":"age","effect":"smoking"},{"cause":"age","effect":"cancer"},{"cause":"occupation","effect":"cancer"}],"exposure_id":"smoking","outcome_id":"cancer","confounders":[{"variable_id":"age","adjustment_strategy":"stratification and multivariable adjustment","evidence_refs":["source:cohort-1:excerpt-7"]}],"alternative_mechanisms":["occupational carcinogen exposure"],"population":"adult cohort","setting":"population cohort","time_horizon":"10 years"})}
#[test]fn validates_structure_without_claiming_causality(){let r=review_causal_structure_json(&valid().to_string()).unwrap();assert_eq!(r["status"],"STRUCTURE_VALIDATED_CAUSAL_EFFECT_NOT_ESTABLISHED");assert_eq!(r["human_review"],"PENDING");}
#[test]fn rejects_cycles(){let mut v=valid();v["edges"].as_array_mut().unwrap().push(serde_json::json!({"cause":"cancer","effect":"smoking"}));assert!(review_causal_structure_json(&v.to_string()).unwrap_err().contains("cycle"));}
#[test]fn requires_adjustment_and_evidence(){let mut v=valid();v["confounders"][0]["evidence_refs"]=serde_json::json!([]);assert!(review_causal_structure_json(&v.to_string()).unwrap_err().contains("adjustment strategy"));}
}

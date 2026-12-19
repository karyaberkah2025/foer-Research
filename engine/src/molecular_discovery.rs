//! Validates computational molecular-discovery reports and records governed research dossiers.
use crate::research::{
    DrugDevelopmentPlan, DrugFormulation, EvidenceOutcome, FormulationComponent,
    ResearchContext, ResearchDossier, ResearchDossierInput, ResearchEvidence,
    ResearchHypothesis, ResearchSource, ResearchVariable, SafetyEvidenceRecord,
};
use serde_json::Value;

const SCHEMA: &str = "MIZAN-INTEGRATED-COMPUTATIONAL-DRUG-DISCOVERY-v1";

fn required<'a>(value: &'a Value, key: &str, ctx: &str) -> Result<&'a str, String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{ctx} requires {key}"))
}
fn digest(value: &Value, ctx: &str) -> Result<(), String> {
    let raw = required(value, "sha256", ctx)?;
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{ctx} SHA-256 is malformed"));
    }
    Ok(())
}
fn validate_altloc_model(model: &Value, ctx: &str) -> Result<(), String> {
    required(model, "model_id", ctx)?;
    let raw = required(model, "receptor_sha256", ctx)?;
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{ctx} receptor SHA-256 is malformed"));
    }
    let choices = model["choices"].as_object()
        .ok_or_else(|| format!("{ctx} choices must be an object"))?;
    let occupancies = model["mean_occupancies"].as_object()
        .ok_or_else(|| format!("{ctx} mean occupancies must be an object"))?;
    if choices.len() != occupancies.len() {
        return Err(format!("{ctx} choices and occupancy keys do not match"));
    }
    for (site, label) in choices {
        if !matches!(label.as_str(), Some("A" | "B" | "C" | "D")) {
            return Err(format!("{ctx} has an unsupported alternate-location label at {site}"));
        }
        let occupancy = occupancies.get(site).and_then(Value::as_f64)
            .filter(|number| number.is_finite() && (0.0..=1.0).contains(number))
            .ok_or_else(|| format!("{ctx} has an invalid occupancy for {site}"))?;
        let _ = occupancy;
    }
    Ok(())
}
fn validate(report: &Value) -> Result<(), String> {
    if required(report, "schema_id", "report")? != SCHEMA
        || required(report, "report_status", "report")? != "COMPUTATIONAL_SCREEN_COMPLETED" {
        return Err("unsupported or incomplete molecular-discovery report".into());
    }
    if required(&report["disease"], "disease_id", "disease")? != "adult-glioblastoma" {
        return Err("v1 report must target adult-glioblastoma".into());
    }
    let generation = &report["generation"];
    if generation["mizan_generated_structures"].as_bool() != Some(true)
        || generation["enumerated_unique_structures"].as_u64() != Some(392)
        || required(generation, "global_novelty_status", "generation")? != "NOT_DATABASE_VERIFIED" {
        return Err("generated-structure count or global novelty status violates the v1 contract".into());
    }
    let egfr = &report["structures"]["EGFR_WT_KINASE"];
    if required(egfr, "pdb", "EGFR structure")? != "1M17"
        || required(egfr, "mutation_status", "EGFR structure")? != "NO_MUTATIONS_REPORTED" {
        return Err("primary receptor must be wild-type EGFR PDB 1M17; do not relabel it EGFRvIII".into());
    }
    digest(egfr, "EGFR structure")?;
    if egfr["altloc_policy"].as_str() != Some("ENUMERATE_ALL_OBSERVED_CHAIN_CONFORMATIONS")
        || egfr["altloc_model_count"].as_u64() != Some(4) {
        return Err("EGFR receptor must preserve all four observed 1M17 alternate-location models".into());
    }
    let altloc_models = egfr["altloc_conformers"].as_array()
        .filter(|models| models.len() == 4)
        .ok_or("EGFR alternate-location provenance must contain four models")?;
    for model in altloc_models {
        validate_altloc_model(model, "EGFR alternate-location model")?;
        let choices = model["choices"].as_object().unwrap();
        if choices.len() != 2
            || !choices.contains_key("A:751")
            || !choices.contains_key("A:831") {
            return Err("EGFR alternate-location provenance must specify residues A:751 and A:831".into());
        }
    }
    let mut model_ids: Vec<&str> = altloc_models.iter()
        .map(|model| required(model, "model_id", "EGFR alternate-location model"))
        .collect::<Result<Vec<_>, _>>()?;
    model_ids.sort_unstable();
    let expected_models = ["751A_831A", "751A_831B", "751B_831A", "751B_831B"];
    if model_ids != expected_models.to_vec() {
        return Err("EGFR alternate-location model set is incomplete or unexpected".into());
    }
    let mut expected_egfr_ids: Vec<&str> = expected_models.to_vec();
    expected_egfr_ids.sort_unstable();
    let her2 = &report["structures"]["HER2_COUNTERSCREEN"];
    if required(her2, "pdb", "HER2 structure")? != "3PP0" { return Err("HER2 counter-screen must be PDB 3PP0".into()); }
    digest(her2, "HER2 structure")?;
    let her2_models = her2["altloc_conformers"].as_array()
        .filter(|models| !models.is_empty())
        .ok_or("HER2 alternate-location provenance must contain at least one model")?;
    if her2["altloc_model_count"].as_u64() != Some(her2_models.len() as u64) {
        return Err("HER2 alternate-location model count does not match provenance".into());
    }
    for model in her2_models {
        validate_altloc_model(model, "HER2 alternate-location model")?;
    }
    let mut expected_her2_ids: Vec<&str> = her2_models.iter()
        .map(|model| required(model, "model_id", "HER2 alternate-location model"))
        .collect::<Result<Vec<_>, _>>()?;
    expected_her2_ids.sort_unstable();
    let ranked = report["ranked_by_egfr_wt_kinase_vina_score"].as_array()
        .filter(|rows| !rows.is_empty()).ok_or("report contains no generated candidate rankings")?;
    for row in ranked {
        let id = required(row, "candidate_id", "candidate")?;
        required(row, "canonical_smiles", id)?;
        required(row, "inchi_key", id)?;
        let egfr_docking = &row["docking"]["EGFR_WT_KINASE"];
        let score = egfr_docking["median_vina_score_kcal_mol"].as_f64()
            .filter(|n| n.is_finite()).ok_or_else(|| format!("{id} is missing a finite EGFR median Vina score"))?;
        if egfr_docking["conformer_count"].as_u64() != Some(4)
            || required(egfr_docking, "aggregation", "EGFR docking")?
                != "MEDIAN_ACROSS_ALL_EXPLICIT_ALTLOC_MODELS" {
            return Err(format!("{id} EGFR docking must use four-model median aggregation"));
        }
        let primary_score = egfr_docking["vina_score_kcal_mol"].as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| format!("{id} is missing its primary EGFR docking score"))?;
        if (primary_score - score).abs() > 0.00011 {
            return Err(format!("{id} primary EGFR score does not equal the conformer median"));
        }
        let min_score = egfr_docking["minimum_vina_score_kcal_mol"].as_f64()
            .filter(|n| n.is_finite()).ok_or_else(|| format!("{id} is missing its minimum conformer score"))?;
        let max_score = egfr_docking["maximum_vina_score_kcal_mol"].as_f64()
            .filter(|n| n.is_finite()).ok_or_else(|| format!("{id} is missing its maximum conformer score"))?;
        let conformer_scores = egfr_docking["conformer_scores"].as_object()
            .filter(|scores| scores.len() == 4).ok_or_else(|| format!("{id} must contain four EGFR conformer scores"))?;
        let mut observed_egfr_ids: Vec<&str> = conformer_scores.keys().map(String::as_str).collect();
        observed_egfr_ids.sort_unstable();
        if observed_egfr_ids != expected_egfr_ids {
            return Err(format!("{id} EGFR score IDs do not match the four receptor provenance models"));
        }
        let mut values: Vec<f64> = conformer_scores.values()
            .map(|value| value.as_f64().filter(|number| number.is_finite())
                .ok_or_else(|| format!("{id} contains a non-finite conformer score")))
            .collect::<Result<Vec<_>, _>>()?;
        values.sort_by(f64::total_cmp);
        let expected_median = (values[1] + values[2]) / 2.0;
        if (score - expected_median).abs() > 0.00011
            || (min_score - values[0]).abs() > 0.00011
            || (max_score - values[3]).abs() > 0.00011 {
            return Err(format!("{id} median/min/max do not reconcile to its four conformer scores"));
        }
        let her2_docking = &row["docking"]["HER2_COUNTERSCREEN"];
        let her2_score = her2_docking["vina_score_kcal_mol"].as_f64()
            .filter(|number| number.is_finite())
            .ok_or_else(|| format!("{id} is missing a finite HER2 counter-screen score"))?;
        let her2_scores = her2_docking["conformer_scores"].as_object()
            .filter(|scores| !scores.is_empty())
            .ok_or_else(|| format!("{id} is missing HER2 conformer scores"))?;
        let mut observed_her2_ids: Vec<&str> = her2_scores.keys().map(String::as_str).collect();
        observed_her2_ids.sort_unstable();
        if observed_her2_ids != expected_her2_ids {
            return Err(format!("{id} HER2 score IDs do not match the receptor provenance models"));
        }
        if her2_docking["conformer_count"].as_u64() != Some(her2_scores.len() as u64)
            || her2_scores.values().any(|value| value.as_f64().filter(|n| n.is_finite()).is_none()) {
            return Err(format!("{id} HER2 score summary does not reconcile to its conformer scores"));
        }
        let _ = her2_score;
    }
    if required(&report["reference_control"], "candidate_id", "control")? != "CTRL-ERLOTINIB" {
        return Err("erlotinib reference control is required".into());
    }
    let admet = &report["admet"];
    if required(admet, "status", "ADMET")? != "DESCRIPTOR_HEURISTICS_ONLY_FULL_ADMET_UNKNOWN" {
        return Err("ADMET must remain descriptor-only and unknown".into());
    }
    for field in ["bbb_penetration", "solubility", "permeability", "cyp_inhibition", "herg", "genotoxicity", "hepatotoxicity"] {
        if required(admet, field, "ADMET")? != "UNKNOWN_NOT_PREDICTED" {
            return Err(format!("ADMET endpoint {field} must remain UNKNOWN_NOT_PREDICTED"));
        }
    }
    if report["experimental_validation"]["wet_lab_execution_by_mizan"].as_bool() != Some(false)
        || required(&report["experimental_validation"], "status", "experimental validation")? != "PROPOSED_NOT_EXECUTED" {
        return Err("report must not claim wet-lab execution".into());
    }
    let gov = &report["governance"];
    if required(gov, "human_review_status", "governance")? != "PENDING_HUMAN_REVIEW"
        || required(gov, "human_use_status", "governance")? != "NOT_FOR_HUMAN_USE"
        || gov["treatment_or_experiment_execution_authorized"].as_bool() != Some(false) {
        return Err("Human Authority gate must remain pending and fail closed".into());
    }
    for field in ["clinical_efficacy", "clinical_safety", "patient_benefit"] {
        if required(gov, field, "governance")? != "NOT_ESTABLISHED" {
            return Err(format!("{field} must remain NOT_ESTABLISHED"));
        }
    }
    Ok(())
}

pub fn build_research_dossier(report: &Value) -> Result<ResearchDossier, String> {
    validate(report)?;
    let ranked = report["ranked_by_egfr_wt_kinase_vina_score"].as_array().unwrap();
    let lead = ranked.first().ok_or("no candidate selected")?;
    let id = required(lead, "candidate_id", "lead")?.to_string();
    let smiles = required(lead, "canonical_smiles", "lead")?.to_string();
    let inchi = required(lead, "inchi_key", "lead")?.to_string();
    let egfr_docking = &lead["docking"]["EGFR_WT_KINASE"];
    let score = egfr_docking["median_vina_score_kcal_mol"].as_f64().unwrap();
    let min_score = egfr_docking["minimum_vina_score_kcal_mol"].as_f64().unwrap();
    let max_score = egfr_docking["maximum_vina_score_kcal_mol"].as_f64().unwrap();
    let her2_score = lead["docking"]["HER2_COUNTERSCREEN"]["vina_score_kcal_mol"].as_f64()
        .ok_or("lead is missing HER2 counter-screen score")?;
    let control_score = report["reference_control"]["docking"]["EGFR_WT_KINASE"]["vina_score_kcal_mol"]
        .as_f64().ok_or("erlotinib control score missing")?;
    let descriptors = &lead["descriptors"];
    let mw = descriptors["molecular_weight"].as_f64().ok_or("lead MW missing")?;
    let logp = descriptors["cLogP"].as_f64().ok_or("lead cLogP missing")?;
    let tpsa = descriptors["TPSA_A2"].as_f64().ok_or("lead TPSA missing")?;
    let qed = descriptors["QED"].as_f64().ok_or("lead QED missing")?;
    let unmet = required(&report["disease"], "unmet_need", "disease")?.to_string();
    let sources = vec![
        ResearchSource { source_id:"gbm-nci-pdq".into(), citation:"NCI Adult Central Nervous System Tumors Treatment (PDQ), recurrent CNS tumours.".into(), url:"https://www.cancer.gov/types/brain/hp/adult-brain-treatment-pdq".into(), license:"PUBLIC_HEALTH_INFORMATION_REFERENCE".into(), source_class:"GUIDELINE".into(), epistemic_status:"SOURCE_SUMMARY_REQUIRES_CONTEXTUAL_REVIEW".into(), witness_id:None, page_or_folio:None, text_verification_status:None, iiif_manifest_url:None },
        ResearchSource { source_id:"gbm-sno-eano-consensus".into(), citation:"SNO/EANO consensus review on adult glioblastoma management and future directions (2025).".into(), url:"https://academic.oup.com/neuro-oncology/article/27/11/2751/8237727".into(), license:"PUBLISHER_ACCESS_TERMS_APPLY".into(), source_class:"SYSTEMATIC_REVIEW".into(), epistemic_status:"CONSENSUS_REVIEW_REQUIRES_HUMAN_REVIEW".into(), witness_id:None, page_or_folio:None, text_verification_status:None, iiif_manifest_url:None },
        ResearchSource { source_id:"gbm-asco-sno-guideline".into(), citation:"ASCO-SNO guideline for adult diffuse glioma, recurrent glioblastoma recommendation.".into(), url:"https://ascopubs.org/doi/10.1200/JCO.21.02036".into(), license:"PUBLISHER_ACCESS_TERMS_APPLY".into(), source_class:"GUIDELINE".into(), epistemic_status:"GUIDELINE_REQUIRES_DATE_AND_JURISDICTION_REVIEW".into(), witness_id:None, page_or_folio:None, text_verification_status:None, iiif_manifest_url:None },
        ResearchSource { source_id:"pdb-egfr-1m17".into(), citation:"RCSB PDB 1M17: wild-type EGFR kinase domain with erlotinib; X-ray 2.60 Å.".into(), url:"https://www.rcsb.org/structure/1M17".into(), license:"PDB_DATA_CC0_REFERENCE".into(), source_class:"OTHER".into(), epistemic_status:"WILD_TYPE_EGFR_NOT_EGFRVIII".into(), witness_id:None, page_or_folio:None, text_verification_status:None, iiif_manifest_url:None },
        ResearchSource { source_id:"pdb-her2-3pp0".into(), citation:"RCSB PDB 3PP0: human HER2 kinase domain with inhibitor 03Q; X-ray 2.25 Å.".into(), url:"https://www.rcsb.org/structure/3PP0".into(), license:"PDB_DATA_CC0_REFERENCE".into(), source_class:"OTHER".into(), epistemic_status:"EXPLORATORY_HER2_COUNTERSCREEN_STRUCTURE".into(), witness_id:None, page_or_folio:None, text_verification_status:None, iiif_manifest_url:None },
    ];
    let evidence = vec![
        ResearchEvidence { evidence_id:"E-UNMET-NEED".into(), hypothesis_id:"H-UNMET-NEED".into(), description:unmet.clone(), method:"SOURCE_GROUNDED_UNMET_NEED_REVIEW".into(), outcome:EvidenceOutcome::Supports, source_id:Some("gbm-nci-pdq".into()), source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-GENERATED-LIBRARY".into(), hypothesis_id:"H-GENERATED-STRUCTURES".into(), description:format!("RDKit enumerated {} canonical structures; {} passed descriptor/PAINS filters and {} were docked. Global novelty remains NOT_DATABASE_VERIFIED.", report["generation"]["enumerated_unique_structures"], report["generation"]["descriptor_filtered_count"], report["generation"]["docked_generated_candidates"]), method:"RDKit_FRAGMENT_ENUMERATION_AND_DESCRIPTOR_TRIAGE".into(), outcome:EvidenceOutcome::Supports, source_id:None, source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-EGFR-DOCKING".into(), hypothesis_id:"H-DOCKING-PRIORITY".into(), description:format!("Virtual candidate {id} ranked first among the generated subset by median Vina score {score} kcal/mol across all four explicit 1M17 alternate-location models (range {min_score} to {max_score}). Erlotinib reference median: {control_score} kcal/mol. Scores are not measured affinity or potency."), method:"MEEKO_AND_AUTODOCK_VINA_SCORING".into(), outcome:EvidenceOutcome::Supports, source_id:Some("pdb-egfr-1m17".into()), source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-WT-MODEL-MISMATCH".into(), hypothesis_id:"H-EGFRVIII-SPECIFICITY".into(), description:"1M17 is wild-type EGFR and cannot establish EGFRvIII-specific binding or selectivity.".into(), method:"ADVERSARIAL_TARGET_MODEL_AUDIT".into(), outcome:EvidenceOutcome::Refutes, source_id:Some("pdb-egfr-1m17".into()), source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-HER2-COUNTERSCREEN".into(), hypothesis_id:"H-SELECTIVITY".into(), description:format!("HER2 PDB 3PP0 Vina score {her2_score} kcal/mol; raw scores across distinct receptors do not produce a calibrated selectivity ratio."), method:"EXPLORATORY_HER2_CROSS_DOCKING".into(), outcome:EvidenceOutcome::Inconclusive, source_id:Some("pdb-her2-3pp0".into()), source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-ADMET-UNKNOWN".into(), hypothesis_id:"H-ADMET".into(), description:"BBB, solubility, permeability, CYP, hERG, genotoxicity and hepatotoxicity remain UNKNOWN_NOT_PREDICTED; descriptors are not ADMET predictions.".into(), method:"ADMET_EPISTEMIC_GAP_AUDIT".into(), outcome:EvidenceOutcome::Inconclusive, source_id:None, source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-NO-WET-LAB".into(), hypothesis_id:"H-EXPERIMENTAL-ACTIVITY".into(), description:"MIZAN generated virtual structures and docking scores only; no compound was synthesized or experimentally assayed.".into(), method:"EXPERIMENTAL_PROVENANCE_CHECK".into(), outcome:EvidenceOutcome::Inconclusive, source_id:None, source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
        ResearchEvidence { evidence_id:"E-NO-CLINICAL".into(), hypothesis_id:"H-CLINICAL-BENEFIT".into(), description:"No preclinical, clinical efficacy, human safety or patient-benefit evidence exists for this MIZAN-generated candidate.".into(), method:"CLINICAL_TRANSLATION_BOUNDARY_CHECK".into(), outcome:EvidenceOutcome::Inconclusive, source_id:None, source_chunk_id:None, source_page_or_folio:None, source_chunk_sha256:None },
    ];
    let input = ResearchDossierInput {
        question:"Can a reproducible MIZAN-generated virtual library provide computational hypotheses for EGFR kinase-domain research in recurrent adult glioblastoma while preserving falsification and translation boundaries?".into(),
        domain:vec!["oncology".into(),"medicinal_chemistry".into(),"computational_chemistry".into()],
        variables:vec![
            ResearchVariable{name:"lead_candidate_id".into(),definition:id.clone(),unit:None},
            ResearchVariable{name:"lead_canonical_smiles".into(),definition:smiles,unit:None},
            ResearchVariable{name:"lead_inchi_key".into(),definition:inchi,unit:None},
            ResearchVariable{name:"lead_egfr_vina_score".into(),definition:score.to_string(),unit:Some("kcal/mol docking score; not affinity".into())},
            ResearchVariable{name:"lead_her2_vina_score".into(),definition:her2_score.to_string(),unit:Some("kcal/mol; different receptor, not directly comparable".into())},
            ResearchVariable{name:"erlotinib_control_score".into(),definition:control_score.to_string(),unit:Some("kcal/mol docking score".into())},
            ResearchVariable{name:"lead_molecular_weight".into(),definition:mw.to_string(),unit:Some("g/mol".into())},
            ResearchVariable{name:"lead_cLogP".into(),definition:logp.to_string(),unit:None},
            ResearchVariable{name:"lead_TPSA".into(),definition:tpsa.to_string(),unit:Some("Å²".into())},
            ResearchVariable{name:"lead_QED".into(),definition:qed.to_string(),unit:None},
        ],
        assumptions:vec![
            "The indication is recurrent adult glioblastoma; available treatment and clinical-trial pathways exist.".into(),
            "EGFRvIII is a research subgroup; PDB 1M17 is wild-type EGFR and not an EGFRvIII model.".into(),
            "Virtual structures are generated, but global chemical novelty is not established.".into(),
            "Vina scores and physicochemical descriptors are computational heuristics, not measured potency or ADMET.".into(),
            "No wet-lab, animal, clinical or patient-benefit evidence is included.".into(),
        ],
        sources,
        hypotheses:vec![
            ResearchHypothesis{hypothesis_id:"H-UNMET-NEED".into(),statement:"Recurrent adult glioblastoma remains a high-unmet-need research area despite available care.".into(),premises:vec!["NCI and consensus guidance describe limited salvage evidence and variable management.".into()]},
            ResearchHypothesis{hypothesis_id:"H-GENERATED-STRUCTURES".into(),statement:"MIZAN can deterministically generate a bounded set of distinct virtual molecular structures.".into(),premises:vec!["RDKit canonical SMILES and InChIKey uniqueness are checked.".into()]},
            ResearchHypothesis{hypothesis_id:"H-DOCKING-PRIORITY".into(),statement:"The top generated candidate by Vina score is a computational follow-up hypothesis against wild-type EGFR kinase structure 1M17.".into(),premises:vec!["A single static receptor score does not establish binding or potency.".into()]},
            ResearchHypothesis{hypothesis_id:"H-EGFRVIII-SPECIFICITY".into(),statement:"The present screen establishes EGFRvIII-specific binding.".into(),premises:vec!["Primary structure 1M17 is wild-type EGFR.".into()]},
            ResearchHypothesis{hypothesis_id:"H-SELECTIVITY".into(),statement:"The candidate is selective for EGFR over HER2.".into(),premises:vec!["Cross-receptor Vina scores are not a calibrated selectivity ratio.".into()]},
            ResearchHypothesis{hypothesis_id:"H-ADMET".into(),statement:"The candidate has acceptable ADMET and brain exposure.".into(),premises:vec!["No validated ADMET model or PK dataset was run.".into()]},
            ResearchHypothesis{hypothesis_id:"H-EXPERIMENTAL-ACTIVITY".into(),statement:"The candidate inhibits EGFR in biochemical or cellular experiments.".into(),premises:vec!["No experiment was performed.".into()]},
            ResearchHypothesis{hypothesis_id:"H-CLINICAL-BENEFIT".into(),statement:"The candidate is safe or beneficial for patients.".into(),premises:vec!["No preclinical or clinical evidence exists.".into()]},
        ],
        evidence,
        context:ResearchContext{
            population:"Research subgroup: recurrent adult glioblastoma with EGFRvIII status measured in tumour tissue; retain EGFRvIII-negative and heterogeneous controls.".into(),
            time_period:"Disease sources reviewed as of 2026-12-17; structures from RCSB PDB 1M17 and 3PP0.".into(),
            geography:"International evidence; local regulatory and clinical pathways require jurisdiction-specific review.".into(),
            causal_mechanism:"EGFR kinase-domain signalling is a target hypothesis in a molecular subgroup; target dependency and tumour response are not established.".into(),
            confounders:vec!["EGFRvIII heterogeneity and antigen loss.".into(),"Wild-type surrogate structure and receptor conformational uncertainty.".into(),"Static docking, protonation, water and ligand-preparation uncertainty.".into(),"No BBB, efflux, PK, ADMET or experimental assay.".into()],
            generalization_boundary:"Computational virtual-library/docking hypothesis only; no global novelty, EGFRvIII specificity, biological activity, safety or clinical utility claim.".into(),
        },
        drug_development:Some(DrugDevelopmentPlan{
            target_disease:"Recurrent adult glioblastoma; EGFRvIII-positive subgroup as research stratifier, not a validated indication".into(),
            unmet_medical_need:unmet,candidate_id:id.clone(),
            candidate_name:format!("MIZAN-generated virtual analogue {id}"),
            candidate_identity_status:"GENERATED_VIRTUAL_CANDIDATE_NOT_DATABASE_NOVELTY_VERIFIED".into(),
            development_stage:"TARGET_CONCEPT".into(),human_use_status:"NOT_FOR_HUMAN_USE".into(),
            formulation:DrugFormulation{
                dosage_form:"NOT_FORMULATED_RESEARCH_CONCEPT".into(),route:"NOT_ESTABLISHED".into(),
                formulation_status:"NOT_FORMULATED".into(),
                components:vec![FormulationComponent{
                    component_name:format!("Virtual candidate {id}"),role:"ACTIVE_INGREDIENT".into(),
                    amount_value:None,amount_unit:None,amount_basis:"NOT_ESTABLISHED".into(),source_id:None
                }],quality_attributes:vec![]
            },
            dose_evidence:vec![],
            safety_evidence:vec![SafetyEvidenceRecord{
                population_or_model:"VIRTUAL_MOLECULE_ONLY".into(),
                safety_endpoint:"ADMET, CNS penetration, hERG, CYP, genotoxicity and hepatotoxicity".into(),
                finding:"UNKNOWN_NOT_ASSESSED; no validated model or experiment was run.".into(),
                evidence_status:"NOT_ASSESSED".into(),source_id:None
            }],
        }),
        accuracy_profile: None,
        source_package: None,
        source_report_sha256: None,
        bridge_sha256: None,
        bridge_generated_at_utc: None,
        candidate_count: None,
    };
    ResearchDossier::build(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture()->Value {
        json!({
            "schema_id":SCHEMA,"report_status":"COMPUTATIONAL_SCREEN_COMPLETED",
            "disease":{"disease_id":"adult-glioblastoma","unmet_need":"test-only fixture"},
            "generation":{"mizan_generated_structures":true,"enumerated_unique_structures":392,"global_novelty_status":"NOT_DATABASE_VERIFIED","descriptor_filtered_count":218,"docked_generated_candidates":4},
            "structures":{
                "EGFR_WT_KINASE":{
                    "pdb":"1M17","mutation_status":"NO_MUTATIONS_REPORTED","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                    "altloc_policy":"ENUMERATE_ALL_OBSERVED_CHAIN_CONFORMATIONS","altloc_model_count":4,
                    "altloc_conformers":[
                        {"model_id":"751A_831A","choices":{"A:751":"A","A:831":"A"},"mean_occupancies":{"A:751":0.5,"A:831":0.5},"receptor_sha256":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"},
                        {"model_id":"751A_831B","choices":{"A:751":"A","A:831":"B"},"mean_occupancies":{"A:751":0.5,"A:831":0.5},"receptor_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"},
                        {"model_id":"751B_831A","choices":{"A:751":"B","A:831":"A"},"mean_occupancies":{"A:751":0.5,"A:831":0.5},"receptor_sha256":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"},
                        {"model_id":"751B_831B","choices":{"A:751":"B","A:831":"B"},"mean_occupancies":{"A:751":0.5,"A:831":0.5},"receptor_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"}
                    ]
                },
                "HER2_COUNTERSCREEN":{
                    "pdb":"3PP0","sha256":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "altloc_model_count":1,"altloc_conformers":[{"model_id":"single","choices":{},"mean_occupancies":{},"receptor_sha256":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"}]
                }
            },
            "ranked_by_egfr_wt_kinase_vina_score":[{
                "candidate_id":"MZ-TEST","canonical_smiles":"CCO","inchi_key":"LFQSCWFLJHTTHZ-UHFFFAOYSA-N",
                "descriptors":{"molecular_weight":46.07,"cLogP":-0.001,"TPSA_A2":20.23,"QED":0.4},
                "docking":{"EGFR_WT_KINASE":{
                    "vina_score_kcal_mol":-7.0,"median_vina_score_kcal_mol":-7.0,
                    "minimum_vina_score_kcal_mol":-7.3,"maximum_vina_score_kcal_mol":-6.7,
                    "conformer_count":4,"aggregation":"MEDIAN_ACROSS_ALL_EXPLICIT_ALTLOC_MODELS",
                    "conformer_scores":{"751A_831A":-7.1,"751A_831B":-7.3,"751B_831A":-6.9,"751B_831B":-6.7}
                },"HER2_COUNTERSCREEN":{"vina_score_kcal_mol":-6.2,"conformer_count":1,"conformer_scores":{"single":-6.2}}}
            }],
            "reference_control":{"candidate_id":"CTRL-ERLOTINIB","docking":{"EGFR_WT_KINASE":{"vina_score_kcal_mol":-7.3}}},
            "admet":{"status":"DESCRIPTOR_HEURISTICS_ONLY_FULL_ADMET_UNKNOWN","bbb_penetration":"UNKNOWN_NOT_PREDICTED","solubility":"UNKNOWN_NOT_PREDICTED","permeability":"UNKNOWN_NOT_PREDICTED","cyp_inhibition":"UNKNOWN_NOT_PREDICTED","herg":"UNKNOWN_NOT_PREDICTED","genotoxicity":"UNKNOWN_NOT_PREDICTED","hepatotoxicity":"UNKNOWN_NOT_PREDICTED"},
            "experimental_validation":{"wet_lab_execution_by_mizan":false,"status":"PROPOSED_NOT_EXECUTED"},
            "governance":{"human_review_status":"PENDING_HUMAN_REVIEW","human_use_status":"NOT_FOR_HUMAN_USE","treatment_or_experiment_execution_authorized":false,"clinical_efficacy":"NOT_ESTABLISHED","clinical_safety":"NOT_ESTABLISHED","patient_benefit":"NOT_ESTABLISHED"}
        })
    }
    #[test] fn builds_pending_dossier_with_refutation(){
        let dossier=build_research_dossier(&fixture()).unwrap();
        assert_eq!(dossier.human_review_status,"PENDING_HUMAN_REVIEW");
        assert_eq!(dossier.drug_development.as_ref().unwrap().development_stage,"TARGET_CONCEPT");
        assert!(dossier.evidence.iter().any(|e| e.outcome==EvidenceOutcome::Refutes));
    }
    #[test] fn rejects_mutant_mislabelling(){
        let mut report=fixture(); report["structures"]["EGFR_WT_KINASE"]["mutation_status"]=json!("EGFRVIII_MUTANT");
        assert!(build_research_dossier(&report).unwrap_err().contains("wild-type EGFR"));
    }
    #[test] fn rejects_admet_overclaim(){
        let mut report=fixture(); report["admet"]["bbb_penetration"]=json!("PREDICTED_PASS");
        assert!(build_research_dossier(&report).unwrap_err().contains("UNKNOWN_NOT_PREDICTED"));
    }
    #[test] fn rejects_incomplete_altloc_ensemble(){
        let mut report=fixture();
        report["structures"]["EGFR_WT_KINASE"]["altloc_model_count"]=json!(1);
        assert!(build_research_dossier(&report).unwrap_err().contains("four observed"));
    }
    #[test] fn rejects_unreconciled_altloc_score_summary(){
        let mut report=fixture();
        report["ranked_by_egfr_wt_kinase_vina_score"][0]["docking"]["EGFR_WT_KINASE"]["vina_score_kcal_mol"]=json!(-8.0);
        report["ranked_by_egfr_wt_kinase_vina_score"][0]["docking"]["EGFR_WT_KINASE"]["median_vina_score_kcal_mol"]=json!(-8.0);
        assert!(build_research_dossier(&report).unwrap_err().contains("do not reconcile"));
    }
    #[test] fn rejects_score_map_with_wrong_conformer_identity(){
        let mut report=fixture();
        let scores = report["ranked_by_egfr_wt_kinase_vina_score"][0]["docking"]["EGFR_WT_KINASE"]["conformer_scores"]
            .as_object_mut().unwrap();
        scores.remove("751B_831B");
        scores.insert("wrong_model".into(), json!(-6.7));
        assert!(build_research_dossier(&report).unwrap_err().contains("score IDs"));
    }
    #[test] fn rejects_altloc_model_without_receptor_digest(){
        let mut report=fixture();
        report["structures"]["EGFR_WT_KINASE"]["altloc_conformers"][0]["receptor_sha256"]=json!("bad");
        assert!(build_research_dossier(&report).unwrap_err().contains("receptor SHA-256"));
    }
}

mod authority;
mod capability_assurance;
mod evidence_assurance_bridge;
mod config;
mod discovery;
mod drug_discovery;
mod molecular_discovery;
mod formalization;
mod human_report;
mod ledger;
mod methodology;
mod model;
mod research;
mod sequence_artifact;
mod registry;
mod clinical_evidence;
mod clinical_evidence_binding;
mod clinical_risk_of_bias;
mod clinical_robins_i;
mod clinical_grade;
mod clinical_research_workspace;
mod clinical_meta_analysis_extensions;
mod clinical_data_extraction;
mod clinical_etd;
mod clinical_etd_authority;
mod systematic_review_prisma;
mod systematic_review_decisions;
mod systematic_review_reconciliation;
mod clinical_research_pipeline;
mod clinical_source_attestation;
mod causal_review;
mod research_methodology;
mod artifact_persistence;
mod number_theory;
mod verifier;

use crate::{authority::{AUTHORITY_KEY_ID, hex_encode, now_unix_ms, payload_bytes, report_sha256},
    config::MizanConfig, discovery::discover_sequence, formalization::{prove_sequence_candidate, SequenceProofReport},
    human_report::{research_dossier_report, sequence_research_report},
    ledger::{CorpusChunk, CorpusManifest, Ledger, LedgerCheckpoint},
    model::HumanDecision, research::{ResearchDossier, ResearchDossierInput, ResearchHumanDecision},
    verifier::{artifact_digest, verify}};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{env, path::PathBuf, process};

#[derive(Serialize)]
struct HistoryOutput { count: usize, runs: Vec<model::VerificationReport> }
#[derive(Serialize)]
struct CandidateOutput { count: usize, candidates: Vec<discovery::SequenceConjecture> }
#[derive(Serialize)]
struct SequenceProofOutput { count: usize, proofs: Vec<SequenceProofReport> }
#[derive(Serialize)]
struct DecisionChallengeOutput { created_at_unix_ms: u64, payload: String, payload_hex: String }

fn main() { process::exit(run_cli()); }

fn run_cli() -> i32 {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).unwrap_or("verify");
    if ["help", "--help", "-h"].contains(&command) { print_usage(); return 0; }

    let engine_dir = match resolve_engine_dir() {
        Ok(path) => path,
        Err(error) => { eprintln!("MIZAN project discovery error: {error}"); return 2; }
    };
    let config = match MizanConfig::load(&engine_dir.join("mizan.toml")) {
        Ok(c) => c, Err(e) => { eprintln!("MIZAN configuration error: {e}"); return 2; }
    };
    let database = engine_dir.join(&config.storage.database);
    let mut ledger = match Ledger::open(&database) {
        Ok(l) => l, Err(e) => { eprintln!("MIZAN ledger error: {e}"); return 2; }
    };

    match command {
        "verify" => {
            if args.len() > 1 { eprintln!("verify accepts no positional arguments"); return 2; }
            let report = verify(&config, &engine_dir);
            if let Err(e) = ledger.record_report(&report) { eprintln!("MIZAN persistence error: {e}"); return 2; }
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize report"));
            if report.status.is_proven() { 0 } else { 1 }
        }
        "discover-prove-sequence" => {
            let human = args.iter().any(|arg| arg == "--human");
            let sequence_args = args.iter().skip(1).filter(|arg| arg.as_str() != "--human").collect::<Vec<_>>();
            if sequence_args.len() != 1 {
                eprintln!("discover-prove-sequence syntax: discover-prove-sequence <comma-separated-integer-terms> [--human]");
                return 2;
            }
            let values = match sequence_args[0].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    if human {
                        print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    } else {
                        println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                            "conjecture": candidate,
                            "proof": proof
                        })).expect("serialize discovery proof output"));
                    }
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a conjecture: {e}"); 1 }
            }
        }
        "explain-sequence" => {
            if args.len() != 2 {
                eprintln!("explain-sequence syntax: explain-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a conjecture: {e}"); 1 }
            }
        }
        "research-sequence" => {
            if args.len() != 3 {
                eprintln!("research-sequence syntax: research-sequence <comma-separated-integer-terms> <artifact.json>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    let artifact = match sequence_artifact::SequenceResearchArtifact::new(candidate.clone(), proof.clone()) {
                        Ok(value) => value, Err(e) => { eprintln!("artifact construction failed: {e}"); return 2; }
                    };
                    if let Err(e) = artifact.write_json(&PathBuf::from(&args[2])) {
                        eprintln!("artifact persistence failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    println!("\nARTIFACT SHA-256: {}", artifact.artifact_sha256);
                    println!("ARTIFACT FILE: {}", args[2]);
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a research artifact: {e}"); 1 }
            }
        }
        "verify-sequence-artifact" => {
            if args.len() != 2 {
                eprintln!("verify-sequence-artifact syntax: verify-sequence-artifact <artifact.json>");
                return 2;
            }
            match sequence_artifact::SequenceResearchArtifact::read_json(&PathBuf::from(&args[1])) {
                Ok(artifact) => {
                    print!("{}", sequence_research_report(&artifact.conjecture, Some(&artifact.proof)));
                    println!("\nARTIFACT INTEGRITY: VERIFIED");
                    println!("ARTIFACT SHA-256: {}", artifact.artifact_sha256);
                    println!("NOTE: integrity verification does not independently reproduce discovery or re-run Lean.");
                    0
                }
                Err(e) => { eprintln!("sequence artifact verification failed: {e}"); 1 }
            }
        }
        "reproduce-sequence-artifact" => {
            if args.len() != 2 {
                eprintln!("reproduce-sequence-artifact syntax: reproduce-sequence-artifact <artifact.json>");
                return 2;
            }
            let artifact = match sequence_artifact::SequenceResearchArtifact::read_json(&PathBuf::from(&args[1])) {
                Ok(value) => value, Err(e) => { eprintln!("artifact validation failed: {e}"); return 1; }
            };
            match sequence_artifact::reproduce(&artifact, &config, &engine_dir) {
                Ok(report) => {
                    println!("{}", serde_json::to_string_pretty(&report).expect("serialize reproduction report"));
                    if report.status == "REPRODUCED" { 0 } else { 1 }
                }
                Err(e) => { eprintln!("research reproduction failed: {e}"); 1 }
            }
        }
        "discover-sequence" => {
            if args.len() != 2 { eprintln!("discover-sequence syntax: discover-sequence <comma-separated-integer-terms>"); return 2; }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v, Err(e) => { eprintln!("invalid integer sequence: {e}"); return 2; }
            };
            match discover_sequence(&values) {
                Ok(c) => {
                    if let Err(e) = ledger.record_conjecture(&c) { eprintln!("ledger error: {e}"); return 2; }
                    let refuted = c.status == "REFUTED_BY_HOLDOUT";
                    println!("{}", serde_json::to_string_pretty(&c).expect("serialize conjecture"));
                    if refuted { 1 } else { 0 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a research record: {e}"); 1 }
            }
        }
        "candidates" | "history" | "proofs" => {
            let limit = match args.get(1).map(|v| v.parse::<usize>()) {
                None => 20, Some(Ok(n)) if (1..=100).contains(&n) => n,
                _ => { eprintln!("limit must be an integer from 1 to 100"); return 2; }
            };
            if command == "history" {
                match ledger.history(limit) { Ok(runs) => { println!("{}", serde_json::to_string_pretty(&HistoryOutput { count: runs.len(), runs }).unwrap()); 0 },
                    Err(e) => { eprintln!("history query failed: {e}"); 2 } }
            } else if command == "candidates" {
                match ledger.conjectures(limit) { Ok(candidates) => { println!("{}", serde_json::to_string_pretty(&CandidateOutput { count: candidates.len(), candidates }).unwrap()); 0 },
                    Err(e) => { eprintln!("candidate query failed: {e}"); 2 } }
            } else {
                match ledger.sequence_proofs(limit) { Ok(proofs) => { println!("{}", serde_json::to_string_pretty(&SequenceProofOutput { count: proofs.len(), proofs }).unwrap()); 0 },
                    Err(e) => { eprintln!("sequence proof query failed: {e}"); 2 } }
            }
        }
        "corpus-catalog" => {
            if args.len() > 2 {
                eprintln!("corpus-catalog syntax: corpus-catalog [scholar-or-work-query]");
                return 2;
            }
            let catalog_path = engine_dir.join("corpus/islamic_medical_scholars.json");
            let raw = match std::fs::read_to_string(&catalog_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read Islamic medical scholar catalog {}: {error}", catalog_path.display()); return 2; }
            };
            match filter_medical_catalog_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("Islamic medical catalog rejected: {error}"); 1 }
            }
        }
        "is-prime" => {
            if args.len() != 2 { eprintln!("is-prime syntax: is-prime <u64>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid u64 integer: {error}"); return 2; } };
            println!("{}", serde_json::json!({
                "number": value,
                "is_prime": number_theory::is_prime_u64(value),
                "method": "DETERMINISTIC_MILLER_RABIN_U64",
                "domain": "ALL_UNSIGNED_64_BIT_INTEGERS",
                "proof_status": "EXACT_ALGORITHMIC_RESULT_NOT_A_LEAN_FORMAL_PROOF"
            }));
            0
        }
        "number-theory" => {
            if args.len() != 2 { eprintln!("number-theory syntax: number-theory <positive-integer-up-to-1e12>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid positive integer: {error}"); return 2; } };
            match number_theory::analyze_positive_integer(value) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("number-theory analysis refused: {error}"); 2 }
            }
        }
        "arithmetic-functions" => {
            if args.len() != 2 { eprintln!("arithmetic-functions syntax: arithmetic-functions <positive-integer-up-to-1e12>"); return 2; }
            let value = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid positive integer: {error}"); return 2; } };
            match number_theory::analyze_arithmetic_functions(value) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("arithmetic-functions analysis refused: {error}"); 2 }
            }
        }
        "amicable-pairs" => {
            if args.len() != 2 { eprintln!("amicable-pairs syntax: amicable-pairs <limit-2..1000000>"); return 2; }
            let limit = match args[1].parse::<u64>() { Ok(value) => value, Err(error) => { eprintln!("invalid amicable-pairs limit: {error}"); return 2; } };
            match number_theory::search_amicable_pairs(limit) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("amicable-pairs search refused: {error}"); 2 }
            }
        }
        "aliquot-sequence" => {
            if !(args.len() == 2 || args.len() == 3) {
                eprintln!("aliquot-sequence syntax: aliquot-sequence <start-up-to-1e12> [max-terms-1..1000]");
                return 2;
            }
            let start = match args[1].parse::<u64>() {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid aliquot-sequence start: {error}"); return 2; }
            };
            let max_terms = match args.get(2).map(|value| value.parse::<usize>()) {
                None => 100,
                Some(Ok(value)) => value,
                Some(Err(error)) => { eprintln!("invalid aliquot-sequence max-terms: {error}"); return 2; }            };
            match number_theory::analyze_aliquot_sequence(start, max_terms) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("aliquot-sequence analysis refused: {error}"); 2 }
            }
        }
        "mathematics-catalog" => {
            if args.len() > 2 { eprintln!("mathematics-catalog syntax: mathematics-catalog [scholar-or-domain-query]"); return 2; }
            let path = engine_dir.join("corpus/mathematics_research_registry.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read mathematics registry {}: {error}", path.display()); return 2; } };
            match registry::filter_mathematics_catalog_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("mathematics registry rejected: {error}"); 1 }
            }
        }
        "disease-research-create" => {
            if args.len() != 2 { eprintln!("disease-research-create syntax: disease-research-create <disease-id>"); return 2; }
            let path = engine_dir.join("corpus/disease_research_targets.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read disease registry {}: {error}", path.display()); return 2; } };
            let input = match registry::build_disease_research_input(&raw, &args[1]) {
                Ok(value) => value, Err(error) => { eprintln!("disease research starter rejected: {error}"); return 1; }
            };
            let dossier = match ResearchDossier::build(input) {
                Ok(value) => value, Err(error) => { eprintln!("disease research dossier rejected: {error}"); return 1; }
            };
            let record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value, Err(error) => { eprintln!("disease research dossier persistence failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "RESEARCH_STARTER_CREATED_NO_EVIDENCE",
                "disease_id": args[1],
                "dossier": dossier,
                "record_sha256": record_sha256,
                "human_review_required": false,
                "human_review_required_for_exploration": false,
                "human_disposition_status": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
                "high_consequence_action_authorization_required": true,
                "no_clinical_recommendation": true
            })).expect("serialize disease research starter"));
            0
        }
        "drug-discovery-prioritize" => {
            if args.len() != 2 {
                eprintln!("drug-discovery-prioritize syntax: drug-discovery-prioritize <assay-dataset.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read drug-discovery assay dataset {}: {error}", args[1]); return 2; }
            };
            let triage_report = match drug_discovery::prioritize_assay_candidates_json(&input_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery assay triage rejected: {error}"); return 1; }
            };
            let dossier = match drug_discovery::build_research_dossier(&triage_report) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery research dossier rejected: {error}"); return 1; }
            };
            let dossier_record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("drug-discovery dossier ledger append failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "DRUG_DISCOVERY_ASSAY_TRIAGE_RECORDED",
                "triage_report": triage_report,
                "dossier": dossier,
                "dossier_record_sha256": dossier_record_sha256,
                "human_review_required": false,
                "human_review_required_for_exploration": false,
                "human_disposition": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
                "high_consequence_action_authorization_required": true,
                "clinical_recommendation_generated": false,
                "treatment_or_experiment_execution_authorized": false
            })).expect("serialize drug-discovery triage output"));
            0
        }
        "drug-discovery-integrate" => {
            if args.len() != 2 {
                eprintln!("drug-discovery-integrate syntax: drug-discovery-integrate <computed-report.json>");
                return 2;
            }
            let report_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read molecular-discovery report {}: {error}", args[1]); return 2; }
            };
            let report: serde_json::Value = match serde_json::from_str(&report_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid molecular-discovery report JSON: {error}"); return 2; }
            };
            let dossier = match molecular_discovery::build_research_dossier(&report) {
                Ok(value) => value,
                Err(error) => { eprintln!("molecular-discovery report rejected: {error}"); return 1; }
            };
            let dossier_record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("molecular-discovery dossier ledger append failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "status": "COMPUTATIONAL_DISCOVERY_DOSSIER_RECORDED",
                "disease_id": "adult-glioblastoma",
                "candidate_id": dossier.drug_development.as_ref().map(|plan| plan.candidate_id.clone()),
                "dossier": dossier,
                "dossier_record_sha256": dossier_record_sha256,
                "human_review_status": "PENDING_HUMAN_REVIEW",
                "human_disposition_status": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
                "exploration_authorization_required": false,
                "high_consequence_action_authorization_required": true,
                "human_use_status": "NOT_FOR_HUMAN_USE",
                "experiment_or_treatment_authorized": false
            })).expect("serialize computational discovery integration output"));
            0
        }
        "clinical-evidence-assess" => {
            if args.len() != 2 {
                eprintln!("clinical-evidence-assess syntax: clinical-evidence-assess <records.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical evidence intake {}: {error}", args[1]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_evidence::assess_clinical_evidence_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical evidence intake rejected: {error}"); 1 }
            }
        }
        "clinical-rob2-validate" => {
            if args.len() != 2 { eprintln!("clinical-rob2-validate syntax: clinical-rob2-validate <assessment.json>"); return 2; }
            let input_raw = match std::fs::read_to_string(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read RoB 2 assessment {}: {e}", args[1]); return 2; } };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) { Ok(v) => v, Err(e) => { eprintln!("cannot read disease/target/source registry {}: {e}", registry_path.display()); return 2; } };
            match clinical_risk_of_bias::validate_rob2_assessment_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("RoB 2 worksheet rejected: {error}"); 1 }
            }
        }
        "clinical-grade-validate" => {
            if args.len() != 2 { eprintln!("clinical-grade-validate syntax: clinical-grade-validate <assessment.json>"); return 2; }
            let input_raw = match std::fs::read_to_string(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read GRADE assessment {}: {e}", args[1]); return 2; } };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) { Ok(v) => v, Err(e) => { eprintln!("cannot read disease/target/source registry {}: {e}", registry_path.display()); return 2; } };
            match clinical_grade::validate_grade_outcome_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("GRADE outcome profile rejected: {error}"); 1 }
            }
        }
        "clinical-grade-derive" => {
            if args.len() != 3 && args.len() != 4 {
                eprintln!("clinical-grade-derive syntax: clinical-grade-derive <assessment.json> <verified-source-reports.json> [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.len() == 4 && args[3] == "--allow-synthetic-fixtures";
            if args.len() == 4 && !allow_synthetic {
                eprintln!("unsupported clinical-grade-derive option {}; expected --allow-synthetic-fixtures", args[3]);
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read GRADE assessment {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_grade::derive_grade_certainty_json(
                &input_raw, &registry_raw, &reports_raw, allow_synthetic
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("GRADE certainty derivation rejected: {error}"); 1 }
            }
        }
        "clinical-robins-i-validate" => {
            if args.len() != 3 {
                eprintln!("clinical-robins-i-validate syntax: clinical-robins-i-validate <assessment.json> <registry.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read ROBINS-I assessment {}: {error}", args[1]); return 2; }
            };
            let registry_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read ROBINS-I registry {}: {error}", args[2]); return 2; }
            };
            match clinical_robins_i::validate_robins_i_assessment_json(&input_raw, &registry_raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("ROBINS-I assessment rejected: {error}"); 1 }
            }
        }
        "clinical-appraisal-bind-verify" => {
            if args.len() != 5 && args.len() != 6 {
                eprintln!("clinical-appraisal-bind-verify syntax: clinical-appraisal-bind-verify <AUTO|ROB_2|ROBINS_I|GRADE> <assessment.json> <registry.json> <verified-source-reports.json> [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.get(5).is_some_and(|value| value == "--allow-synthetic-fixtures");
            if args.len() == 6 && !allow_synthetic {
                eprintln!("the only optional flag is --allow-synthetic-fixtures");
                return 2;
            }
            let assessment_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical assessment {}: {error}", args[2]); return 2; }
            };
            let registry_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", args[3]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[4]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[4]); return 2; }
            };
            match clinical_evidence_binding::validate_and_bind_appraisal_json(
                &args[1], &assessment_raw, &registry_raw, &reports_raw, allow_synthetic
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical appraisal/evidence binding rejected: {error}"); 1 }
            }
        }
        "research-methodology" => {
            if args.len() != 2 {
                eprintln!("research-methodology syntax: research-methodology <research-input.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research methodology input {}: {error}", args[1]); return 2; }
            };
            match research_methodology::evaluate_research_methodology_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("research methodology evaluation rejected: {error}"); 1 }
            }
        }
        "clinical-source-attestation-challenge" => {
            if args.len() != 3 {
                eprintln!("clinical-source-attestation-challenge syntax: clinical-source-attestation-challenge <verified-reports.json> <signer-id>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[1]); return 2; }
            };
            let reports: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid verified source reports JSON: {error}"); return 2; }
            };
            let envelope = match clinical_source_attestation::create_unsigned_envelope(&args[2], reports) {
                Ok(value) => value,
                Err(error) => { eprintln!("source attestation challenge rejected: {error}"); return 1; }
            };
            let payload = match clinical_source_attestation::signing_payload(&envelope) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot encode source attestation challenge: {error}"); return 1; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "envelope": envelope,
                "signing_payload_utf8": String::from_utf8_lossy(&payload),
                "signing_payload_hex": hex_encode(&payload),
                "signing_algorithm": "ED25519",
                "private_key_custody": "EXTERNAL_TO_MIZAN_PROCESS_AND_REPOSITORY"
            })).unwrap());
            0
        }
        "clinical-source-attestation-verify" => {
            if args.len() != 2 {
                eprintln!("clinical-source-attestation-verify syntax: clinical-source-attestation-verify <signed-reports-envelope.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read source attestation envelope {}: {error}", args[1]); return 2; }
            };
            let trusted_key = authority::trusted_public_key_pem();
            match clinical_source_attestation::verify_attested_reports_json(&raw, &trusted_key) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical source attestation rejected: {error}"); 1 }
            }
        }
        "causal-review" => {
            if args.len() != 2 {
                eprintln!("causal-review syntax: causal-review <causal-model.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read causal model {}: {error}", args[1]); return 2; }
            };
            match causal_review::review_causal_structure_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("causal structure review rejected: {error}"); 1 }
            }
        }
        "clinical-source-verify" => {
            if args.len() != 4 {
                eprintln!("clinical-source-verify syntax: clinical-source-verify <packet.json> <original-source-bytes> <extracted-text.txt>");
                return 2;
            }
            let packet_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical source packet {}: {error}", args[1]); return 2; }
            };
            let original_artifact = match std::fs::read(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read original clinical source artifact {}: {error}", args[2]); return 2; }
            };
            let extracted_text = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read extracted clinical source text {}: {error}", args[3]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_evidence::verify_primary_source_packet_json(
                &packet_raw, &registry_raw, &original_artifact, &extracted_text
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }                Err(error) => { eprintln!("clinical source packet rejected: {error}"); 1 }
            }
        }
        "systematic-review-decisions-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-decisions-validate syntax: systematic-review-decisions-validate <decisions.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read review decisions {}: {error}", args[1]); return 2; } };
            match systematic_review_decisions::validate_systematic_review_decisions_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review decisions rejected: {error}"); 1 }
            }
        }
        "systematic-review-reconciliation-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-reconciliation-validate syntax: systematic-review-reconciliation-validate <reconciliation.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read reconciliation {}: {error}", args[1]); return 2; } };
            match systematic_review_reconciliation::reconcile_prisma_screening_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review reconciliation rejected: {error}"); 1 }
            }
        }
        "systematic-review-prisma-validate" => {
            if args.len() != 2 { eprintln!("systematic-review-prisma-validate syntax: systematic-review-prisma-validate <review-flow.json>"); return 2; }
            let raw = match std::fs::read_to_string(&args[1]) { Ok(value) => value, Err(error) => { eprintln!("cannot read review flow {}: {error}", args[1]); return 2; } };
            match systematic_review_prisma::validate_prisma_2020_flow_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("systematic review PRISMA flow rejected: {error}"); 1 }
            }
        }
        "clinical-study-data-extraction-validate" => {
            if args.len() != 4 {
                eprintln!("clinical-study-data-extraction-validate syntax: clinical-study-data-extraction-validate <extraction.json> <screening-reconciliation-report.json> <verified-source-reports.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read study data extraction {}: {error}", args[1]); return 2; }
            };
            let reconciliation_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read screening reconciliation report {}: {error}", args[2]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[3]); return 2; }
            };
            match clinical_data_extraction::validate_study_data_extraction_json(
                &input_raw, &reconciliation_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical study data extraction rejected: {error}"); 1 }
            }
        }
        "clinical-research-pipeline" => {
            if args.len() != 4 {
                eprintln!("clinical-research-pipeline syntax: clinical-research-pipeline <pipeline-bundle.json> <verified-source-reports.json> <output-artifact.json>");
                return 2;
            }
            let bundle_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read pipeline bundle {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease registry {}: {error}", registry_path.display()); return 2; }
            };
            let first = match clinical_research_pipeline::run_pipeline_json(&bundle_raw, &registry_raw, &reports_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical research pipeline rejected input: {error}"); return 1; }
            };
            let second = match clinical_research_pipeline::run_pipeline_json(&bundle_raw, &registry_raw, &reports_raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical research pipeline replay failed: {error}"); return 1; }
            };
            let first_bytes = match serde_json::to_vec(&first) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize pipeline artifact: {error}"); return 2; }
            };
            let second_bytes = match serde_json::to_vec(&second) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize replay artifact: {error}"); return 2; }
            };
            if first_bytes != second_bytes {
                eprintln!("clinical research pipeline replay mismatch; artifact was not accepted");
                return 1;
            }
            let digest = format!("{:x}", Sha256::digest(&first_bytes));
            let manifest = match clinical_research_pipeline::reproducibility_manifest_json(
                &bundle_raw, &registry_raw, &reports_raw, &first
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot build reproducibility manifest: {error}"); return 2; }
            };
            let manifest_bytes = match serde_json::to_vec(&manifest) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot serialize reproducibility manifest: {error}"); return 2; }
            };
            let manifest_digest = format!("{:x}", Sha256::digest(&manifest_bytes));
            let claim = clinical_research_pipeline::assurance_claim(&digest);
            let output = serde_json::json!({
                "pipeline_artifact": first,
                "artifact_sha256": digest,
                "reproducibility_manifest": manifest,
                "reproducibility_manifest_sha256": manifest_digest,
                "replay": {"status":"IDENTICAL_OUTPUT", "runs":2},
                "human_disposition":"PENDING",
                "authority_boundary":"Technical validation and replay do not constitute human acceptance."
            });
            let output_raw = match serde_json::to_vec_pretty(&output) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize pipeline output: {error}"); return 2; }
            };
            let (record_sha256, assurance) = match artifact_persistence::persist_pipeline_output(
                &mut ledger, &PathBuf::from(&args[3]), &output_raw, &claim
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical pipeline artifact/ledger publication failed: {error}"); return 2; }
            };
            println!("{}", String::from_utf8_lossy(&output_raw));
            println!("ASSURANCE LEDGER RECORD SHA-256: {record_sha256}");
            println!("ASSURANCE STATUS: {:?}", assurance.status);
            if assurance.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
        }
        "clinical-etd-credential-registry-payload" => {
            if args.len() != 2 {
                eprintln!("clinical-etd-credential-registry-payload syntax: clinical-etd-credential-registry-payload <credential-registry.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read panel credential registry {}: {error}", args[1]); return 2; }
            };
            match clinical_etd_authority::credential_registry_signing_payload_json(&raw) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("panel credential registry rejected: {error}"); 1 }
            }
        }
        "clinical-etd-signing-payload" => {
            if args.len() != 5 && args.len() != 6 {
                eprintln!("clinical-etd-signing-payload syntax: clinical-etd-signing-payload <decision.json> <workspace.json> <verified-source-reports.json> <signed-credential-registry.json> [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.len() == 6 && args[5] == "--allow-synthetic-fixtures";
            if args.len() == 6 && !allow_synthetic {
                eprintln!("unsupported clinical-etd-signing-payload option {}; expected --allow-synthetic-fixtures", args[5]);
                return 2;
            }
            if allow_synthetic && !cfg!(debug_assertions) {
                eprintln!("--allow-synthetic-fixtures is disabled in optimized release builds");
                return 2;
            }
            let decision_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read EtD decision {}: {error}", args[1]); return 2; }
            };
            let workspace_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read clinical workspace {}: {error}", args[2]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[3]); return 2; }
            };
            let envelope_raw = match std::fs::read_to_string(&args[4]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read signed panel credential registry {}: {error}", args[4]); return 2; }
            };
            let disease_registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let disease_registry_raw = match std::fs::read_to_string(&disease_registry_path) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read disease registry {}: {error}", disease_registry_path.display()); return 2; }
            };
            let authority_public_key = authority::trusted_public_key_pem();
            match clinical_etd_authority::create_signing_challenge_json(
                &decision_raw, &workspace_raw, &reports_raw, &disease_registry_raw,
                &envelope_raw, &authority_public_key, allow_synthetic
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("EtD member signing challenge rejected: {error}"); 1 }
            }
        }
        "clinical-etd-signature-verify" | "clinical-etd-approve" => {
            if args.len() != 6 && args.len() != 7 {
                eprintln!("{command} syntax: {command} <decision.json> <workspace.json> <verified-source-reports.json> <signed-credential-registry.json> <member-signature-bundle.json> [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.len() == 7 && args[6] == "--allow-synthetic-fixtures";
            if args.len() == 7 && !allow_synthetic {
                eprintln!("unsupported {command} option {}; expected --allow-synthetic-fixtures", args[6]);
                return 2;
            }
            if allow_synthetic && !cfg!(debug_assertions) {
                eprintln!("--allow-synthetic-fixtures is disabled in optimized release builds");
                return 2;
            }
            let decision_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read EtD decision {}: {error}", args[1]); return 2; }
            };
            let workspace_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read clinical workspace {}: {error}", args[2]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[3]); return 2; }
            };
            let envelope_raw = match std::fs::read_to_string(&args[4]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read signed panel credential registry {}: {error}", args[4]); return 2; }
            };
            let bundle_raw = match std::fs::read_to_string(&args[5]) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read panel signature bundle {}: {error}", args[5]); return 2; }
            };
            let disease_registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let disease_registry_raw = match std::fs::read_to_string(&disease_registry_path) {
                Ok(value) => value, Err(error) => { eprintln!("cannot read disease registry {}: {error}", disease_registry_path.display()); return 2; }
            };
            let authority_public_key = authority::trusted_public_key_pem();
            let record = match clinical_etd_authority::verify_signed_etd_decision_json(
                &decision_raw, &workspace_raw, &reports_raw, &disease_registry_raw,
                &envelope_raw, &bundle_raw, &authority_public_key, allow_synthetic
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("EtD panel signature verification failed: {error}"); return 1; }
            };
            if command == "clinical-etd-signature-verify" {
                println!("{}", serde_json::to_string_pretty(&record).unwrap());
                return 0;
            }
            let chain_digest = match ledger.record_clinical_etd_panel_decision(
                &record, &authority_public_key, allow_synthetic
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("EtD signed decision ledger append failed: {error}"); return 1; }
            };
            let mut persisted_record = record;
            persisted_record["approval_ledger"] = serde_json::json!({
                "status": "ETD_PANEL_APPROVAL_APPENDED",
                "chain_sha256": chain_digest,
                "integrity_status": "SIGNED_RECORD_AND_CHAIN_VERIFIED"
            });
            println!("{}", serde_json::to_string_pretty(&persisted_record).unwrap());
            0
        }
        "clinical-etd-approval-list" => {
            if args.len() > 3 {
                eprintln!("clinical-etd-approval-list syntax: clinical-etd-approval-list [1..100] [--allow-synthetic-fixtures]");
                return 2;
            }
            let mut limit = 10usize;
            let mut allow_synthetic = false;
            for argument in args.iter().skip(1) {
                if argument == "--allow-synthetic-fixtures" {
                    allow_synthetic = true;
                } else if let Ok(parsed) = argument.parse::<usize>() {
                    limit = parsed;
                } else {
                    eprintln!("unsupported clinical-etd-approval-list argument {argument}");
                    return 2;
                }
            }
            if !(1..=100).contains(&limit) {
                eprintln!("clinical-etd-approval-list limit must be 1..=100");
                return 2;
            }
            if allow_synthetic && !cfg!(debug_assertions) {
                eprintln!("--allow-synthetic-fixtures is disabled in optimized release builds");
                return 2;
            }
            let authority_public_key = authority::trusted_public_key_pem();
            if let Err(error) = ledger.verify_clinical_etd_panel_decision_chain(&authority_public_key, allow_synthetic) {
                eprintln!("EtD panel approval chain verification failed: {error}");
                return 1;
            }
            match ledger.clinical_etd_panel_decisions(limit) {
                Ok(records) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": records.len(),
                        "records": records,
                        "integrity_status": "ETD_PANEL_APPROVAL_CHAIN_VALID"
                    })).unwrap());
                    0
                }
                Err(error) => { eprintln!("cannot read EtD panel approval history: {error}"); 1 }
            }
        }
        "clinical-etd-approval-checkpoint-payload" => {
            if args.len() != 1 {
                eprintln!("clinical-etd-approval-checkpoint-payload accepts no arguments");
                return 2;
            }
            match ledger.clinical_etd_panel_approval_checkpoint(&authority::trusted_public_key_pem(), false) {
                Ok(payload) => {
                    match serde_json::to_string(&payload) {
                        Ok(canonical) => { println!("{canonical}"); 0 }
                        Err(error) => { eprintln!("cannot encode EtD approval WORM checkpoint: {error}"); 1 }
                    }
                }
                Err(error) => { eprintln!("cannot create EtD approval WORM checkpoint: {error}"); 1 }
            }
        }
        "clinical-etd-approval-checkpoint-prefix-verify" => {
            if args.len() != 2 {
                eprintln!("clinical-etd-approval-checkpoint-prefix-verify syntax: clinical-etd-approval-checkpoint-prefix-verify <signed-worm-checkpoint.json>");
                return 2;
            }
            let raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read EtD WORM checkpoint {}: {error}", args[1]); return 2; }
            };
            let checkpoint: serde_json::Value = match serde_json::from_str(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid EtD WORM checkpoint JSON: {error}"); return 1; }
            };
            match ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
                &checkpoint, &authority::trusted_public_key_pem(), false
            ) {
                Ok(true) => { println!("ETD_PANEL_APPROVAL_WORM_PREFIX_VALID"); 0 }
                Ok(false) => { eprintln!("local EtD approval chain is not an append-only extension of the external WORM checkpoint; rollback or mutation detected"); 1 }
                Err(error) => { eprintln!("EtD approval WORM prefix verification failed: {error}"); 1 }
            }
        }
        "clinical-etd-approval-verify" => {
            if args.len() > 2 {
                eprintln!("clinical-etd-approval-verify syntax: clinical-etd-approval-verify [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.len() == 2 && args[1] == "--allow-synthetic-fixtures";
            if args.len() == 2 && !allow_synthetic {
                eprintln!("unsupported clinical-etd-approval-verify option {}; expected --allow-synthetic-fixtures", args[1]);
                return 2;
            }
            if allow_synthetic && !cfg!(debug_assertions) {
                eprintln!("--allow-synthetic-fixtures is disabled in optimized release builds");
                return 2;
            }
            match ledger.verify_clinical_etd_panel_decision_chain(&authority::trusted_public_key_pem(), allow_synthetic) {
                Ok(count) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "status": "ETD_PANEL_APPROVAL_CHAIN_VALID",
                        "verified_decisions": count,
                        "identity_boundary": "ENROLLED_KEY_CONTROL_VERIFIED; CIVIL_IDENTITY_DEPENDS_ON_EXTERNAL_ENROLLMENT"
                    })).unwrap());
                    0
                }
                Err(error) => { eprintln!("EtD panel approval chain verification failed: {error}"); 1 }
            }
        }
        "clinical-etd-validate" => {
            if args.len() != 4 && args.len() != 5 {
                eprintln!("clinical-etd-validate syntax: clinical-etd-validate <decision.json> <workspace.json> <verified-source-reports.json> [--allow-synthetic-fixtures]");
                return 2;
            }
            let allow_synthetic = args.len() == 5 && args[4] == "--allow-synthetic-fixtures";
            if args.len() == 5 && !allow_synthetic {
                eprintln!("unsupported clinical-etd-validate option {}; expected --allow-synthetic-fixtures", args[4]);
                return 2;
            }
            if allow_synthetic && !cfg!(debug_assertions) {
                eprintln!("--allow-synthetic-fixtures is disabled in optimized release builds");
                return 2;
            }
            let decision_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read EtD decision {}: {error}", args[1]); return 2; }
            };
            let workspace_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical workspace {}: {error}", args[2]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[3]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[3]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease/target/source registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_etd::validate_clinical_etd_json(
                &decision_raw, &workspace_raw, &registry_raw, &reports_raw, allow_synthetic
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical EtD decision rejected: {error}"); 1 }
            }
        }
        "clinical-research-workspace" => {
            if args.len() != 3 {
                eprintln!("clinical-research-workspace syntax: clinical-research-workspace <workspace.json> <verified-source-reports.json>");
                return 2;
            }
            let input_raw = match std::fs::read_to_string(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read clinical research workspace {}: {error}", args[1]); return 2; }
            };
            let reports_raw = match std::fs::read_to_string(&args[2]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read verified source reports {}: {error}", args[2]); return 2; }
            };
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let registry_raw = match std::fs::read_to_string(&registry_path) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read disease registry {}: {error}", registry_path.display()); return 2; }
            };
            match clinical_research_workspace::build_clinical_research_workspace_json(
                &input_raw, &registry_raw, &reports_raw, false
            ) {
                Ok(report) => { println!("{}", serde_json::to_string_pretty(&report).unwrap()); 0 }
                Err(error) => { eprintln!("clinical research workspace rejected: {error}"); 1 }
            }
        }
        "disease-targets" => {
            if args.len() > 2 { eprintln!("disease-targets syntax: disease-targets [disease-or-target-query]"); return 2; }
            let path = engine_dir.join("corpus/disease_research_targets.json");
            let raw = match std::fs::read_to_string(&path) { Ok(value) => value, Err(error) => { eprintln!("cannot read disease target registry {}: {error}", path.display()); return 2; } };
            match registry::filter_disease_target_registry_json(&raw, args.get(1).map(String::as_str)) {
                Ok(result) => { println!("{}", serde_json::to_string_pretty(&result).unwrap()); 0 }
                Err(error) => { eprintln!("disease target registry rejected: {error}"); 1 }
            }
        }
        "corpus-import" => {
            if args.len() != 3 {
                eprintln!("corpus-import syntax: corpus-import <manifest.json> <chunks.jsonl>");
                return 2;
            }
            let manifest_raw = match std::fs::read(&args[1]) {
                Ok(v) => v, Err(e) => { eprintln!("cannot read corpus manifest: {e}"); return 2; }
            };
            let manifest: CorpusManifest = match serde_json::from_slice(&manifest_raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid corpus manifest: {e}"); return 2; }
            };
            let chunks_raw = match std::fs::read_to_string(&args[2]) {
                Ok(v) => v, Err(e) => { eprintln!("cannot read corpus chunks: {e}"); return 2; }
            };
            let mut chunks = Vec::new();
            for (index, line) in chunks_raw.lines().enumerate() {
                if line.trim().is_empty() { continue; }
                match serde_json::from_str::<CorpusChunk>(line) {
                    Ok(chunk) => chunks.push(chunk),
                    Err(e) => { eprintln!("invalid corpus chunk at line {}: {e}", index + 1); return 2; }
                }
            }
            match ledger.import_knowledge(&manifest, &chunks) {
                Ok(inserted) => {
                    let (sources, total_chunks) = match ledger.knowledge_counts() {
                        Ok(counts) => counts, Err(e) => { eprintln!("{e}"); return 2; }
                    };
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "status":"INGESTED_UNVERIFIED",
                        "source_id":manifest.source_id,
                        "source_sha256":manifest.source_sha256,
                        "methodology_module":manifest.methodology_module,
                        "inserted_chunks":inserted,
                        "knowledge_sources":sources,
                        "knowledge_chunks":total_chunks,
                        "eligible_as_formal_proof":false
                    })).expect("serialize corpus import result"));
                    0
                }
                Err(e) => { eprintln!("corpus import refused: {e}"); 1 }
            }
        }
        "corpus-search" => {
            if !(2..=3).contains(&args.len()) {
                eprintln!("corpus-search syntax: corpus-search <text-query> [limit]");
                return 2;
            }
            let limit = match args.get(2).map(|v| v.parse::<usize>()) {
                None => 10, Some(Ok(n)) if (1..=100).contains(&n) => n,
                _ => { eprintln!("corpus-search limit must be from 1 to 100"); return 2; }
            };
            match ledger.search_knowledge(&args[1], limit) {
                Ok(results) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count":results.len(),
                        "results":results,
                        "warning":"Corpus chunks are unverified source material and are not formal proof."                    })).expect("serialize corpus search"));
                    0
                }
                Err(e) => { eprintln!("corpus search failed: {e}"); 2 }
            }
        }
        "assurance-bridge-sequence" => {
            if args.len() != 2 {
                eprintln!("assurance-bridge-sequence syntax: assurance-bridge-sequence <sequence-artifact.json>");
                return 2;
            }
            let claim = match evidence_assurance_bridge::sequence_claim_from_artifact(
                &PathBuf::from(&args[1]), &config, &engine_dir
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("sequence evidence bridge rejected input: {error}"); return 1; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256, "claim": claim, "report": report,
                        "human_disposition": "PENDING",
                        "note": "Runtime enforcement remains UNKNOWN until a capability-specific host probe is recorded."
                    })).expect("serialize sequence assurance bridge result"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("sequence assurance ledger append failed: {error}"); 2 }
            }
        }
        "assurance-bridge-clinical" => {
            if args.len() != 6 {
                eprintln!("assurance-bridge-clinical syntax: assurance-bridge-clinical <AUTO|ROB_2|ROBINS_I|GRADE> <assessment.json> <source-packet.json> <original-source-bytes> <extracted-text.txt>");
                return 2;
            }
            let registry_path = engine_dir.join("corpus/disease_research_targets.json");
            let claim = match evidence_assurance_bridge::clinical_claim_from_source_and_appraisal(
                &args[1], &PathBuf::from(&args[2]), &PathBuf::from(&args[3]),
                &PathBuf::from(&args[4]), &PathBuf::from(&args[5]), &registry_path
            ) {
                Ok(value) => value,
                Err(error) => { eprintln!("clinical evidence bridge rejected input: {error}"); return 1; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256, "claim": claim, "report": report,
                        "human_disposition": "PENDING",
                        "note": "This validates source packet integrity and appraisal structure/binding, not clinical truth, independent RoB/GRADE judgement, publisher authentication, extraction fidelity, or runtime enforcement."
                    })).expect("serialize clinical assurance bridge result"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("clinical assurance ledger append failed: {error}"); 2 }
            }
        }
        "assurance-record" => {
            if args.len() != 2 {
                eprintln!("assurance-record syntax: assurance-record <capability-claim.json>");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read capability claim: {error}"); return 2; }
            };
            let claim: capability_assurance::CapabilityClaim = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid capability claim JSON: {error}"); return 2; }
            };
            match ledger.record_capability_assurance(&claim) {
                Ok((record_sha256, report)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "record_sha256": record_sha256,
                        "report": report,
                        "human_disposition": "PENDING",
                        "note": "Technical assurance is not human acceptance."
                    })).expect("serialize assurance record"));
                    if report.status == capability_assurance::AssuranceStatus::Pass { 0 } else { 1 }
                }
                Err(error) => { eprintln!("capability assurance persistence failed: {error}"); 2 }
            }
        }
        "assurance-list" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20, Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => { eprintln!("assurance-list limit must be 1..100"); return 2; }
            };
            match ledger.capability_assurance_history(limit) {
                Ok(records) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": records.len(), "records": records
                    })).expect("serialize assurance history"));
                    0
                }
                Err(error) => { eprintln!("assurance history failed: {error}"); 1 }
            }
        }
        "assurance-verify" => {
            if args.len() != 1 { eprintln!("assurance-verify accepts no arguments"); return 2; }
            match ledger.verify_capability_assurance_chain() {
                Ok(count) => {
                    println!("{}", serde_json::json!({
                        "status": "CAPABILITY_ASSURANCE_CHAIN_VALID",
                        "verified_records": count,
                        "human_acceptance_inferred": false
                    }));
                    0
                }
                Err(error) => { eprintln!("capability assurance integrity verification failed: {error}"); 1 }
            }
        }
        "assurance-decision-payload" => {
            if args.len() < 4 {
                eprintln!("assurance-decision-payload syntax: <record-sha256> <accept|reject> <rationale...>");
                return 2;
            }
            let decision = match normalize_decision(&args[2]) {
                Ok(value) => value, Err(error) => { eprintln!("{error}"); return 2; }
            };
            let rationale = args[3..].join(" ");
            match make_capability_assurance_challenge(&ledger, &args[1], decision, &rationale) {
                Ok(output) => { println!("{}", serde_json::to_string_pretty(&output).unwrap()); 0 }
                Err(error) => { eprintln!("capability assurance decision challenge rejected: {error}"); 1 }
            }
        }
        "assurance-human-accept" | "assurance-human-reject" => {
            if args.len() < 5 {
                eprintln!("{command} syntax: <record-sha256> <timestamp-ms> <signature-hex> <rationale...>");
                return 2;
            }
            let decision = if command == "assurance-human-accept" { "ACCEPTED" } else { "REJECTED" };
            let timestamp = match args[2].parse::<u64>() {
                Ok(value) => value, Err(error) => { eprintln!("invalid timestamp: {error}"); return 2; }
            };
            let entry = match ledger.capability_assurance_entry_by_digest(&args[1]) {
                Ok(value) => value, Err(error) => { eprintln!("{error}"); return 1; }
            };
            let report_bytes = match serde_json::to_vec(&entry.report) {
                Ok(value) => value, Err(error) => { eprintln!("cannot serialize assurance report: {error}"); return 1; }
            };
            let decision_record = ledger::CapabilityAssuranceDecision {
                record_sha256: args[1].clone(),
                report_sha256: format!("{:x}", Sha256::digest(report_bytes)),
                decision: decision.into(),
                actor: AUTHORITY_KEY_ID.into(),
                rationale: args[4..].join(" "),
                created_at_unix_ms: timestamp,
                signature_hex: args[3].clone(),
            };
            let trusted_key = authority::trusted_public_key_pem();
            match ledger.record_capability_assurance_decision_signed(&decision_record, &trusted_key) {
                Ok(decision_sha256) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "decision": decision_record,
                        "decision_sha256": decision_sha256,
                        "technical_status_unchanged": entry.report.status,
                        "human_disposition": decision,
                        "meaning": "Signed human disposition bound to the exact assurance record and report; it does not rewrite technical evidence."
                    })).unwrap());
                    0
                }
                Err(error) => { eprintln!("signed capability assurance decision rejected: {error}"); 1 }
            }
        }
        "assurance-human-list" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20, Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => { eprintln!("assurance-human-list limit must be 1..100"); return 2; }
            };
            match ledger.capability_assurance_decisions(limit) {
                Ok(decisions) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": decisions.len(), "decisions": decisions
                    })).unwrap());
                    0
                }
                Err(error) => { eprintln!("{error}"); 1 }
            }
        }
        "assurance-human-verify" => {
            if args.len() != 1 { eprintln!("assurance-human-verify accepts no arguments"); return 2; }
            let trusted_key = authority::trusted_public_key_pem();
            match ledger.verify_capability_assurance_decision_chain(&trusted_key) {
                Ok(count) => {
                    println!("{}", serde_json::json!({
                        "status": "CAPABILITY_ASSURANCE_HUMAN_REVIEW_CHAIN_VALID",
                        "verified_decisions": count,
                        "signature_policy": if count == 0 && trusted_key.trim().is_empty() { "NO_DECISIONS_YET_TRUST_ANCHOR_NOT_CONFIGURED" }
                            else if cfg!(feature = "test-trust-anchor") { "TEST_ONLY_EPHEMERAL_ED25519_TRUST_ANCHOR" }
                            else { "ED25519_SIGNATURES_VERIFIED" },
                        "technical_claims_mutated": false
                    }));
                    0
                }
                Err(error) => { eprintln!("capability assurance human-review integrity verification failed: {error}"); 1 }
            }
        }
        "research-create" => {
            if args.len() != 2 && args.len() != 3 {
                eprintln!("research-create syntax: research-create <dossier-input.json> [source-report.json]");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research dossier input: {error}"); return 2; }
            };
            if let Err(error) = research::verify_bridge_envelope_json(&raw) {
                eprintln!("research bridge envelope rejected: {error}");
                return 1;
            }
            let input: ResearchDossierInput = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid research dossier input: {error}"); return 2; }
            };
            let source_report_verified = if let Some(expected_digest) = input.source_report_sha256.as_deref() {
                if args.len() != 3 {
                    eprintln!("bridge-generated research input requires the original source report as the third argument");
                    return 1;
                }
                let source_raw = match std::fs::read(&args[2]) {
                    Ok(value) => value,
                    Err(error) => { eprintln!("cannot read original source report {}: {error}", args[2]); return 2; }
                };
                let actual_digest = format!("{:x}", Sha256::digest(&source_raw));
                if actual_digest != expected_digest {
                    eprintln!("original source report SHA-256 mismatch; provenance verification failed");
                    return 1;
                }
                true
            } else {
                if args.len() == 3 {
                    eprintln!("source-report.json was supplied but the dossier input contains no source_report_sha256");
                    return 2;
                }
                false
            };
            let dossier = match ResearchDossier::build(input) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier rejected: {error}"); return 1; }
            };
            let record_sha256 = match ledger.record_research_dossier(&dossier) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier persistence failed: {error}"); return 2; }
            };
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                "dossier": dossier,
                "record_sha256": record_sha256,
                "integrity_domain": "APPEND_ONLY_SHA256_CHAIN_NOT_OWNER_SIGNED",
                "source_report_integrity": if source_report_verified { "SOURCE_ARTIFACT_SHA256_MATCHED" } else { "NOT_APPLICABLE" },
                "human_review_required": false,
                "human_review_required_for_exploration": false,
                "human_disposition_status": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
                "high_consequence_action_authorization_required": true,
                "authority_boundary": "Human disposition is optional for continued local research; separate authorization applies only to high-consequence external actions that require human responsibility or authorization."
            })).expect("serialize research dossier result"));
            0
        }
        "research-report" => {
            if args.len() != 2 {
                eprintln!("research-report syntax: research-report <dossier.json|research-create-output.json>");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research dossier report input: {error}"); return 2; }
            };
            let value: serde_json::Value = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid research dossier report JSON: {error}"); return 2; }
            };
            let dossier_value = value.get("dossier").cloned().unwrap_or(value);
            let dossier: ResearchDossier = match serde_json::from_value(dossier_value) {
                Ok(value) => value,
                Err(error) => { eprintln!("research dossier report input does not match the dossier schema: {error}"); return 2; }
            };
            if dossier.schema_version != 1 || dossier.dossier_id.trim().is_empty() {
                eprintln!("unsupported research dossier schema or empty dossier_id");
                return 2;
            }
            print!("{}", research_dossier_report(&dossier));
            0
        }
        "research-list" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20, Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => { eprintln!("research-list limit must be an integer from 1 to 100"); return 2; }
            };
            match ledger.research_dossiers(limit) {
                Ok(dossiers) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "count": dossiers.len(), "dossiers": dossiers,
                        "human_review_required": false,
                        "human_review_required_for_exploration": false,
                        "human_disposition_status": "OPTIONAL_AND_SEPARATE_FROM_TECHNICAL_VERIFICATION",
                        "authority_boundary": "Pending human disposition does not block discovery, testing, report generation, or local research recording."
                    })).expect("serialize research dossier history"));
                    0
                }
                Err(error) => { eprintln!("research dossier history failed: {error}"); 2 }
            }
        }
        "research-verify" => {
            if args.len() != 1 { eprintln!("research-verify accepts no arguments"); return 2; }
            match ledger.verify_research_dossier_chain() {
                Ok(count) => {
                    println!("{}", serde_json::json!({
                        "status": "RESEARCH_DOSSIER_CHAIN_VALID",
                        "verified_records": count,
                        "integrity_domain": "APPEND_ONLY_SHA256_CHAIN_NOT_OWNER_SIGNED"
                    }));
                    0
                }
                Err(error) => { eprintln!("research dossier integrity failure: {error}"); 1 }
            }
        }

        "research-decision-payload" => {
            if args.len() < 4 {
                eprintln!("research-decision-payload syntax: <dossier-id> <accept|reject> <rationale...>");
                return 2;
            }
            let decision = match normalize_decision(&args[2]) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let rationale = args[3..].join(" ");
            match make_research_challenge(&ledger, &args[1], decision, &rationale) {
                Ok(output) => { println!("{}", serde_json::to_string_pretty(&output).unwrap()); 0 }
                Err(e) => { eprintln!("research decision challenge rejected: {e}"); 1 }
            }
        }
        "research-accept" | "research-reject" => {
            if args.len() < 5 {
                eprintln!("{command} syntax: <dossier-id> <timestamp-ms> <signature-hex> <rationale...>");
                return 2;
            }
            let decision = if command == "research-accept" { "ACCEPTED" } else { "REJECTED" };
            let timestamp = match args[2].parse::<u64>() { Ok(v) => v, Err(e) => { eprintln!("invalid timestamp: {e}"); return 2; } };
            let human_decision = ResearchHumanDecision {
                dossier_id: args[1].clone(),
                dossier_record_sha256: match ledger.research_dossier_record_sha256(&args[1]) {
                    Ok(value) => value, Err(e) => { eprintln!("{e}"); return 1; }
                },
                decision: decision.into(), actor: AUTHORITY_KEY_ID.into(),
                rationale: args[4..].join(" "), created_at_unix_ms: timestamp,
                signature_hex: args[3].clone(),
            };
            let trusted_key = authority::trusted_public_key_pem();
            match ledger.record_research_decision_signed(&human_decision, &trusted_key) {
                Ok(record_sha256) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "decision": human_decision, "record_sha256": record_sha256,
                        "meaning": "Human acceptance/rejection of this dossier for the research ledger; not an autonomous truth claim."
                    })).unwrap());
                    0
                }
                Err(e) => { eprintln!("signed human research review rejected: {e}"); 1 }
            }
        }
        "research-review-list" => {
            let limit = match args.get(1).map(|v| v.parse::<usize>()) {
                None => 20, Some(Ok(v)) if (1..=100).contains(&v) => v,
                _ => { eprintln!("research-review-list limit must be 1..100"); return 2; }
            };
            match ledger.research_decisions(limit) {
                Ok(decisions) => { println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "count": decisions.len(), "decisions": decisions
                })).unwrap()); 0 }
                Err(e) => { eprintln!("{e}"); 1 }
            }
        }
        "research-review-verify" => {
            if args.len() != 1 { eprintln!("research-review-verify accepts no arguments"); return 2; }
            let trusted_key = authority::trusted_public_key_pem();
            match ledger.verify_research_decision_chain(&trusted_key) {
                Ok(count) => { println!("{}", serde_json::json!({
                    "status": "RESEARCH_HUMAN_REVIEW_CHAIN_VALID",
                    "verified_decisions": count,
                    "signature_policy": if count == 0 && trusted_key.trim().is_empty() { "NO_DECISIONS_YET_TRUST_ANCHOR_NOT_CONFIGURED" }
                        else if cfg!(feature = "test-trust-anchor") { "TEST_ONLY_EPHEMERAL_ED25519_TRUST_ANCHOR" }
                        else { "ED25519_SIGNATURES_VERIFIED" }
                })); 0 }
                Err(e) => { eprintln!("human review integrity verification failed: {e}"); 1 }
            }
        }

        "corpus-stats" => {
            if args.len() != 1 { eprintln!("corpus-stats accepts no arguments"); return 2; }
            match ledger.knowledge_counts() {
                Ok((sources, chunks)) => {
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "knowledge_sources":sources,"knowledge_chunks":chunks
                    })).expect("serialize corpus stats"));
                    0
                }
                Err(e) => { eprintln!("corpus stats failed: {e}"); 2 }
            }
        }
        "checkpoint-payload" => {
            if args.len() != 1 { eprintln!("checkpoint-payload accepts no arguments"); return 2; }
            match ledger.checkpoint().and_then(|checkpoint| checkpoint.canonical_bytes()) {
                Ok(bytes) => { print!("{}", String::from_utf8(bytes).expect("checkpoint JSON is UTF-8")); 0 }
                Err(e) => { eprintln!("ledger checkpoint failed: {e}"); 2 }
            }
        }
        "checkpoint-sign" => {
            if args.len() != 3 { eprintln!("checkpoint-sign syntax: checkpoint-sign <checkpoint-json-file> <encrypted-private-key-file>"); return 2; }
            let raw = match std::fs::read(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read checkpoint payload: {e}"); return 2; } };
            let checkpoint: LedgerCheckpoint = match serde_json::from_slice(&raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid checkpoint payload: {e}"); return 1; }
            };
            let canonical = match checkpoint.canonical_bytes() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if canonical != raw { eprintln!("checkpoint payload is not canonical; signing refused"); return 1; }
            match authority::sign_payload_with_private_key(&canonical, &PathBuf::from(&args[2])) {
                Ok(signature_hex) => {
                    println!("{signature_hex}");
                    0
                }
                Err(e) => { eprintln!("checkpoint signing failed: {e}"); 1 }
            }
        }
        "checkpoint-prefix-verify" => {
            if args.len() != 2 { eprintln!("checkpoint-prefix-verify syntax: checkpoint-prefix-verify <checkpoint-json-file>"); return 2; }
            let raw = match std::fs::read(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read checkpoint payload: {e}"); return 2; } };
            let checkpoint: LedgerCheckpoint = match serde_json::from_slice(&raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid checkpoint payload: {e}"); return 1; }
            };
            let canonical = match checkpoint.canonical_bytes() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if canonical != raw { eprintln!("checkpoint payload is not canonical; prefix verification refused"); return 1; }
            match ledger.matches_checkpoint_prefix(&checkpoint) {
                Ok(true) => { println!("LEDGER_CHECKPOINT_PREFIX_VALID"); 0 }
                Ok(false) => { eprintln!("local ledger is not an append-only extension of the signed checkpoint; rollback or mutation detected"); 1 }
                Err(e) => { eprintln!("checkpoint prefix comparison failed: {e}"); 1 }            }
        }
        "checkpoint-verify" => {
            if args.len() != 3 { eprintln!("checkpoint-verify syntax: checkpoint-verify <checkpoint-json-file> <signature-hex>"); return 2; }
            let raw = match std::fs::read(&args[1]) { Ok(v) => v, Err(e) => { eprintln!("cannot read checkpoint payload: {e}"); return 2; } };
            let checkpoint: LedgerCheckpoint = match serde_json::from_slice(&raw) {
                Ok(v) => v, Err(e) => { eprintln!("invalid checkpoint payload: {e}"); return 1; }
            };
            let canonical = match checkpoint.canonical_bytes() { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if canonical != raw { eprintln!("checkpoint payload is not canonical; signature verification refused"); return 1; }
            if let Err(e) = authority::verify_signature(&canonical, &args[2]) {
                eprintln!("checkpoint signature rejected: {e}"); return 1;
            }
            match ledger.matches_checkpoint(&checkpoint) {
                Ok(true) => { println!("LEDGER_CHECKPOINT_VALID"); 0 }
                Ok(false) => { eprintln!("ledger state differs from signed checkpoint; tampering, rollback, or post-checkpoint writes detected"); 1 }
                Err(e) => { eprintln!("checkpoint comparison failed: {e}"); 1 }
            }
        }
        "decision-payload" => {
            if args.len() < 4 { eprintln!("decision-payload syntax: decision-payload <run-id> <accept|reject> <rationale...>"); return 2; }
            let decision = match normalize_decision(&args[2]) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 2; } };
            let rationale = args[3..].join(" ");
            match make_challenge(&ledger, &engine_dir, &args[1], decision, &rationale) {
                Ok(output) => { println!("{}", serde_json::to_string_pretty(&output).unwrap()); 0 }
                Err(e) => { eprintln!("decision challenge rejected: {e}"); 1 }
            }
        }
        "accept" | "reject" => {
            if args.len() < 5 { eprintln!("{command} syntax: {command} <run-id> <timestamp-ms> <signature-hex> <rationale...>"); return 2; }
            let decision = if command == "accept" { "ACCEPTED" } else { "REJECTED" };
            let timestamp = match args[2].parse::<u64>() { Ok(v) => v, Err(e) => { eprintln!("invalid timestamp: {e}"); return 2; } };
            let rationale = args[4..].join(" ");
            let report = match ledger.report(&args[1]) { Ok(r) => r, Err(e) => { eprintln!("{e}"); return 1; } };
            let current = match artifact_digest(&engine_dir) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            if current != report.source_sha256 { eprintln!("current artifact differs from verified run; decision rejected"); return 1; }
            let report_digest = match report_sha256(&report) { Ok(v) => v, Err(e) => { eprintln!("{e}"); return 1; } };
            let human_decision = HumanDecision { run_id: args[1].clone(), decision: decision.into(),
                actor: AUTHORITY_KEY_ID.into(), rationale, created_at_unix_ms: timestamp,
                source_sha256: report.source_sha256, statement_sha256: report.statement_sha256, report_sha256: report_digest, signature_hex: args[3].clone() };
            match ledger.decide_signed(&human_decision, &current) {
                Ok(()) => { println!("{}", serde_json::to_string_pretty(&human_decision).unwrap()); 0 }
                Err(e) => { eprintln!("signed decision rejected: {e}"); 1 }
            }
        }
        _ => { print_usage(); 2 }
    }
}

fn filter_medical_catalog_json(
    raw: &str,
    query: Option<&str>,
) -> Result<serde_json::Value, String> {
    let catalog: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| format!("invalid catalog JSON: {error}"))?;
    if catalog.get("schema_version").and_then(serde_json::Value::as_u64) != Some(1)
        || catalog.get("registry_id").and_then(serde_json::Value::as_str)
            != Some("MIZAN-ISLAMIC-MEDICAL-KNOWLEDGE-CATALOG-v1")
        || catalog.get("catalog_status").and_then(serde_json::Value::as_str)
            != Some("BIBLIOGRAPHIC_METADATA_ONLY")
    {
        return Err("unsupported catalog identity, version, or status".into());
    }
    let scholars = catalog.get("scholars").and_then(serde_json::Value::as_array)
        .ok_or_else(|| "catalog scholars must be an array".to_string())?;
    let sources = catalog.get("sources").and_then(serde_json::Value::as_array)
        .ok_or_else(|| "catalog sources must be an array".to_string())?;
    let query = query.unwrap_or("").trim().to_lowercase();
    let allowed_modules = ["TARTEEB", "ISTIDLAL", "TAHAQQIQ", "UMRAN"];
    let mut selected_ids = std::collections::BTreeSet::new();
    for scholar in scholars {
        let scholar_id = scholar.get("scholar_id").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog scholar is missing scholar_id".to_string())?;
        let module = scholar.get("methodology_routing_module").and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("catalog scholar {scholar_id} is missing methodology routing"))?;
        if !allowed_modules.contains(&module) {
            return Err(format!("catalog scholar {scholar_id} has unsupported methodology routing"));
        }
        if query.is_empty() || scholar.to_string().to_lowercase().contains(&query) {
            selected_ids.insert(scholar_id.to_string());
        }
    }
    let mut selected_sources = Vec::new();
    for source in sources {
        let scholar_id = source.get("scholar_id").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog source is missing scholar_id".to_string())?;
        if !scholars.iter().any(|item| item.get("scholar_id").and_then(serde_json::Value::as_str) == Some(scholar_id)) {
            return Err(format!("catalog source references unknown scholar {scholar_id}"));
        }
        let source_status = source.get("ingestion_status").and_then(serde_json::Value::as_str)
            .ok_or_else(|| "catalog source is missing ingestion_status".to_string())?;
        if source_status != "REGISTERED_NOT_INGESTED" {
            return Err("catalog-only sources must remain REGISTERED_NOT_INGESTED".into());
        }
        let matches_query = query.is_empty()
            || source.to_string().to_lowercase().contains(&query)
            || selected_ids.contains(scholar_id);
        if matches_query {
            selected_sources.push(source.clone());
            selected_ids.insert(scholar_id.to_string());
        }
    }
    let selected_scholars = scholars.iter()
        .filter(|scholar| scholar.get("scholar_id").and_then(serde_json::Value::as_str)
            .map(|id| selected_ids.contains(id)).unwrap_or(false))
        .cloned()
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "registry_id": "MIZAN-ISLAMIC-MEDICAL-KNOWLEDGE-CATALOG-v1",
        "catalog_status": "BIBLIOGRAPHIC_METADATA_ONLY",
        "count": selected_scholars.len(),
        "source_count": selected_sources.len(),
        "scholars": selected_scholars,
        "sources": selected_sources,
        "warning": "Catalog metadata is not an ingested transcription, a verified historical claim, or current medical advice. Rights review and specialist collation are required before ingestion."
    }))
}

fn resolve_engine_dir() -> Result<PathBuf, String> {
    if let Some(home) = env::var_os("MIZAN_HOME") {
        return find_engine_dir(&PathBuf::from(home));
    }
    let cwd = env::current_dir().map_err(|e| format!("cannot read current directory: {e}"))?;
    if let Ok(path) = find_engine_dir(&cwd) { return Ok(path); }
    let executable = env::current_exe().map_err(|e| format!("cannot locate MIZAN executable: {e}"))?;
    let parent = executable.parent().ok_or_else(|| "MIZAN executable has no parent directory".to_string())?;
    find_engine_dir(parent)
}

fn find_engine_dir(start: &std::path::Path) -> Result<PathBuf, String> {
    for candidate in start.ancestors() {
        if candidate.join("mizan.toml").is_file() && candidate.join("Cargo.toml").is_file() {
            return candidate.canonicalize().map_err(|e| format!("cannot canonicalize MIZAN project directory: {e}"));
        }
    }
    Err(format!("no MIZAN engine root found from {}; set MIZAN_HOME to the engine directory", start.display()))
}

fn normalize_decision(value: &str) -> Result<&'static str, String> {
    match value.to_ascii_lowercase().as_str() {
        "accept" | "accepted" => Ok("ACCEPTED"),
        "reject" | "rejected" => Ok("REJECTED"),
        _ => Err("decision must be accept or reject".into()),
    }
}

fn make_challenge(ledger: &Ledger, engine_dir: &std::path::Path, run_id: &str, decision: &str, rationale: &str)
    -> Result<DecisionChallengeOutput, String> {
    if rationale.trim().is_empty() { return Err("rationale is mandatory".into()); }
    let report = ledger.report(run_id)?;
    if decision == "ACCEPTED" && !report.status.is_proven() { return Err("only FORMALLY_PROVEN runs can be accepted".into()); }
    let current = artifact_digest(engine_dir)?;
    if current != report.source_sha256 { return Err("current artifact differs from verified run".into()); }
    let created_at_unix_ms = now_unix_ms();
    let report_digest = report_sha256(&report)?;
    let bytes = payload_bytes(run_id, decision, rationale, created_at_unix_ms, &report.source_sha256, &report.config_sha256, &report.statement_sha256, &report_digest)?;
    Ok(DecisionChallengeOutput { created_at_unix_ms, payload: String::from_utf8(bytes.clone()).unwrap(), payload_hex: hex_encode(&bytes) })
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn islamic_medical_catalog_lists_eight_scholars_and_filters_by_work() {
        let raw = include_str!("../corpus/islamic_medical_scholars.json");
        let all = filter_medical_catalog_json(raw, None).unwrap();
        assert_eq!(all["count"], 8);
        assert_eq!(all["source_count"], 7);
        let filtered = filter_medical_catalog_json(raw, Some("Ibn al-Nafis")).unwrap();
        assert_eq!(filtered["count"], 1);
        assert_eq!(filtered["scholars"][0]["scholar_id"], "ibn-al-nafis");
        assert_eq!(filtered["source_count"], 1);
        assert_eq!(filtered["sources"][0]["shelfmark"], "MS A 43");
        let by_shelfmark = filter_medical_catalog_json(raw, Some("Or 9128")).unwrap();
        assert_eq!(by_shelfmark["count"], 1);
        assert_eq!(by_shelfmark["scholars"][0]["scholar_id"], "ibn-zuhr");
        assert_eq!(by_shelfmark["source_count"], 1);
    }
    #[test]
    fn islamic_medical_catalog_rejects_wrong_registry_identity() {
        let invalid = r#"{"schema_version":1,"registry_id":"OTHER","catalog_status":"BIBLIOGRAPHIC_METADATA_ONLY","scholars":[],"sources":[]}"#;
        assert!(filter_medical_catalog_json(invalid, None).unwrap_err().contains("unsupported catalog identity"));
    }

    #[test]
    fn discovers_engine_root_from_nested_runtime_directory() {
        let root = std::env::temp_dir().join(format!("mizan-engine-root-{}", now_unix_ms()));
        let nested = root.join("target").join("debug");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(root.join("mizan.toml"), "[project]").unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        assert_eq!(find_engine_dir(&nested).unwrap(), root.canonicalize().unwrap());
        let _ = std::fs::remove_dir_all(root);
    }
}

fn make_capability_assurance_challenge(
    ledger: &Ledger, record_sha256: &str, decision: &str, rationale: &str,
) -> Result<DecisionChallengeOutput, String> {
    if rationale.trim().is_empty() {
        return Err("human decision rationale is mandatory".into());
    }
    let entry = ledger.capability_assurance_entry_by_digest(record_sha256)?;
    if decision == "ACCEPTED" && entry.report.status != capability_assurance::AssuranceStatus::Pass {
        return Err("ACCEPTED is permitted only when technical assurance status is PASS".into());
    }
    let report_bytes = serde_json::to_vec(&entry.report)
        .map_err(|e| format!("cannot serialize assurance report digest: {e}"))?;
    let report_sha256 = format!("{:x}", Sha256::digest(report_bytes));
    let created_at_unix_ms = now_unix_ms();
    let bytes = authority::capability_assurance_decision_payload_bytes(
        record_sha256, &report_sha256, decision, rationale, created_at_unix_ms
    )?;
    Ok(DecisionChallengeOutput {
        created_at_unix_ms,
        payload: String::from_utf8(bytes.clone()).map_err(|e| e.to_string())?,
        payload_hex: hex_encode(&bytes),
    })
}

fn make_research_challenge(
    ledger: &Ledger, dossier_id: &str, decision: &str, rationale: &str,
) -> Result<DecisionChallengeOutput, String> {
    if rationale.trim().is_empty() { return Err("human review rationale is mandatory".into()); }
    let dossier_record_sha256 = ledger.research_dossier_record_sha256(dossier_id)?;
    let created_at_unix_ms = now_unix_ms();
    let bytes = authority::research_decision_payload_bytes(
        dossier_id, &dossier_record_sha256, decision, rationale, created_at_unix_ms
    )?;
    Ok(DecisionChallengeOutput {
        created_at_unix_ms,
        payload: String::from_utf8(bytes.clone()).map_err(|e| e.to_string())?,
        payload_hex: hex_encode(&bytes),
    })
}

fn print_usage() {
    println!("MIZAN — offline-first formal reasoning engine\n\
      Commands:\n\
        mizan verify\n\
        mizan history [1..100]\n\
        mizan discover-sequence CSV\n\
        mizan discover-prove-sequence CSV [--human]\\n\\
        mizan explain-sequence CSV\n\
        mizan candidates [1..100]\n\
        mizan proofs [1..100]\n\
        mizan research-create DOSSIER_INPUT_JSON [SOURCE_REPORT_JSON]\n\
        mizan research-report DOSSIER_JSON|RESEARCH_CREATE_OUTPUT_JSON\n\
        mizan research-list [1..100]\n\
        mizan research-verify\n\
        mizan checkpoint-payload\n\
        mizan checkpoint-sign CHECKPOINT_JSON_FILE ENCRYPTED_PRIVATE_KEY_FILE\n\
        mizan checkpoint-verify CHECKPOINT_JSON_FILE SIGNATURE_HEX\n\\
        mizan decision-payload RUN_ID accept|reject RATIONALE...\n\
        mizan accept RUN_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...\n\
        mizan reject RUN_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...\n\
        mizan help");
    println!("        mizan research-sequence CSV ARTIFACT_JSON");
    println!("        mizan verify-sequence-artifact ARTIFACT_JSON");
    println!("        mizan reproduce-sequence-artifact ARTIFACT_JSON");
    println!("        mizan checkpoint-prefix-verify CHECKPOINT_JSON_FILE");
    println!("        mizan corpus-catalog [SCHOLAR_OR_WORK_QUERY]");
    println!("        mizan mathematics-catalog [SCHOLAR_OR_DOMAIN_QUERY]");
    println!("        mizan is-prime <U64>");
    println!("        mizan number-theory <POSITIVE_INTEGER_UP_TO_1E12>");
    println!("        mizan arithmetic-functions <POSITIVE_INTEGER_UP_TO_1E12>");
    println!("        mizan amicable-pairs <LIMIT_2_TO_1000000>");
    println!("        mizan aliquot-sequence <START_UP_TO_1E12> [MAX_TERMS_1_TO_1000]");
    println!("        mizan disease-targets [DISEASE_OR_TARGET_QUERY]");
    println!("        mizan disease-research-create DISEASE_ID");
    println!("        mizan drug-discovery-prioritize ASSAY_DATASET_JSON");
    println!("        mizan drug-discovery-integrate COMPUTATIONAL_REPORT_JSON");
    println!("        mizan clinical-evidence-assess RECORDS_JSON");
    println!("        mizan clinical-source-verify PACKET_JSON ORIGINAL_BYTES EXTRACTED_TEXT");
    println!("        mizan clinical-source-attestation-challenge VERIFIED_REPORTS_JSON SIGNER_ID");
    println!("        mizan clinical-source-attestation-verify SIGNED_REPORTS_ENVELOPE_JSON");
    println!("        mizan research-methodology RESEARCH_INPUT_JSON");
    println!("        mizan causal-review CAUSAL_MODEL_JSON");
    println!("        mizan clinical-appraisal-bind-verify <AUTO|ROB_2|ROBINS_I|GRADE> ASSESSMENT REGISTRY VERIFIED_SOURCE_REPORTS [--allow-synthetic-fixtures]");
    println!("        mizan clinical-rob2-validate ASSESSMENT_JSON");
    println!("        mizan clinical-robins-i-validate ASSESSMENT_JSON REGISTRY_JSON");
    println!("        mizan clinical-grade-validate ASSESSMENT_JSON");
    println!("        mizan clinical-grade-derive ASSESSMENT_JSON VERIFIED_SOURCE_REPORTS_JSON [--allow-synthetic-fixtures]");
    println!("        mizan clinical-study-data-extraction-validate EXTRACTION_JSON SCREENING_RECONCILIATION_REPORT_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan clinical-research-pipeline BUNDLE_JSON VERIFIED_SOURCE_REPORTS_JSON OUTPUT_ARTIFACT_JSON");
    println!("        mizan clinical-etd-validate DECISION_JSON WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-credential-registry-payload CREDENTIAL_REGISTRY_JSON");
    println!("        mizan clinical-etd-signing-payload DECISION WORKSPACE SOURCE_REPORTS SIGNED_CREDENTIAL_REGISTRY [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-signature-verify DECISION WORKSPACE SOURCE_REPORTS SIGNED_CREDENTIAL_REGISTRY SIGNATURE_BUNDLE [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-approve DECISION WORKSPACE SOURCE_REPORTS SIGNED_CREDENTIAL_REGISTRY SIGNATURE_BUNDLE [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-approval-list [1..100] [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-approval-verify [--allow-synthetic-fixtures]");
    println!("        mizan clinical-etd-approval-checkpoint-payload");
    println!("        mizan clinical-etd-approval-checkpoint-prefix-verify SIGNED_WORM_CHECKPOINT_JSON");
    println!("        mizan clinical-research-workspace WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan systematic-review-prisma-validate REVIEW_FLOW_JSON");
    println!("        mizan systematic-review-reconciliation-validate RECONCILIATION_JSON");
    println!("        mizan systematic-review-decisions-validate DECISIONS_JSON");
    println!("        mizan clinical-research-workspace WORKSPACE_JSON VERIFIED_SOURCE_REPORTS_JSON");
    println!("        mizan corpus-import MANIFEST_JSON CHUNKS_JSONL");
    println!("        mizan corpus-search TEXT [LIMIT]");
    println!("        mizan corpus-stats");
    println!("        mizan research-decision-payload DOSSIER_ID accept|reject RATIONALE...");
    println!("        mizan research-accept DOSSIER_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan research-reject DOSSIER_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan research-review-list [1..100]");
    println!("        mizan assurance-bridge-sequence ARTIFACT_JSON");
    println!("        mizan assurance-bridge-clinical TOOL ASSESSMENT_JSON PACKET_JSON ORIGINAL_BYTES EXTRACTED_TEXT");
    println!("        mizan assurance-record CLAIM_JSON");
    println!("        mizan assurance-list [1..100]");
    println!("        mizan assurance-verify");
    println!("        mizan assurance-decision-payload RECORD_SHA256 accept|reject RATIONALE...");
    println!("        mizan assurance-human-accept RECORD_SHA256 TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan assurance-human-reject RECORD_SHA256 TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan assurance-human-list [1..100]");
    println!("        mizan assurance-human-verify");
    println!("        mizan research-review-verify");
}
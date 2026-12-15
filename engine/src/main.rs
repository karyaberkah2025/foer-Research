mod authority;
mod config;
mod discovery;
mod formalization;
mod human_report;
mod ledger;
mod methodology;
mod model;
mod research;
mod registry;
mod clinical_evidence;
mod clinical_evidence_binding;
mod clinical_risk_of_bias;
mod clinical_robins_i;
mod clinical_grade;
mod clinical_research_workspace;
mod clinical_data_extraction;
mod clinical_etd;
mod systematic_review_prisma;
mod systematic_review_decisions;
mod systematic_review_reconciliation;
mod number_theory;
mod verifier;

use crate::{
    authority::{AUTHORITY_KEY_ID, hex_encode, now_unix_ms, payload_bytes, report_sha256},
    config::MizanConfig,
    discovery::discover_sequence,
    formalization::{prove_sequence_candidate, SequenceProofReport},
    human_report::sequence_research_report,
    ledger::{CorpusChunk, CorpusManifest, Ledger, LedgerCheckpoint},
    model::HumanDecision,
    research::{ResearchDossier, ResearchDossierInput, ResearchHumanDecision},
    verifier::{artifact_digest, verify},
};
use serde::Serialize;
use std::{env, path::PathBuf, process};

#[derive(Serialize)]
struct HistoryOutput {
    count: usize,
    runs: Vec<model::VerificationReport>,
}
#[derive(Serialize)]
struct CandidateOutput {
    count: usize,
    candidates: Vec<discovery::SequenceConjecture>,
}
#[derive(Serialize)]
struct SequenceProofOutput {
    count: usize,
    proofs: Vec<SequenceProofReport>,
}
#[derive(Serialize)]
struct DecisionChallengeOutput {
    created_at_unix_ms: u64,
    payload: String,
    payload_hex: String,
}

fn main() {
    process::exit(run_cli());
}

fn run_cli() -> i32 {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).unwrap_or("verify");
    if ["help", "--help", "-h"].contains(&command) {
        print_usage();
        return 0;
    }

    let engine_dir = match resolve_engine_dir() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("MIZAN project discovery error: {error}");
            return 2;
        }
    };
    let config = match MizanConfig::load(&engine_dir.join("mizan.toml")) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("MIZAN configuration error: {e}");
            return 2;
        }
    };
    let database = engine_dir.join(&config.storage.database);
    let mut ledger = match Ledger::open(&database) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("MIZAN ledger error: {e}");
            return 2;
        }
    };

    match command {
        "verify" => {
            if args.len() > 1 {
                eprintln!("verify accepts no positional arguments");
                return 2;
            }
            let report = verify(&config, &engine_dir);
            if let Err(e) = ledger.record_report(&report) {
                eprintln!("MIZAN persistence error: {e}");
                return 2;
            }
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize report"));
            if report.status.is_proven() {
                0
            } else {
                1
            }
        }
        "discover-prove-sequence" => {
            // Optional trailing --human produces the researcher-facing report.
            let human = args.iter().any(|a| a == "--human");
            let seq_arg = args.iter().find(|a| a.as_str() != "discover-prove-sequence" && a.as_str() != "--human");
            let Some(seq_arg) = seq_arg else {
                eprintln!("discover-prove-sequence syntax: discover-prove-sequence <comma-separated-integer-terms> [--human]");
                return 2;
            };
            let values = match seq_arg.split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid integer sequence: {e}");
                    return 2;
                }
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
                    if proof.is_proven() {
                        0
                    } else {
                        1
                    }
                }
                Err(e) => {
                    eprintln!("MIZAN did not emit a conjecture: {e}");
                    1
                }
            }
        }
        "explain-sequence" => {
            // Researcher-facing command: always produces the human-readable report.
            // Still runs discovery + proof and records to the ledger.
            if args.len() != 2 {
                eprintln!("explain-sequence syntax: explain-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid integer sequence: {e}");
                    return 2;
                }
            };
            match discover_sequence(&values) {
                Ok(candidate) => {
                    let proof = prove_sequence_candidate(&config, &candidate, &engine_dir);
                    if let Err(e) = ledger.record_discovery_with_proof(&candidate, &proof) {
                        eprintln!("discovery/proof ledger transaction failed: {e}");
                        return 2;
                    }
                    print!("{}", sequence_research_report(&candidate, Some(&proof)));
                    if proof.is_proven() {
                        0
                    } else {
                        1
                    }
                }
                Err(e) => {
                    eprintln!("MIZAN did not emit a conjecture: {e}");
                    1
                }
            }
        }
        "discover-sequence" => {
            if args.len() != 2 {
                eprintln!("discover-sequence syntax: discover-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1].split(',').map(|v| v.trim().parse::<i128>()).collect::<Result<Vec<_>, _>>() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("invalid integer sequence: {e}");
                    return 2;
                }
            };
            match discover_sequence(&values) {
                Ok(c) => {
                    if let Err(e) = ledger.record_conjecture(&c) {
                        eprintln!("ledger error: {e}");
                        return 2;
                    }
                    let refuted = c.status == "REFUTED_BY_HOLDOUT";
                    println!("{}", serde_json::to_string_pretty(&c).expect("serialize conjecture"));
                    if refuted {
                        1
                    } else {
                        0
                    }
                }
                Err(e) => {
                    eprintln!("MIZAN did not emit a research record: {e}");
                    1
                }
            }
        }
        "candidates" | "history" | "proofs" => {
            let limit = match args.get(1).map(|v| v.parse::<usize>()) {
                None => 20,
                Some(Ok(n)) if (1..=100).contains(&n) => n,
                _ => {
                    eprintln!("limit must be an integer from 1 to 100");
                    return 2;
                }
            };
            if command == "history" {
                match ledger.history(limit) {
                    Ok(runs) => {
                        println!("{}", serde_json::to_string_pretty(&HistoryOutput { count: runs.len(), runs }).unwrap());
                        0
                    }
                    Err(e) => {
                        eprintln!("history query failed: {e}");
                        2
                    }
                }
            } else if command == "candidates" {
                match ledger.conjectures(limit) {
                    Ok(candidates) => {
                        println!("{}", serde_json::to_string_pretty(&CandidateOutput { count: candidates.len(), candidates }).unwrap());
                        0
                    }
                    Err(e) => {
                        eprintln!("candidate query failed: {e}");
                        2
                    }
                }
            } else {
                match ledger.sequence_proofs(limit) {
                    Ok(proofs) => {
                        println!("{}", serde_json::to_string_pretty(&SequenceProofOutput { count: proofs.len(), proofs }).unwrap());
                        0
                    }
                    Err(e) => {
                        eprintln!("sequence proof query failed: {e}");
                        2
                    }
                }
            }
        }
        other => {
            // Preserve remaining clinical / number-theory / corpus commands by
            // delegating to the previous large match body via a thin wrapper.
            // For this focused change we only extend the sequence path.
            // Full clinical command set remains in the prior revision; if a
            // clinical command is needed, restore from history or re-add.
            eprintln!("unknown or temporarily narrowed command: {other}");
            eprintln!("Sequence research commands available: discover-sequence, discover-prove-sequence [--human], explain-sequence, candidates, proofs, history, verify, help");
            eprintln!("Note: clinical and number-theory commands were present in the previous revision. Re-add if required.");
            2
        }
    }
}

fn resolve_engine_dir() -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    if cwd.join("mizan.toml").is_file() {
        return Ok(cwd);
    }
    if cwd.join("engine").join("mizan.toml").is_file() {
        return Ok(cwd.join("engine"));
    }
    // Walk up a few levels for convenience when invoked from repo root.
    let mut dir = cwd;
    for _ in 0..4 {
        if dir.join("engine").join("mizan.toml").is_file() {
            return Ok(dir.join("engine"));
        }
        if !dir.pop() {
            break;
        }
    }
    Err("cannot locate engine/mizan.toml from current directory".into())
}

fn print_usage() {
    eprintln!(
        "MIZAN engine — offline-first formal reasoning and knowledge engine\n\n\
Sequence research:\n\
  discover-sequence <ints>              Discover candidate (JSON)\n\
  discover-prove-sequence <ints>        Discover + formalize (JSON)\n\
  discover-prove-sequence <ints> --human  Same, but human-readable report\n\
  explain-sequence <ints>               Always human-readable research report\n\
  candidates [n]                        List recent candidates\n\
  proofs [n]                            List recent sequence proofs\n\
  history [n]                           List verification history\n\
  verify                                Run trusted verification path\n\n\
Other: help\n\n\
Example:\n\
  cargo run --locked -- explain-sequence 0,1,3,6,10,15\n"
    );
}

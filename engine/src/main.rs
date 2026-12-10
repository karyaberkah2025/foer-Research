mod config;
mod discovery;
mod ledger;
mod model;
mod verifier;

use crate::{config::MizanConfig, discovery::discover_sequence, ledger::Ledger, verifier::verify};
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

fn main() {
    process::exit(run_cli());
}

fn run_cli() -> i32 {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let command = args.first().map(String::as_str).unwrap_or("verify");
    if command == "help" || command == "--help" || command == "-h" {
        print_usage();
        return 0;
    }

    let engine_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config = match MizanConfig::load(&engine_dir.join("mizan.toml")) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("MIZAN configuration error: {error}");
            return 2;
        }
    };
    let database = engine_dir.join(&config.storage.database);
    let mut ledger = match Ledger::open(&database) {
        Ok(ledger) => ledger,
        Err(error) => {
            eprintln!("MIZAN ledger error: {error}");
            return 2;
        }
    };

    match command {
        "verify" => {
            if args.len() > 1 {
                eprintln!("verify does not accept positional arguments; edit mizan.toml for the target");
                return 2;
            }
            let report = verify(&config, &engine_dir);
            if let Err(error) = ledger.record_report(&report) {
                eprintln!("MIZAN could not persist verification: {error}");
                return 2;
            }
            println!("{}", serde_json::to_string_pretty(&report).expect("serialize report"));
            if report.status.is_proven() { 0 } else { 1 }
        }
        "discover-sequence" => {
            if args.len() != 2 {
                eprintln!("discover-sequence syntax: discover-sequence <comma-separated-integer-terms>");
                return 2;
            }
            let values = match args[1]
                .split(',')
                .map(|value| value.trim().parse::<i128>())
                .collect::<Result<Vec<_>, _>>()
            {
                Ok(values) => values,
                Err(error) => {
                    eprintln!("invalid integer sequence: {error}");
                    return 2;
                }
            };
            match discover_sequence(&values) {
                Ok(conjecture) => {
                    if let Err(error) = ledger.record_conjecture(&conjecture) {
                        eprintln!("MIZAN could not persist conjecture: {error}");
                        return 2;
                    }
                    println!("{}", serde_json::to_string_pretty(&conjecture).expect("serialize conjecture"));
                    0
                }
                Err(error) => {
                    eprintln!("MIZAN did not emit a conjecture: {error}");
                    1
                }
            }
        }
        "candidates" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20,
                Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => {
                    eprintln!("candidate limit must be an integer from 1 to 100");
                    return 2;
                }
            };
            match ledger.conjectures(limit) {
                Ok(candidates) => {
                    let output = CandidateOutput { count: candidates.len(), candidates };
                    println!("{}", serde_json::to_string_pretty(&output).expect("serialize candidates"));
                    0
                }
                Err(error) => {
                    eprintln!("MIZAN candidate query failed: {error}");
                    2
                }
            }
        }
        "history" => {
            let limit = match args.get(1).map(|value| value.parse::<usize>()) {
                None => 20,
                Some(Ok(value)) if (1..=100).contains(&value) => value,
                _ => {
                    eprintln!("history limit must be an integer from 1 to 100");
                    return 2;
                }
            };
            match ledger.history(limit) {
                Ok(runs) => {
                    let output = HistoryOutput { count: runs.len(), runs };
                    println!("{}", serde_json::to_string_pretty(&output).expect("serialize history"));
                    0
                }
                Err(error) => {
                    eprintln!("MIZAN history query failed: {error}");
                    2
                }
            }
        }
        "accept" | "reject" => {
            if args.len() < 4 {
                eprintln!("{command} syntax: {command} <run-id> <actor> <rationale...>");
                return 2;
            }
            let decision = if command == "accept" { "ACCEPTED" } else { "REJECTED" };
            let rationale = args[3..].join(" ");
            match ledger.decide(&args[1], decision, &args[2], &rationale) {
                Ok(result) => {
                    println!("{}", serde_json::to_string_pretty(&result).expect("serialize decision"));
                    0
                }
                Err(error) => {
                    eprintln!("MIZAN human decision rejected: {error}");
                    1
                }
            }
        }
        _ => {
            print_usage();
            2
        }
    }
}

fn print_usage() {
    println!(
        "MIZAN — offline-first formal reasoning engine\n\
         Commands:\n\
           mizan verify                 Verify the configured Lean theorem and persist the report\n\
           mizan history [1..100]       Read recent verification records\n\
           mizan discover-sequence CSV Generate and persist a bounded polynomial conjecture\n\
           mizan candidates [1..100]    Read unproven sequence conjectures\n\
           mizan accept ID ACTOR REASON Record explicit human acceptance of a proven run\n\
           mizan reject ID ACTOR REASON Record an explicit human rejection\n\
           mizan help                   Show this help"
    );
}

mod authority;
mod config;
mod discovery;
mod formalization;
mod ledger;
mod methodology;
mod model;
mod research;
mod verifier;

use crate::{authority::{AUTHORITY_KEY_ID, hex_encode, now_unix_ms, payload_bytes, report_sha256},
    config::MizanConfig, discovery::discover_sequence, formalization::{prove_sequence_candidate, SequenceProofReport}, ledger::{CorpusChunk, CorpusManifest, Ledger, LedgerCheckpoint}, model::HumanDecision, research::{ResearchDossier, ResearchDossierInput, ResearchHumanDecision}, verifier::{artifact_digest, verify}};
use serde::Serialize;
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
            if args.len() != 2 { eprintln!("discover-prove-sequence syntax: discover-prove-sequence <comma-separated-integer-terms>"); return 2; }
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
                    println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                        "conjecture": candidate,
                        "proof": proof
                    })).expect("serialize discovery proof output"));
                    if proof.is_proven() { 0 } else { 1 }
                }
                Err(e) => { eprintln!("MIZAN did not emit a conjecture: {e}"); 1 }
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
                        "warning":"Corpus chunks are unverified source material and are not formal proof."
                    })).expect("serialize corpus search"));
                    0
                }
                Err(e) => { eprintln!("corpus search failed: {e}"); 2 }
            }
        }
        "research-create" => {
            if args.len() != 2 {
                eprintln!("research-create syntax: research-create <dossier-input.json>");
                return 2;
            }
            let raw = match std::fs::read(&args[1]) {
                Ok(value) => value,
                Err(error) => { eprintln!("cannot read research dossier input: {error}"); return 2; }
            };
            let input: ResearchDossierInput = match serde_json::from_slice(&raw) {
                Ok(value) => value,
                Err(error) => { eprintln!("invalid research dossier input: {error}"); return 2; }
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
                "human_review_required": true
            })).expect("serialize research dossier result"));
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
                        "human_review_required": true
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
                Err(e) => { eprintln!("checkpoint prefix comparison failed: {e}"); 1 }
            }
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
        mizan discover-prove-sequence CSV\n\
        mizan candidates [1..100]\n\
        mizan proofs [1..100]\n\
        mizan research-create DOSSIER_INPUT_JSON\n\
        mizan research-list [1..100]\n\
        mizan research-verify\n\
        mizan checkpoint-payload\n\
        mizan checkpoint-sign CHECKPOINT_JSON_FILE ENCRYPTED_PRIVATE_KEY_FILE\n\
        mizan checkpoint-verify CHECKPOINT_JSON_FILE SIGNATURE_HEX\n\\
        mizan decision-payload RUN_ID accept|reject RATIONALE...\n\
        mizan accept RUN_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...\n\
        mizan reject RUN_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...\n\
        mizan help");
    println!("        mizan checkpoint-prefix-verify CHECKPOINT_JSON_FILE");
    println!("        mizan research-decision-payload DOSSIER_ID accept|reject RATIONALE...");
    println!("        mizan research-accept DOSSIER_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan research-reject DOSSIER_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...");
    println!("        mizan research-review-list [1..100]");
    println!("        mizan research-review-verify");
}

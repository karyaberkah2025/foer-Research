use crate::{capability_assurance::{evaluate_claim, AssuranceReport, AssuranceStatus, CapabilityClaim, HumanDisposition}, authority, discovery::SequenceConjecture, formalization::SequenceProofReport, model::{HumanDecision, VerificationReport}, research::{ResearchDossier, ResearchHumanDecision}};
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

pub struct Ledger { connection: Connection }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityAssuranceEntry {
    pub created_at_unix_ms: u64,
    pub previous_sha256: String,
    pub record_sha256: String,
    pub claim: CapabilityClaim,
    pub report: AssuranceReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityAssuranceDecision {
    pub record_sha256: String,
    pub report_sha256: String,
    pub decision: String,
    pub actor: String,
    pub rationale: String,
    pub created_at_unix_ms: u64,
    pub signature_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapabilityAssuranceDecisionEntry {
    pub previous_sha256: String,
    pub decision_sha256: String,
    pub decision: CapabilityAssuranceDecision,
}

#[derive(Serialize)]
struct CapabilityAssurancePayload<'a> {
    domain: &'static str,
    created_at_unix_ms: u64,
    claim: &'a CapabilityClaim,
    report: &'a AssuranceReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerCheckpoint {
    pub domain: String,
    pub schema_version: u32,
    pub created_at_unix_ms: u64,
    pub database_sha256: String,
    pub schema_objects: u64,
    pub schema_sha256: String,
    pub verification_runs: u64,
    pub verification_runs_sha256: String,
    pub conjectures: u64,
    pub conjectures_sha256: String,
    pub proof_reports: u64,
    pub proof_reports_sha256: String,
    pub human_decisions: u64,
    pub human_decisions_sha256: String,
    pub knowledge_sources: u64,
    pub knowledge_sources_sha256: String,
    pub knowledge_chunks: u64,
    pub knowledge_chunks_sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorpusManifest {
    pub source_id: String,
    pub scholar: String,
    pub methodology_module: String,
    pub work: String,
    pub domain: Vec<String>,
    pub language: String,
    pub source_url: String,
    pub license: String,
    pub source_sha256: String,
    pub page_count: u64,
    pub chunk_count: u64,
    pub evidence_type: String,
    pub epistemic_status: String,
    pub human_review_status: String,
    pub eligible_as_formal_proof: bool,
    pub ingested_at_utc: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorpusChunk {
    pub chunk_id: String,
    pub source_id: String,
    pub scholar: String,
    pub methodology_module: String,
    pub work: String,
    pub domain: Vec<String>,
    pub language: String,
    pub page_or_folio: String,
    pub chunk_index_on_page: u64,
    pub chunk_text: String,
    pub source_sha256: String,
    pub chunk_sha256: String,
    pub license: String,
    pub source_url: String,
    pub evidence_type: String,
    pub epistemic_status: String,
    pub human_review_status: String,
    pub eligible_as_formal_proof: bool,
    pub ingested_at_utc: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct KnowledgeSearchResult {
    pub chunk_id: String,
    pub scholar: String,
    pub methodology_module: String,
    pub work: String,
    pub page_or_folio: String,
    pub chunk_text: String,
    pub source_url: String,
    pub license: String,
    pub evidence_type: String,
    pub epistemic_status: String,
}

impl LedgerCheckpoint {
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| format!("cannot serialize ledger checkpoint: {e}"))
    }
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot create ledger directory: {e}"))?;
        }
        let connection = Connection::open(path).map_err(|e| format!("cannot open MIZAN ledger: {e}"))?;
        connection.execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS verification_runs (
                run_id TEXT PRIMARY KEY, created_at_unix_ms INTEGER NOT NULL,
                project TEXT NOT NULL, module_name TEXT NOT NULL, theorem_name TEXT NOT NULL,
                status TEXT NOT NULL, source_sha256 TEXT NOT NULL, report_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_verification_runs_created ON verification_runs(created_at_unix_ms DESC);
             CREATE TABLE IF NOT EXISTS sequence_conjectures (
                conjecture_id TEXT PRIMARY KEY, created_at_unix_ms INTEGER NOT NULL,
                status TEXT NOT NULL, method TEXT NOT NULL, conjecture_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_sequence_conjectures_created ON sequence_conjectures(created_at_unix_ms DESC);
             CREATE TRIGGER IF NOT EXISTS immutable_sequence_conjectures_update
             BEFORE UPDATE ON sequence_conjectures BEGIN SELECT RAISE(ABORT, 'sequence conjectures are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_sequence_conjectures_delete
             BEFORE DELETE ON sequence_conjectures BEGIN SELECT RAISE(ABORT, 'sequence conjectures are append-only'); END;
             CREATE TABLE IF NOT EXISTS sequence_proof_reports (
                proof_id TEXT PRIMARY KEY, conjecture_id TEXT NOT NULL REFERENCES sequence_conjectures(conjecture_id),
                created_at_unix_ms INTEGER NOT NULL, status TEXT NOT NULL, report_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_sequence_proof_reports_created ON sequence_proof_reports(created_at_unix_ms DESC);
             CREATE TABLE IF NOT EXISTS human_decisions (
                decision_id INTEGER PRIMARY KEY AUTOINCREMENT,
                run_id TEXT NOT NULL REFERENCES verification_runs(run_id),
                decision TEXT NOT NULL CHECK(decision IN ('ACCEPTED', 'REJECTED')),
                actor TEXT NOT NULL, rationale TEXT NOT NULL, created_at_unix_ms INTEGER NOT NULL,
                source_sha256 TEXT NOT NULL DEFAULT '', statement_sha256 TEXT NOT NULL DEFAULT '', report_sha256 TEXT NOT NULL DEFAULT '',
                signature_hex TEXT NOT NULL DEFAULT 'LEGACY_UNSIGNED', UNIQUE(run_id)
             );
             CREATE TRIGGER IF NOT EXISTS immutable_verification_runs_update
             BEFORE UPDATE ON verification_runs BEGIN SELECT RAISE(ABORT, 'verification runs are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_verification_runs_delete
             BEFORE DELETE ON verification_runs BEGIN SELECT RAISE(ABORT, 'verification runs are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_sequence_proof_reports_update
             BEFORE UPDATE ON sequence_proof_reports BEGIN SELECT RAISE(ABORT, 'sequence proof reports are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_sequence_proof_reports_delete
             BEFORE DELETE ON sequence_proof_reports BEGIN SELECT RAISE(ABORT, 'sequence proof reports are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_human_decisions_update
             BEFORE UPDATE ON human_decisions BEGIN SELECT RAISE(ABORT, 'human decisions are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_human_decisions_delete
             BEFORE DELETE ON human_decisions BEGIN SELECT RAISE(ABORT, 'human decisions are append-only'); END;
             CREATE TABLE IF NOT EXISTS knowledge_sources (
                source_id TEXT NOT NULL, source_sha256 TEXT NOT NULL, scholar TEXT NOT NULL,
                methodology_module TEXT NOT NULL, work TEXT NOT NULL, source_url TEXT NOT NULL,
                license TEXT NOT NULL, evidence_type TEXT NOT NULL, epistemic_status TEXT NOT NULL,
                human_review_status TEXT NOT NULL, page_count INTEGER NOT NULL, chunk_count INTEGER NOT NULL,
                ingested_at_utc TEXT NOT NULL, PRIMARY KEY(source_id, source_sha256)
             );
             CREATE INDEX IF NOT EXISTS idx_knowledge_sources_module ON knowledge_sources(methodology_module, scholar);
             CREATE TABLE IF NOT EXISTS knowledge_chunks (
                chunk_id TEXT PRIMARY KEY, source_id TEXT NOT NULL, source_sha256 TEXT NOT NULL,
                scholar TEXT NOT NULL, methodology_module TEXT NOT NULL, work TEXT NOT NULL,
                domain_json TEXT NOT NULL, language TEXT NOT NULL, page_or_folio TEXT NOT NULL,
                chunk_index_on_page INTEGER NOT NULL, chunk_text TEXT NOT NULL, chunk_sha256 TEXT NOT NULL,
                license TEXT NOT NULL, source_url TEXT NOT NULL, evidence_type TEXT NOT NULL,
                epistemic_status TEXT NOT NULL, human_review_status TEXT NOT NULL,
                eligible_as_formal_proof INTEGER NOT NULL CHECK(eligible_as_formal_proof = 0),
                ingested_at_utc TEXT NOT NULL,
                FOREIGN KEY(source_id, source_sha256) REFERENCES knowledge_sources(source_id, source_sha256)
             );
             CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_module ON knowledge_chunks(methodology_module, scholar);
             CREATE INDEX IF NOT EXISTS idx_knowledge_chunks_source ON knowledge_chunks(source_id, source_sha256);
             CREATE TRIGGER IF NOT EXISTS immutable_knowledge_sources_update
             BEFORE UPDATE ON knowledge_sources BEGIN SELECT RAISE(ABORT, 'knowledge sources are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_knowledge_sources_delete
             BEFORE DELETE ON knowledge_sources BEGIN SELECT RAISE(ABORT, 'knowledge sources are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_knowledge_chunks_update
             BEFORE UPDATE ON knowledge_chunks BEGIN SELECT RAISE(ABORT, 'knowledge chunks are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_knowledge_chunks_delete
             BEFORE DELETE ON knowledge_chunks BEGIN SELECT RAISE(ABORT, 'knowledge chunks are append-only'); END;
             CREATE TABLE IF NOT EXISTS research_dossiers (
                dossier_id TEXT PRIMARY KEY, created_at_unix_ms INTEGER NOT NULL,
                previous_sha256 TEXT NOT NULL, record_sha256 TEXT NOT NULL UNIQUE,
                dossier_json TEXT NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS immutable_research_dossiers_update
             BEFORE UPDATE ON research_dossiers BEGIN SELECT RAISE(ABORT, 'research dossiers are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_research_dossiers_delete
             BEFORE DELETE ON research_dossiers BEGIN SELECT RAISE(ABORT, 'research dossiers are append-only'); END;
             CREATE TABLE IF NOT EXISTS research_dossier_decisions (
                decision_id INTEGER PRIMARY KEY AUTOINCREMENT,
                dossier_id TEXT NOT NULL UNIQUE REFERENCES research_dossiers(dossier_id),
                previous_sha256 TEXT NOT NULL, record_sha256 TEXT NOT NULL UNIQUE,
                decision_json TEXT NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS immutable_research_dossier_decisions_update
             BEFORE UPDATE ON research_dossier_decisions BEGIN SELECT RAISE(ABORT, 'research dossier decisions are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_research_dossier_decisions_delete
             BEFORE DELETE ON research_dossier_decisions BEGIN SELECT RAISE(ABORT, 'research dossier decisions are append-only'); END;
             CREATE TABLE IF NOT EXISTS capability_assurance_records (
                record_id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at_unix_ms INTEGER NOT NULL,
                previous_sha256 TEXT NOT NULL,
                record_sha256 TEXT NOT NULL UNIQUE,
                claim_json TEXT NOT NULL,
                report_json TEXT NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_update
             BEFORE UPDATE ON capability_assurance_records BEGIN SELECT RAISE(ABORT, 'capability assurance records are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_delete
             BEFORE DELETE ON capability_assurance_records BEGIN SELECT RAISE(ABORT, 'capability assurance records are append-only'); END;
             CREATE TABLE IF NOT EXISTS capability_assurance_artifacts (
                record_sha256 TEXT PRIMARY KEY REFERENCES capability_assurance_records(record_sha256),
                artifact_path TEXT NOT NULL,
                artifact_sha256 TEXT NOT NULL UNIQUE,
                created_at_unix_ms INTEGER NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_artifacts_update
             BEFORE UPDATE ON capability_assurance_artifacts BEGIN SELECT RAISE(ABORT, 'capability assurance artifact bindings are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_artifacts_delete
             BEFORE DELETE ON capability_assurance_artifacts BEGIN SELECT RAISE(ABORT, 'capability assurance artifact bindings are append-only'); END;
             CREATE TABLE IF NOT EXISTS capability_assurance_decisions (
                decision_id INTEGER PRIMARY KEY AUTOINCREMENT,
                record_sha256 TEXT NOT NULL UNIQUE REFERENCES capability_assurance_records(record_sha256),
                previous_sha256 TEXT NOT NULL,
                decision_sha256 TEXT NOT NULL UNIQUE,
                decision_json TEXT NOT NULL
             );
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_decisions_update
             BEFORE UPDATE ON capability_assurance_decisions BEGIN SELECT RAISE(ABORT, 'capability assurance decisions are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_capability_assurance_decisions_delete
             BEFORE DELETE ON capability_assurance_decisions BEGIN SELECT RAISE(ABORT, 'capability assurance decisions are append-only'); END;
             CREATE TABLE IF NOT EXISTS clinical_etd_panel_decisions (
                decision_row_id INTEGER PRIMARY KEY AUTOINCREMENT,
                decision_id TEXT NOT NULL UNIQUE,
                workspace_id TEXT NOT NULL,
                registry_epoch INTEGER NOT NULL CHECK(registry_epoch > 0),
                registry_sha256 TEXT NOT NULL,
                created_at_unix_ms INTEGER NOT NULL,
                previous_sha256 TEXT NOT NULL,
                chain_sha256 TEXT NOT NULL UNIQUE,
                record_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_clinical_etd_panel_decisions_created
             ON clinical_etd_panel_decisions(created_at_unix_ms DESC);
             CREATE TRIGGER IF NOT EXISTS immutable_clinical_etd_panel_decisions_update
             BEFORE UPDATE ON clinical_etd_panel_decisions BEGIN SELECT RAISE(ABORT, 'signed EtD panel decisions are append-only'); END;
             CREATE TRIGGER IF NOT EXISTS immutable_clinical_etd_panel_decisions_delete
             BEFORE DELETE ON clinical_etd_panel_decisions BEGIN SELECT RAISE(ABORT, 'signed EtD panel decisions are append-only'); END;"
        ).map_err(|e| format!("cannot initialize MIZAN ledger: {e}"))?;
        ensure_column(&connection, "human_decisions", "source_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "statement_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "report_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "signature_hex", "TEXT NOT NULL DEFAULT 'LEGACY_UNSIGNED'")?;
        Ok(Self { connection })
    }

    pub fn checkpoint(&self) -> Result<LedgerCheckpoint, String> {
        let tables = checkpoint_queries();
        let mut root = Sha256::new();
        let mut counts = [0_u64; 7];
        let mut digests = [String::new(), String::new(), String::new(), String::new(), String::new(), String::new(), String::new()];
        for (index, (name, sql)) in tables.iter().enumerate() {
            let (count, digest) = digest_query(&self.connection, name, sql)?;
            counts[index] = count;
            digests[index] = digest.clone();
            root.update(name.as_bytes());
            root.update([0]);
            root.update(count.to_be_bytes());
            root.update(digest.as_bytes());
        }
        Ok(LedgerCheckpoint {
            domain: "MIZAN-LEDGER-CHECKPOINT-v3".into(), schema_version: 3,
            created_at_unix_ms: authority::now_unix_ms(),
            database_sha256: format!("{:x}", root.finalize()),
            schema_objects: counts[0], schema_sha256: digests[0].clone(),
            verification_runs: counts[1], verification_runs_sha256: digests[1].clone(),
            conjectures: counts[2], conjectures_sha256: digests[2].clone(),
            proof_reports: counts[3], proof_reports_sha256: digests[3].clone(),
            human_decisions: counts[4], human_decisions_sha256: digests[4].clone(),
            knowledge_sources: counts[5], knowledge_sources_sha256: digests[5].clone(),
            knowledge_chunks: counts[6], knowledge_chunks_sha256: digests[6].clone(),
        })
    }

    pub fn matches_checkpoint(&self, checkpoint: &LedgerCheckpoint) -> Result<bool, String> {
        validate_checkpoint_v3(checkpoint)?;
        let current = self.checkpoint()?;
        Ok(current.database_sha256 == checkpoint.database_sha256
            && current.schema_objects == checkpoint.schema_objects
            && current.schema_sha256 == checkpoint.schema_sha256
            && current.verification_runs == checkpoint.verification_runs
            && current.verification_runs_sha256 == checkpoint.verification_runs_sha256
            && current.conjectures == checkpoint.conjectures
            && current.conjectures_sha256 == checkpoint.conjectures_sha256
            && current.proof_reports == checkpoint.proof_reports
            && current.proof_reports_sha256 == checkpoint.proof_reports_sha256
            && current.human_decisions == checkpoint.human_decisions
            && current.human_decisions_sha256 == checkpoint.human_decisions_sha256
            && current.knowledge_sources == checkpoint.knowledge_sources
            && current.knowledge_sources_sha256 == checkpoint.knowledge_sources_sha256
            && current.knowledge_chunks == checkpoint.knowledge_chunks
            && current.knowledge_chunks_sha256 == checkpoint.knowledge_chunks_sha256)
    }

    /// True only when the current ledger is an append-only extension of the signed checkpoint.
    /// Schema must remain identical; existing rows are hashed in insertion order and must match.
    pub fn matches_checkpoint_prefix(&self, checkpoint: &LedgerCheckpoint) -> Result<bool, String> {
        validate_checkpoint_v3(checkpoint)?;
        let tables = checkpoint_queries();
        let expected_counts = [checkpoint.schema_objects, checkpoint.verification_runs,
            checkpoint.conjectures, checkpoint.proof_reports, checkpoint.human_decisions,
            checkpoint.knowledge_sources, checkpoint.knowledge_chunks];
        let expected_digests = [&checkpoint.schema_sha256, &checkpoint.verification_runs_sha256,
            &checkpoint.conjectures_sha256, &checkpoint.proof_reports_sha256,
            &checkpoint.human_decisions_sha256, &checkpoint.knowledge_sources_sha256,
            &checkpoint.knowledge_chunks_sha256];
        for (index, (name, sql)) in tables.iter().enumerate() {
            let (count, digest) = if index == 0 {
                digest_query(&self.connection, name, sql)?
            } else {
                digest_query_limit(&self.connection, name, sql, expected_counts[index])?
            };
            if count < expected_counts[index] || digest.as_str() != expected_digests[index].as_str() {
                return Ok(false);
            }
            if index == 0 && count != expected_counts[index] {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Append a technical evaluation. This ingestion path cannot grant human approval.
    pub fn record_capability_assurance(&mut self, claim: &CapabilityClaim) -> Result<(String, AssuranceReport), String> {
        self.record_capability_assurance_internal(claim, None)
    }

    /// Atomically append the assurance record and its published-artifact binding
    /// in one SQLite transaction. The filesystem artifact is published first.
    pub fn record_capability_assurance_with_artifact(
        &mut self, claim: &CapabilityClaim, artifact_path: &str, artifact_sha256: &str
    ) -> Result<(String, AssuranceReport), String> {
        if artifact_path.trim().is_empty() || artifact_sha256.len() != 64
            || !artifact_sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("artifact binding requires a path and 64-character SHA-256 digest".into());
        }
        if !claim.evidence.iter().any(|evidence| evidence.artifact_sha256.as_deref() == Some(artifact_sha256)) {
            return Err("artifact digest must be bound by at least one evidence record in the capability claim".into());
        }
        self.record_capability_assurance_internal(claim, Some((artifact_path, artifact_sha256)))
    }

    fn record_capability_assurance_internal(
        &mut self, claim: &CapabilityClaim, artifact: Option<(&str, &str)>
    ) -> Result<(String, AssuranceReport), String> {
        if claim.human_disposition != HumanDisposition::Pending {
            return Err("assurance ingestion only accepts PENDING human disposition".into());
        }
        let report = evaluate_claim(claim);
        let created_at_unix_ms = authority::now_unix_ms();
        let tx = self.connection.transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("cannot begin capability assurance append transaction: {e}"))?;
        let previous: Option<String> = tx.query_row(
            "SELECT record_sha256 FROM capability_assurance_records ORDER BY record_id DESC LIMIT 1",
            [], |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read capability assurance chain head: {e}"))?;
        let previous_sha256 = previous.unwrap_or_else(|| "0".repeat(64));
        let payload = CapabilityAssurancePayload {
            domain: "MIZAN-CAPABILITY-ASSURANCE-CHAIN-v1", created_at_unix_ms, claim, report: &report,
        };
        let payload_json = serde_json::to_string(&payload)
            .map_err(|e| format!("cannot serialize capability assurance payload: {e}"))?;
        let mut hasher = Sha256::new();
        hasher.update(b"MIZAN-CAPABILITY-ASSURANCE-CHAIN-v1\0");
        hasher.update(previous_sha256.as_bytes());
        hasher.update([0]);
        hasher.update(payload_json.as_bytes());
        let record_sha256 = format!("{:x}", hasher.finalize());
        let claim_json = serde_json::to_string(claim).map_err(|e| format!("cannot serialize capability claim: {e}"))?;
        let report_json = serde_json::to_string(&report).map_err(|e| format!("cannot serialize assurance report: {e}"))?;
        tx.execute(
            "INSERT INTO capability_assurance_records
             (created_at_unix_ms, previous_sha256, record_sha256, claim_json, report_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![created_at_unix_ms as i64, previous_sha256, record_sha256, claim_json, report_json]
        ).map_err(|e| format!("cannot append capability assurance record: {e}"))?;
        if let Some((path, digest)) = artifact {
            tx.execute(
                "INSERT INTO capability_assurance_artifacts (record_sha256, artifact_path, artifact_sha256, created_at_unix_ms)
                 VALUES (?1, ?2, ?3, ?4)",
                params![record_sha256, path, digest, created_at_unix_ms as i64]
            ).map_err(|e| format!("cannot bind published artifact to assurance record: {e}"))?;
        }
        tx.commit().map_err(|e| format!("cannot commit capability assurance record and artifact binding: {e}"))?;
        Ok((record_sha256, report))
    }

    /// Resolve an artifact digest after an ambiguous SQLite commit result.
    pub fn capability_assurance_artifact_by_digest(&self, artifact_sha256: &str) -> Result<Option<(String, String)>, String> {
        self.connection.query_row(
            "SELECT record_sha256, artifact_path FROM capability_assurance_artifacts WHERE artifact_sha256 = ?1",
            params![artifact_sha256], |row| Ok((row.get(0)?, row.get(1)?))
        ).optional().map_err(|e| format!("cannot reconcile artifact/assurance publication: {e}"))
    }

    pub fn capability_assurance_history(&self, limit: usize) -> Result<Vec<CapabilityAssuranceEntry>, String> {
        if !(1..=100).contains(&limit) { return Err("capability assurance history limit must be 1..100".into()); }
        let mut statement = self.connection.prepare(
            "SELECT created_at_unix_ms, previous_sha256, record_sha256, claim_json, report_json
             FROM capability_assurance_records ORDER BY record_id DESC LIMIT ?1"
        ).map_err(|e| format!("cannot prepare capability assurance history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| Ok((
            row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
            row.get::<_, String>(3)?, row.get::<_, String>(4)?
        ))).map_err(|e| format!("cannot query capability assurance history: {e}"))?;
        rows.map(|row| {
            let (created, previous, digest, claim_json, report_json) = row.map_err(|e| e.to_string())?;
            Ok(CapabilityAssuranceEntry {
                created_at_unix_ms: created as u64, previous_sha256: previous, record_sha256: digest,
                claim: serde_json::from_str(&claim_json).map_err(|e| format!("stored claim is invalid: {e}"))?,
                report: serde_json::from_str(&report_json).map_err(|e| format!("stored report is invalid: {e}"))?,
            })
        }).collect()
    }

    pub fn verify_capability_assurance_chain(&self) -> Result<u64, String> {
        let mut statement = self.connection.prepare(
            "SELECT created_at_unix_ms, previous_sha256, record_sha256, claim_json, report_json
             FROM capability_assurance_records ORDER BY record_id"
        ).map_err(|e| format!("cannot prepare capability assurance integrity scan: {e}"))?;
        let mut rows = statement.query([]).map_err(|e| format!("cannot scan capability assurance chain: {e}"))?;
        let mut expected_previous = "0".repeat(64);
        let mut count = 0_u64;
        while let Some(row) = rows.next().map_err(|e| format!("cannot read capability assurance chain: {e}"))? {
            let created: i64 = row.get(0).map_err(|e| e.to_string())?;
            let previous: String = row.get(1).map_err(|e| e.to_string())?;
            let digest: String = row.get(2).map_err(|e| e.to_string())?;
            let claim_json: String = row.get(3).map_err(|e| e.to_string())?;
            let report_json: String = row.get(4).map_err(|e| e.to_string())?;
            if previous != expected_previous { return Err(format!("assurance chain predecessor mismatch at record {count}")); }
            let claim: CapabilityClaim = serde_json::from_str(&claim_json)
                .map_err(|e| format!("capability claim {count} cannot be decoded: {e}"))?;
            let report: AssuranceReport = serde_json::from_str(&report_json)
                .map_err(|e| format!("assurance report {count} cannot be decoded: {e}"))?;
            if claim.human_disposition != HumanDisposition::Pending || report != evaluate_claim(&claim) {
                return Err(format!("assurance report or human-authority boundary invalid at record {count}"));
            }
            let payload = CapabilityAssurancePayload {
                domain: "MIZAN-CAPABILITY-ASSURANCE-CHAIN-v1",
                created_at_unix_ms: created as u64, claim: &claim, report: &report,
            };
            let payload_json = serde_json::to_string(&payload)
                .map_err(|e| format!("cannot serialize assurance verification payload: {e}"))?;
            let mut hasher = Sha256::new();
            hasher.update(b"MIZAN-CAPABILITY-ASSURANCE-CHAIN-v1\0");
            hasher.update(previous.as_bytes());
            hasher.update([0]);
            hasher.update(payload_json.as_bytes());
            let calculated = format!("{:x}", hasher.finalize());
            if calculated != digest { return Err(format!("assurance record digest mismatch at record {count}")); }
            expected_previous = digest;
            count += 1;
        }
        Ok(count)
    }

    pub fn capability_assurance_entry_by_digest(&self, record_sha256: &str) -> Result<CapabilityAssuranceEntry, String> {
        if !is_sha256_hex(record_sha256) {
            return Err("record SHA-256 must be 64 hexadecimal characters".into());
        }
        self.connection.query_row(
            "SELECT created_at_unix_ms, previous_sha256, record_sha256, claim_json, report_json
             FROM capability_assurance_records WHERE record_sha256=?1",
            [record_sha256],
            |row| Ok((
                row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?,
                row.get::<_, String>(3)?, row.get::<_, String>(4)?
            ))
        ).optional().map_err(|e| format!("cannot read capability assurance record: {e}"))?
            .ok_or_else(|| format!("capability assurance record not found: {record_sha256}"))
            .and_then(|(created, previous, digest, claim_json, report_json)| Ok(CapabilityAssuranceEntry {
                created_at_unix_ms: created as u64,
                previous_sha256: previous,
                record_sha256: digest,
                claim: serde_json::from_str(&claim_json).map_err(|e| format!("stored capability claim is invalid: {e}"))?,
                report: serde_json::from_str(&report_json).map_err(|e| format!("stored capability report is invalid: {e}"))?,
            }))
    }

    pub fn record_capability_assurance_decision_signed(
        &mut self,
        decision: &CapabilityAssuranceDecision,
        public_key_pem: &str,
    ) -> Result<String, String> {
        if decision.actor != authority::AUTHORITY_KEY_ID {
            return Err("decision actor must match the configured authority key ID".into());
        }
        if decision.rationale.trim().is_empty() {
            return Err("human decision rationale is mandatory".into());
        }
        if !matches!(decision.decision.as_str(), "ACCEPTED" | "REJECTED") {
            return Err("human decision must be ACCEPTED or REJECTED".into());
        }
        let entry = self.capability_assurance_entry_by_digest(&decision.record_sha256)?;
        if entry.claim.human_disposition != HumanDisposition::Pending {
            return Err("assurance record is not awaiting its first human decision".into());
        }
        let report_bytes = serde_json::to_vec(&entry.report)
            .map_err(|e| format!("cannot serialize assurance report digest: {e}"))?;
        let expected_report_sha256 = format!("{:x}", Sha256::digest(report_bytes));
        if decision.report_sha256 != expected_report_sha256 {
            return Err("decision report digest does not match the stored assurance report".into());
        }
        if decision.decision == "ACCEPTED" && entry.report.status != AssuranceStatus::Pass {
            return Err("ACCEPTED is permitted only when technical assurance status is PASS".into());
        }
        let payload = authority::capability_assurance_decision_payload_bytes(
            &decision.record_sha256, &decision.report_sha256, &decision.decision,
            &decision.rationale, decision.created_at_unix_ms
        )?;
        authority::verify_signature_with_key(&payload, &decision.signature_hex, public_key_pem)?;

        let tx = self.connection.transaction()
            .map_err(|e| format!("cannot begin capability assurance decision transaction: {e}"))?;
        let current: Option<(String, String)> = tx.query_row(
            "SELECT claim_json, report_json FROM capability_assurance_records WHERE record_sha256=?1",
            [&decision.record_sha256],
            |row| Ok((row.get(0)?, row.get(1)?))
        ).optional().map_err(|e| format!("cannot reload capability assurance record: {e}"))?;
        let (claim_json, report_json) = current
            .ok_or_else(|| "capability assurance record disappeared before decision commit".to_string())?;
        let claim: CapabilityClaim = serde_json::from_str(&claim_json)
            .map_err(|e| format!("stored capability claim is invalid: {e}"))?;
        let report: AssuranceReport = serde_json::from_str(&report_json)
            .map_err(|e| format!("stored capability report is invalid: {e}"))?;
        if claim.human_disposition != HumanDisposition::Pending || report != evaluate_claim(&claim) {
            return Err("capability assurance record changed or violates the pending-human-review boundary".into());
        }
        let current_report_sha256 = format!("{:x}", Sha256::digest(report_json.as_bytes()));
        if current_report_sha256 != decision.report_sha256 {
            return Err("stored assurance report changed before decision commit".into());
        }
        if decision.decision == "ACCEPTED" && report.status != AssuranceStatus::Pass {
            return Err("ACCEPTED is permitted only when technical assurance status is PASS".into());
        }
        let previous: Option<String> = tx.query_row(
            "SELECT decision_sha256 FROM capability_assurance_decisions ORDER BY decision_id DESC LIMIT 1",
            [], |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read capability assurance decision chain head: {e}"))?;
        let previous_sha256 = previous.unwrap_or_else(|| "0".repeat(64));
        let decision_json = serde_json::to_string(decision)
            .map_err(|e| format!("cannot serialize capability assurance decision: {e}"))?;
        let mut hasher = Sha256::new();
        hasher.update(b"MIZAN-CAPABILITY-HUMAN-REVIEW-CHAIN-v1");
        hasher.update([0]);
        hasher.update(previous_sha256.as_bytes());
        hasher.update([0]);
        hasher.update(decision_json.as_bytes());
        let decision_sha256 = format!("{:x}", hasher.finalize());
        tx.execute(
            "INSERT INTO capability_assurance_decisions (record_sha256, previous_sha256, decision_sha256, decision_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![decision.record_sha256, previous_sha256, decision_sha256, decision_json]
        ).map_err(|e| format!("signed capability assurance decision was not recorded: {e}"))?;
        tx.commit().map_err(|e| format!("cannot commit capability assurance decision: {e}"))?;
        Ok(decision_sha256)
    }

    pub fn capability_assurance_decisions(&self, limit: usize) -> Result<Vec<CapabilityAssuranceDecisionEntry>, String> {
        if !(1..=100).contains(&limit) {
            return Err("capability assurance decision history limit must be 1..100".into());
        }
        let mut statement = self.connection.prepare(
            "SELECT previous_sha256, decision_sha256, decision_json
             FROM capability_assurance_decisions ORDER BY decision_id DESC LIMIT ?1"
        ).map_err(|e| format!("cannot prepare capability assurance decision history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| Ok((
            row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?
        ))).map_err(|e| format!("cannot query capability assurance decision history: {e}"))?;
        rows.map(|row| {
            let (previous_sha256, decision_sha256, decision_json) = row.map_err(|e| e.to_string())?;
            Ok(CapabilityAssuranceDecisionEntry {
                previous_sha256,
                decision_sha256,
                decision: serde_json::from_str(&decision_json)
                    .map_err(|e| format!("stored capability assurance decision is invalid: {e}"))?,
            })
        }).collect()
    }

    pub fn verify_capability_assurance_decision_chain(&self, public_key_pem: &str) -> Result<u64, String> {
        self.verify_capability_assurance_chain()?;
        let mut statement = self.connection.prepare(
            "SELECT previous_sha256, decision_sha256, decision_json
             FROM capability_assurance_decisions ORDER BY decision_id"
        ).map_err(|e| format!("cannot prepare capability assurance decision integrity scan: {e}"))?;
        let mut rows = statement.query([]).map_err(|e| format!("cannot scan capability assurance decisions: {e}"))?;
        let mut expected_previous = "0".repeat(64);
        let mut count = 0_u64;
        while let Some(row) = rows.next().map_err(|e| format!("cannot read capability assurance decision chain: {e}"))? {
            let previous: String = row.get(0).map_err(|e| e.to_string())?;
            let digest: String = row.get(1).map_err(|e| e.to_string())?;
            let decision_json: String = row.get(2).map_err(|e| e.to_string())?;
            if previous != expected_previous {
                return Err(format!("capability assurance decision predecessor mismatch at record {count}"));
            }
            let decision: CapabilityAssuranceDecision = serde_json::from_str(&decision_json)
                .map_err(|e| format!("capability assurance decision {count} cannot be decoded: {e}"))?;
            if decision.actor != authority::AUTHORITY_KEY_ID || decision.rationale.trim().is_empty()
                || !matches!(decision.decision.as_str(), "ACCEPTED" | "REJECTED") {
                return Err(format!("capability assurance decision identity or disposition invalid at record {count}"));
            }
            let entry = self.capability_assurance_entry_by_digest(&decision.record_sha256)?;
            if entry.claim.human_disposition != HumanDisposition::Pending {
                return Err(format!("capability assurance decision target is not pending at record {count}"));
            }
            let report_json = serde_json::to_string(&entry.report)
                .map_err(|e| format!("cannot serialize capability report for verification: {e}"))?;
            let report_sha256 = format!("{:x}", Sha256::digest(report_json.as_bytes()));
            if report_sha256 != decision.report_sha256 {
                return Err(format!("capability assurance decision report binding mismatch at record {count}"));
            }
            if decision.decision == "ACCEPTED" && entry.report.status != AssuranceStatus::Pass {
                return Err(format!("non-PASS capability assurance record was accepted at record {count}"));
            }
            let payload = authority::capability_assurance_decision_payload_bytes(
                &decision.record_sha256, &decision.report_sha256, &decision.decision,
                &decision.rationale, decision.created_at_unix_ms
            )?;
            authority::verify_signature_with_key(&payload, &decision.signature_hex, public_key_pem)?;
                let mut hasher = Sha256::new();
            hasher.update(b"MIZAN-CAPABILITY-HUMAN-REVIEW-CHAIN-v1");
            hasher.update([0]);
            hasher.update(previous.as_bytes());
            hasher.update([0]);
            hasher.update(decision_json.as_bytes());
            let calculated = format!("{:x}", hasher.finalize());
            if calculated != digest {
                return Err(format!("capability assurance decision content digest mismatch at record {count}"));
            }
            expected_previous = digest;
            count += 1;
        }
        Ok(count)
    }

    pub fn import_knowledge(&mut self, manifest: &CorpusManifest, chunks: &[CorpusChunk]) -> Result<usize, String> {
        let expected_module = methodology_module_for_scholar(&manifest.scholar)
            .ok_or_else(|| "unrecognized scholar; corpus import refused".to_string())?;
        if manifest.methodology_module != expected_module {
            return Err("scholar-to-methodology module mapping mismatch".into());
        }
        if !["CC0-1.0", "PUBLIC-DOMAIN", "PUBLIC-DOMAIN-MARK-1.0"].contains(&manifest.license.as_str()) {
            return Err("corpus license is not approved for commercial-use ingestion".into());
        }
        if manifest.source_id.trim().is_empty() || manifest.work.trim().is_empty()
            || manifest.source_url.trim().is_empty() || !manifest.source_url.starts_with("https://")
            || manifest.domain.is_empty() || manifest.language.trim().is_empty()
        {
            return Err("corpus source metadata is incomplete".into());
        }
        if !is_sha256_hex(&manifest.source_sha256) {
            return Err("source_sha256 must be a 64-character hexadecimal digest".into());
        }
        if manifest.page_count == 0 || manifest.chunk_count == 0 || chunks.len() as u64 != manifest.chunk_count {
            return Err("manifest page/chunk counts do not match imported chunk data".into());
        }
        if manifest.epistemic_status != "INGESTED_UNVERIFIED"
            || manifest.human_review_status != "PENDING_SCHOLAR_COLLATION"
            || manifest.eligible_as_formal_proof
        {
            return Err("unreviewed corpus data must remain INGESTED_UNVERIFIED and ineligible as formal proof".into());
        }
        if !["TRANSCRIPTION_UNVERIFIED", "OCR_UNVERIFIED"].contains(&manifest.evidence_type.as_str()) {
            return Err("unsupported corpus evidence type".into());
        }

        let tx = self.connection.transaction().map_err(|e| format!("cannot begin corpus import transaction: {e}"))?;
        tx.execute(
            "INSERT OR IGNORE INTO knowledge_sources
             (source_id, source_sha256, scholar, methodology_module, work, source_url, license, evidence_type,
              epistemic_status, human_review_status, page_count, chunk_count, ingested_at_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![manifest.source_id, manifest.source_sha256, manifest.scholar, manifest.methodology_module,
                manifest.work, manifest.source_url, manifest.license, manifest.evidence_type,
                manifest.epistemic_status, manifest.human_review_status, manifest.page_count as i64,
                manifest.chunk_count as i64, manifest.ingested_at_utc]
        ).map_err(|e| format!("cannot persist corpus source metadata: {e}"))?;
        let existing: (String, String, String, String, String, String, String, i64, i64) = tx.query_row(
            "SELECT scholar, methodology_module, work, source_url, license, evidence_type,
                    epistemic_status, page_count, chunk_count
             FROM knowledge_sources WHERE source_id=?1 AND source_sha256=?2",
            params![manifest.source_id, manifest.source_sha256],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?,
                     row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?))
        ).map_err(|e| format!("cannot verify persisted corpus source metadata: {e}"))?;
        if existing != (manifest.scholar.clone(), manifest.methodology_module.clone(), manifest.work.clone(),
            manifest.source_url.clone(), manifest.license.clone(), manifest.evidence_type.clone(),
            manifest.epistemic_status.clone(), manifest.page_count as i64, manifest.chunk_count as i64)
        {
            return Err("source_id/source_sha256 already exists with conflicting metadata".into());
        }

        let mut inserted = 0_usize;
        for chunk in chunks {
            if chunk.source_id != manifest.source_id || chunk.source_sha256 != manifest.source_sha256
                || chunk.scholar != manifest.scholar || chunk.methodology_module != manifest.methodology_module
                || chunk.work != manifest.work || chunk.domain != manifest.domain || chunk.language != manifest.language
                || chunk.license != manifest.license || chunk.source_url != manifest.source_url
                || chunk.evidence_type != manifest.evidence_type
                || chunk.epistemic_status != "INGESTED_UNVERIFIED"
                || chunk.human_review_status != "PENDING_SCHOLAR_COLLATION"
                || chunk.eligible_as_formal_proof
            {
                return Err("corpus chunk provenance or epistemic status differs from its manifest".into());
            }
            if chunk.chunk_text.trim().is_empty() || chunk.page_or_folio.trim().is_empty()
                || !is_sha256_hex(&chunk.chunk_id) || !is_sha256_hex(&chunk.chunk_sha256)
                || sha256_hex(chunk.chunk_text.as_bytes()) != chunk.chunk_sha256
            {
                return Err("corpus chunk hash, page provenance, or text is invalid".into());
            }
            let domain_json = serde_json::to_string(&chunk.domain)
                .map_err(|e| format!("cannot serialize corpus domain tags: {e}"))?;
            let changed = tx.execute(
                "INSERT OR IGNORE INTO knowledge_chunks
                 (chunk_id, source_id, source_sha256, scholar, methodology_module, work, domain_json, language,
                  page_or_folio, chunk_index_on_page, chunk_text, chunk_sha256, license, source_url, evidence_type,
                  epistemic_status, human_review_status, eligible_as_formal_proof, ingested_at_utc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, 0, ?18)",
                params![chunk.chunk_id, chunk.source_id, chunk.source_sha256, chunk.scholar, chunk.methodology_module,
                    chunk.work, domain_json, chunk.language, chunk.page_or_folio, chunk.chunk_index_on_page as i64,
                    chunk.chunk_text, chunk.chunk_sha256, chunk.license, chunk.source_url, chunk.evidence_type,
                    chunk.epistemic_status, chunk.human_review_status, chunk.ingested_at_utc]
            ).map_err(|e| format!("cannot persist corpus chunk: {e}"))?;
            if changed == 0 {
                let existing_hash: String = tx.query_row(
                    "SELECT chunk_sha256 FROM knowledge_chunks WHERE chunk_id=?1",
                    [&chunk.chunk_id], |row| row.get(0)
                ).map_err(|e| format!("cannot verify existing corpus chunk: {e}"))?;
                if existing_hash != chunk.chunk_sha256 {
                    return Err("chunk_id collision with different content hash".into());
                }
            } else {
                inserted += changed;
            }
        }
        tx.commit().map_err(|e| format!("cannot commit corpus import transaction: {e}"))?;
        Ok(inserted)
    }

    pub fn search_knowledge(&self, query: &str, limit: usize) -> Result<Vec<KnowledgeSearchResult>, String> {
        if query.trim().is_empty() || !(1..=100).contains(&limit) {
            return Err("corpus-search requires a non-empty query and limit from 1 to 100".into());
        }
        let pattern = format!("%{}%", query.trim());
        let mut statement = self.connection.prepare(
            "SELECT chunk_id, scholar, methodology_module, work, page_or_folio, chunk_text,
                    source_url, license, evidence_type, epistemic_status
             FROM knowledge_chunks WHERE chunk_text LIKE ?1 OR work LIKE ?1 OR scholar LIKE ?1
             ORDER BY rowid DESC LIMIT ?2"
        ).map_err(|e| format!("cannot prepare corpus search: {e}"))?;
        let rows = statement.query_map(params![pattern, limit as i64], |row| {
            Ok(KnowledgeSearchResult {
                chunk_id: row.get(0)?, scholar: row.get(1)?, methodology_module: row.get(2)?,
                work: row.get(3)?, page_or_folio: row.get(4)?, chunk_text: row.get(5)?,
                source_url: row.get(6)?, license: row.get(7)?, evidence_type: row.get(8)?,
                epistemic_status: row.get(9)?,
            })
        }).map_err(|e| format!("corpus search query failed: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| format!("cannot read corpus search results: {e}"))
    }

    pub fn knowledge_counts(&self) -> Result<(u64, u64), String> {
        let sources: u64 = self.connection.query_row("SELECT COUNT(*) FROM knowledge_sources", [], |row| row.get(0))
            .map_err(|e| format!("cannot count knowledge sources: {e}"))?;
        let chunks: u64 = self.connection.query_row("SELECT COUNT(*) FROM knowledge_chunks", [], |row| row.get(0))
            .map_err(|e| format!("cannot count knowledge chunks: {e}"))?;
        Ok((sources, chunks))
    }

    /// Persist a dossier in an append-only SHA-256 chain. The chain is a separate
    /// integrity domain; legacy v3 checkpoints intentionally do not authenticate it.
    pub fn record_research_dossier(&mut self, dossier: &ResearchDossier) -> Result<String, String> {
        for evidence in &dossier.evidence {
            if let Some(chunk_id) = evidence.source_chunk_id.as_deref() {
                let source_id = evidence.source_id.as_deref()
                    .ok_or_else(|| format!("evidence {} links a corpus chunk without a source ID", evidence.evidence_id))?;
                let page_or_folio = evidence.source_page_or_folio.as_deref()
                    .ok_or_else(|| format!("evidence {} links a corpus chunk without page/folio provenance", evidence.evidence_id))?;
                let chunk_sha256 = evidence.source_chunk_sha256.as_deref()
                    .ok_or_else(|| format!("evidence {} links a corpus chunk without its SHA-256", evidence.evidence_id))?;
                if !is_sha256_hex(chunk_id) || !is_sha256_hex(chunk_sha256) {
                    return Err(format!("evidence {} has an invalid corpus chunk ID or SHA-256", evidence.evidence_id));
                }
                let recorded: Option<(String, String, String)> = self.connection.query_row(
                    "SELECT source_id, page_or_folio, chunk_sha256 FROM knowledge_chunks WHERE chunk_id=?1",
                    [chunk_id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                ).optional().map_err(|error| format!("cannot verify GDR corpus chunk link: {error}"))?;
                let (recorded_source, recorded_page, recorded_hash) = recorded
                    .ok_or_else(|| format!("evidence {} references a corpus chunk absent from the MIZAN knowledge ledger", evidence.evidence_id))?;
                if recorded_source != source_id || recorded_page != page_or_folio || recorded_hash != chunk_sha256 {
                    return Err(format!("evidence {} corpus source, folio, or chunk hash does not match the MIZAN knowledge ledger", evidence.evidence_id));
                }
            }
        }
        let previous: Option<String> = self.connection.query_row(
            "SELECT record_sha256 FROM research_dossiers ORDER BY rowid DESC LIMIT 1", [],
            |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read prior research dossier chain head: {e}"))?;
        let previous_sha256 = previous.unwrap_or_else(|| "0".repeat(64));
        let dossier_json = String::from_utf8(dossier.canonical_bytes()?)
            .map_err(|e| format!("research dossier JSON is not UTF-8: {e}"))?;
        let mut hasher = Sha256::new();
        hasher.update(b"MIZAN-RESEARCH-DOSSIER-CHAIN-v1\0");
        hasher.update(previous_sha256.as_bytes());
        hasher.update([0]);
        hasher.update(dossier_json.as_bytes());
        let record_sha256 = format!("{:x}", hasher.finalize());
        self.connection.execute(
            "INSERT INTO research_dossiers (dossier_id, created_at_unix_ms, previous_sha256, record_sha256, dossier_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![dossier.dossier_id, dossier.created_at_unix_ms as i64, previous_sha256, record_sha256, dossier_json]
        ).map_err(|e| format!("cannot append research dossier: {e}"))?;
        Ok(record_sha256)
    }

    /// Append a fully validated, root-authorized and individually signed EtD decision.
    /// Exact source inputs are retained in the signed artifact for offline replay.
    pub fn record_clinical_etd_panel_decision(
        &mut self,
        record: &Value,
        organization_public_key_pem: &str,
        allow_synthetic: bool,
    ) -> Result<String, String> {
        let record_raw = serde_json::to_string(record)
            .map_err(|error| format!("cannot serialize signed EtD panel record: {error}"))?;
        let record_sha256 = record.get("record_sha256").and_then(Value::as_str)
            .filter(|digest| is_sha256_hex(digest))
            .ok_or_else(|| "signed EtD panel record requires record_sha256".to_string())?
            .to_string();
        let verified_record = crate::clinical_etd_authority::verify_stored_signed_record_json(
            &record_raw, organization_public_key_pem, allow_synthetic
        )?;
        if verified_record.get("record_sha256").and_then(Value::as_str) != Some(record_sha256.as_str()) {
            return Err("signed EtD panel record digest differs from independent verification".into());
        }
        // A new append requires a currently valid registry and a fresh
        // challenge. Historical verification intentionally does not apply
        // these freshness gates after a record is already stored.
        let append_time = crate::authority::now_unix_ms();
        let challenge_time = record.get("signature_verification")
            .and_then(|value| value.get("common_challenge_issued_at_unix_ms"))
            .and_then(Value::as_u64)
            .ok_or_else(|| "signed EtD record requires common_challenge_issued_at_unix_ms".to_string())?;
        let registry_expiry = record.get("credential_registry_envelope")
            .and_then(|value| value.get("registry"))
            .and_then(|value| value.get("expires_at_unix_ms"))
            .and_then(Value::as_u64)
            .ok_or_else(|| "signed EtD record requires credential registry expiry".to_string())?;
        let decision_id = record.get("decision_id").and_then(Value::as_str)
            .map(str::trim).filter(|value| !value.is_empty())
            .ok_or_else(|| "signed EtD panel record requires decision_id".to_string())?;
        let workspace_id = record.get("workspace_id").and_then(Value::as_str)
            .map(str::trim).filter(|value| !value.is_empty())
            .ok_or_else(|| "signed EtD panel record requires workspace_id".to_string())?;
        let registry = record.get("signature_verification")
            .ok_or_else(|| "signed EtD panel record requires signature_verification".to_string())?;
        let registry_epoch = registry.get("credential_registry_epoch").and_then(Value::as_u64)
            .filter(|epoch| *epoch > 0 && *epoch <= i64::MAX as u64)
            .ok_or_else(|| "signed EtD panel record requires a positive SQLite-safe credential_registry_epoch".to_string())?;
        let registry_sha256 = registry.get("credential_registry_sha256").and_then(Value::as_str)
            .filter(|digest| is_sha256_hex(digest))
            .ok_or_else(|| "signed EtD panel record requires credential_registry_sha256".to_string())?;
        let created_at_unix_ms = record.get("created_at_unix_ms").and_then(Value::as_u64)
            .filter(|timestamp| *timestamp > 0 && *timestamp <= i64::MAX as u64)
            .ok_or_else(|| "signed EtD panel record requires a valid created_at_unix_ms".to_string())?;
        let challenge_issued_at = registry.get("common_challenge_issued_at_unix_ms").and_then(Value::as_u64)
            .ok_or_else(|| "signed EtD panel record requires common challenge issuance timestamp".to_string())?;
        let tx = self.connection.transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| format!("cannot begin EtD panel decision append transaction: {error}"))?;
        let existing: Option<(String, String)> = tx.query_row(
            "SELECT chain_sha256, record_json FROM clinical_etd_panel_decisions WHERE decision_id=?1",
            [decision_id],
            |row| Ok((row.get(0)?, row.get(1)?))
        ).optional().map_err(|error| format!("cannot check prior EtD decision identity: {error}"))?;
        if let Some((existing_chain_digest, existing_json)) = existing {
            if existing_json == record_raw {
                return Ok(existing_chain_digest);
            }
            return Err(format!("EtD decision_id {decision_id} is already recorded with different signed content"));
        }
        // Freshness is enforced only for a new append. An exact repeat is a
        // read-only idempotent result even after the historical challenge or
        // credential registry has expired.
        crate::clinical_etd_authority::validate_new_challenge_freshness(
            challenge_time, registry_expiry, append_time
        )?;
        if created_at_unix_ms < challenge_issued_at
            || created_at_unix_ms > append_time.saturating_add(5 * 60 * 1000) {
            return Err("signed EtD record creation time is inconsistent with the signed challenge or local clock".into());
        }

        let latest_registry: Option<(i64, String)> = tx.query_row(
            "SELECT registry_epoch, registry_sha256 FROM clinical_etd_panel_decisions ORDER BY decision_row_id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?))
        ).optional().map_err(|error| format!("cannot read EtD credential registry chain head: {error}"))?;
        if let Some((latest_epoch, latest_digest)) = latest_registry {
            let latest_epoch = u64::try_from(latest_epoch)
                .map_err(|_| "stored EtD credential registry epoch is negative".to_string())?;
            if registry_epoch < latest_epoch {
                return Err(format!("EtD credential registry epoch rollback: {registry_epoch} is older than {latest_epoch}"));
            }
            if registry_epoch == latest_epoch && registry_sha256 != latest_digest {
                return Err("EtD credential registry content changed without incrementing its epoch".into());
            }
        }

        let previous_sha256: String = tx.query_row(
            "SELECT chain_sha256 FROM clinical_etd_panel_decisions ORDER BY decision_row_id DESC LIMIT 1",
            [],
            |row| row.get(0)
        ).optional().map_err(|error| format!("cannot read EtD decision chain head: {error}"))?
            .unwrap_or_else(|| "0".repeat(64));
        let mut hasher = Sha256::new();
        hasher.update(b"MIZAN-CLINICAL-ETD-APPROVAL-CHAIN-v1\0");
        hasher.update(previous_sha256.as_bytes());
        hasher.update([0]);
        hasher.update(record_raw.as_bytes());
        let chain_sha256 = format!("{:x}", hasher.finalize());
        tx.execute(
            "INSERT INTO clinical_etd_panel_decisions
             (decision_id, workspace_id, registry_epoch, registry_sha256, created_at_unix_ms,
              previous_sha256, chain_sha256, record_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                decision_id, workspace_id, registry_epoch as i64, registry_sha256,
                created_at_unix_ms as i64, previous_sha256, chain_sha256, record_raw
            ]
        ).map_err(|error| format!("cannot append signed EtD panel decision: {error}"))?;
        tx.commit().map_err(|error| format!("cannot commit signed EtD panel decision: {error}"))?;
        Ok(chain_sha256)
    }

    pub fn clinical_etd_panel_decisions(&self, limit: usize) -> Result<Vec<Value>, String> {
        if !(1..=100).contains(&limit) {
            return Err("EtD panel decision history limit must be 1..=100".into());
        }
        let mut statement = self.connection.prepare(
            "SELECT record_json FROM clinical_etd_panel_decisions ORDER BY decision_row_id DESC LIMIT ?1"
        ).map_err(|error| format!("cannot prepare EtD panel decision history: {error}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|error| format!("cannot query EtD panel decision history: {error}"))?;
        rows.map(|row| {
            let raw = row.map_err(|error| error.to_string())?;
            serde_json::from_str(&raw).map_err(|error| format!("stored EtD panel record is invalid: {error}"))
        }).collect()
    }

    pub fn verify_clinical_etd_panel_decision_chain(
        &self,
        organization_public_key_pem: &str,
        allow_synthetic: bool,
    ) -> Result<u64, String> {
        if organization_public_key_pem.trim().is_empty() {
            return Err("EtD panel approval-chain verification is disabled without the organization trust anchor".into());
        }
        let mut statement = self.connection.prepare(
            "SELECT decision_id, workspace_id, registry_epoch, registry_sha256,
                    created_at_unix_ms, previous_sha256, chain_sha256, record_json
             FROM clinical_etd_panel_decisions ORDER BY decision_row_id"
        ).map_err(|error| format!("cannot prepare EtD panel decision chain verification: {error}"))?;
        let mut rows = statement.query([])
            .map_err(|error| format!("cannot scan EtD panel decision chain: {error}"))?;
        let mut expected_previous = "0".repeat(64);
        let mut previous_epoch = 0_u64;
        let mut previous_registry_digest = String::new();
        let mut count = 0_u64;
        while let Some(row) = rows.next()
            .map_err(|error| format!("cannot read EtD panel decision chain: {error}"))? {
            let decision_id: String = row.get(0).map_err(|error| error.to_string())?;
            let workspace_id: String = row.get(1).map_err(|error| error.to_string())?;
            let registry_epoch: i64 = row.get(2).map_err(|error| error.to_string())?;
            let registry_sha256: String = row.get(3).map_err(|error| error.to_string())?;
            let created_at_unix_ms: i64 = row.get(4).map_err(|error| error.to_string())?;
            let previous_sha256: String = row.get(5).map_err(|error| error.to_string())?;
            let chain_sha256: String = row.get(6).map_err(|error| error.to_string())?;
            let record_json: String = row.get(7).map_err(|error| error.to_string())?;
            if previous_sha256 != expected_previous {
                return Err(format!("EtD panel approval chain predecessor mismatch at {decision_id}"));
            }
            let epoch = u64::try_from(registry_epoch)
                .map_err(|_| format!("EtD panel credential registry epoch is negative at {decision_id}"))?;
            if epoch == 0 || epoch < previous_epoch {
                return Err(format!("EtD panel credential registry epoch rollback at {decision_id}"));
            }
            if epoch == previous_epoch && !previous_registry_digest.is_empty()
                && registry_sha256 != previous_registry_digest {
                return Err(format!("EtD panel credential registry changed without a new epoch at {decision_id}"));
            }
            let record: Value = serde_json::from_str(&record_json)
                .map_err(|error| format!("EtD panel record {decision_id} cannot be decoded: {error}"))?;
            let replay = crate::clinical_etd_authority::verify_stored_signed_record_json(
                &record_json, organization_public_key_pem, allow_synthetic
            ).map_err(|error| format!("EtD panel record {decision_id} signature/source replay failed: {error}"))?;
            if record.get("decision_id").and_then(Value::as_str) != Some(decision_id.as_str())
                || record.get("workspace_id").and_then(Value::as_str) != Some(workspace_id.as_str())
                || record.get("signature_verification")
                    .and_then(|value| value.get("credential_registry_epoch"))
                    .and_then(Value::as_u64) != Some(epoch)
                || record.get("signature_verification")
                    .and_then(|value| value.get("credential_registry_sha256"))
                    .and_then(Value::as_str) != Some(registry_sha256.as_str())
                || record.get("created_at_unix_ms").and_then(Value::as_i64) != Some(created_at_unix_ms) {
                return Err(format!("EtD panel record metadata mismatch at {decision_id}"));
            }
            if replay.get("record_sha256").and_then(Value::as_str)
                != record.get("record_sha256").and_then(Value::as_str) {
                return Err(format!("EtD panel record replay digest mismatch at {decision_id}"));
            }
            let mut hasher = Sha256::new();
            hasher.update(b"MIZAN-CLINICAL-ETD-APPROVAL-CHAIN-v1\0");
            hasher.update(previous_sha256.as_bytes());
            hasher.update([0]);
            hasher.update(record_json.as_bytes());
            let calculated = format!("{:x}", hasher.finalize());
            if calculated != chain_sha256 {
                return Err(format!("EtD panel approval record chain digest mismatch at {decision_id}"));
            }
            expected_previous = chain_sha256;
            previous_epoch = epoch;
            previous_registry_digest = registry_sha256;
            count += 1;
        }
        Ok(count)
    }

    /// Produce an independent WORM checkpoint for the EtD approval chain.
    /// It deliberately does not modify the legacy MIZAN-LEDGER-CHECKPOINT-v3.
    pub fn clinical_etd_panel_approval_checkpoint(
        &self,
        organization_public_key_pem: &str,
        allow_synthetic: bool,
    ) -> Result<Value, String> {
        let count = self.verify_clinical_etd_panel_decision_chain(
            organization_public_key_pem, allow_synthetic
        )?;
        let latest: Option<(String, i64, String, String)> = self.connection.query_row(
            "SELECT decision_id, registry_epoch, registry_sha256, chain_sha256
             FROM clinical_etd_panel_decisions ORDER BY decision_row_id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        ).optional().map_err(|error| format!("cannot read EtD approval WORM checkpoint head: {error}"))?;
        let (head, latest_decision_id, latest_registry_epoch, latest_registry_sha256) =
            if let Some((decision_id, epoch, registry_digest, chain_digest)) = latest {
                let epoch = u64::try_from(epoch)
                    .map_err(|_| "EtD approval WORM checkpoint registry epoch is negative".to_string())?;
                (chain_digest, Value::String(decision_id), epoch, Value::String(registry_digest))
            } else {
                ("0".repeat(64), Value::Null, 0, Value::Null)
            };
        Ok(serde_json::json!({
            "domain": "MIZAN-ETD-PANEL-APPROVAL-WORM-CHECKPOINT-v1",
            "schema_version": 1,
            "created_at_unix_ms": authority::now_unix_ms(),
            "decision_count": count,
            "chain_head_sha256": head,
            "latest_decision_id": latest_decision_id,
            "latest_registry_epoch": latest_registry_epoch,
            "latest_registry_sha256": latest_registry_sha256
        }))
    }

    /// Verify that the local EtD approval chain is an append-only extension
    /// of an externally signed WORM checkpoint.
    pub fn matches_clinical_etd_panel_approval_checkpoint_prefix(
        &self,
        checkpoint: &Value,
        organization_public_key_pem: &str,
        allow_synthetic: bool,
    ) -> Result<bool, String> {
        let object = checkpoint.as_object()
            .ok_or_else(|| "EtD approval WORM checkpoint must be a JSON object".to_string())?;
        let expected_keys = [
            "domain", "schema_version", "created_at_unix_ms", "decision_count",
            "chain_head_sha256", "latest_decision_id", "latest_registry_epoch",
            "latest_registry_sha256"
        ];
        if object.len() != expected_keys.len()
            || object.keys().any(|key| !expected_keys.contains(&key.as_str())) {
            return Err("EtD approval WORM checkpoint has missing or unsupported fields".into());
        }
        if checkpoint.get("domain").and_then(Value::as_str)
            != Some("MIZAN-ETD-PANEL-APPROVAL-WORM-CHECKPOINT-v1")
            || checkpoint.get("schema_version").and_then(Value::as_u64) != Some(1) {
            return Err("unsupported EtD approval WORM checkpoint domain or schema version".into());
        }
        let checkpoint_created = checkpoint.get("created_at_unix_ms").and_then(Value::as_u64)
            .filter(|value| *value > 0)
            .ok_or_else(|| "EtD approval WORM checkpoint requires created_at_unix_ms".to_string())?;
        if checkpoint_created > authority::now_unix_ms().saturating_add(5 * 60 * 1000) {
            return Err("EtD approval WORM checkpoint timestamp is more than five minutes in the future".into());
        }
        let expected_count = checkpoint.get("decision_count").and_then(Value::as_u64)
            .ok_or_else(|| "EtD approval WORM checkpoint requires decision_count".to_string())?;
        let expected_head = checkpoint.get("chain_head_sha256").and_then(Value::as_str)
            .filter(|value| is_sha256_hex(value))
            .ok_or_else(|| "EtD approval WORM checkpoint requires a SHA-256 chain head".to_string())?;
        let expected_decision = checkpoint.get("latest_decision_id").cloned()
            .ok_or_else(|| "EtD approval WORM checkpoint requires latest_decision_id".to_string())?;
        let expected_epoch = checkpoint.get("latest_registry_epoch").and_then(Value::as_u64)
            .ok_or_else(|| "EtD approval WORM checkpoint requires latest_registry_epoch".to_string())?;
        let expected_registry_digest = checkpoint.get("latest_registry_sha256").cloned()
            .ok_or_else(|| "EtD approval WORM checkpoint requires latest_registry_sha256".to_string())?;

        let current_count = self.verify_clinical_etd_panel_decision_chain(
            organization_public_key_pem, allow_synthetic
        )?;
        if current_count < expected_count {
            return Ok(false);
        }
        if expected_count == 0 {
            let genesis_head = "0".repeat(64);
            return Ok(expected_head == genesis_head.as_str()
                && expected_decision.is_null()
                && expected_epoch == 0
                && expected_registry_digest.is_null());
        }
        let row: Option<(String, i64, String, String)> = self.connection.query_row(
            "SELECT decision_id, registry_epoch, registry_sha256, chain_sha256
             FROM clinical_etd_panel_decisions ORDER BY decision_row_id LIMIT 1 OFFSET ?1",
            [i64::try_from(expected_count - 1)
                .map_err(|_| "EtD approval WORM checkpoint count exceeds SQLite range".to_string())?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        ).optional().map_err(|error| format!("cannot read EtD approval WORM checkpoint prefix: {error}"))?;
        let Some((decision_id, epoch, registry_digest, chain_digest)) = row else {
            return Ok(false);
        };
        let epoch = u64::try_from(epoch)
            .map_err(|_| "EtD approval WORM checkpoint prefix has a negative registry epoch".to_string())?;
        Ok(chain_digest == expected_head
            && Value::String(decision_id) == expected_decision
            && epoch == expected_epoch
            && Value::String(registry_digest) == expected_registry_digest)
    }

    pub fn research_dossiers(&self, limit: usize) -> Result<Vec<ResearchDossier>, String> {
        let mut statement = self.connection.prepare(
            "SELECT dossier_json FROM research_dossiers ORDER BY rowid DESC LIMIT ?1"
        ).map_err(|e| format!("cannot prepare research dossier history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| format!("cannot query research dossier history: {e}"))?;
        rows.map(|row| serde_json::from_str(&row.map_err(|e| e.to_string())?)
            .map_err(|e| format!("stored research dossier is invalid: {e}"))).collect()
    }

    pub fn verify_research_dossier_chain(&self) -> Result<u64, String> {
        let mut statement = self.connection.prepare(
            "SELECT dossier_id, previous_sha256, record_sha256, dossier_json
             FROM research_dossiers ORDER BY rowid"
        ).map_err(|e| format!("cannot prepare research dossier integrity scan: {e}"))?;
        let mut rows = statement.query([]).map_err(|e| format!("cannot scan research dossier chain: {e}"))?;
        let mut expected_previous = "0".repeat(64);
        let mut count = 0_u64;
        while let Some(row) = rows.next().map_err(|e| format!("cannot read research dossier chain: {e}"))? {
            let dossier_id: String = row.get(0).map_err(|e| e.to_string())?;
            let previous_sha256: String = row.get(1).map_err(|e| e.to_string())?;
            let record_sha256: String = row.get(2).map_err(|e| e.to_string())?;
            let dossier_json: String = row.get(3).map_err(|e| e.to_string())?;
            if previous_sha256 != expected_previous {
                return Err(format!("research dossier chain predecessor mismatch at {dossier_id}"));
            }
            let dossier: ResearchDossier = serde_json::from_str(&dossier_json)
                .map_err(|e| format!("research dossier {dossier_id} cannot be decoded: {e}"))?;
            if dossier.dossier_id != dossier_id || dossier.human_review_status != "PENDING_HUMAN_REVIEW" {
                return Err(format!("research dossier identity or human-review gate invalid at {dossier_id}"));
            }
            let mut hasher = Sha256::new();
            hasher.update(b"MIZAN-RESEARCH-DOSSIER-CHAIN-v1\0");
            hasher.update(previous_sha256.as_bytes());
            hasher.update([0]);
            hasher.update(dossier_json.as_bytes());
            let calculated = format!("{:x}", hasher.finalize());
            if calculated != record_sha256 {
                return Err(format!("research dossier content digest mismatch at {dossier_id}"));
            }
            expected_previous = record_sha256;
            count += 1;
        }
        Ok(count)
    }


    pub fn research_dossier_record_sha256(&self, dossier_id: &str) -> Result<String, String> {
        self.connection.query_row(
            "SELECT record_sha256 FROM research_dossiers WHERE dossier_id=?1",
            [dossier_id], |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read research dossier digest: {e}"))?
            .ok_or_else(|| format!("research dossier not found: {dossier_id}"))
    }

    pub fn record_research_decision_signed(
        &mut self, decision: &ResearchHumanDecision, public_key_pem: &str,
    ) -> Result<String, String> {
        if decision.actor != authority::AUTHORITY_KEY_ID {
            return Err("research decision actor must match the configured authority key ID".into());
        }
        if decision.rationale.trim().is_empty() {
            return Err("human review rationale is mandatory".into());
        }
        if decision.decision != "ACCEPTED" && decision.decision != "REJECTED" {
            return Err("research decision must be ACCEPTED or REJECTED".into());
        }
        let current_digest = self.research_dossier_record_sha256(&decision.dossier_id)?;
        if current_digest != decision.dossier_record_sha256 {
            return Err("dossier digest changed; signed human review rejected".into());
        }
        let payload = authority::research_decision_payload_bytes(
            &decision.dossier_id, &decision.dossier_record_sha256, &decision.decision,
            &decision.rationale, decision.created_at_unix_ms
        )?;
        authority::verify_signature_with_key(&payload, &decision.signature_hex, public_key_pem)?;

        let tx = self.connection.transaction()
            .map_err(|e| format!("cannot begin research decision transaction: {e}"))?;
        let dossier_json: String = tx.query_row(
            "SELECT dossier_json FROM research_dossiers WHERE dossier_id=?1",
            [&decision.dossier_id], |row| row.get(0)
        ).map_err(|e| format!("cannot reload dossier for review: {e}"))?;
        let dossier: ResearchDossier = serde_json::from_str(&dossier_json)
            .map_err(|e| format!("stored dossier is invalid: {e}"))?;
        if dossier.human_review_status != "PENDING_HUMAN_REVIEW" {
            return Err("dossier is not awaiting its first human review".into());
        }
        let previous: Option<String> = tx.query_row(
            "SELECT record_sha256 FROM research_dossier_decisions ORDER BY decision_id DESC LIMIT 1",
            [], |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read research decision chain head: {e}"))?;
        let previous_sha256 = previous.unwrap_or_else(|| "0".repeat(64));
        let decision_json = serde_json::to_string(decision)
            .map_err(|e| format!("cannot serialize signed research decision: {e}"))?;
        let mut hasher = Sha256::new();
        hasher.update(b"MIZAN-RESEARCH-HUMAN-REVIEW-CHAIN-v1\0");
        hasher.update(previous_sha256.as_bytes());
        hasher.update([0]);
        hasher.update(decision_json.as_bytes());
        let record_sha256 = format!("{:x}", hasher.finalize());
        tx.execute(
            "INSERT INTO research_dossier_decisions (dossier_id, previous_sha256, record_sha256, decision_json)
             VALUES (?1, ?2, ?3, ?4)",
            params![decision.dossier_id, previous_sha256, record_sha256, decision_json]
        ).map_err(|e| format!("signed research decision was not recorded: {e}"))?;
        tx.commit().map_err(|e| format!("cannot commit human review decision: {e}"))?;
        Ok(record_sha256)
    }

    pub fn research_decisions(&self, limit: usize) -> Result<Vec<ResearchHumanDecision>, String> {
        let mut statement = self.connection.prepare(
            "SELECT decision_json FROM research_dossier_decisions ORDER BY decision_id DESC LIMIT ?1"
        ).map_err(|e| format!("cannot prepare human review history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| format!("cannot query human review history: {e}"))?;
        rows.map(|row| serde_json::from_str(&row.map_err(|e| e.to_string())?)
            .map_err(|e| format!("stored human review decision is invalid: {e}"))).collect()
    }

    pub fn verify_research_decision_chain(&self, public_key_pem: &str) -> Result<u64, String> {
        let mut statement = self.connection.prepare(
            "SELECT dossier_id, previous_sha256, record_sha256, decision_json
             FROM research_dossier_decisions ORDER BY decision_id"
        ).map_err(|e| format!("cannot prepare human review integrity scan: {e}"))?;
        let mut rows = statement.query([]).map_err(|e| format!("cannot scan human review chain: {e}"))?;
        let mut expected_previous = "0".repeat(64);
        let mut count = 0_u64;
        while let Some(row) = rows.next().map_err(|e| format!("cannot read human review chain: {e}"))? {
            let dossier_id: String = row.get(0).map_err(|e| e.to_string())?;
            let previous_sha256: String = row.get(1).map_err(|e| e.to_string())?;
            let record_sha256: String = row.get(2).map_err(|e| e.to_string())?;
            let decision_json: String = row.get(3).map_err(|e| e.to_string())?;
            if previous_sha256 != expected_previous {
                return Err(format!("human review chain predecessor mismatch at {dossier_id}"));
            }
            let decision: ResearchHumanDecision = serde_json::from_str(&decision_json)
                .map_err(|e| format!("human review record {dossier_id} cannot be decoded: {e}"))?;
            if decision.dossier_id != dossier_id || decision.actor != authority::AUTHORITY_KEY_ID
                || !matches!(decision.decision.as_str(), "ACCEPTED" | "REJECTED")
                || decision.rationale.trim().is_empty() {
                return Err(format!("human review identity or decision invalid at {dossier_id}"));
            }
            let dossier_digest = self.research_dossier_record_sha256(&dossier_id)?;
            if dossier_digest != decision.dossier_record_sha256 {
                return Err(format!("human review is bound to a different dossier digest at {dossier_id}"));
            }
            let payload = authority::research_decision_payload_bytes(
                &decision.dossier_id, &decision.dossier_record_sha256, &decision.decision,
                &decision.rationale, decision.created_at_unix_ms
            )?;
            authority::verify_signature_with_key(&payload, &decision.signature_hex, public_key_pem)?;
            let mut hasher = Sha256::new();
            hasher.update(b"MIZAN-RESEARCH-HUMAN-REVIEW-CHAIN-v1\0");
            hasher.update(previous_sha256.as_bytes());
            hasher.update([0]);
            hasher.update(decision_json.as_bytes());
            let calculated = format!("{:x}", hasher.finalize());
            if calculated != record_sha256 {
                return Err(format!("human review content digest mismatch at {dossier_id}"));
            }
            expected_previous = record_sha256;
            count += 1;
        }
        Ok(count)
    }

    pub fn record_report(&mut self, report: &VerificationReport) -> Result<(), String> {
        let json = serde_json::to_string(report).map_err(|e| format!("cannot serialize verification report: {e}"))?;
        self.connection.execute(
            "INSERT INTO verification_runs (run_id, created_at_unix_ms, project, module_name, theorem_name, status, source_sha256, report_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![report.run_id, report.created_at_unix_ms as i64, report.project, report.module_name,
                report.theorem_name, report.status.label(), report.source_sha256, json]
        ).map_err(|e| format!("cannot persist verification report: {e}"))?;
        Ok(())
    }

    pub fn report(&self, run_id: &str) -> Result<VerificationReport, String> {
        let json: Option<String> = self.connection.query_row(
            "SELECT report_json FROM verification_runs WHERE run_id = ?1", [run_id], |row| row.get(0)
        ).optional().map_err(|e| format!("cannot read verification run: {e}"))?;
        let json = json.ok_or_else(|| format!("verification run not found: {run_id}"))?;
        serde_json::from_str(&json).map_err(|e| format!("stored verification report is invalid: {e}"))
    }

    pub fn history(&self, limit: usize) -> Result<Vec<VerificationReport>, String> {
        let mut statement = self.connection.prepare("SELECT report_json FROM verification_runs ORDER BY created_at_unix_ms DESC LIMIT ?1")
            .map_err(|e| format!("cannot query verification history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| format!("cannot read verification history: {e}"))?;
        rows.map(|row| serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())).collect()
    }

    pub fn record_discovery_with_proof(
        &mut self,
        conjecture: &SequenceConjecture,
        proof: &SequenceProofReport,
    ) -> Result<(), String> {
        if proof.conjecture_id != conjecture.conjecture_id {
            return Err("proof report does not reference the supplied conjecture".into());
        }
        let conjecture_json = serde_json::to_string(conjecture)
            .map_err(|e| format!("cannot serialize sequence conjecture: {e}"))?;
        let proof_json = serde_json::to_string(proof)
            .map_err(|e| format!("cannot serialize sequence proof report: {e}"))?;
        let tx = self.connection.transaction()
            .map_err(|e| format!("cannot begin discovery/proof ledger transaction: {e}"))?;
        tx.execute(
            "INSERT INTO sequence_conjectures (conjecture_id, created_at_unix_ms, status, method, conjecture_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![conjecture.conjecture_id, conjecture.created_at_unix_ms as i64, conjecture.status, conjecture.method, conjecture_json]
        ).map_err(|e| format!("cannot persist discovered conjecture: {e}"))?;
        tx.execute(
            "INSERT INTO sequence_proof_reports (proof_id, conjecture_id, created_at_unix_ms, status, report_json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![proof.proof_id, proof.conjecture_id, proof.created_at_unix_ms as i64, proof.status, proof_json]
        ).map_err(|e| format!("cannot persist formal proof report: {e}"))?;
        tx.commit().map_err(|e| format!("cannot commit discovery/proof ledger transaction: {e}"))?;
        Ok(())
    }

    pub fn sequence_proofs(&self, limit: usize) -> Result<Vec<SequenceProofReport>, String> {
        let mut statement = self.connection.prepare(
            "SELECT report_json FROM sequence_proof_reports ORDER BY created_at_unix_ms DESC LIMIT ?1"
        ).map_err(|e| format!("cannot query sequence proof history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| format!("cannot read sequence proof history: {e}"))?;
        rows.map(|row| serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())).collect()
    }

    pub fn record_conjecture(&mut self, conjecture: &SequenceConjecture) -> Result<(), String> {
        let json = serde_json::to_string(conjecture).map_err(|e| format!("cannot serialize sequence conjecture: {e}"))?;
        self.connection.execute(
            "INSERT INTO sequence_conjectures (conjecture_id, created_at_unix_ms, status, method, conjecture_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![conjecture.conjecture_id, conjecture.created_at_unix_ms as i64, conjecture.status, conjecture.method, json]
        ).map_err(|e| format!("cannot persist sequence conjecture: {e}"))?;
        Ok(())
    }

    pub fn conjectures(&self, limit: usize) -> Result<Vec<SequenceConjecture>, String> {
        let mut statement = self.connection.prepare("SELECT conjecture_json FROM sequence_conjectures ORDER BY created_at_unix_ms DESC LIMIT ?1")
            .map_err(|e| format!("cannot query conjecture history: {e}"))?;
        let rows = statement.query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|e| format!("cannot read conjecture history: {e}"))?;
        rows.map(|row| serde_json::from_str(&row.map_err(|e| e.to_string())?).map_err(|e| e.to_string())).collect()
    }

    pub fn decide_signed(&mut self, decision: &HumanDecision, current_artifact_sha256: &str) -> Result<(), String> {
        if decision.actor != authority::AUTHORITY_KEY_ID {
            return Err("decision actor must be the configured cryptographic authority key ID".into());
        }
        if decision.rationale.trim().is_empty() { return Err("decision rationale is mandatory".into()); }
        let report = self.report(&decision.run_id)?;
        if decision.decision == "ACCEPTED" && !report.status.is_proven() {
            return Err("only FORMALLY_PROVEN runs can be accepted".into());
        }
        if decision.decision != "ACCEPTED" && decision.decision != "REJECTED" {
            return Err("decision must be ACCEPTED or REJECTED".into());
        }
        if current_artifact_sha256 != report.source_sha256 || decision.source_sha256 != report.source_sha256 {
            return Err("current artifact digest differs from the verified run; decision rejected".into());
        }
        if decision.statement_sha256 != report.statement_sha256 {
            return Err("decision statement digest differs from the verified run".into());
        }
        let signed_config_sha256 = report.config_sha256.clone();
        let report_sha256 = authority::report_sha256(&report)?;
        if decision.report_sha256 != report_sha256 {
            return Err("decision report digest differs from the stored verification evidence".into());
        }
        let payload = authority::payload_bytes(&decision.run_id, &decision.decision, &decision.rationale,
            decision.created_at_unix_ms, &report.source_sha256, &report.config_sha256, &report.statement_sha256, &report_sha256)?;
        authority::verify_signature(&payload, &decision.signature_hex)?;
        let tx = self.connection.transaction().map_err(|e| format!("cannot begin decision transaction: {e}"))?;
        let json: Option<String> = tx.query_row("SELECT report_json FROM verification_runs WHERE run_id = ?1",
            [&decision.run_id], |row| row.get(0)).optional().map_err(|e| e.to_string())?;
        let report: VerificationReport = serde_json::from_str(&json.ok_or_else(|| format!("verification run not found: {}", decision.run_id))?)
            .map_err(|e| format!("stored report is invalid: {e}"))?;
        if decision.decision == "ACCEPTED" && !report.status.is_proven() {
            return Err("only FORMALLY_PROVEN runs can be accepted".into());
        }
        if decision.decision != "ACCEPTED" && decision.decision != "REJECTED" {
            return Err("decision must be ACCEPTED or REJECTED".into());
        }
        if current_artifact_sha256 != report.source_sha256 || decision.source_sha256 != report.source_sha256 {
            return Err("current artifact digest differs from the verified run; decision rejected".into());
        }
        if decision.statement_sha256 != report.statement_sha256 || report.config_sha256 != signed_config_sha256
            || authority::report_sha256(&report)? != decision.report_sha256 {
            return Err("decision provenance differs from the signed verification run".into());
        }
        tx.execute(
            "INSERT INTO human_decisions (run_id, decision, actor, rationale, created_at_unix_ms, source_sha256, statement_sha256, report_sha256, signature_hex)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![decision.run_id, decision.decision, decision.actor, decision.rationale,
                decision.created_at_unix_ms as i64, decision.source_sha256, decision.statement_sha256, decision.report_sha256, decision.signature_hex]
        ).map_err(|e| format!("signed human decision was not recorded: {e}"))?;
        tx.commit().map_err(|e| format!("cannot commit signed human decision: {e}"))?;
        Ok(())
    }
}

fn methodology_module_for_scholar(scholar: &str) -> Option<&'static str> {
    match scholar {
        "Muhammad ibn Musa al-Khwarizmi" => Some("TARTEEB"),
        "Ibn Sina (Avicenna)" | "Abu Ali al-Husayn ibn Abd Allah Ibn Sina" => Some("ISTIDLAL"),
        "Ibn al-Haytham" => Some("TAHAQQIQ"),
        "Ibn Khaldun" => Some("UMRAN"),
        "Abu Bakr Muhammad ibn Zakariya al-Razi" => Some("TAHAQQIQ"),
        "Abu al-Qasim Khalaf ibn al-Abbas al-Zahrawi" => Some("TAHAQQIQ"),
        "Ala al-Din Ali ibn Abi al-Hazm al-Qurashi (Ibn al-Nafis)" => Some("ISTIDLAL"),
        "Abu Marwan Abd al-Malik ibn Abi al-Ala ibn Zuhr" => Some("TAHAQQIQ"),
        "Abu al-Walid Muhammad ibn Ahmad ibn Rushd" => Some("ISTIDLAL"),
        "Abu Rayhan Muhammad ibn Ahmad al-Biruni" => Some("TARTEEB"),
        _ => None,
    }
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn sha256_hex(value: &[u8]) -> String {
    format!("{:x}", Sha256::digest(value))
}

fn checkpoint_queries() -> [(&'static str, &'static str); 7] {
    [
        ("schema_objects", "SELECT type, name, tbl_name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' AND name NOT LIKE 'research_dossiers%' AND name NOT LIKE 'immutable_research_dossiers_%' AND name NOT LIKE 'research_dossier_decisions%' AND name NOT LIKE 'immutable_research_dossier_decisions_%' AND name NOT LIKE 'capability_assurance_records%' AND name NOT LIKE 'immutable_capability_assurance_%' AND name NOT LIKE 'clinical_etd_panel_decisions%' AND name NOT LIKE 'idx_clinical_etd_panel_decisions_%' AND name NOT LIKE 'immutable_clinical_etd_panel_decisions_%' AND type IN ('table', 'index', 'trigger') ORDER BY type, name"),
        ("verification_runs", "SELECT run_id, created_at_unix_ms, project, module_name, theorem_name, status, source_sha256, report_json FROM verification_runs ORDER BY rowid"),
        ("sequence_conjectures", "SELECT conjecture_id, created_at_unix_ms, status, method, conjecture_json FROM sequence_conjectures ORDER BY rowid"),
        ("sequence_proof_reports", "SELECT proof_id, conjecture_id, created_at_unix_ms, status, report_json FROM sequence_proof_reports ORDER BY rowid"),
        ("human_decisions", "SELECT decision_id, run_id, decision, actor, rationale, created_at_unix_ms, source_sha256, statement_sha256, report_sha256, signature_hex FROM human_decisions ORDER BY rowid"),
        ("knowledge_sources", "SELECT source_id, source_sha256, scholar, methodology_module, work, source_url, license, evidence_type, epistemic_status, human_review_status, page_count, chunk_count, ingested_at_utc FROM knowledge_sources ORDER BY rowid"),
        ("knowledge_chunks", "SELECT chunk_id, source_id, source_sha256, scholar, methodology_module, work, domain_json, language, page_or_folio, chunk_index_on_page, chunk_text, chunk_sha256, license, source_url, evidence_type, epistemic_status, human_review_status, eligible_as_formal_proof, ingested_at_utc FROM knowledge_chunks ORDER BY rowid"),
    ]
}

fn validate_checkpoint_v3(checkpoint: &LedgerCheckpoint) -> Result<(), String> {
    if checkpoint.domain != "MIZAN-LEDGER-CHECKPOINT-v3" || checkpoint.schema_version != 3 {
        return Err("unsupported or invalid MIZAN ledger checkpoint domain/version".into());
    }
    Ok(())
}

fn digest_query_limit(connection: &Connection, table: &str, sql: &str, limit: u64) -> Result<(u64, String), String> {
    let limited_sql = format!("{sql} LIMIT ?1");
    let mut statement = connection.prepare(&limited_sql)
        .map_err(|e| format!("cannot prepare {table} prefix checkpoint query: {e}"))?;
    let columns = statement.column_count();
    let mut rows = statement.query([limit as i64])
        .map_err(|e| format!("cannot query {table} prefix for checkpoint: {e}"))?;
    let mut hasher = Sha256::new();
    let mut count = 0_u64;
    while let Some(row) = rows.next().map_err(|e| format!("cannot read {table} prefix checkpoint row: {e}"))? {
        hasher.update(count.to_be_bytes());
        for index in 0..columns {
            match row.get_ref(index).map_err(|e| format!("cannot read {table} prefix checkpoint value: {e}"))? {
                ValueRef::Null => hasher.update([0]),
                ValueRef::Integer(value) => { hasher.update([1]); hasher.update(value.to_be_bytes()); }
                ValueRef::Real(value) => { hasher.update([2]); hasher.update(value.to_bits().to_be_bytes()); }
                ValueRef::Text(value) => { hasher.update([3]); hasher.update((value.len() as u64).to_be_bytes()); hasher.update(value); }
                ValueRef::Blob(value) => { hasher.update([4]); hasher.update((value.len() as u64).to_be_bytes()); hasher.update(value); }
            }
        }
        hasher.update([0xff]);
        count += 1;
    }
    Ok((count, format!("{:x}", hasher.finalize())))
}

fn digest_query(connection: &Connection, table: &str, sql: &str) -> Result<(u64, String), String> {
    let mut statement = connection.prepare(sql).map_err(|e| format!("cannot prepare {table} checkpoint query: {e}"))?;
    let columns = statement.column_count();
    let mut rows = statement.query([]).map_err(|e| format!("cannot query {table} for checkpoint: {e}"))?;
    let mut hasher = Sha256::new();
    let mut count = 0_u64;
    while let Some(row) = rows.next().map_err(|e| format!("cannot read {table} checkpoint row: {e}"))? {
        hasher.update(count.to_be_bytes());
        for index in 0..columns {
            match row.get_ref(index).map_err(|e| format!("cannot read {table} checkpoint value: {e}"))? {
                ValueRef::Null => hasher.update([0]),
                ValueRef::Integer(value) => { hasher.update([1]); hasher.update(value.to_be_bytes()); }
                ValueRef::Real(value) => { hasher.update([2]); hasher.update(value.to_bits().to_be_bytes()); }
                ValueRef::Text(value) => { hasher.update([3]); hasher.update((value.len() as u64).to_be_bytes()); hasher.update(value); }
                ValueRef::Blob(value) => { hasher.update([4]); hasher.update((value.len() as u64).to_be_bytes()); hasher.update(value); }
            }
        }
        hasher.update([0xff]);
        count += 1;
    }
    Ok((count, format!("{:x}", hasher.finalize())))
}

fn ensure_column(connection: &Connection, table: &str, column: &str, definition: &str) -> Result<(), String> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})")).map_err(|e| e.to_string())?;
    let names = statement.query_map([], |row| row.get::<_, String>(1)).map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
    drop(statement);
    if !names.iter().any(|name| name == column) {
        connection.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition}"))
            .map_err(|e| format!("cannot migrate ledger column {column}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn capability_assurance_chain_persists_verifies_and_rejects_mutation() {
        use crate::capability_assurance::{
            CapabilityClaim, EvidenceRecord, EvidenceStatus, FormalizationStatus,
            HumanDisposition, Obligation, ASSURANCE_SCHEMA_VERSION,
        };
        let path = db();
        let claim = CapabilityClaim {
            schema_version: ASSURANCE_SCHEMA_VERSION,
            capability_id: "math.integer-sequence".into(),
            domain: "mathematics".into(),
            declared_scope: "bounded integer sequence families".into(),
            supported: true,
            formalization_status: FormalizationStatus::Bounded,
            required_obligations: Obligation::ALL.to_vec(),
            evidence: Obligation::ALL.into_iter().enumerate().map(|(i, obligation)| EvidenceRecord {
                evidence_id: format!("evidence-{i}"), obligation, status: EvidenceStatus::Verified,
                test_id: Some(format!("test-{i}")), artifact_sha256: Some("a".repeat(64)),
                environment_id: if obligation == Obligation::RuntimeEnforcement { Some("ci-linux-x86_64".into()) } else { None },
                reproduced: true, notes: "ledger integrity fixture".into(),
            }).collect(),
            human_disposition: HumanDisposition::Pending,
        };
        {
            let mut ledger = Ledger::open(&path).unwrap();
            let (digest, report) = ledger.record_capability_assurance(&claim).unwrap();
            assert_eq!(report.status, crate::capability_assurance::AssuranceStatus::Pass);
            assert_eq!(report.human_disposition, HumanDisposition::Pending);
            assert_eq!(ledger.verify_capability_assurance_chain().unwrap(), 1);
            assert_eq!(ledger.capability_assurance_history(10).unwrap()[0].record_sha256, digest);
            let accepted = CapabilityClaim { human_disposition: HumanDisposition::Accepted, ..claim.clone() };
            assert!(ledger.record_capability_assurance(&accepted).is_err());
        }
        {
            let ledger = Ledger::open(&path).unwrap();
            assert_eq!(ledger.verify_capability_assurance_chain().unwrap(), 1);
            assert_eq!(ledger.capability_assurance_history(10).unwrap()[0].claim.capability_id, "math.integer-sequence");
            assert!(ledger.connection.execute(
                "UPDATE capability_assurance_records SET report_json='{}' WHERE record_id=1", []
            ).is_err());
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn capability_assurance_human_review_is_signed_bound_append_only_and_separate() {
        use crate::capability_assurance::{
            CapabilityClaim, EvidenceRecord, EvidenceStatus, FormalizationStatus,
            HumanDisposition, Obligation, ASSURANCE_SCHEMA_VERSION,
        };
        use crate::authority;
        use std::process::Command;

        let nonce = authority::now_unix_ms();
        let key_dir = std::env::temp_dir().join(format!("mizan-capability-review-key-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&key_dir).unwrap();
        let private_key = key_dir.join("private.pem");
        let public_key = key_dir.join("public.pem");
        let generated = Command::new("openssl")
            .args(["genpkey", "-algorithm", "ED25519", "-out"]).arg(&private_key)
            .output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let exported = Command::new("openssl")
            .arg("pkey").arg("-in").arg(&private_key).args(["-pubout", "-out"]).arg(&public_key)
            .output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&private_key, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let public_key_pem = std::fs::read_to_string(&public_key).unwrap();

        let pass_claim = CapabilityClaim {
            schema_version: ASSURANCE_SCHEMA_VERSION,
            capability_id: "math.sequence.review-test".into(),
            domain: "mathematics".into(),
            declared_scope: "bounded test sequence family".into(),
            supported: true,
            formalization_status: FormalizationStatus::Bounded,
            required_obligations: Obligation::ALL.to_vec(),
            evidence: Obligation::ALL.into_iter().enumerate().map(|(index, obligation)| EvidenceRecord {
                evidence_id: format!("review-evidence-{index}"),
                obligation,
                status: EvidenceStatus::Verified,
                test_id: Some(format!("REVIEW-TEST-{index}")),
                artifact_sha256: Some("b".repeat(64)),
                environment_id: (obligation == Obligation::RuntimeEnforcement).then(|| "ci-linux-x86_64".into()),
                reproduced: true,
                notes: "signed review test fixture".into(),
            }).collect(),
            human_disposition: HumanDisposition::Pending,
        };
        let incomplete_claim = CapabilityClaim {
            capability_id: "medicine.clinical-review-test".into(),
            domain: "medicine".into(),
            declared_scope: "test fixture with missing evidence".into(),
            evidence: Vec::new(),
            ..pass_claim.clone()
        };

        let path = db();
        {
            let mut ledger = Ledger::open(&path).unwrap();
            let (pass_digest, pass_report) = ledger.record_capability_assurance(&pass_claim).unwrap();
            assert_eq!(pass_report.status, AssuranceStatus::Pass);
            let pass_report_bytes = serde_json::to_vec(&pass_report).unwrap();
            let pass_report_digest = format!("{:x}", Sha256::digest(pass_report_bytes));
            let timestamp = authority::now_unix_ms();
            let payload = authority::capability_assurance_decision_payload_bytes(
                &pass_digest, &pass_report_digest, "ACCEPTED", "reviewed reproducible evidence", timestamp
            ).unwrap();
            let signature = authority::sign_payload_with_private_key(&payload, &private_key).unwrap();
            let accepted = CapabilityAssuranceDecision {
                record_sha256: pass_digest.clone(), report_sha256: pass_report_digest.clone(),
                decision: "ACCEPTED".into(), actor: authority::AUTHORITY_KEY_ID.into(),
                rationale: "reviewed reproducible evidence".into(), created_at_unix_ms: timestamp,
                signature_hex: signature.clone(),
            };
            let decision_digest = ledger.record_capability_assurance_decision_signed(&accepted, &public_key_pem).unwrap();
            assert_eq!(ledger.verify_capability_assurance_decision_chain(&public_key_pem).unwrap(), 1);
            assert_eq!(ledger.capability_assurance_entry_by_digest(&pass_digest).unwrap().claim.human_disposition, HumanDisposition::Pending);
            assert!(ledger.record_capability_assurance_decision_signed(&accepted, &public_key_pem).is_err());

            let mut tampered = accepted.clone();
            tampered.rationale = "changed after signing".into();
            assert!(ledger.record_capability_assurance_decision_signed(&tampered, &public_key_pem).is_err());
            tampered = accepted.clone();
            tampered.report_sha256 = "c".repeat(64);
            assert!(ledger.record_capability_assurance_decision_signed(&tampered, &public_key_pem).is_err());
            tampered = accepted.clone();
            tampered.signature_hex = "00".repeat(64);
            assert!(ledger.record_capability_assurance_decision_signed(&tampered, &public_key_pem).is_err());

            let (incomplete_digest, incomplete_report) = ledger.record_capability_assurance(&incomplete_claim).unwrap();
            assert_eq!(incomplete_report.status, AssuranceStatus::Incomplete);
            let incomplete_report_digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&incomplete_report).unwrap()));
            let rejected_at = authority::now_unix_ms();
            let accept_payload = authority::capability_assurance_decision_payload_bytes(
                &incomplete_digest, &incomplete_report_digest, "ACCEPTED", "must not pass", rejected_at
            ).unwrap();
            let accept_signature = authority::sign_payload_with_private_key(&accept_payload, &private_key).unwrap();
            let invalid_accept = CapabilityAssuranceDecision {
                record_sha256: incomplete_digest.clone(), report_sha256: incomplete_report_digest.clone(),
                decision: "ACCEPTED".into(), actor: authority::AUTHORITY_KEY_ID.into(),
                rationale: "must not pass".into(), created_at_unix_ms: rejected_at,
                signature_hex: accept_signature,
            };
            assert!(ledger.record_capability_assurance_decision_signed(&invalid_accept, &public_key_pem).is_err());

            let reject_payload = authority::capability_assurance_decision_payload_bytes(
                &incomplete_digest, &incomplete_report_digest, "REJECTED", "evidence remains incomplete", rejected_at
            ).unwrap();
            let reject_signature = authority::sign_payload_with_private_key(&reject_payload, &private_key).unwrap();
            let rejected = CapabilityAssuranceDecision {
                decision: "REJECTED".into(), rationale: "evidence remains incomplete".into(),
                signature_hex: reject_signature, ..invalid_accept
            };
            ledger.record_capability_assurance_decision_signed(&rejected, &public_key_pem).unwrap();
            assert_eq!(ledger.verify_capability_assurance_decision_chain(&public_key_pem).unwrap(), 2);
            assert_eq!(ledger.capability_assurance_decisions(10).unwrap().len(), 2);
            assert!(ledger.connection.execute(
                "UPDATE capability_assurance_decisions SET decision_json='{}' WHERE decision_id=1", []
            ).is_err());
            assert!(ledger.connection.execute(
                "DELETE FROM capability_assurance_decisions WHERE decision_id=1", []
            ).is_err());
            assert_eq!(ledger.capability_assurance_entry_by_digest(&pass_digest).unwrap().report, pass_report);
            assert_eq!(ledger.capability_assurance_decisions(10).unwrap().iter()
                .find(|entry| entry.decision.decision == "ACCEPTED").unwrap().decision_sha256, decision_digest);
        }
        {
            let ledger = Ledger::open(&path).unwrap();
            assert_eq!(ledger.verify_capability_assurance_decision_chain(&public_key_pem).unwrap(), 2);
            ledger.connection.execute_batch(
                "DROP TRIGGER immutable_capability_assurance_decisions_update;
                 UPDATE capability_assurance_decisions SET previous_sha256='ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff' WHERE decision_id=2;"
            ).unwrap();
            assert!(ledger.verify_capability_assurance_decision_chain(&public_key_pem).is_err());
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
        let _ = std::fs::remove_dir_all(key_dir);
    }

    #[test]
    fn corpus_methodology_router_accepts_islamic_medical_scholars() {
        assert_eq!(methodology_module_for_scholar("Abu Bakr Muhammad ibn Zakariya al-Razi"), Some("TAHAQQIQ"));
        assert_eq!(methodology_module_for_scholar("Abu al-Qasim Khalaf ibn al-Abbas al-Zahrawi"), Some("TAHAQQIQ"));
        assert_eq!(methodology_module_for_scholar("Ala al-Din Ali ibn Abi al-Hazm al-Qurashi (Ibn al-Nafis)"), Some("ISTIDLAL"));
        assert_eq!(methodology_module_for_scholar("Abu Marwan Abd al-Malik ibn Abi al-Ala ibn Zuhr"), Some("TAHAQQIQ"));
        assert_eq!(methodology_module_for_scholar("Abu al-Walid Muhammad ibn Ahmad ibn Rushd"), Some("ISTIDLAL"));
        assert_eq!(methodology_module_for_scholar("Abu Rayhan Muhammad ibn Ahmad al-Biruni"), Some("TARTEEB"));
        assert_eq!(methodology_module_for_scholar("Abu Ali al-Husayn ibn Abd Allah Ibn Sina"), Some("ISTIDLAL"));
    }

        use super::*;
    use crate::model::ProofStatus;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn db() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("mizan-ledger-{}-{}.sqlite3", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }
    fn report(status: ProofStatus) -> VerificationReport {
        VerificationReport { schema_version: 2, run_id: "run-test".into(), created_at_unix_ms: 1,
            project: "MIZAN".into(), module_name: "Mizan.Main".into(), theorem_name: "sum_of_naturals".into(),
            expected_statement: "statement".into(), status, lean_version: "Lean 4.19.0".into(),
            source_sha256: "artifact".into(), config_sha256: "config".into(), statement_sha256: "statement-hash".into(),
            axiom_dependencies: vec![], diagnostics: vec![], human_action_required: true }
    }

    #[test]
    fn signed_checkpoint_digest_detects_database_mutation() {
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        let checkpoint = ledger.checkpoint().unwrap();
        assert!(checkpoint.schema_objects > 0);
        let canonical = checkpoint.canonical_bytes().unwrap();
        assert_eq!(serde_json::from_slice::<LedgerCheckpoint>(&canonical).unwrap(), checkpoint);
        assert!(ledger.matches_checkpoint(&checkpoint).unwrap());
        ledger.record_report(&report(ProofStatus::FormallyProven)).unwrap();
        assert!(!ledger.matches_checkpoint(&checkpoint).unwrap());
        let updated = ledger.checkpoint().unwrap();
        assert!(ledger.matches_checkpoint(&updated).unwrap());
        ledger.connection.execute_batch("DROP TRIGGER immutable_verification_runs_update;").unwrap();
        assert!(!ledger.matches_checkpoint(&updated).unwrap(), "checkpoint must detect schema/trigger removal");
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    fn sample_corpus() -> (CorpusManifest, Vec<CorpusChunk>) {
        let text = "algebra test text".to_string();
        let source_sha = "a".repeat(64);
        let chunk_sha = sha256_hex(text.as_bytes());
        let source_id = "khwarizmi-algebra-cc0-2026".to_string();
        let scholar = "Muhammad ibn Musa al-Khwarizmi".to_string();
        let work = "al-Kitāb al-muḫtaṣar".to_string();
        let domain = vec!["mathematics".to_string(), "algebra".to_string()];
        let source_url = "https://example.org/algebra".to_string();
        let license = "CC0-1.0".to_string();
        let ingested_at = "2026-12-11T00:00:00Z".to_string();
        let manifest = CorpusManifest {
            source_id: source_id.clone(), scholar: scholar.clone(), methodology_module: "TARTEEB".into(),
            work: work.clone(), domain: domain.clone(), language: "Arabic".into(), source_url: source_url.clone(),
            license: license.clone(), source_sha256: source_sha.clone(), page_count: 1, chunk_count: 1,
            evidence_type: "TRANSCRIPTION_UNVERIFIED".into(), epistemic_status: "INGESTED_UNVERIFIED".into(),
            human_review_status: "PENDING_SCHOLAR_COLLATION".into(), eligible_as_formal_proof: false,
            ingested_at_utc: ingested_at.clone(),
        };
        let chunk_id = sha256_hex(format!("{source_id}|{source_sha}|1r|0|{chunk_sha}").as_bytes());
        let chunk = CorpusChunk {
            chunk_id, source_id, scholar, methodology_module: "TARTEEB".into(), work,
            domain, language: "Arabic".into(), page_or_folio: "1r".into(), chunk_index_on_page: 0,
            chunk_text: text, source_sha256: source_sha, chunk_sha256: chunk_sha, license, source_url,
            evidence_type: "TRANSCRIPTION_UNVERIFIED".into(), epistemic_status: "INGESTED_UNVERIFIED".into(),
            human_review_status: "PENDING_SCHOLAR_COLLATION".into(), eligible_as_formal_proof: false,
            ingested_at_utc: ingested_at,
        };
        (manifest, vec![chunk])
    }

    #[test]
    fn gdr_historical_evidence_must_resolve_to_the_same_ledger_chunk_and_folio() {
        use crate::research::{
            EvidenceOutcome, ResearchContext, ResearchDossier, ResearchDossierInput,
            ResearchEvidence, ResearchHypothesis, ResearchSource,
        };
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        let text = "transcription snippet from Ibn Zuhr witness".to_string();
        let source_sha = "c".repeat(64);
        let chunk_sha = sha256_hex(text.as_bytes());
        let source_id = "ibn-zuhr-or9128-test".to_string();
        let scholar = "Abu Marwan Abd al-Malik ibn Abi al-Ala ibn Zuhr".to_string();
        let work = "Kitab al-Taysir fi al-mudawat wa-al-tadbir".to_string();
        let domain = vec!["medicine".to_string(), "pharmacology".to_string()];
        let source_url = "https://www.qdl.qa/en/iiif/81055/vdc_100048155982.0x000001/manifest".to_string();
        let ingested_at = "2026-12-13T00:00:00Z".to_string();
        let manifest = CorpusManifest {
            source_id: source_id.clone(), scholar: scholar.clone(), methodology_module: "TAHAQQIQ".into(),
            work: work.clone(), domain: domain.clone(), language: "Arabic".into(), source_url: source_url.clone(),
            license: "PUBLIC-DOMAIN".into(), source_sha256: source_sha.clone(), page_count: 1, chunk_count: 1,
            evidence_type: "TRANSCRIPTION_UNVERIFIED".into(), epistemic_status: "INGESTED_UNVERIFIED".into(),
            human_review_status: "PENDING_SCHOLAR_COLLATION".into(), eligible_as_formal_proof: false,
            ingested_at_utc: ingested_at.clone(),
        };
        let chunk_id = sha256_hex(format!("{source_id}|{source_sha}|87v|0|{chunk_sha}").as_bytes());
        let chunk = CorpusChunk {
            chunk_id: chunk_id.clone(), source_id: source_id.clone(), scholar: scholar.clone(),
            methodology_module: "TAHAQQIQ".into(), work: work.clone(), domain: domain.clone(),
            language: "Arabic".into(), page_or_folio: "87v".into(), chunk_index_on_page: 0,
            chunk_text: text, source_sha256: source_sha, chunk_sha256: chunk_sha.clone(),
            license: "PUBLIC-DOMAIN".into(), source_url: source_url.clone(),
            evidence_type: "TRANSCRIPTION_UNVERIFIED".into(), epistemic_status: "INGESTED_UNVERIFIED".into(),
            human_review_status: "PENDING_SCHOLAR_COLLATION".into(), eligible_as_formal_proof: false,
            ingested_at_utc: ingested_at,
        };
        ledger.import_knowledge(&manifest, &[chunk]).unwrap();

        let make_dossier = |linked_chunk_id: String| {
            ResearchDossier::build(ResearchDossierInput {
                question: "What does the unverified transcription record?".into(),
                domain: vec!["history of medicine".into()],
                variables: vec![],
                assumptions: vec!["Transcription has not yet been specialist-collated.".into()],
                sources: vec![ResearchSource {
                    source_id: source_id.clone(),
                    citation: "British Library Or 9128, Ibn Zuhr, folio 87v".into(),
                    url: source_url.clone(),
                    license: "PUBLIC-DOMAIN".into(),
                    source_class: "CLASSICAL_MEDICAL_TEXT".into(),
                    epistemic_status: "TRANSCRIPTION_UNVERIFIED".into(),
                    witness_id: Some("British Library Oriental Manuscripts, Or 9128".into()),
                    page_or_folio: Some("87v".into()),
                    text_verification_status: Some("TRANSCRIPTION_UNVERIFIED".into()),
                    iiif_manifest_url: Some("https://www.qdl.qa/en/iiif/81055/vdc_100048155982.0x000001/manifest".into()),
                }],
                hypotheses: vec![ResearchHypothesis {
                    hypothesis_id: "h-historical-passage".into(),
                    statement: "The unverified transcription contains the described historical passage.".into(),
                    premises: vec![],
                }],
                evidence: vec![ResearchEvidence {
                    evidence_id: "e-historical-passage".into(),
                    hypothesis_id: "h-historical-passage".into(),
                    description: "Unverified transcription snippet; no positive or negative historical claim is made.".into(),
                    method: "UNVERIFIED_TRANSCRIPTION_RECORD".into(),
                    outcome: EvidenceOutcome::Inconclusive,
                    source_id: Some(source_id.clone()),
                    source_chunk_id: Some(linked_chunk_id),
                    source_page_or_folio: Some("87v".into()),
                    source_chunk_sha256: Some(chunk_sha.clone()),
                }],
                context: ResearchContext::default(),
                drug_development: None,
            accuracy_profile: None,
            source_package: None,
            source_report_sha256: None,
            bridge_sha256: None,
            bridge_generated_at_utc: None,
            candidate_count: None,
            }).unwrap()
        };

        let valid_dossier = make_dossier(chunk_id);
        assert!(ledger.record_research_dossier(&valid_dossier).is_ok());
        let absent_chunk_dossier = make_dossier("b".repeat(64));
        assert!(ledger.record_research_dossier(&absent_chunk_dossier)
            .unwrap_err().contains("absent from the MIZAN knowledge ledger"));
        assert_eq!(ledger.verify_research_dossier_chain().unwrap(), 1);
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn imports_searches_and_keeps_unverified_corpus_append_only() {
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        let (manifest, chunks) = sample_corpus();
        let anchor = ledger.checkpoint().unwrap();
        assert_eq!(ledger.import_knowledge(&manifest, &chunks).unwrap(), 1);
        assert_eq!(ledger.knowledge_counts().unwrap(), (1, 1));
        let results = ledger.search_knowledge("algebra", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].methodology_module, "TARTEEB");
        assert_eq!(results[0].epistemic_status, "INGESTED_UNVERIFIED");
        assert_eq!(ledger.import_knowledge(&manifest, &chunks).unwrap(), 0);
        assert!(ledger.matches_checkpoint_prefix(&anchor).unwrap());

        assert!(ledger.connection.execute(
            "UPDATE knowledge_chunks SET epistemic_status='VERIFIED' WHERE chunk_id=?1",
            [&chunks[0].chunk_id]
        ).is_err());
        assert!(ledger.connection.execute(
            "DELETE FROM knowledge_chunks WHERE chunk_id=?1", [&chunks[0].chunk_id]
        ).is_err());
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn checkpoint_prefix_accepts_append_only_growth_and_rejects_rollback_or_mutation() {
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        ledger.record_report(&report(ProofStatus::FormallyProven)).unwrap();
        let anchor = ledger.checkpoint().unwrap();
        let mut second = report(ProofStatus::FormallyProven);
        second.run_id = "run-test-2".into();
        second.created_at_unix_ms = 2;
        ledger.record_report(&second).unwrap();
        assert!(ledger.matches_checkpoint_prefix(&anchor).unwrap());
        assert!(!ledger.matches_checkpoint(&anchor).unwrap());

        ledger.connection.execute_batch("DROP TRIGGER immutable_verification_runs_update;").unwrap();
        ledger.connection.execute("UPDATE verification_runs SET status='UNKNOWN' WHERE run_id='run-test'", []).unwrap();
        assert!(!ledger.matches_checkpoint_prefix(&anchor).unwrap());
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn report_rows_are_append_only_and_decisions_require_matching_artifact() {
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        ledger.record_report(&report(ProofStatus::FormallyProven)).unwrap();
        assert!(ledger.connection.execute("UPDATE verification_runs SET status='UNKNOWN' WHERE run_id='run-test'", []).is_err());
        assert!(ledger.connection.execute("DELETE FROM verification_runs WHERE run_id='run-test'", []).is_err());
        let decision = HumanDecision { run_id: "run-test".into(), decision: "ACCEPTED".into(),
            actor: authority::AUTHORITY_KEY_ID.into(), rationale: "reviewed".into(), created_at_unix_ms: 2,
            source_sha256: "artifact".into(), statement_sha256: "statement-hash".into(),
            report_sha256: authority::report_sha256(&report(ProofStatus::FormallyProven)).unwrap(), signature_hex: "signed".into() };
        assert!(ledger.decide_signed(&decision, "tampered-artifact").is_err());
        let error = ledger.decide_signed(&decision, "artifact").unwrap_err();
        assert!(error.contains("disabled") || error.contains("invalid"));
        assert_eq!(ledger.connection.query_row("SELECT COUNT(*) FROM human_decisions", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        ledger.connection.execute("INSERT INTO human_decisions (run_id, decision, actor, rationale, created_at_unix_ms) VALUES ('run-test', 'REJECTED', 'legacy', 'legacy row', 3)", []).unwrap();
        assert!(ledger.connection.execute("UPDATE human_decisions SET rationale='forged' WHERE run_id='run-test'", []).is_err());
        drop(ledger); let _ = std::fs::remove_file(path);
    }

    #[test]
    fn discovery_and_formal_proof_are_persisted_atomically_and_append_only() {
        use crate::{discovery::discover_sequence, formalization::SequenceProofReport};
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        let candidate = discover_sequence(&[0, 1, 3, 6, 10, 15]).unwrap();
        let proof = SequenceProofReport {
            proof_id: "proof-test".into(), conjecture_id: candidate.conjecture_id.clone(),
            created_at_unix_ms: 2, status: "FORMALLY_PROVEN".into(),
            formalization: "test".into(), theorem_name: "test_bundle".into(),
            statement: "statement".into(), candidate_model: "model".into(),
            generated_lean_path: ".mizan/test.lean".into(), generated_lean_sha256: "generated".into(),
            artifact_sha256: "artifact".into(), lean_version: "Lean 4.19.0".into(),
            axiom_dependencies: vec![], checked_observations: 6, diagnostics: vec![],
            scope_limit: "model only".into(),
        };
        ledger.record_discovery_with_proof(&candidate, &proof).unwrap();
        assert!(ledger.connection.execute(
            "UPDATE sequence_conjectures SET status='TAMPERED' WHERE conjecture_id=?1", [&candidate.conjecture_id]
        ).is_err());
        assert!(ledger.connection.execute(
            "DELETE FROM sequence_conjectures WHERE conjecture_id=?1", [&candidate.conjecture_id]
        ).is_err());
        let reports = ledger.sequence_proofs(5).unwrap();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].proof_id, "proof-test");
        assert!(ledger.connection.execute(
            "UPDATE sequence_proof_reports SET status='TAMPERED' WHERE proof_id='proof-test'", []
        ).is_err());
        assert!(ledger.connection.execute(
            "DELETE FROM sequence_proof_reports WHERE proof_id='proof-test'", []
        ).is_err());
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn geometric_rolling_origin_diagnostics_survive_ledger_reopen() {
        use crate::discovery::discover_sequence;
        let path = db();
        let candidate = discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        assert_eq!(candidate.selected_family, "GEOMETRIC_INTEGER_RATIO");
        assert_eq!(candidate.adversarial_checks.len(), 2);
        assert!(candidate.adversarial_checks.iter().all(|check| check.status == "SURVIVED"));
        let expected = serde_json::to_value(&candidate).unwrap();

        {
            let mut ledger = Ledger::open(&path).unwrap();
            ledger.record_conjecture(&candidate).unwrap();
        }

        {
            let ledger = Ledger::open(&path).unwrap();
            let restored = ledger.conjectures(10).unwrap();
            assert_eq!(restored.len(), 1);
            assert_eq!(serde_json::to_value(&restored[0]).unwrap(), expected,
                "persisted conjecture must retain every family and rolling-origin diagnostic");
            assert_eq!(restored[0].tahaqqiq_status, "MULTI_ORIGIN_TESTED");
            assert_eq!(restored[0].adversarial_checks[0].prefix_observation_count, 2);
            assert_eq!(restored[0].adversarial_checks[0].predicted, Some(18));
            assert_eq!(restored[0].adversarial_checks[0].observed, 18);
            assert_eq!(restored[0].adversarial_checks[1].prefix_observation_count, 3);
            assert_eq!(restored[0].adversarial_checks[1].predicted, Some(54));
            assert_eq!(restored[0].adversarial_checks[1].observed, 54);
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn holdout_refuted_family_diagnostics_survive_ledger_reopen() {
        use crate::discovery::discover_sequence;
        let path = db();
        let candidate = discover_sequence(&[0, 1, 4, 9, 17]).unwrap();
        assert_eq!(candidate.status, "REFUTED_BY_HOLDOUT");
        assert_eq!(candidate.selected_family, "NO_FAMILY_SURVIVED_HOLDOUT");
        assert!(!candidate.family_hypotheses.is_empty());
        assert!(candidate.family_hypotheses.iter().all(|family| !family.holdout_match));
        let expected = serde_json::to_value(&candidate).unwrap();

        {
            let mut ledger = Ledger::open(&path).unwrap();
            ledger.record_conjecture(&candidate).unwrap();
        }

        {
            let ledger = Ledger::open(&path).unwrap();
            let restored = ledger.conjectures(10).unwrap();
            assert_eq!(restored.len(), 1);
            assert_eq!(serde_json::to_value(&restored[0]).unwrap(), expected,
                "a refuted candidate and all family diagnostics must remain auditable after restart");
            assert_eq!(restored[0].status, "REFUTED_BY_HOLDOUT");
            assert_eq!(restored[0].family_selection_status, "NO_FAMILY_SURVIVED_HOLDOUT");
            assert!(restored[0].family_hypotheses.iter().all(|family| {
                !family.holdout_match && family.status == "HOLDOUT_REFUTED"
            }));
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
    }

    #[test]
    fn refuses_acceptance_of_unproven_run() {
        let path = db();
        let mut ledger = Ledger::open(&path).unwrap();
        ledger.record_report(&report(ProofStatus::ProofFailed("sorryAx".into()))).unwrap();
        let decision = HumanDecision { run_id: "run-test".into(), decision: "ACCEPTED".into(),
            actor: authority::AUTHORITY_KEY_ID.into(), rationale: "try".into(), created_at_unix_ms: 2,
            source_sha256: "artifact".into(), statement_sha256: "statement-hash".into(),
            report_sha256: authority::report_sha256(&report(ProofStatus::ProofFailed("sorryAx".into()))).unwrap(), signature_hex: "signed".into() };
        assert!(ledger.decide_signed(&decision, "artifact").is_err());
        drop(ledger); let _ = std::fs::remove_file(path);
    }

    #[test]
    fn research_human_review_requires_ed25519_and_is_bound_to_immutable_dossier() {
        use crate::research::{ResearchContext, ResearchDossierInput, ResearchHypothesis, ResearchHumanDecision};
        use std::process::Command;
        let path = db();
        let key_dir = std::env::temp_dir().join(format!("mizan-review-key-{}-{}", std::process::id(), authority::now_unix_ms()));
        std::fs::create_dir_all(&key_dir).unwrap();
        let private = key_dir.join("review-private.pem");
        let public = key_dir.join("review-public.pem");
        let generated = Command::new("openssl")
            .args(["genpkey", "-algorithm", "ED25519", "-out"]).arg(&private).output().unwrap();
        assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
        let exported = Command::new("openssl").arg("pkey").arg("-in").arg(&private)
            .args(["-pubout", "-out"]).arg(&public).output().unwrap();
        assert!(exported.status.success(), "{}", String::from_utf8_lossy(&exported.stderr));
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let public_pem = std::fs::read_to_string(&public).unwrap();
        let input = ResearchDossierInput {
            question: "Does X affect Y?".into(), domain: vec!["biology".into()],
            variables: vec![], assumptions: vec![], sources: vec![],
            hypotheses: vec![ResearchHypothesis { hypothesis_id: "h1".into(), statement: "X affects Y".into(), premises: vec![] }],
            evidence: vec![], context: ResearchContext::default(), drug_development: None,
            accuracy_profile: None,
            source_package: None,
            source_report_sha256: None,
            bridge_sha256: None,
            bridge_generated_at_utc: None,
            candidate_count: None,
        };
        let dossier = ResearchDossier::build(input).unwrap();
        let mut ledger = Ledger::open(&path).unwrap();
        let checkpoint = ledger.checkpoint().unwrap();
        let dossier_digest = ledger.record_research_dossier(&dossier).unwrap();
        assert!(ledger.matches_checkpoint_prefix(&checkpoint).unwrap(),
            "new human-review tables must not silently alter legacy v3 checkpoint scope");
        let timestamp = authority::now_unix_ms();
        let rationale = "Human reviewer examined the dossier and its limits.";
        let payload = authority::research_decision_payload_bytes(
            &dossier.dossier_id, &dossier_digest, "ACCEPTED", rationale, timestamp
        ).unwrap();
        let signature = authority::sign_payload_with_private_key(&payload, &private).unwrap();
        let decision = ResearchHumanDecision {
            dossier_id: dossier.dossier_id.clone(), dossier_record_sha256: dossier_digest,
            decision: "ACCEPTED".into(), actor: authority::AUTHORITY_KEY_ID.into(),
            rationale: rationale.into(), created_at_unix_ms: timestamp, signature_hex: signature,
        };
        let record_digest = ledger.record_research_decision_signed(&decision, &public_pem).unwrap();
        assert_eq!(record_digest.len(), 64);
        assert_eq!(ledger.research_decisions(10).unwrap(), vec![decision.clone()]);
        assert_eq!(ledger.verify_research_decision_chain(&public_pem).unwrap(), 1);
        assert!(ledger.matches_checkpoint_prefix(&checkpoint).unwrap(),
            "human-review append must remain outside the legacy v3 checkpoint scope");
        assert!(ledger.record_research_decision_signed(&decision, &public_pem).is_err(),
            "one immutable first decision per dossier prevents silent replacement");
        assert!(ledger.connection.execute(
            "UPDATE research_dossier_decisions SET decision_json='{}' WHERE dossier_id=?1", [&dossier.dossier_id]
        ).is_err());
        assert!(ledger.connection.execute(
            "DELETE FROM research_dossier_decisions WHERE dossier_id=?1", [&dossier.dossier_id]
        ).is_err());
        assert_eq!(ledger.verify_research_dossier_chain().unwrap(), 1);
        drop(ledger);
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_dir_all(key_dir);
    }

    #[test]
    fn research_human_review_rejects_wrong_dossier_digest_and_unsigned_decisions() {
        use crate::research::{ResearchContext, ResearchDossierInput, ResearchHypothesis, ResearchHumanDecision};
        let path = db();
        let input = ResearchDossierInput {
            question: "Can a claim be reproduced?".into(), domain: vec!["science".into()],
            variables: vec![], assumptions: vec![], sources: vec![],
            hypotheses: vec![ResearchHypothesis { hypothesis_id: "h1".into(), statement: "Claim".into(), premises: vec![] }],
            evidence: vec![], context: ResearchContext::default(), drug_development: None,
            accuracy_profile: None,
            source_package: None,
            source_report_sha256: None,
            bridge_sha256: None,
            bridge_generated_at_utc: None,
            candidate_count: None,
        };
        let dossier = ResearchDossier::build(input).unwrap();
        let mut ledger = Ledger::open(&path).unwrap();
        let dossier_digest = ledger.record_research_dossier(&dossier).unwrap();
        let decision = ResearchHumanDecision {
            dossier_id: dossier.dossier_id.clone(), dossier_record_sha256: dossier_digest,
            decision: "REJECTED".into(), actor: authority::AUTHORITY_KEY_ID.into(),
            rationale: "Reviewed".into(), created_at_unix_ms: 7, signature_hex: "00".into(),
        };
        let error = ledger.record_research_decision_signed(&decision, "").unwrap_err();
        assert!(error.contains("disabled"), "empty production trust anchor must fail closed: {error}");
        assert_eq!(ledger.research_decisions(10).unwrap().len(), 0);
        drop(ledger);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn etd_worm_checkpoint_rejects_malformed_or_future_payloads() {
        let path = db();
        let (_record, organization_public_key, _key_dir) =
            crate::clinical_etd_authority::tests::make_signed_test_record_for_ledger();
        let ledger = Ledger::open(&path).unwrap();
        let genesis = ledger.clinical_etd_panel_approval_checkpoint(
            &organization_public_key, true
        ).unwrap();

        let mut unknown = genesis.clone();
        unknown["unexpected"] = serde_json::json!(true);
        assert!(ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
            &unknown, &organization_public_key, true
        ).is_err());

        let mut malformed_head = genesis.clone();
        malformed_head["chain_head_sha256"] = serde_json::json!("not-a-digest");
        assert!(ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
            &malformed_head, &organization_public_key, true
        ).is_err());

        let mut future = genesis;
        future["created_at_unix_ms"] =
            serde_json::json!(authority::now_unix_ms().saturating_add(10 * 60 * 1000));
        assert!(ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
            &future, &organization_public_key, true
        ).unwrap_err().contains("future"));

        drop(ledger);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn signed_etd_panel_decisions_replay_idempotently_and_remain_append_only() {
        let path = db();
        let (record, organization_public_key, key_dir) =
            crate::clinical_etd_authority::tests::make_signed_test_record_for_ledger();
        {
            let mut ledger = Ledger::open(&path).unwrap();
            let checkpoint = ledger.checkpoint().unwrap();
            let worm_genesis = ledger.clinical_etd_panel_approval_checkpoint(
                &organization_public_key, true
            ).unwrap();
            assert_eq!(worm_genesis["decision_count"], 0);

            let disabled = ledger.record_clinical_etd_panel_decision(
                &record, "", true
            ).unwrap_err();
            assert!(disabled.contains("disabled"));
            assert_eq!(ledger.clinical_etd_panel_decisions(10).unwrap().len(), 0);

            let production_rejection = ledger.record_clinical_etd_panel_decision(
                &record, &organization_public_key, false
            ).unwrap_err();
            assert!(production_rejection.contains("synthetic"));

            let record_digest = ledger.record_clinical_etd_panel_decision(
                &record, &organization_public_key, true
            ).unwrap();
            assert_eq!(record_digest.len(), 64);
            assert_eq!(ledger.record_clinical_etd_panel_decision(
                &record, &organization_public_key, true
            ).unwrap(), record_digest, "same exact signed decision must be idempotent");
            assert_eq!(ledger.clinical_etd_panel_decisions(10).unwrap().len(), 1);
            assert_eq!(ledger.verify_clinical_etd_panel_decision_chain(
                &organization_public_key, true
            ).unwrap(), 1);
            assert!(ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
                &worm_genesis, &organization_public_key, true
            ).unwrap(), "a local append must remain an extension of the external genesis checkpoint");
            let worm_after_append = ledger.clinical_etd_panel_approval_checkpoint(
                &organization_public_key, true
            ).unwrap();
            assert_eq!(worm_after_append["decision_count"], 1);
            assert!(ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
                &worm_after_append, &organization_public_key, true
            ).unwrap());
            let mut forged_worm_checkpoint = worm_after_append.clone();
            forged_worm_checkpoint["chain_head_sha256"] = serde_json::json!("f".repeat(64));
            assert!(!ledger.matches_clinical_etd_panel_approval_checkpoint_prefix(
                &forged_worm_checkpoint, &organization_public_key, true
            ).unwrap(), "altered external chain head must not match local state");
            assert!(ledger.matches_checkpoint(&checkpoint).unwrap(),
                "EtD panel ledger must remain outside the existing v3 checkpoint digest domain");
            assert!(ledger.connection.execute(
                "UPDATE clinical_etd_panel_decisions SET record_json='{}' WHERE decision_id=?1",
                [record["decision_id"].as_str().unwrap()]
            ).is_err());
            assert!(ledger.connection.execute(
                "DELETE FROM clinical_etd_panel_decisions WHERE decision_id=?1",
                [record["decision_id"].as_str().unwrap()]
            ).is_err());

            let mut tampered_record_digest = record.clone();
            tampered_record_digest["record_sha256"] = serde_json::json!("0".repeat(64));
            assert!(ledger.record_clinical_etd_panel_decision(
                &tampered_record_digest, &organization_public_key, true
            ).is_err(), "tampered signed-record digest must be rejected before ledger append");

            let mut tampered = record.clone();
            tampered["exact_source_inputs"]["decision_json_utf8"] = serde_json::json!("{}");
            assert!(ledger.record_clinical_etd_panel_decision(
                &tampered, &organization_public_key, true
            ).is_err(), "tampered source bytes must not reach the ledger");
        }
        {
            let ledger = Ledger::open(&path).unwrap();
            assert_eq!(ledger.clinical_etd_panel_decisions(10).unwrap().len(), 1);
            assert_eq!(ledger.verify_clinical_etd_panel_decision_chain(
                &organization_public_key, true
            ).unwrap(), 1, "signature, source replay and chain must survive ledger reopen");
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite3-shm"));
        let _ = std::fs::remove_dir_all(key_dir);
    }

}

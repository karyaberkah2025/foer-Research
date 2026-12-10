use crate::{authority, discovery::SequenceConjecture, formalization::SequenceProofReport, model::{HumanDecision, VerificationReport}};
use rusqlite::{params, types::ValueRef, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

pub struct Ledger { connection: Connection }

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
             BEFORE DELETE ON knowledge_chunks BEGIN SELECT RAISE(ABORT, 'knowledge chunks are append-only'); END;"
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
        validate_checkpoint_v2(checkpoint)?;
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

fn checkpoint_queries() -> [(&'static str, &'static str); 7] {
    [
        ("schema_objects", "SELECT type, name, tbl_name, sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' AND type IN ('table', 'index', 'trigger') ORDER BY type, name"),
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
}

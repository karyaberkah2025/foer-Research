use crate::{authority, discovery::SequenceConjecture, formalization::SequenceProofReport, model::{HumanDecision, VerificationReport}};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Ledger { connection: Connection }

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
             BEFORE DELETE ON human_decisions BEGIN SELECT RAISE(ABORT, 'human decisions are append-only'); END;"
        ).map_err(|e| format!("cannot initialize MIZAN ledger: {e}"))?;
        ensure_column(&connection, "human_decisions", "source_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "statement_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "report_sha256", "TEXT NOT NULL DEFAULT ''")?;
        ensure_column(&connection, "human_decisions", "signature_hex", "TEXT NOT NULL DEFAULT 'LEGACY_UNSIGNED'")?;
        Ok(Self { connection })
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

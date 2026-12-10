use crate::{discovery::SequenceConjecture, model::{HumanDecision, VerificationReport}};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Ledger {
    connection: Connection,
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create ledger directory: {error}"))?;
        }
        let connection = Connection::open(path)
            .map_err(|error| format!("cannot open MIZAN ledger: {error}"))?;
        connection
            .execute_batch(
                "PRAGMA foreign_keys = ON;
                 PRAGMA journal_mode = WAL;
                 CREATE TABLE IF NOT EXISTS verification_runs (
                    run_id TEXT PRIMARY KEY,
                    created_at_unix_ms INTEGER NOT NULL,
                    project TEXT NOT NULL,
                    module_name TEXT NOT NULL,
                    theorem_name TEXT NOT NULL,
                    status TEXT NOT NULL,
                    source_sha256 TEXT NOT NULL,
                    report_json TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_verification_runs_created
                    ON verification_runs(created_at_unix_ms DESC);
                 CREATE TABLE IF NOT EXISTS sequence_conjectures (
                    conjecture_id TEXT PRIMARY KEY,
                    created_at_unix_ms INTEGER NOT NULL,
                    status TEXT NOT NULL,
                    method TEXT NOT NULL,
                    conjecture_json TEXT NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_sequence_conjectures_created
                    ON sequence_conjectures(created_at_unix_ms DESC);
                 CREATE TABLE IF NOT EXISTS human_decisions (
                    decision_id INTEGER PRIMARY KEY AUTOINCREMENT,
                    run_id TEXT NOT NULL REFERENCES verification_runs(run_id),
                    decision TEXT NOT NULL CHECK(decision IN ('ACCEPTED', 'REJECTED')),
                    actor TEXT NOT NULL,
                    rationale TEXT NOT NULL,
                    created_at_unix_ms INTEGER NOT NULL,
                    UNIQUE(run_id)
                 );",
            )
            .map_err(|error| format!("cannot initialize MIZAN ledger: {error}"))?;
        Ok(Self { connection })
    }

    pub fn record_report(&mut self, report: &VerificationReport) -> Result<(), String> {
        let json = serde_json::to_string(report)
            .map_err(|error| format!("cannot serialize verification report: {error}"))?;
        self.connection
            .execute(
                "INSERT INTO verification_runs
                 (run_id, created_at_unix_ms, project, module_name, theorem_name, status, source_sha256, report_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    report.run_id,
                    report.created_at_unix_ms as i64,
                    report.project,
                    report.module_name,
                    report.theorem_name,
                    report.status.label(),
                    report.source_sha256,
                    json
                ],
            )
            .map_err(|error| format!("cannot persist verification report: {error}"))?;
        Ok(())
    }

    pub fn history(&self, limit: usize) -> Result<Vec<VerificationReport>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT report_json FROM verification_runs
                 ORDER BY created_at_unix_ms DESC LIMIT ?1",
            )
            .map_err(|error| format!("cannot query verification history: {error}"))?;
        let rows = statement
            .query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|error| format!("cannot read verification history: {error}"))?;

        rows.map(|row| {
            let json = row.map_err(|error| error.to_string())?;
            serde_json::from_str(&json).map_err(|error| error.to_string())
        })
        .collect()
    }

    pub fn record_conjecture(&mut self, conjecture: &SequenceConjecture) -> Result<(), String> {
        let json = serde_json::to_string(conjecture)
            .map_err(|error| format!("cannot serialize sequence conjecture: {error}"))?;
        self.connection
            .execute(
                "INSERT INTO sequence_conjectures
                 (conjecture_id, created_at_unix_ms, status, method, conjecture_json)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    conjecture.conjecture_id,
                    conjecture.created_at_unix_ms as i64,
                    conjecture.status,
                    conjecture.method,
                    json
                ],
            )
            .map_err(|error| format!("cannot persist sequence conjecture: {error}"))?;
        Ok(())
    }

    pub fn conjectures(&self, limit: usize) -> Result<Vec<SequenceConjecture>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT conjecture_json FROM sequence_conjectures
                 ORDER BY created_at_unix_ms DESC LIMIT ?1",
            )
            .map_err(|error| format!("cannot query conjecture history: {error}"))?;
        let rows = statement
            .query_map([limit as i64], |row| row.get::<_, String>(0))
            .map_err(|error| format!("cannot read conjecture history: {error}"))?;

        rows.map(|row| {
            let json = row.map_err(|error| error.to_string())?;
            serde_json::from_str(&json).map_err(|error| error.to_string())
        })
        .collect()
    }

    pub fn decide(
        &mut self,
        run_id: &str,
        decision: &str,
        actor: &str,
        rationale: &str,
    ) -> Result<HumanDecision, String> {
        let decision = decision.to_ascii_uppercase();
        if decision != "ACCEPTED" && decision != "REJECTED" {
            return Err("decision must be ACCEPTED or REJECTED".into());
        }
        if actor.trim().is_empty() || rationale.trim().is_empty() {
            return Err("human actor and rationale are mandatory".into());
        }

        let transaction = self
            .connection
            .transaction()
            .map_err(|error| format!("cannot begin human decision transaction: {error}"))?;
        let status: Option<String> = transaction
            .query_row(
                "SELECT status FROM verification_runs WHERE run_id = ?1",
                [run_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| format!("cannot read verification run: {error}"))?;

        let Some(status) = status else {
            return Err(format!("verification run not found: {run_id}"));
        };
        if decision == "ACCEPTED" && status != "FORMALLY_PROVEN" {
            return Err("only FORMALLY_PROVEN runs can be accepted".into());
        }

        let created_at_unix_ms = now_unix_ms();
        transaction
            .execute(
                "INSERT INTO human_decisions (run_id, decision, actor, rationale, created_at_unix_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![run_id, decision, actor.trim(), rationale.trim(), created_at_unix_ms as i64],
            )
            .map_err(|error| format!("human decision was not recorded: {error}"))?;
        transaction
            .commit()
            .map_err(|error| format!("cannot commit human decision: {error}"))?;

        Ok(HumanDecision {
            run_id: run_id.to_owned(),
            decision,
            actor: actor.trim().to_owned(),
            rationale: rationale.trim().to_owned(),
            created_at_unix_ms,
        })
    }
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ProofStatus, VerificationReport};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_database() -> std::path::PathBuf {
        let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("mizan-ledger-{}-{id}.sqlite3", std::process::id()))
    }

    fn report(status: ProofStatus) -> VerificationReport {
        VerificationReport {
            schema_version: 1,
            run_id: "test-run-001".into(),
            created_at_unix_ms: 1,
            project: "MIZAN".into(),
            module_name: "Mizan.Main".into(),
            theorem_name: "sum_of_naturals".into(),
            status,
            lean_version: "Lean 4.19.0".into(),
            source_sha256: "abc".into(),
            axiom_dependencies: vec![],
            diagnostics: vec![],
            human_action_required: true,
        }
    }

    #[test]
    fn persists_reports_and_requires_human_acceptance() {
        let path = temporary_database();
        let mut ledger = Ledger::open(&path).unwrap();
        ledger.record_report(&report(ProofStatus::FormallyProven)).unwrap();
        let history = ledger.history(10).unwrap();
        assert_eq!(history.len(), 1);
        let decision = ledger.decide("test-run-001", "ACCEPTED", "human", "reviewed proof").unwrap();
        assert_eq!(decision.decision, "ACCEPTED");
        assert!(ledger.decide("test-run-001", "REJECTED", "human", "duplicate").is_err());
        drop(ledger);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn refuses_acceptance_of_unproven_run() {
        let path = temporary_database();
        let mut ledger = Ledger::open(&path).unwrap();
        ledger.record_report(&report(ProofStatus::ProofFailed("sorryAx".into()))).unwrap();
        assert!(ledger.decide("test-run-001", "ACCEPTED", "human", "try").is_err());
        drop(ledger);
        let _ = std::fs::remove_file(&path);
    }
}

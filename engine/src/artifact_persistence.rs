//! Safe publication of clinical pipeline artifacts and their assurance records.
//!
//! Filesystem publication precedes the append-only ledger write. This prevents a
//! failed artifact write from leaving a ledger record that points to a missing
//! deliverable. The filesystem and SQLite cannot share one atomic transaction;
//! a process crash between the two operations can leave an unledgered artifact,
//! but never a ledger record created before successful artifact publication.
use crate::{
    capability_assurance::{AssuranceReport, CapabilityClaim},
    ledger::Ledger,
};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn parent_directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

/// Atomically publish a new file without replacing an existing destination.
/// A same-directory hard link provides an atomic no-clobber publication step.
pub fn write_new_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let file_name = path.file_name()
        .ok_or_else(|| "artifact output path must name a file".to_string())?
        .to_string_lossy();
    let parent = parent_directory(path);
    let mut temporary_path = None;
    let mut temporary_file = None;

    for _ in 0..32 {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(
            ".{file_name}.mizan-tmp-{}-{sequence}",
            std::process::id()
        ));
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => {
                temporary_path = Some(candidate);
                temporary_file = Some(file);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create artifact staging file: {error}")),
        }
    }

    let temporary_path = temporary_path
        .ok_or_else(|| "cannot allocate a unique artifact staging file after 32 attempts".to_string())?;
    let mut file = temporary_file.expect("staging path and file are created together");
    if let Err(error) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("cannot durably write staged artifact: {error}"));
    }
    drop(file);

    if let Err(error) = fs::hard_link(&temporary_path, path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("cannot atomically publish artifact without replacing an existing file: {error}"));
    }
    if let Err(error) = fs::remove_file(&temporary_path) {
        return match fs::remove_file(path) {
            Ok(()) => Err(format!("artifact was linked but staging-file cleanup failed; published link was removed: {error}")),
            Err(cleanup_error) => Err(format!("artifact staging-file cleanup failed: {error}; published artifact cleanup also failed: {cleanup_error}; inspect both paths")),
        };
    }
    if let Err(error) = File::open(parent).and_then(|directory| directory.sync_all()) {
        return match fs::remove_file(path) {
            Ok(()) => {
                let _ = File::open(parent).and_then(|directory| directory.sync_all());
                Err(format!("cannot sync artifact output directory; published artifact was removed: {error}"))
            }
            Err(cleanup_error) => Err(format!("cannot sync artifact output directory: {error}; rollback also failed: {cleanup_error}; artifact may remain at {}", path.display())),
        };
    }
    Ok(())
}

/// Publish the complete artifact first, then append the assurance record.
/// If ledger append fails, remove the just-published artifact; if cleanup also
/// fails, report that the remaining artifact is unledgered rather than hiding it.
pub fn persist_pipeline_output(
    ledger: &mut Ledger,
    output_path: &Path,
    output_bytes: &[u8],
    claim: &CapabilityClaim,
) -> Result<(String, AssuranceReport), String> {
    write_new_atomically(output_path, output_bytes)?;
    let artifact_sha256 = format!("{:x}", Sha256::digest(output_bytes));
    match ledger.record_capability_assurance_with_artifact(
        claim, &output_path.to_string_lossy(), &artifact_sha256
    ) {
        Ok(record) => Ok(record),
        Err(ledger_error) => match ledger.capability_assurance_artifact_by_digest(&artifact_sha256) {
            Ok(Some((record_sha256, recorded_path))) if recorded_path == output_path.to_string_lossy().to_string() => {
                // The COMMIT result may be ambiguous. Verify the referenced bytes
                // before preserving the artifact as the committed ledger target.
                match fs::read(output_path) {
                    Ok(bytes) if format!("{:x}", Sha256::digest(&bytes)) == artifact_sha256 => Err(format!(
                        "assurance append returned an error but its artifact binding is present and bytes match (record {record_sha256}); artifact preserved for reconciliation: {ledger_error}"
                    )),
                    Ok(_) => Err(format!(
                        "assurance binding exists (record {record_sha256}) but artifact bytes no longer match its recorded digest; artifact preserved for forensic review: {ledger_error}"
                    )),
                    Err(read_error) => Err(format!(
                        "assurance binding exists (record {record_sha256}) but bound artifact cannot be read: {read_error}; ledger record retained: {ledger_error}"
                    )),
                }
            }
            Ok(Some((record_sha256, recorded_path))) => Err(format!(
                "assurance append returned an error and artifact digest is bound to unexpected path {recorded_path} (record {record_sha256}); artifact preserved: {ledger_error}"
            )),
            Ok(None) => match ledger.verify_capability_assurance_chain() {
                Ok(_) => match fs::remove_file(output_path) {
                    Ok(()) => {
                        let _ = File::open(parent_directory(output_path))
                            .and_then(|directory| directory.sync_all());
                        Err(format!(
                            "assurance record and artifact binding are absent after verified ledger read; artifact cleanup completed: {ledger_error}"
                        ))
                    }
                    Err(cleanup_error) => Err(format!(
                        "assurance append failed: {ledger_error}; artifact cleanup also failed: {cleanup_error}; an unledgered artifact remains at {}",
                        output_path.display()
                    )),
                },
                Err(reconcile_error) => Err(format!(
                    "assurance append outcome is ambiguous and ledger chain could not be verified: {ledger_error}; {reconcile_error}; artifact preserved at {}",
                    output_path.display()
                )),
            },
            Err(reconcile_error) => Err(format!(
                "assurance append outcome is ambiguous; ledger reconciliation failed: {ledger_error}; {reconcile_error}; artifact preserved at {}",
                output_path.display()
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clinical_research_pipeline;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mizan-artifact-publication-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn claim(bytes: &[u8]) -> CapabilityClaim {
        let digest = format!("{:x}", Sha256::digest(bytes));
        clinical_research_pipeline::assurance_claim(&digest)
    }

    #[test]
    fn atomically_publishes_complete_bytes_without_clobbering_existing_output() {
        let dir = temp_dir("atomic");
        let output = dir.join("artifact.json");
        write_new_atomically(&output, b"complete-artifact").unwrap();
        assert_eq!(fs::read(&output).unwrap(), b"complete-artifact");
        assert!(write_new_atomically(&output, b"replacement").is_err());
        assert_eq!(fs::read(&output).unwrap(), b"complete-artifact");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_artifact_publication_does_not_append_assurance_record() {
        let dir = temp_dir("missing-parent");
        let database = dir.join("ledger.sqlite3");
        let output = dir.join("missing").join("artifact.json");
        let mut ledger = Ledger::open(&database).unwrap();
        assert!(persist_pipeline_output(&mut ledger, &output, b"artifact", &claim(b"artifact")).is_err());
        assert_eq!(ledger.verify_capability_assurance_chain().unwrap(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ledger_rejection_removes_the_newly_published_artifact() {
        let dir = temp_dir("ledger-reject");
        let database = dir.join("ledger.sqlite3");
        let output = dir.join("artifact.json");
        let mut ledger = Ledger::open(&database).unwrap();
        let rejected_claim = CapabilityClaim {
            evidence: Vec::new(),
            ..claim(b"artifact")
        };
        let error = persist_pipeline_output(&mut ledger, &output, b"artifact", &rejected_claim)
            .expect_err("ledger must reject an artifact claim with no digest-bound evidence");
        assert!(error.contains("artifact digest must be bound by at least one evidence record"));
        assert!(error.contains("artifact cleanup completed"));
        assert!(!output.exists());
        assert_eq!(ledger.verify_capability_assurance_chain().unwrap(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn successful_publication_precedes_and_records_assurance() {
        let dir = temp_dir("success");
        let database = dir.join("ledger.sqlite3");
        let output = dir.join("artifact.json");
        let mut ledger = Ledger::open(&database).unwrap();
        let (record_sha256, report) =
            persist_pipeline_output(&mut ledger, &output, b"complete-artifact", &claim(b"complete-artifact")).unwrap();
        assert_eq!(fs::read(&output).unwrap(), b"complete-artifact");
        assert_eq!(record_sha256.len(), 64);
        assert_eq!(ledger.verify_capability_assurance_chain().unwrap(), 1);
        let artifact_sha256 = format!("{:x}", Sha256::digest(b"complete-artifact"));
        let binding = ledger.capability_assurance_artifact_by_digest(&artifact_sha256).unwrap();
        assert!(binding.is_some());
        fs::remove_dir_all(dir).unwrap();
    }
}

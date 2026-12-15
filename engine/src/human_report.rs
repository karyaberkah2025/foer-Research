//! Human-readable research result reports.
//!
//! Goal: let a researcher understand what MIZAN claimed, why the status is
//! what it is, how the four-scholar methodology was applied, and what the
//! hard limits of the claim are — without reading raw JSON or Lean source.

use crate::{
    discovery::SequenceConjecture,
    formalization::SequenceProofReport,
    methodology::MethodologyStep,
};

/// Produce a plain-text research report that a non-formal researcher can read.
pub fn sequence_research_report(
    candidate: &SequenceConjecture,
    proof: Option<&SequenceProofReport>,
) -> String {
    let mut out = String::new();

    out.push_str("================================================================================\n");
    out.push_str("MIZAN — LAPORAN HASIL RISET (Human-Readable)\n");
    out.push_str("================================================================================\n\n");

    // 1. Identity
    out.push_str(&format!("ID Kandidat     : {}\n", candidate.conjecture_id));
    if let Some(p) = proof {
        out.push_str(&format!("ID Bukti        : {}\n", p.proof_id));
    }
    out.push_str(&format!("Waktu (unix ms): {}\n\n", candidate.created_at_unix_ms));

    // 2. Plain-language claim
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("1. KLAIM YANG DIAJUKAN\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str(&format!("Observasi yang diberikan : {:?}\n", candidate.observations));
    out.push_str(&format!("Formula yang diusulkan   : {}\n", candidate.formula));
    out.push_str(&format!("Prediksi langkah berikutnya: a({}) = {}\n", candidate.next_index, candidate.next_prediction));
    out.push_str(&format!("Keluarga model terpilih  : {}\n\n", candidate.selected_family));

    // 3. Epistemic status (the most important section for trust)
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("2. STATUS EPISTEMIK (apa arti hasil ini)\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    let (status_label, status_explain) = epistemic_explanation(candidate, proof);
    out.push_str(&format!("Status utama : {}\n", status_label));
    out.push_str(&format!("Penjelasan   : {}\n\n", status_explain));

    if let Some(p) = proof {
        out.push_str(&format!("Status formalisasi Lean : {}\n", p.status));
        if !p.theorem_name.is_empty() {
            out.push_str(&format!("Nama theorem            : {}\n", p.theorem_name));
        }
        if !p.statement.is_empty() {
            out.push_str(&format!("Pernyataan formal       : {}\n", p.statement));
        }
        if !p.axiom_dependencies.is_empty() {
            out.push_str(&format!("Axiom yang dipakai      : {}\n", p.axiom_dependencies.join(", ")));
        }
        out.push_str(&format!("Lean version            : {}\n", p.lean_version));
        if !p.generated_lean_sha256.is_empty() {
            out.push_str(&format!("SHA-256 sumber Lean     : {}\n", p.generated_lean_sha256));
        }
        if !p.artifact_sha256.is_empty() {
            out.push_str(&format!("SHA-256 artefak trusted : {}\n", p.artifact_sha256));
        }
        out.push('\n');
    }

    // 4. Four-scholar methodology in human language
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("3. JEJAK METODOLOGI EMPAT INTELEKTUAL\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("Setiap tahap di bawah ini adalah interpretasi rekayasa modern yang terinspirasi\n");
    out.push_str("dari tradisi intelektual, bukan klaim bahwa tokoh tersebut menulis software ini.\n\n");

    if candidate.methodology_trace.is_empty() {
        out.push_str("(Tidak ada methodology_trace yang tersimpan pada kandidat ini.)\n\n");
    } else {
        for step in &candidate.methodology_trace {
            out.push_str(&format_methodology_step(step));
            out.push('\n');
        }
    }

    // 5. Empirical checks
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("4. PEMERIKSAAN EMPIRIS\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str(&format!("Holdout index          : {}\n", candidate.holdout_index));
    out.push_str(&format!("Prediksi holdout       : {}\n", candidate.holdout_prediction));
    out.push_str(&format!("Observasi holdout      : {}\n", candidate.holdout_observation));
    out.push_str(&format!("Holdout cocok?         : {}\n", if candidate.holdout_match { "YA" } else { "TIDAK" }));
    out.push_str(&format!("Status TAHAQQIQ        : {}\n", candidate.tahaqqiq_status));
    out.push_str(&format!("Status seleksi keluarga: {}\n\n", candidate.family_selection_status));

    if !candidate.adversarial_checks.is_empty() {
        out.push_str("Uji rolling-origin (prefix models):\n");
        for check in &candidate.adversarial_checks {
            let pred = check.predicted.map(|v| v.to_string()).unwrap_or_else(|| "-".into());
            out.push_str(&format!(
                "  - prefix={} | prediksi={} | observasi={} | status={}\n",
                check.prefix_observation_count, pred, check.observed, check.status
            ));
        }
        out.push('\n');
    }

    // 6. Hard limits (critical for trust)
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("5. BATAS KLAIM (WAJIB DIBACA)\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str(&format!("{}\n\n", candidate.limitation));
    if let Some(p) = proof {
        if !p.scope_limit.is_empty() {
            out.push_str(&format!("Batas formalisasi: {}\n\n", p.scope_limit));
        }
        if !p.diagnostics.is_empty() {
            out.push_str("Diagnostik formalisasi:\n");
            for d in &p.diagnostics {
                out.push_str(&format!("  - {}\n", d));
            }
            out.push('\n');
        }
    }

    out.push_str("Catatan penting:\n");
    out.push_str("- FORMALLY_PROVEN berarti kernel Lean menerima bukti relatif terhadap definisi,\n");
    out.push_str("  asumsi, library, dan axiom yang dilaporkan. Itu BUKAN persetujuan manusia.\n");
    out.push_str("- HUMAN_ACCEPTED hanya boleh muncul setelah keputusan manusia yang terautentikasi.\n");
    out.push_str("- Holdout yang lolos adalah dukungan empiris terbatas, bukan bukti universal.\n");
    out.push_str("- Observasi berhingga tidak membuktikan keunikan barisan yang tidak diketahui.\n\n");

    // 7. Researcher action
    out.push_str("--------------------------------------------------------------------------------\n");
    out.push_str("6. APA YANG PERLU DILAKUKAN PENELITI\n");
    out.push_str("--------------------------------------------------------------------------------\n");
    match status_label.as_str() {
        "FORMALLY_PROVEN" => {
            out.push_str("Hasil ini telah melewati pemeriksa formal Lean.\n");
            out.push_str("Langkah berikutnya: review manusia (Human Authority) sebelum menerima\n");
            out.push_str("klaim ini sebagai pengetahuan yang disetujui.\n");
        }
        "UNPROVEN_CONJECTURE" | "EMPIRICALLY_SUPPORTED" => {
            out.push_str("Ini masih dugaan / dukungan empiris terbatas.\n");
            out.push_str("Belum ada bukti formal yang diterima kernel. Jangan perlakukan sebagai theorem.\n");
        }
        "REFUTED_BY_HOLDOUT" => {
            out.push_str("Kandidat ditolak oleh data holdout. Model ini tidak cocok untuk observasi yang diberikan.\n");
        }
        "FORMALIZATION_UNSUPPORTED" => {
            out.push_str("Keluarga model ini belum memiliki formalizer Lean yang terdaftar.\n");
            out.push_str("Hasil empiris ada, tetapi tidak ada klaim formal.\n");
        }
        _ => {
            out.push_str("Status di atas memerlukan perhatian. Periksa diagnostik dan batas klaim.\n");
        }
    }

    out.push_str("\n================================================================================\n");
    out.push_str("Akhir laporan MIZAN\n");
    out.push_str("================================================================================\n");

    out
}

fn epistemic_explanation(
    candidate: &SequenceConjecture,
    proof: Option<&SequenceProofReport>,
) -> (String, String) {
    if let Some(p) = proof {
        match p.status.as_str() {
            "FORMALLY_PROVEN" => (
                "FORMALLY_PROVEN".into(),
                "Kernel Lean menerima bukti formal untuk model yang dinyatakan, relatif terhadap definisi, asumsi, library, dan axiom yang tercatat. Ini adalah status formal, bukan penerimaan manusia.".into(),
            ),
            "FORMALIZATION_UNSUPPORTED" => (
                "FORMALIZATION_UNSUPPORTED".into(),
                "Kandidat empiris ada, tetapi belum ada formalizer Lean yang mendukung keluarga model ini. Tidak ada klaim theorem.".into(),
            ),
            "PROOF_FAILED" => (
                "PROOF_FAILED".into(),
                "Percobaan formalisasi atau pemeriksaan bukti gagal. Lihat diagnostik.".into(),
            ),
            "UNKNOWN" => (
                "UNKNOWN".into(),
                "Pemeriksaan formal tidak menghasilkan kesimpulan yang dapat diandalkan (timeout, toolchain, atau lingkungan). UNKNOWN bukan bukti benar maupun salah.".into(),
            ),
            other => (
                other.to_string(),
                format!("Status formalisasi: {other}. Periksa diagnostik dan batas klaim."),
            ),
        }
    } else {
        match candidate.status.as_str() {
            "REFUTED_BY_HOLDOUT" => (
                "REFUTED_BY_HOLDOUT".into(),
                "Model gagal memprediksi observasi yang sengaja disisihkan (holdout). Kandidat ditolak secara empiris.".into(),
            ),
            "UNPROVEN_CONJECTURE" => (
                "UNPROVEN_CONJECTURE".into(),
                "Ada kandidat model yang lolos pemeriksaan empiris terbatas, tetapi belum ada bukti formal. Ini masih dugaan.".into(),
            ),
            other => (
                other.to_string(),
                format!("Status kandidat: {other}."),
            ),
        }
    }
}

fn format_methodology_step(step: &MethodologyStep) -> String {
    format!(
        "[{}] {} — {}\n  Operasi     : {}\n  Dasar bukti : {}\n  Status      : {}\n  Batas       : {}\n",
        step.module_id,
        step.intellectual_anchor,
        match step.module_id.as_str() {
            "TARTEEB" => "Penataan & partisi bukti",
            "ISTIDLAL" => "Inferensi & pembentukan hipotesis",
            "TAHAQQIQ" => "Pengujian & upaya falsifikasi",
            "UMRAN" => "Batas konteks & kritik generalisasi",
            _ => "Tahap metodologi",
        },
        step.operation,
        step.evidence_basis,
        step.status,
        step.epistemic_limit,
    )
}

//! Human-readable research result reports.
//!
//! Goal: let a researcher understand what MIZAN claimed, why the status is
//! what it is, how the four-scholar methodology was applied, and what the
//! hard limits of the claim are — without reading raw JSON or Lean source.

use crate::{
    discovery::SequenceConjecture,
    formalization::SequenceProofReport,
    methodology::MethodologyStep,
    research::ResearchDossier,
};

/// Produce a plain-text research report that a non-formal researcher can read.
fn wilson_interval_percent(successes: usize, trials: usize) -> (f64, f64) {
    let n = trials as f64;
    let p = successes as f64 / n;
    let z = 1.959_963_984_540_054_f64;
    let z2 = z * z;
    let denominator = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denominator;
    let margin = z * ((p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt()) / denominator;
    ((center - margin).max(0.0) * 100.0, (center + margin).min(1.0) * 100.0)
}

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
    }
    let evaluated_checks = candidate.adversarial_checks.iter()
        .filter(|check| check.predicted.is_some() && matches!(check.status.as_str(), "SURVIVED" | "REFUTED"))
        .count();
    let correct_checks = candidate.adversarial_checks.iter()
        .filter(|check| check.predicted.is_some() && check.status == "SURVIVED")
        .count();
    if evaluated_checks > 0 {
        let hit_rate = correct_checks as f64 * 100.0 / evaluated_checks as f64;
        let (lower, upper) = wilson_interval_percent(correct_checks, evaluated_checks);
        out.push_str(&format!(
            "Akurasi empiris rolling-origin: {:.2}% ({}/{} prediksi teruji)\n",
            hit_rate, correct_checks, evaluated_checks
        ));
        out.push_str(&format!(
            "Interval Wilson 95%          : {:.2}%–{:.2}%\n",
            lower, upper
        ));
        out.push_str("Catatan: hit rate ini hanya mengukur prediksi rolling-origin yang dapat dinilai pada data ini; bukan probabilitas keberhasilan masa depan atau bukti hukum umum.\n\n");
    } else {
        out.push_str("Akurasi empiris rolling-origin: NOT_ESTIMABLE (tidak ada prediksi holdout yang dapat dinilai).\n\n");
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
            out.push_str("Anda dapat melanjutkan eksplorasi tanpa menunggu persetujuan manusia.\n");
            out.push_str("Jika ingin menetapkan klaim ini sebagai pengetahuan yang diterima atau menggunakannya\n");
            out.push_str("dalam tindakan yang memerlukan akuntabilitas manusia, gunakan proses otorisasi yang sesuai.\n");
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

/// Render a complete research dossier in plain language for non-specialist users.
/// This is a presentation layer: it does not upgrade evidence, authenticate sources,
/// or imply human acceptance.
pub fn research_dossier_report(dossier: &ResearchDossier) -> String {
    let mut out = String::new();
    out.push_str("================================================================================\n");
    out.push_str("MIZAN — LAPORAN PENELITIAN (Human-Readable)\n");
    out.push_str("================================================================================\n\n");
    out.push_str(&format!("ID dossier : {}\nPertanyaan : {}\nDomain     : {}\nWaktu      : {}\n",
        dossier.dossier_id, dossier.question, dossier.domain.join(", "), dossier.created_at_unix_ms));
    if dossier.variables.is_empty() {
        out.push_str("Variabel: NOT_RECORDED\n");
    } else {
        out.push_str("Variabel:\n");
        for variable in &dossier.variables {
            out.push_str(&format!("  - {}: {} | unit={}\n", variable.name, variable.definition,
                variable.unit.as_deref().unwrap_or("NOT_SPECIFIED")));
        }
    }
    if dossier.assumptions.is_empty() {
        out.push_str("Asumsi: NOT_RECORDED\n\n");
    } else {
        out.push_str("Asumsi:\n");
        for assumption in &dossier.assumptions { out.push_str(&format!("  - {}\n", assumption)); }
        out.push('\n');
    }

    out.push_str("1. HASIL EKSPLORASI DAN NORMALISASI MASALAH (TARTEEB)\n");
    out.push_str(&format!("Status penelitian : {}\n", dossier.analysis.overall_status));
    out.push_str(&format!("Hipotesis         : {}\nBukti tercatat    : {}\nSumber tercatat   : {}\n",
        dossier.hypotheses.len(), dossier.evidence.len(), dossier.sources.len()));
    out.push_str(&format!("Otorisasi manusia untuk eksplorasi : {}\n",
        if dossier.exploration_authorization_required { "DIPERLUKAN" } else { "TIDAK DIPERLUKAN" }));
    out.push_str(&format!("Disposition manusia               : {}\n",
        dossier.human_disposition_status));
    out.push_str(&format!("Otorisasi tindakan berkonsekuensi tinggi       : {}\n\n",
        if dossier.high_consequence_action_authorization_required { "DIPERLUKAN JIKA BERLAKU" } else { "TIDAK DINYATAKAN DIPERLUKAN" }));

    out.push_str("2. HIPOTESIS DAN BUKTI\n");
    if dossier.hypotheses.is_empty() {
        out.push_str("Belum ada hipotesis yang tercatat.\n");
    }
    for hypothesis in &dossier.hypotheses {
        let assessment = dossier.analysis.hypothesis_assessments.iter()
            .find(|item| item.hypothesis_id == hypothesis.hypothesis_id);
        out.push_str(&format!("\nHipotesis {}: {}\n", hypothesis.hypothesis_id, hypothesis.statement));
        if !hypothesis.premises.is_empty() {
            for premise in &hypothesis.premises { out.push_str(&format!("  Premis: {}\n", premise)); }
        }
        if let Some(item) = assessment {
            out.push_str(&format!("  Penilaian: {}\n  Mendukung: {} | Membantah: {} | Belum konklusif: {}\n",
                item.disposition, item.supporting_evidence, item.refuting_evidence, item.inconclusive_evidence));
        } else {
            out.push_str("  Penilaian: NOT_RECORDED\n");
        }
        let linked = dossier.evidence.iter().filter(|e| e.hypothesis_id == hypothesis.hypothesis_id).collect::<Vec<_>>();
        if linked.is_empty() {
            out.push_str("  Belum ada bukti yang ditautkan ke hipotesis ini.\n");
        }
        for evidence in linked {
            out.push_str(&format!("  - [{}] {} | metode={} | sumber={}\n",
                match evidence.outcome {
                    crate::research::EvidenceOutcome::Supports => "MENDUKUNG",
                    crate::research::EvidenceOutcome::Refutes => "MEMBANTAH",
                    crate::research::EvidenceOutcome::Inconclusive => "BELUM_KONKLUSIF",
                },
                evidence.description, evidence.method,
                evidence.source_id.as_deref().unwrap_or("TIDAK_DITAUTKAN")));
            if let Some(chunk_id) = evidence.source_chunk_id.as_deref() {
                out.push_str(&format!("    Potongan sumber: {}\n", chunk_id));
            }
            if let Some(page) = evidence.source_page_or_folio.as_deref() {
                out.push_str(&format!("    Halaman/folio bukti: {}\n", page));
            }
            if let Some(digest) = evidence.source_chunk_sha256.as_deref() {
                out.push_str(&format!("    SHA-256 potongan: {}\n", digest));
            }
        }
    }
    out.push('\n');

    out.push_str("3. SUMBER DAN KETERLACAKAN\n");
    if dossier.sources.is_empty() {
        out.push_str("Tidak ada sumber yang tercatat. Klaim berbasis sumber belum dapat dinilai.\n");
    }
    for source in &dossier.sources {
        out.push_str(&format!("- {} | {} | kelas={} | status={} | lisensi={}\n  URL: {}\n",
            source.source_id, source.citation, source.source_class, source.epistemic_status,
            source.license, source.url));
        if let Some(page) = source.page_or_folio.as_deref() {
            out.push_str(&format!("  Halaman/folio: {}\n", page));
        }
    }
    out.push_str(&format!("Paket sumber: {}\nSource report SHA-256: {}\nBridge SHA-256: {}\nBridge dibuat UTC: {}\n",
        dossier.source_package.as_deref().unwrap_or("NOT_RECORDED"),
        dossier.source_report_sha256.as_deref().unwrap_or("NOT_RECORDED"),
        dossier.bridge_sha256.as_deref().unwrap_or("NOT_RECORDED"),
        dossier.bridge_generated_at_utc.as_deref().unwrap_or("NOT_RECORDED")));
    out.push('\n');

    out.push_str("4. METODOLOGI TARTEEB — ISTIDLAL — TAHAQQIQ — UMRAN\n");
    if dossier.analysis.methodology_trace.is_empty() {
        out.push_str("Jejak metodologi belum tersedia.\n");
    } else {
        for step in &dossier.analysis.methodology_trace {
            out.push_str(&format_methodology_step(step));
            out.push('\n');
        }
    }

    out.push_str("5. KONTEKS DAN BATAS GENERALISASI\n");
    let population = if dossier.context.population.is_empty() { "NOT_RECORDED" } else { dossier.context.population.as_str() };
    let period = if dossier.context.time_period.is_empty() { "NOT_RECORDED" } else { dossier.context.time_period.as_str() };
    let geography = if dossier.context.geography.is_empty() { "NOT_RECORDED" } else { dossier.context.geography.as_str() };
    let mechanism = if dossier.context.causal_mechanism.is_empty() { "NOT_RECORDED" } else { dossier.context.causal_mechanism.as_str() };
    let generalization = if dossier.context.generalization_boundary.is_empty() { "NOT_RECORDED" } else { dossier.context.generalization_boundary.as_str() };
    let confounders = if dossier.context.confounders.is_empty() { "NOT_RECORDED".to_string() } else { dossier.context.confounders.join(", ") };
    out.push_str(&format!("Populasi: {} | Periode: {} | Geografi: {}\n", population, period, geography));
    out.push_str(&format!("Mekanisme kausal: {}\nPerancu: {}\nBatas generalisasi: {}\n\n",
        mechanism, confounders, generalization));

    out.push_str("6. METRIK EPISTEMIK — TIDAK BOLEH DICAMPUR\n");
    out.push_str("Prediction confidence : NOT_ESTIMABLE (tidak ada model prediksi terkalibrasi pada dossier ini).\n");
    out.push_str("Statistical confidence: NOT_ESTIMABLE (desain sampling dan model ketidakpastian belum tersedia).\n");
    out.push_str("Evidence strength     : NOT_GRADED_BY_GENERAL_DOSSIER (lihat penilaian domain-spesifik bila tersedia).\n");
    out.push_str("Reproducibility       : NOT_VERIFIED_BY_REPORT_RENDERER (periksa artefak dan research-verify).\n");
    out.push_str("Formal verification   : NOT_RECORDED_IN_THIS_DOSSIER (Lean hanya berlaku untuk klaim yang diformalkan).\n");
    out.push_str("Calibration           : NOT_CALIBRATED.\n");
    out.push_str("Angka akurasi empiris hanya boleh dihitung dari prediksi teruji dengan ground truth dan protokol evaluasi yang jelas.\n\n");

    if let Some(profile) = dossier.accuracy_profile.as_ref() {
        out.push_str("7. PROFIL AKURASI DAN BATAS PENGGUNAAN\n");
        out.push_str(&format!("Identitas/struktur: {}\nPerhitungan/deskriptor: {}\nAktivitas biologis: {}\nDosis manusia: {}\nEfikasi/keamanan klinis: {}\n",
            profile.structure_or_identity, profile.descriptors_or_calculations, profile.biological_activity,
            profile.human_dose, profile.clinical_efficacy_safety));
        out.push_str(&format!("Disposition otoritas manusia: {} (bukan gerbang eksplorasi).\n", profile.human_authority));
        out.push_str("Skor akurasi 0–100%: NOT_ESTIMABLE dari profil ini saja; skor memerlukan data validasi independen dan kalibrasi yang sesuai.\n");
        out.push_str(&format!("Batas penggunaan: {}\nCatatan: {}\n\n", profile.use_boundary, profile.researcher_note));
    } else {
        out.push_str("7. UKURAN AKURASI\n");
        out.push_str("Skor akurasi 0–100%: NOT_ESTIMABLE tanpa dataset validasi, ground truth, dan metode kalibrasi yang sesuai.\n\n");
    }

    if let Some(plan) = dossier.drug_development.as_ref() {
        out.push_str("8. RENCANA PENGEMBANGAN KANDIDAT\n");
        out.push_str(&format!("Penyakit: {}\nKebutuhan medis yang belum terpenuhi: {}\nKandidat: {} ({})\nIdentitas kandidat: {}\nTahap: {}\nStatus penggunaan manusia: {}\nJumlah kandidat dalam analisis: {}\n",
            plan.target_disease, plan.unmet_medical_need, plan.candidate_name, plan.candidate_id,
            plan.candidate_identity_status, plan.development_stage, plan.human_use_status,
            dossier.candidate_count.map(|value| value.to_string()).unwrap_or_else(|| "NOT_RECORDED".into())));
        out.push_str(&format!("Formulasi: {} | rute={} | status={}\n",
            plan.formulation.dosage_form, plan.formulation.route, plan.formulation.formulation_status));
        out.push_str("Komposisi yang tercatat:\n");
        for component in &plan.formulation.components {
            out.push_str(&format!("- {} | peran={} | jumlah={} {} | basis={}\n",
                component.component_name, component.role,
                component.amount_value.as_deref().unwrap_or("NOT_REPORTED"),
                component.amount_unit.as_deref().unwrap_or(""),
                component.amount_basis));
        }
        out.push_str("Dosis yang dilaporkan (bukan otomatis dosis klinis):\n");
        for dose in &plan.dose_evidence {
            out.push_str(&format!("- {} {} | populasi/model={} | rute={} | jadwal={} | durasi={} | status={} | sumber={}\n",
                dose.amount_value, dose.amount_unit, dose.population_or_model, dose.route,
                dose.schedule, dose.duration, dose.evidence_status,
                dose.source_id.as_deref().unwrap_or("NOT_LINKED")));
        }
        if !plan.formulation.quality_attributes.is_empty() {
            out.push_str("Atribut mutu formulasi:\n");
            for attribute in &plan.formulation.quality_attributes {
                out.push_str(&format!("- {} | spesifikasi={} | metode={} | sumber={}\n",
                    attribute.attribute_name, attribute.specification, attribute.test_method,
                    attribute.source_id.as_deref().unwrap_or("NOT_LINKED")));
            }
        }
        out.push_str("Bukti keamanan:\n");
        for safety in &plan.safety_evidence {
            out.push_str(&format!("- {}: {} | populasi/model={} | status={} | sumber={}\n",
                safety.safety_endpoint, safety.finding, safety.population_or_model,
                safety.evidence_status, safety.source_id.as_deref().unwrap_or("NOT_LINKED")));
        }
        out.push_str("\n");
    }

    out.push_str("9. KESIMPULAN DAN BATAS EPISTEMIK\n");
    out.push_str(&dossier.analysis.epistemic_limit);
    out.push_str("\n\nHuman authorization tidak diperlukan untuk melanjutkan eksplorasi atau menyimpan temuan lokal. ");
    out.push_str("Independent verification menentukan apa yang benar-benar telah diuji. ");
    out.push_str("Otorisasi manusia tetap berlaku untuk tindakan eksternal yang memerlukan tanggung jawab manusia.\n");
    out.push_str("UNKNOWN atau NOT_ESTIMABLE bukan bukti benar maupun salah. Laporan ini tidak mengubah prediksi menjadi fakta.\n");
    out.push_str("================================================================================\n");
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::research::{EvidenceOutcome, HypothesisAssessment, ResearchAnalysis, ResearchContext, ResearchEvidence, ResearchHypothesis, ResearchSource, ResearchVariable};

    #[test]
    fn sequence_report_calculates_held_out_hit_rate_with_sample_size_and_interval() {
        let candidate = crate::discovery::discover_sequence(&[2, 6, 18, 54, 162]).unwrap();
        let report = sequence_research_report(&candidate, None);
        assert!(report.contains("Akurasi empiris rolling-origin: 100.00% (2/2 prediksi teruji)"));
        assert!(report.contains("Interval Wilson 95%"));
        assert!(report.contains("bukan probabilitas keberhasilan masa depan"));
    }

    #[test]
    fn dossier_report_explains_optional_human_disposition_and_unknown_accuracy() {
        let dossier = ResearchDossier {
            schema_version: 1,
            dossier_id: "dossier-report-test".into(),
            created_at_unix_ms: 1,
            question: "Can hypothesis H be supported?".into(),
            domain: vec!["biology".into()],
            variables: vec![ResearchVariable { name: "dose".into(), definition: "Reported experimental amount".into(), unit: Some("mg".into()) }],
            assumptions: vec!["No human efficacy is inferred from the computational result.".into()],
            sources: vec![ResearchSource {
                source_id: "source1".into(),
                citation: "Example primary study".into(),
                url: "https://example.org/source".into(),
                license: "CC-BY".into(),
                source_class: "PRIMARY_STUDY".into(),
                epistemic_status: "SOURCE_RECORDED_NOT_AUTHENTICATED".into(),
                witness_id: None,
                page_or_folio: Some("p. 3".into()),
                text_verification_status: None,
                iiif_manifest_url: None,
            }],
            hypotheses: vec![ResearchHypothesis {
                hypothesis_id: "h1".into(),
                statement: "H may be associated with outcome Y".into(),
                premises: vec![],
            }],
            evidence: vec![ResearchEvidence {
                evidence_id: "e1".into(),
                hypothesis_id: "h1".into(),
                description: "An inconclusive observation".into(),
                method: "Independent replication".into(),
                outcome: EvidenceOutcome::Inconclusive,
                source_id: Some("source1".into()),
                source_chunk_id: Some("chunk1".into()),
                source_page_or_folio: Some("p. 3".into()),
                source_chunk_sha256: Some("a".repeat(64)),
            }],
            context: ResearchContext::default(),
            drug_development: None,
            accuracy_profile: None,
            source_package: None,
            source_report_sha256: None,
            bridge_sha256: None,
            bridge_generated_at_utc: None,
            candidate_count: None,
            analysis: ResearchAnalysis {
                hypothesis_assessments: vec![HypothesisAssessment {
                    hypothesis_id: "h1".into(),
                    supporting_evidence: 0,
                    refuting_evidence: 0,
                    inconclusive_evidence: 1,
                    disposition: "INCONCLUSIVE_EVIDENCE_RECORDED".into(),
                }],
                methodology_trace: vec![],
                overall_status: "HYPOTHESES_RECORDED_NO_EVIDENCE".into(),
                epistemic_limit: "No evidence has been supplied.".into(),
            },
            human_review_status: "PENDING_HUMAN_REVIEW".into(),
            exploration_authorization_required: false,
            human_disposition_status: "PENDING_OPTIONAL_HUMAN_DISPOSITION".into(),
            high_consequence_action_authorization_required: true,
        };
        let report = research_dossier_report(&dossier);
        assert!(report.contains("Otorisasi manusia untuk eksplorasi : TIDAK DIPERLUKAN"));
        assert!(report.contains("Variabel:") || report.contains("Variabel:\\n"));
        assert!(report.contains("Reported experimental amount"));
        assert!(report.contains("No human efficacy is inferred"));
        assert!(report.contains("Example primary study"));
        assert!(report.contains("chunk1"));
        let chunk_digest = "a".repeat(64);
        assert!(report.contains(chunk_digest.as_str()));
        assert!(report.contains("p. 3"));
        assert!(report.contains("PENDING_OPTIONAL_HUMAN_DISPOSITION"));
        assert!(report.contains("Skor akurasi 0–100%: NOT_ESTIMABLE"));
        assert!(report.contains("Prediction confidence : NOT_ESTIMABLE"));
        assert!(report.contains("Evidence strength     : NOT_GRADED_BY_GENERAL_DOSSIER"));
        assert!(report.contains("Calibration           : NOT_CALIBRATED"));
        assert!(report.contains("Independent verification menentukan"));
        assert!(!report.contains("Human review is mandatory"));
    }
}


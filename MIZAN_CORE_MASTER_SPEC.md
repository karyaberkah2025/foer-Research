# MIZAN CORE — Master Specification

**Nama resmi:** MIZAN CORE — Mathematical & Scientific Knowledge Discovery Engine  
**Repository:** karyaberkah2025/foer-Research (nama repository tidak boleh diubah tanpa izin pemilik)  
**Branch kerja tunggal:** main  
**Tanggal pembaruan:** 10 Desember 2026  
**Status sumber kebenaran:** Dokumen induk proyek; semua perubahan desain, implementasi, pengujian, batasan, dan pekerjaan tersisa dicatat di sini.

## 1. Identitas, visi, dan prinsip yang tidak boleh berubah

MIZAN CORE adalah mesin lokal, offline-first untuk penemuan pengetahuan matematis dan ilmiah. Sasaran risetnya adalah menghasilkan hipotesis, mencari lemma, menyusun conjecture, melakukan pencarian pembuktian, memeriksa bukti secara independen, menyimpan provenance, dan menyajikan temuan untuk keputusan manusia.

MIZAN bukan chatbot matematika, bukan sistem yang menganggap jawaban model AI sebagai kebenaran, dan bukan sekadar generator demonstrasi. Kode yang dinyatakan berfungsi harus benar-benar dijalankan dan hasilnya harus dapat ditelusuri.

Prinsip tetap:
- **Discovery, proof, dan human acceptance adalah tiga tahap berbeda.**
- Generator tidak boleh menjadi validator tunggal atas hasilnya sendiri.
- Lean 4 kernel memeriksa proof term formal. Generator bukti boleh kompleks; pemeriksa harus independen dan ketat.
- FORMALLY_PROVEN berarti terbukti relatif terhadap definisi, asumsi, library, toolchain, dan axiom yang dilaporkan. Itu bukan persetujuan manusia.
- INDEPENDENTLY_CHECKED adalah status pemeriksaan independen yang hanya boleh digunakan ketika checker independen benar-benar dijalankan.
- HUMAN_ACCEPTED dan HUMAN_REJECTED hanya boleh berasal dari keputusan manusia yang terautentikasi.
- Pengujian berhingga tidak membuktikan klaim universal. Satu counterexample yang valid dapat membantah klaim universal.
- Timeout dan UNKNOWN bukan bukti benar maupun bukti salah.
- Z3/cvc5 hanya digunakan pada fragmen logika dan teori yang didukung; bukan proof system universal.
- Kolmogorov complexity tidak dapat dihitung secara umum; proxy kompresi bukan bukti kebenaran.
- Holdout validation memperkuat bukti empiris tetapi bukan pembuktian matematis universal.
- Tidak ada ketergantungan wajib pada cloud model/API.
- Human Authority memegang kendali atas penerimaan pengetahuan permanen, penggunaan temuan, perubahan kebijakan, dan tindakan eksternal.

## 2. Metodologi empat intelektual Islam

Keempat tokoh ini menjadi inspirasi metodologis modern. Pemetaan di bawah bukan klaim bahwa mereka secara historis merancang modul perangkat lunak MIZAN.

| Tokoh | Modul | Peran metodologis |
|---|---|---|
| Al-Khwarizmi | TARTEEB | Normalisasi aljabar, reduksi masalah, transformasi algoritmik, dan struktur matematis. |
| Ibn al-Haytham | TAHAQQIQ | Eksperimen, pengujian adversarial, falsifikasi, dan pencarian counterexample. |
| Ibn Sina | ISTIDLAL | Penalaran, abduksi, diagnosis alternatif, pembentukan hipotesis, dan evaluasi asumsi. |
| Ibn Khaldun | UMRAN | Konteks, kritik sumber, dinamika sistem, dan analisis kausal pada domain empiris yang memerlukannya. |

UMRAN bersifat kontekstual, bukan gerbang wajib bagi matematika murni. Falsifikasi dapat membantah klaim, tetapi tidak menggantikan pembuktian universal.

## 3. Arsitektur target

### 3.1 Discovery Engine
Problem Formation → TARTEEB → ISTIDLAL → TAHAQQIQ → Hypothesis Refinement

- Problem Formation: merumuskan domain, objek, definisi, asumsi, dan batas masalah.
- TARTEEB: normalisasi simbolik dan transformasi yang terkontrol.
- ISTIDLAL: menghasilkan conjecture, lemma, strategi, dan alternatif.
- TAHAQQIQ: mencoba counterexample, kasus adversarial, dan konsekuensi hipotesis.
- UMRAN: menambahkan konteks sumber dan kausalitas ketika jenis penelitian memerlukannya.

### 3.2 Formal Proof Engine
Formalization → Proof Search → Proof Checking → Axiom Audit → Verification Report

- Formalization mengubah kandidat menjadi pernyataan formal beserta asumsi dan domain.
- Proof Search mencari bukti dengan strategi yang sesuai.
- Lean 4 kernel memeriksa bukti.
- Audit axiom memeriksa transitive dependencies dan allowlist.
- Laporan menyimpan statement, bukti/artefak, versi toolchain, axiom, diagnostik, dan provenance.

### 3.3 Intelligence Control dan Human Authority
ICE mengorkestrasi pekerjaan tetapi tidak dapat memberikan izin kepada dirinya sendiri. Otorisasi harus terpisah, memiliki scope, dapat dicabut, dan tercatat. Aktivitas eksperimen, eksekusi kode, akses sumber daya, perubahan knowledge store, dan tindakan eksternal memerlukan kebijakan izin yang eksplisit.

### 3.4 Komponen awal yang telah dipilih
- Rust: orchestration dan runtime.
- Lean 4: proof assistant dan kernel checker awal.
- SQLite: knowledge ledger lokal.
- Z3/cvc5: solver terbatas sesuai dukungan teorinya.
- SymPy/Python: kandidat alat untuk manipulasi simbolik/eksperimen; belum dianggap terintegrasi hanya karena disebut dalam desain.
- Cloud AI provider bersifat opsional. Provider model tidak menjadi otoritas kebenaran.

## 4. Status epistemik

| Status | Makna |
|---|---|
| CONJECTURE | Dugaan belum dibuktikan. |
| EMPIRICALLY_SUPPORTED | Memiliki dukungan eksperimen terbatas. |
| COUNTEREXAMPLE_FOUND | Ditemukan kasus yang membantah klaim. |
| FORMALIZATION_UNSUPPORTED | Belum ada penerjemah formal untuk kelas kandidat ini. |
| PROOF_FAILED | Formulasi/proof attempt gagal. |
| UNKNOWN | Pemeriksaan tidak menghasilkan kesimpulan, termasuk timeout atau lingkungan tidak tersedia. |
| FORMALLY_PROVEN | Lean kernel menerima bukti dalam lingkungan dan asumsi yang dilaporkan. |
| INDEPENDENTLY_CHECKED | Bukti juga diperiksa checker independen yang benar-benar dijalankan. |
| HUMAN_ACCEPTED | Manusia menerima temuan melalui otorisasi yang sah. |
| HUMAN_REJECTED | Manusia menolak temuan melalui otorisasi yang sah. |

Kelulusan holdout tidak boleh menaikkan conjecture menjadi FORMALLY_PROVEN. Pembuktian model matematis hasil formalisasi juga tidak boleh disajikan sebagai bukti bahwa data berhingga menentukan satu-satunya sequence yang mungkin.

## 5. Kolaborasi AI dan independensi vendor

- Mitra AI eksternal untuk proses desain/review yang dimaksud pemilik adalah **Qwen**.
- Claude hanya menjadi jalur eskalasi apabila ChatGPT dan Qwen tidak mampu menyelesaikan persoalan dan pemilik memutuskan mengalihkannya.
- Ketersediaan konektor/API Qwen harus diverifikasi sebelum mengklaim sesi review Qwen benar-benar terjadi. Tidak boleh mengarang hasil konsultasi.
- GPT, Qwen, Claude, Gemini, DeepSeek, Grok atau model lain boleh membantu menghasilkan kandidat, kritik, atau strategi. Tidak satu pun menjadi proof checker.
- MIZAN Core wajib tetap berfungsi tanpa provider AI cloud.
- BYOK/API key adalah kredensial akses provider, bukan Ed25519 authority key dan bukan bukti matematis.
- API secret tidak boleh di-commit, dicetak di log, atau disimpan di source code.

## 6. Aturan repository dan dokumentasi

1. Hanya branch main boleh digunakan untuk perubahan kode, pengujian, dan integrasi.
2. Dilarang membuat branch lain untuk pekerjaan atau pengujian.
3. Nama repository foer-Research dipertahankan sampai ada izin eksplisit.
4. Satu-satunya file Markdown yang diizinkan di repository adalah MIZAN_CORE_MASTER_SPEC.md.
5. Jangan membuat README, handoff, roadmap, catatan, atau dokumentasi Markdown tambahan.
6. Setiap pekerjaan/perbaikan dicatat di dokumen ini dengan tanggal, commit, bukti test, dan status.
7. Item yang selesai dipindahkan dari daftar pending ke riwayat penyelesaian; daftar pending hanya berisi hal yang benar-benar belum selesai.
8. Jangan menyebut test lulus sebelum log CI aktual menunjukkan keberhasilan.
9. Setiap klaim fungsi harus disertai jalur implementasi dan bukti eksekusi; bukan sekadar file, template, atau demo.

## 7. Roadmap rekayasa dan acceptance criteria

### P0 — Trust, integrity, dan human authority

- **P0-A — Statement binding:** theorem pengganti yang valid tetapi memiliki pernyataan berbeda harus ditolak.  
  **Status: SELESAI dan diuji.**
- **P0-B — Artifact immutability dan provenance:** keputusan terikat pada digest artefak, konfigurasi, statement, dan laporan; perubahan artefak menyebabkan keputusan ditolak.  
  **Status: IMPLEMENTASI SELESAI dengan batasan.** SQLite triggers memberi append-only behavior melalui jalur aplikasi normal, tetapi administrator yang dapat mengganti database/menghapus trigger masih dapat memanipulasinya. Ini bukan tamper-proof external ledger.
- **P0-C — Human authorization:** keputusan tidak boleh dianggap sebagai keputusan manusia tanpa signature kriptografis yang valid.  
  **Status: MEKANISME SELESAI, AKTIVASI PEMILIK TERTUNDA.** Ed25519 verification fail-closed sudah dibuat dan diuji. TRUSTED_PUBLIC_KEY_PEM masih kosong. Pemilik harus membuat key pair di perangkatnya, menjaga private key offline/secure, dan memasang hanya public key. Jangan pernah meminta atau mengirim private key ke repository/chat.

### P1 — Reliability, reproducibility, dan governance

- **P1-A — Timeout subprocess:** semua proses Lean/Lake yang dijalankan verifier memiliki batas 180 detik dengan TERM dan eskalasi KILL.  
  **Status: IMPLEMENTASI ADA dan timeout unit test tersedia; verifikasi end-to-end berada di CI.**
- **P1-B — Reproducible toolchain:** Rust 1.100.1, Lean 4.19.0, Mathlib dependency graph/manifest dan Cargo lock dipatok.  
  **Status: IMPLEMENTASI ADA; verifikasi end-to-end berada di CI.**
- **P1-C — Workflow governance:** CI berjalan untuk commit yang memicu workflow dan tidak membatalkan job sebelumnya. Repository harus mewajibkan status check melalui branch protection/ruleset pada main, melarang force-push dan deletion serta membatasi bypass.  
  **Status: WORKFLOW CODE ADA; BRANCH PROTECTION BELUM AKTIF.** Perubahan pengaturan repository memerlukan hak administrasi GitHub; statusnya harus diverifikasi secara terpisah. Jangan menandai P1 sepenuhnya selesai sampai ruleset/branch protection benar-benar aktif dan check diwajibkan.
- **P1-D — Trust-boundary documentation:** semua trust root, batas ancaman, kredensial, ledger limit, dan prosedur operator dijelaskan di dokumen induk ini.  
  **Status: DOKUMENTASI DIPINDAHKAN KE DOKUMEN INDUK; README LAMA DIHAPUS.**

### P2 — Discovery-to-proof bridge

Acceptance criteria: satu kandidat hasil discovery yang tidak diberikan sebagai theorem target harus:
1. dihasilkan dari observasi sequence;
2. divalidasi konsistensi model/holdout;
3. diterjemahkan ke file Lean yang dibuat oleh formalizer;
4. diperiksa Lean kernel;
5. lolos transitive axiom audit sesuai allowlist;
6. memiliki digest generated source dan trusted artifact;
7. disimpan bersama kandidatnya dalam satu transaksi knowledge ledger;
8. dapat dibaca kembali melalui CLI;
9. dilaporkan dengan batas makna yang tidak melebih-lebihkan apa yang dibuktikan.

**Status sebelum integrasi saat ini: BELUM TERHUBUNG.**  
**Status setelah commit/CI: menunggu bukti workflow aktual.** Kasus narrow-core pertama menggunakan Newton coefficients [0, 1, 1] untuk sequence triangular 0, 1, 3, 6, 10, 15. Formal theorem membuktikan model Nat.choose n 1 + Nat.choose n 2 sama dengan jumlah 0+...+n untuk setiap n : Nat, serta semua observasi tercatat cocok. Ini tidak membuktikan bahwa data berhingga menentukan sequence yang unik.

Kandidat dengan signature lain harus menghasilkan status FORMALIZATION_UNSUPPORTED, bukan dipaksa masuk ke theorem yang tidak sesuai.

## 8. Kondisi operasional yang diketahui

### Terverifikasi pada revisi sebelumnya
- Branch listing hanya berisi main.
- HEAD sebelumnya: 236bf9d4119d313b9510731d27b9f581d3a2d356.
- CI sebelumnya: run 48509305389, hasil sukses, Rust tests 20 passed/0 failed, Lean build dan audit berhasil.
- Verifier theorem dasar sum_of_naturals berfungsi.
- Sequence discovery menyimpan kandidat UNPROVEN_CONJECTURE.
- Discovery dan proof verifier pada revisi tersebut masih merupakan subsistem terpisah.

### Perubahan implementasi tanggal 10 Desember 2026
- Menambahkan formalizer sequence kandidat khusus signature Newton [0,1,1].
- Formalizer menghasilkan Lean source deterministik berdasarkan candidate ID dan observasi numerik tervalidasi.
- Lean memeriksa identitas model Newton terhadap triangular finite sum dan seluruh observasi yang tercatat.
- Axiom report dari theorem bundle diperiksa menggunakan parser dan allowlist yang sama dengan verifier utama.
- Menambahkan tabel sequence_proof_reports, append-only triggers, dan transaksi atomik penyimpanan conjecture + proof report.
- Menambahkan CLI discover-prove-sequence dan proofs.
- Workflow CI menjalankan discovery → formalization → Lean → axiom audit → ledger persistence/retrieval.
- Menghapus engine/README.md; file Markdown lain tidak boleh dibuat.
- Status akhir P2 harus diperbarui hanya setelah workflow run aktual sukses. Jika workflow gagal, simpan kegagalan, perbaiki, jalankan kembali, dan catat hasil final.

## 9. Daftar pekerjaan yang masih pending

- [ ] Aktifkan branch protection/ruleset untuk main: wajibkan check MIZAN, cegah force-push/deletion, batasi bypass. Membutuhkan hak pengaturan repository.
- [ ] Pemilik membuat dan memasang public Ed25519 key miliknya untuk mengaktifkan P0-C. Private key tetap di luar repository.
- [ ] Setelah perubahan P2, tunggu hasil CI aktual; perbaiki semua kegagalan sebelum menyatakan P2 selesai.
- [ ] Lanjutkan formalizer ke kelas sequence lain hanya setelah satu kasus narrow-core tervalidasi dan spesifikasi tambahan disetujui.
- [ ] Kembangkan pipeline discovery-to-proof untuk domain selain sequence; belum tersedia.
- [ ] Integrasikan generator discovery yang lebih luas dan proof search yang tidak bergantung pada satu theorem atau pola khusus; belum tersedia.
- [ ] Evaluasi external signed checkpoint/storage untuk threat model administrator terhadap SQLite.
- [ ] Bangun ingestion dan provenance korpus sumber primer/teorema historis empat intelektual; pemetaan metodologi di atas bukan bukti bahwa seluruh karya/teorema mereka sudah di-ingest.

## 10. Graph memory / dependensi pekerjaan

~~~text
MIZAN CORE
├── Identity & Epistemology
│   ├── Al-Khwarizmi → TARTEEB
│   ├── Ibn al-Haytham → TAHAQQIQ
│   ├── Ibn Sina → ISTIDLAL
│   └── Ibn Khaldun → UMRAN (domain-contextual)
├── Discovery Engine
│   └── Problem Formation → Normalization → Hypothesis → Falsification → Refinement
├── Formal Proof Engine
│   └── Formalization → Proof Search → Lean Kernel → Axiom Audit → Report
├── Trust & Governance
│   ├── P0-A Statement Binding [DONE]
│   ├── P0-B Provenance [IMPLEMENTED WITH SQLITE LIMIT]
│   ├── P0-C Ed25519 Human Authority [OWNER KEY PENDING]
│   ├── P1 Reliability [IMPLEMENTED; CI CHECK PENDING]
│   └── Human Authority → Knowledge Acceptance
└── Knowledge Ledger
    ├── Candidate
    ├── Generated Lean Source Digest
    ├── Formal Proof Report
    ├── Axiom Dependencies
    └── Signed Human Decision (separate from proof status)

P2 acceptance edge:
Candidate --> Formalizer --> Lean Kernel --> Axiom Audit
    --> Provenance --> Atomic Ledger Commit --> CLI Retrieval
~~~

## 11. Riwayat perubahan (append-only project memory)

### 10 Desember 2026 — Konsolidasi spesifikasi dan implementasi P2
- Menetapkan dokumen ini sebagai satu-satunya Markdown repository.
- Menghapus README lama setelah batas trust/operasional dipindahkan ke sini.
- Menambahkan jalur formalization sequence Newton [0,1,1].
- Menambahkan pemeriksaan Lean atas model universal dan observasi.
- Menambahkan proof report dengan generated-source SHA-256, trusted-artifact SHA-256, Lean version, axiom list, dan batas klaim.
- Menambahkan persistensi atomik kandidat + proof report, append-only triggers, dan CLI retrieval.
- Mengubah workflow CI agar mengeksekusi jalur discovery-to-proof nyata.
- **Commit dan hasil CI final harus ditambahkan setelah push dan run selesai.**

# MIZAN CORE — Master Specification

**Nama resmi:** MIZAN CORE — Mathematical & Scientific Knowledge Discovery Engine  
**Repository:** karyaberkah2025/foer-Research (nama repository tidak boleh diubah tanpa izin pemilik)  
**Branch kerja tunggal:** main  
**Tanggal pembaruan:** 10 Desember 2026 — generic Newton formalizer, signed checkpoint, dan CI final diperbarui  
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
  **Status: MEKANISME SIGNED CHECKPOINT SELESAI DAN LULUS CI; OPERASIONAL EKSTERNAL MENUNGGU KEY PEMILIK.**
 
**Prosedur checkpoint operasional setelah public key dipasang:**
```bash
cd engine
cargo run --locked -- checkpoint-payload > /media/offline/mizan-ledger-checkpoint.json
cargo run --locked -- checkpoint-sign /media/offline/mizan-ledger-checkpoint.json "$HOME/.config/mizan/authority/human-authority-ed25519-private.pem" > /media/offline/mizan-ledger-checkpoint.sig
cargo run --locked -- checkpoint-verify /media/offline/mizan-ledger-checkpoint.json "$(cat /media/offline/mizan-ledger-checkpoint.sig)"
```
Perintah signing menandatangani byte payload kanonis dari file yang sama, bukan mengambil ulang database, sehingga tidak ada race antara export dan sign. Simpan kedua file di media terpisah yang mempertahankan checkpoint terbaru. Ganti `/media/offline` dengan media eksternal yang benar-benar terpisah.
 SQLite triggers memberi append-only behavior pada jalur normal. Kini `checkpoint-payload` menghasilkan snapshot kanonis, `checkpoint-sign <private-key-file>` menandatangani snapshot dengan Ed25519 private key lokal, dan `checkpoint-verify <checkpoint-json> <signature-hex>` memeriksa signature serta kecocokan snapshot dengan ledger aktif setelah public key dipasang. Uji sign/verify menggunakan key sementara lulus. Snapshot dan signature harus disimpan di media/layanan terpisah dari SQLite dan repository. Ini mendeteksi perubahan relatif terhadap checkpoint yang dipertahankan, tetapi tidak mencegah rollback jika penyerang juga dapat mengganti checkpoint eksternal terbaru; untuk itu dibutuhkan penyimpanan eksternal append-only/WORM atau trusted timestamp/monotonic anchor.
- **P0-C — Human authorization:** keputusan tidak boleh dianggap sebagai keputusan manusia tanpa signature kriptografis yang valid.  
  **Status: MEKANISME SELESAI, AKTIVASI PEMILIK TERTUNDA.** Ed25519 verification fail-closed sudah dibuat dan diuji. `engine/scripts/mizan-authority-keygen.sh` membuat key pair Ed25519 dengan private key terenkripsi passphrase, private file mode 0600 dan public file terpisah. TRUSTED_PUBLIC_KEY_PEM masih kosong. Pemilik menjalankan script di perangkatnya, lalu memberikan hanya isi public PEM untuk dipasang sebagai trust anchor. Private key dan passphrase tidak boleh dikirim ke chat, repository, atau provider AI.

### P1 — Reliability, reproducibility, dan governance

- **P1-A — Timeout subprocess:** semua proses Lean/Lake yang dijalankan verifier memiliki batas 180 detik dengan TERM dan eskalasi KILL.  
  **Status: SELESAI dan terverifikasi CI.** Semua pemanggilan Lean/Lake melalui timeout wrapper 180 detik dengan terminasi bertahap. Tes timeout subprocess lulus pada run 48581492131.
- **P1-B — Reproducible toolchain:** Rust 1.100.1, Lean 4.19.0, Mathlib dependency graph/manifest dan Cargo lock dipatok.  
  **Status: SELESAI dan terverifikasi CI.** Rust 1.100.1, Lean 4.19.0, Mathlib manifest/cache, dan Cargo.lock digunakan pada workflow; instalasi toolchain dan seluruh tes lulus pada run 48581492131.
- **P1-C — Workflow governance:** CI berjalan untuk commit yang memicu workflow dan tidak membatalkan job sebelumnya. Repository harus mewajibkan status check melalui branch protection/ruleset pada main, melarang force-push dan deletion serta membatasi bypass.  
  **Status: WORKFLOW CODE SELESAI; REPOSITORY GOVERNANCE BLOCKED PADA TINDAKAN ADMIN.** Workflow menguji commit pemicu secara tepat dan tidak membatalkan job sebelumnya. Metadata branch terbaru tetap `protected = false`. Konektor GitHub dapat membaca/menulis kode, tetapi endpoint branch-protection mengembalikan 403 karena integrasi tidak memiliki akses administrasi endpoint tersebut; tidak tersedia tool tulis ruleset. Admin repository harus mengaktifkan ruleset/branch protection, melarang force-push dan deletion, membatasi bypass, serta mewajibkan check MIZAN. Catatan arsitektur: mewajibkan status check sebelum merge secara penuh biasanya memerlukan PR; aturan satu-branch-main tanpa PR tidak dapat menjadikan CI pasca-push sebagai pre-receive gate. Jangan mengklaim branch protection aktif.
- **P1-D — Trust-boundary documentation:** semua trust root, batas ancaman, kredensial, ledger limit, dan prosedur operator dijelaskan di dokumen induk ini.  
  **Status: SELESAI.** Trust boundary, risiko SQLite, Ed25519, provider credentials, dan batas klaim dibukukan di dokumen induk tunggal ini; `engine/README.md` dihapus.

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

**Status: BRIDGE END-TO-END BERFUNGSI UNTUK POLINOMIAL BASIS NEWTON TERDAFTAR (DERAJAT 0–16, KOEFISIEN NAT NONNEGATIF); BELUM GENERAL-PURPOSE.** CI run `48597540389` membuktikan candidate degree 0, degree 1, triangular special case `[0,1,1]`, dan general quadratic Newton coefficients `[2,3,4]` melewati discovery → formalization → Lean kernel → axiom audit → ledger → readback (27/27 tests).

Implementasi nyata:
- `engine/src/formalization.rs` memformalisasi basis Newton dengan koefisien natural nonnegatif untuk degree 0–16. Degree 0/1 memakai identitas finite-sum khusus; degree 2–16 memakai theorem generik `sum_newton_polynomial`. Signature triangular `[0,1,1]` tetap memiliki formalisasi khusus yang sudah diverifikasi.
- CLI `discover-prove-sequence 0,1,3,6,10,15` menjalankan discovery, validasi kandidat/holdout, menghasilkan file Lean unik, memeriksa Lean 4.19.0, membaca transitive axiom report, dan menolak dependency di luar allowlist.
- Proof report mengikat conjecture ID, theorem/statement, generated Lean source SHA-256, trusted artifact SHA-256, Lean version, axiom list, observasi yang diperiksa, dan batas klaim.
- Candidate dan proof report disimpan bersama dalam satu transaksi SQLite; update/delete normal ditolak oleh append-only triggers.
- CLI `candidates 5` dan `proofs 5` berhasil membaca kembali kedua rekaman dari ledger.

Bukti eksekusi pada run 48580667674:
- Candidate ID `seq-18efee27ed846d06`; enam observasi [0, 1, 3, 6, 10, 15], holdout cocok, prediksi berikutnya 21.
- Generator tetap memberi kandidat status `UNPROVEN_CONJECTURE`; laporan formal terpisah memberi status `FORMALLY_PROVEN`.
- Lean 4.19.0 menerima theorem bundle yang membuktikan model eksplisit `Nat.choose n 1 + Nat.choose n 2` sama dengan `0 + 1 + ... + n` untuk setiap `n : Nat`, serta memeriksa keenam observasi.
- Axiom yang ditemukan: `propext`, `Classical.choice`, `Quot.sound`; semuanya berada di allowlist.
- Generated source SHA-256: `b162a05a11f656ed234dc62152445f783409cd0b1be09984db11b33939c3f26b`.
- Trusted artifact SHA-256: `0260adc1b61fb710b545259a38d39ceac7af8a9875ac29775476d175364e5e5c`.
- CLI readback menghasilkan satu kandidat dan satu proof report dengan status `FORMALLY_PROVEN`.

**Batas klaim:** yang dibuktikan adalah model finite Newton eksplisit dengan koefisien Nat nonnegatif dan degree paling tinggi 16, beserta kecocokan observasi. Ini bukan bukti bahwa data berhingga menentukan satu-satunya sequence yang sebenarnya atau bahwa hipotesis merupakan penemuan baru. Formalizer belum mendukung koefisien negatif/rational, degree di atas 16, recurrence umum, atau sequence non-polynomial. Kandidat di luar domain harus ditolak sebagai `FORMALIZATION_UNSUPPORTED`, bukan dipaksakan ke theorem yang tidak cocok.

## 8. Kondisi operasional terverifikasi

### Repository dan aturan kerja pada hasil audit terakhir
- Repository: `karyaberkah2025/foer-Research`.
- Source revision terbaru yang menjalani full CI: `48f2852385574db6ed94e461b5c0feab96be9df1`.
- Branch terdaftar: hanya `main`; tidak ada branch pengujian atau branch kerja lain.
- Branch protection metadata: `protected = false`; P1-C masih memerlukan tindakan admin repository.
- Daftar Markdown recursive: hanya `MIZAN_CORE_MASTER_SPEC.md`. `engine/README.md` telah dihapus.
- Workflow terbaru pada HEAD ini: run `48600005058`, kesimpulan SUCCESS; URL https://github.com/karyaberkah2025/foer-Research/actions/runs/48600005058.
- Hasil `cargo test --locked`: 27 passed, 0 failed. Tes mencakup signing checkpoint Ed25519, generic Newton quadratic formalization, Lean adversarial checks, dan ledger integrity. CI juga memvalidasi 4 source registry entries, 40-hex commit/blob pins, license gate, dan status quarantine Ibn Sina.
- Semua langkah workflow terbaru berhasil: toolchain, Mathlib cache, key provisioning smoke test, source registry provenance/license validation, Lean library build, 27 Rust tests, proof-integrity verifier, ledger verification, triangular/constant/linear/general quadratic discovery-formalization-proof-audit-persist, candidate retrieval, proof-report retrieval, dan canonical checkpoint payload validation.

### Bukti integrasi P2
- Run integrasi pertama yang sukses: `48580667674`, HEAD kode `609575143ba7672bfb02c1735e4215061aef4545`; URL https://github.com/karyaberkah2025/foer-Research/actions/runs/48580667674.
- Unit/live tests: 23 passed, 0 failed.
- CLI `discover-prove-sequence 0,1,3,6,10,15` menghasilkan candidate ID `seq-18efee27ed846d06`.
- Discovery candidate tetap berstatus `UNPROVEN_CONJECTURE`; holdout di index 5 cocok (15), prediksi index 6 adalah 21.
- Formalizer menghasilkan theorem bundle Lean; Lean 4.19.0 menerima bukti universal model triangular dan konjungsi enam observasi.
- Axiom audit menemukan `propext`, `Classical.choice`, `Quot.sound`; seluruhnya allowlisted.
- Proof report `proof-18efee27ed846d06` berstatus `FORMALLY_PROVEN`.
- Generated-source SHA-256: `b162a05a11f656ed234dc62152445f783409cd0b1be09984db11b33939c3f26b`.
- Trusted-artifact SHA-256: `0260adc1b61fb710b545259a38d39ceac7af8a9875ac29775476d175364e5e5c`.
- Candidate dan proof report terbaca kembali dari SQLite melalui CLI, setelah disimpan dalam satu transaksi.
- Batas matematis: bukti berlaku bagi model polinomial yang diformalkan; bukan bukti bahwa finite observations menentukan sequence tak diketahui secara unik.

### Riwayat kegagalan dan perbaikan P2 (tidak dihapus)
- Commit `c0f862c79f99907519c949ae829c016cb7fa0cd2`, run `48579505480`: gagal, 21 passed/2 failed. Fixture unsupported tidak lolos discovery; generated Lean proof juga gagal.
- Commit `1ce0b92fa9fe355dfba9b304fe5dfb701c24a503`, run `48580108781`: gagal, 22 passed/1 failed. Rust string continuation menghapus indentasi tactic Lean sehingga generated source tidak dapat dielaborasi.
- Commit `609575143ba7672bfb02c1735e4215061aef4545`: template Lean diubah menjadi raw multiline string; run `48580667674` berhasil 23/23 dan seluruh pipeline P2 lulus.
- Commit `ff10e702e165d30e227a1fe38f2a029c5b0cca30`: import `Instant` dipindahkan ke test module untuk menghapus warning; perubahan spec-only dikeluarkan dari path trigger workflow. Run `48581492131` berhasil 23/23 dan seluruh langkah workflow lulus.

### Implementasi dan pengujian yang dapat diverifikasi
- Statement binding, fixture pertukaran theorem, parser transitive axiom, deteksi sorry/user axioms/opaque definition, timeout subprocess, provenance digest, Ed25519 signature unit tests, ledger append-only, sequence discovery, dan bridge P2 semuanya ter-cover oleh tes CI yang tercatat.
- P0-C tetap fail-closed di production sampai pemilik memasang public key tepercaya. Tes signature menggunakan key pair sementara hanya membuktikan mekanisme verifikasi, bukan aktivasi otoritas produksi.
- P0-B masih memiliki batasan ancaman administrator SQLite; application triggers bukan WORM/remote tamper-proof storage.
- P2 adalah bridge narrow-core satu signature, bukan bukti bahwa MIZAN sudah menjadi autonomous multi-domain mathematical discovery system.

## 9. Daftar pekerjaan yang masih pending

- [ ] **P1-C — Tindakan pemilik/admin repository:** aktifkan ruleset atau branch protection pada `main`; wajibkan status check MIZAN, cegah force-push dan penghapusan branch, serta batasi bypass. Status terakhir masih `protected = false`.
- [ ] **P0-C — Tindakan pemilik:** buat pasangan Ed25519 secara lokal dan pasang hanya public PEM ke trust anchor MIZAN. Private key harus tetap di perangkat/secure storage milik pemilik dan tidak boleh dikirim melalui chat atau commit.
- [ ] **P0-B — Aktivasi operasional checkpoint eksternal:** pemilik perlu menghasilkan key, menyimpan file checkpoint JSON + signature di media/layanan independen, dan menjaga checkpoint terbaru agar tidak dapat di-rollback bersama SQLite. Signed checkpoint code dan uji Ed25519 sudah selesai; WORM/remote monotonic anchor belum diintegrasikan.
- [ ] **Discovery generalization tahap berikutnya:** perluas domain dari basis Newton Nat nonnegatif degree 0–16 ke koefisien integer/rational, degree lebih tinggi, recurrence, dan model non-polynomial; setiap keluarga harus punya theorem Lean dan rejection path adversarial.
- [ ] **Multi-domain discovery:** kembangkan pipeline formalization/proof search yang lebih luas; kemampuan sekarang belum mencakup semua cabang matematika maupun ilmu empiris.
- [ ] **Knowledge corpus:** bangun dan uji ingestion lokal yang menyimpan sumber asli di luar Git, checksum, edisi, halaman, bahasa, license, dan provenance. Empat seed sources sudah terdaftar di `engine/corpus/source_registry.json`, tetapi belum ada teks yang di-ingest. Ibn Sina source saat ini dikarantina karena metadata OpenITI menyebut banyak typo, bagian hilang, dan pagination errors. OpenITI CC BY-NC-SA 4.0 berarti commercial use belum clear; jangan ingest/deploy untuk komersial tanpa izin atau sumber alternatif yang haknya jelas. Klaim/hipotesis harus diekstrak dan diverifikasi per halaman, bukan menganggap semua karya berisi theorem formal.
- [ ] **Qwen review:** sesi konsultasi Qwen langsung belum dilakukan pada sesi engineering ini karena tidak tersedia konektor/tool Qwen di lingkungan kerja. Jangan menulis seolah-olah Qwen sudah meninjau commit; lakukan review kolaboratif ketika akses Qwen tersedia. Claude tetap jalur eskalasi hanya berdasarkan keputusan pemilik.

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
│   ├── P1-A Timeout [DONE + CI VERIFIED]
│   ├── P1-B Reproducible Toolchain [DONE + CI VERIFIED]
│   ├── P1-C Workflow [CODE DONE; BRANCH PROTECTION OWNER PENDING]
│   ├── P1-D Trust Documentation [DONE]
│   └── Human Authority → Knowledge Acceptance
└── Knowledge Ledger
    ├── Candidate
    ├── Generated Lean Source Digest
    ├── Formal Proof Report
    ├── Axiom Dependencies
    └── Signed Human Decision (separate from proof status)

P2 acceptance edge [NARROW-CORE DONE]:
Candidate --> Formalizer --> Lean Kernel --> Axiom Audit
    --> Provenance --> Atomic Ledger Commit --> CLI Retrieval
    Run 48592914849 SUCCESS; 26/26 tests; constant, arithmetic progression, and triangular model proof/readback; checkpoint signing helper test.
~~~

## 11. Riwayat perubahan (append-only project memory)

### 10 Desember 2026 — Konsolidasi spesifikasi, implementasi P2, dan verifikasi final
- Menetapkan dokumen ini sebagai satu-satunya Markdown repository; menghapus `engine/README.md`.
- P2 bridge: `engine/src/formalization.rs`, CLI `discover-prove-sequence`/ `proofs`, proof-report table, append-only triggers, transaksi SQLite atomik, dan CLI readback.
- Generated Lean source memakai raw multiline string agar indentasi tactic dipertahankan; Lean 4.19.0 membuktikan theorem bundle dan audit transitive axioms lulus.
- Run `48580667674`: SUCCESS, 23 passed/0 failed; full discovery → formalization → Lean → axiom audit → ledger → retrieval lulus.
- Run `48581492131` pada HEAD `ff10e702e165d30e227a1fe38f2a029c5b0cca30`: SUCCESS, 23 passed/0 failed; seluruh job langkah juga sukses.
- Dua run gagal sebelum perbaikan (21/23 dan 22/23) dicatat di bagian 8; penyebabnya diperbaiki, tidak dihapus dari sejarah.
- Pembersihan warning: `Instant` dipindah ke test module; workflow path filter tidak menjalankan Lean CI untuk perubahan Markdown spec saja.
- Status P1-A/B/D selesai; P1-C masih menunggu ruleset admin. P0-B signed checkpoint code lulus CI tetapi anchor eksternal/WORM belum tersedia. P0-C menunggu public PEM pemilik. P2 meliputi tiga keluarga sequence terbatas, belum general-purpose.
- Status P0-C tetap menunggu public Ed25519 key pemilik; private key tidak diminta atau disimpan.
 
### 10 Desember 2026 — Perluasan formalizer dan signed external checkpoint
- Memperluas formalizer sequence dengan jalur formal untuk constant sequence (degree 0) dan arithmetic progression (degree 1), melengkapi triangular Newton signature [0,1,1]. Lemma finite-sum constant dan linear dibuktikan di Lean.
- CI run 48590941111 pada commit 04d13fe6e0678e108ba3aa70ba54b2db2c9ce1c3: SUCCESS, 25/25 tes; ketiga keluarga sequence berhasil discovery/formalization/proof/axiom audit/ledger/readback.
- Menambahkan engine/scripts/mizan-authority-keygen.sh untuk keypair Ed25519 terenkripsi lokal; private key mode 0600, public key terpisah. Memperbaiki CI keygen agar passphrase test tidak menunggu input interaktif.
- Menambahkan checkpoint-sign untuk menandatangani canonical checkpoint dengan private key lokal dan checkpoint-verify untuk memeriksa signature serta kecocokan snapshot. Menambahkan tes sign/verify dengan key sementara dan deteksi payload yang diubah.
- checkpoint-sign mencetak signature hex; checkpoint-payload menghasilkan JSON kanonis secara terpisah sehingga keduanya dapat disimpan di luar database/repository.
- CI run 48592711059 pada commit 43380cc336716d39b57f722d61fba6ce3d7d5e72: SUCCESS, 25/25 tes; seluruh tiga keluarga dan checkpoint payload berhasil.
- CI run terbaru 48592914849 pada commit 09318d2be4e948e22feaa376224918927652db92: SUCCESS, 26/26 tes; tes checkpoint_signer_creates_verifiable_signature_from_owner_private_key lulus; semua langkah workflow, discovery, proof audit, ledger readback, dan checkpoint payload validation lulus.
- Branch tunggal tetap main; tree Markdown hanya MIZAN_CORE_MASTER_SPEC.md. Branch main masih protected=false; konektor GitHub tidak diberi akses endpoint administrasi branch protection (403). Aktivasi ruleset tetap tugas admin.
- Trust anchor produksi masih kosong: P0-C belum aktif sebelum pemilik menjalankan keygen lokal dan memberikan public PEM saja. P0-B code signed checkpoint selesai, tetapi checkpoint eksternal harus disimpan di media independen; perlindungan rollback/WORM belum terintegrasi.
- Perluasan ini belum membuktikan general mathematical discovery di luar keluarga polinomial Newton. Formalizer mendukung Nat nonnegatif degree 0–16; koefisien negatif/rational, degree lebih tinggi, recurrence, non-polynomial, dan ingestion korpus empat tokoh tetap pending.
 
### 10 Desember 2026 — General Newton-basis formalizer dan live quadratic proof
- Menambahkan lemma Lean generik sum_choose_fixed dan sum_newton_polynomial, memakai identitas hockey-stick Nat.sum_Icc_choose, untuk membuktikan jumlah polinomial finite Newton tanpa theorem khusus per derajat.
- Memperluas formalizer untuk koefisien Newton natural nonnegatif degree 2–16; mengecek finite-difference coefficients, seluruh observasi, holdout, prediksi berikutnya, dan membatasi degree agar biaya proof terkendali.
- Kandidat live 2,5,12,23,38 menghasilkan koefisien Newton [2,3,4]; Lean membuktikan finite-sum identity generik dan conjunction seluruh observasi, transitive axiom audit lulus, candidate + proof report tersimpan dan terbaca kembali dari ledger.
- Dua iterasi gagal dicatat: run 48596285423 gagal karena finite-sum observations belum di-expand; run 48596950071 gagal karena Nat.choose 4 2 belum dinormalisasi. Perbaikan Finset.sum_range_succ dan Nat.choose_two_right membuat proof lulus; kegagalan tidak disembunyikan.
- CI run final 48597540389 pada commit d52b5a461cf0bed638579316a17bbb66cbd17b3c: SUCCESS, 27/27 tests; semua workflow steps lulus, termasuk live general quadratic discovery → formalization → Lean → axiom audit → ledger → readback dan signed checkpoint payload validation.
- Batas domain yang masih tersisa: koefisien negatif/rational, degree >16, recurrence, sequence non-polynomial, dan multi-domain scientific formalization.
 
### 10 Desember 2026 — Atomic checkpoint payload signing semantics
- Mengubah `checkpoint-sign` agar menerima file JSON checkpoint yang sudah diekspor dan menandatangani byte kanonis dari file tersebut; menolak JSON non-kanonis. Ini menutup race antara `checkpoint-payload` dan signing ketika database berubah di antaranya.
- Prosedur operasional export → sign → verify ditambahkan ke master spec. Signature dan snapshot wajib disimpan di lokasi eksternal yang terpisah dari SQLite.
 
### 10 Desember 2026 — Final checkpoint CLI dan seed corpus provenance
- Menyempurnakan `checkpoint-sign`: kini menerima file checkpoint JSON yang sudah diekspor dan menandatangani byte kanonis dari file itu; menolak JSON non-kanonis. Ini menghindari race jika ledger berubah setelah export. Prosedur export → sign → verify tercatat di master spec.
- CI run 48598615520 pada commit d9377ba94e50d7fe08cd6fb7194c1803f9cb0224: SUCCESS, 27/27 tests; seluruh workflow, general Newton candidate proof, ledger readback, dan checkpoint payload validation lulus.
- Menambahkan registry provenance empat seed texts (bukan salinan teks) dari OpenITI: al-Khwarizmi *al-Jabr wa-al-Muqabala*, Ibn al-Haytham *Kitab al-Manazir*, Ibn Sina *al-Qanun fi al-Tibb*, dan Ibn Khaldun *Kitab al-Ibar*. Setiap record mem-pin repository commit, Git blob SHA-1, metadata blob SHA-1, version URI, language, and quality notes.
- Semua OpenITI transcriptions berlisensi CC BY-NC-SA 4.0; commercial-use clearance belum ada. Ibn Sina Shamela source dikarantina karena OpenITI metadata melaporkan typo, missing parts, dan pagination errors. Ibn Khaldun source perlu specialist review. Tidak ada teks sumber yang disalin ke repo dan tidak ada source yang diklaim sudah di-ingest.
- Knowledge corpus ingestion engine, source segmentation, claim extraction, and source-to-Lean pipeline remain pending.
 
### 10 Desember 2026 — Registry validation CI final
- CI run 48600005058 pada commit 48f2852385574db6ed94e461b5c0feab96be9df1: SUCCESS; 27/27 Rust tests lulus, source registry validation step lulus, seluruh formal proof/axiom audit/ledger/checkpoint steps lulus.
- Registry mem-pin empat source text OpenITI dengan repository commit dan Git blob SHA-1. Tidak ada teks sumber yang disalin ke repository; file registry hanya menyimpan metadata dan immutable source references.
- OpenITI license gate dan quality status diuji di CI; Ibn Sina source wajib tetap quarantine sampai specialist collation selesai.
- P0-C owner action tetap: jalankan bash engine/scripts/mizan-authority-keygen.sh pada perangkat pemilik. Private key terenkripsi disimpan lokal; hanya file ~/.config/mizan/authority/human-authority-ed25519-public.pem yang boleh diberikan untuk dipasang sebagai trust anchor. Jangan pernah mengirim private key atau passphrase.
- P1-C owner action tetap: branch main protected=false. Konektor GitHub tidak menyediakan write endpoint untuk ruleset (403). Admin perlu mengaktifkan branch ruleset melalui GitHub Settings. Jika aturan satu-branch-main tanpa PR dipertahankan, required status check tidak dapat menjadi pre-receive gate untuk direct push; block force-push/deletion tetap dapat diterapkan.
- P0-B signed checkpoint code dan tests selesai; operasi produksi menunggu owner key. Checkpoint JSON dan signature harus disimpan di media eksternal independen. WORM/remote monotonic anchor untuk rollback protection belum diintegrasikan.
- P2 general Newton formalizer degree 0–16, koefisien Nat nonnegatif, lulus end-to-end. General discovery di luar basis Newton dan knowledge-corpus ingestion tetap pekerjaan lanjutan.

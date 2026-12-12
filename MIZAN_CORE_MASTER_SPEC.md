# MIZAN CORE — Master Specification

**Nama resmi:** MIZAN CORE — Mathematical & Scientific Knowledge Discovery Engine  
**Repository:** karyaberkah2025/foer-Research (nama repository tidak boleh diubah tanpa izin pemilik)  
**Branch kerja tunggal:** main  
**Tanggal pembaruan:** 11 Desember 2026 — signed-Int Newton terverifikasi CI; audit akar kegagalan workflow dan pembaruan status  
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
4. Master spec tetap menjadi indeks/status induk; dokumen normatif tambahan hanya boleh dibuat jika secara eksplisit diotorisasi pemilik. Direktif 11 Desember 2026 mengotorisasi delapan dokumen Trust Spec v1 di `docs/` dan JSON Schema di `schemas/`.
5. Jangan membuat README, handoff, roadmap, atau catatan Markdown tambahan di luar artefak yang secara eksplisit diotorisasi.
6. Setiap pekerjaan/perbaikan dicatat di dokumen ini dengan tanggal, commit, bukti test, dan status.
7. Item yang selesai dipindahkan dari daftar pending ke riwayat penyelesaian; daftar pending hanya berisi hal yang benar-benar belum selesai.
8. Jangan menyebut test lulus sebelum log CI aktual menunjukkan keberhasilan.
9. Setiap klaim fungsi harus disertai jalur implementasi dan bukti eksekusi; bukan sekadar file, template, atau demo.

## 7. Roadmap rekayasa dan acceptance criteria

### P0 — Trust, integrity, dan human authority

- **P0-A — Statement binding:** theorem pengganti yang valid tetapi memiliki pernyataan berbeda harus ditolak.  
  **Status: SELESAI dan diuji.**
- **P0-B — Artifact immutability dan provenance:** keputusan terikat pada digest artefak, konfigurasi, statement, dan laporan; perubahan artefak menyebabkan keputusan ditolak.  
  **Status: SIGNED CHECKPOINT CODE SELESAI; CLIENT S3 OBJECT LOCK COMPLIANCE DITAMBAHKAN, TETAPI OPERASIONAL WORM/ANTI-ROLLBACK BELUM AKTIF.**
 
**Prosedur checkpoint operasional setelah public key dipasang:**
```bash
cd engine
cargo run --locked -- checkpoint-payload > /media/offline/mizan-ledger-checkpoint.json
cargo run --locked -- checkpoint-sign /media/offline/mizan-ledger-checkpoint.json "$HOME/.config/mizan/authority/human-authority-ed25519-private.pem" > /media/offline/mizan-ledger-checkpoint.sig
cargo run --locked -- checkpoint-verify /media/offline/mizan-ledger-checkpoint.json "$(cat /media/offline/mizan-ledger-checkpoint.sig)"
```
Perintah signing menandatangani byte payload kanonis dari file yang sama, bukan mengambil ulang database, sehingga tidak ada race antara export dan sign. Simpan kedua file di media terpisah yang mempertahankan checkpoint terbaru. Ganti `/media/offline` dengan media eksternal yang benar-benar terpisah.
 SQLite triggers hanya memberi append-only behavior pada jalur normal; bukan WORM. Client `engine/scripts/mizan-worm-s3-anchor.sh` menambahkan jalur publish/verify terhadap bucket Amazon S3 yang telah mengaktifkan versioning dan Object Lock. Mode COMPLIANCE dan retention per-object dipakai untuk mencegah penghapusan/perubahan object sebelum tanggal retensi; key object mengurutkan timestamp checkpoint sehingga verifikasi membandingkan ledger lokal terhadap anchor remote terbaru. Client menolak publish bila timestamp tidak lebih baru, ledger lokal tertinggal dari anchor terakhir, tanda tangan tidak valid, atau state ledger berubah selama signing. CI baru memeriksa sintaks dan fail-closed behavior client, bukan akses ke bucket produksi. Operasional belum aktif: pemilik harus menyediakan bucket Object Lock COMPLIANCE, IAM policy minimal, public key, private key lokal, dan AWS credentials. Script `engine/scripts/mizan-create-s3-worm-bucket.sh` menyiapkan bucket baru dengan Object Lock, versioning, default COMPLIANCE retention, public-access block, dan SSE-S3; perintah ini memerlukan nama bucket global yang belum dipakai, region, dan retention eksplisit. Jalankan hanya setelah memilih retention karena Object Lock tidak dapat dinonaktifkan dan COMPLIANCE retention tidak dapat dipersingkat. Perintah provisioning:
```bash
MIZAN_WORM_BUCKET=<bucket> MIZAN_WORM_PUBLIC_KEY=$HOME/.config/mizan/authority/human-authority-ed25519-public.pem MIZAN_WORM_PRIVATE_KEY=$HOME/.config/mizan/authority/human-authority-ed25519-private.pem bash scripts/mizan-worm-s3-anchor.sh publish
MIZAN_WORM_BUCKET=<bucket> MIZAN_WORM_PUBLIC_KEY=$HOME/.config/mizan/authority/human-authority-ed25519-public.pem bash scripts/mizan-worm-s3-anchor.sh verify
```
Provisioning bucket:
```bash
MIZAN_WORM_BUCKET=<globally-unique-bucket> AWS_REGION=<region> MIZAN_WORM_RETENTION_DAYS=<days> bash scripts/mizan-create-s3-worm-bucket.sh
```
Setelah bucket siap, publish/verify memakai script anchor di atas. Publish mewajibkan `MIZAN_WORM_RETENTION_DAYS` ditentukan eksplisit (minimum 365 hari); tidak ada default karena COMPLIANCE retention tidak dapat dipersingkat setelah object ditulis. Bucket harus dibuat dengan Object Lock aktif sejak awal dan versioning Enabled. S3 COMPLIANCE retention melindungi object dari penghapusan sebelum retensi habis, termasuk oleh root; ini tidak melindungi dari kompromi AWS account sebelum upload atau penghentian akses bucket. Karena itu kredensial harus dibatasi dan remote verify wajib dijalankan sebelum menerima state ledger lokal.
- **P0-C — Human authorization:** keputusan tidak boleh dianggap sebagai keputusan manusia tanpa signature kriptografis yang valid.  
  **Status: MEKANISME SELESAI, AKTIVASI PEMILIK TERTUNDA.** Ed25519 verification fail-closed sudah dibuat dan diuji. `engine/scripts/mizan-authority-keygen.sh` membuat key pair Ed25519 dengan private key terenkripsi passphrase, private file mode 0600 dan public file terpisah. Script kini mencari OpenSSL melalui PATH atau `MIZAN_OPENSSL_BIN`, sehingga dapat dijalankan di Android Termux. TRUSTED_PUBLIC_KEY_PEM masih kosong. Pemilik menjalankan script di perangkatnya, lalu memberikan hanya isi public PEM untuk dipasang sebagai trust anchor. Private key dan passphrase tidak boleh dikirim ke chat, repository, atau provider AI.

### P1 — Reliability, reproducibility, dan governance

- **P1-A — Timeout subprocess:** semua proses Lean/Lake yang dijalankan verifier memiliki batas 180 detik dengan TERM dan eskalasi KILL.  
  **Status: SELESAI dan terverifikasi CI.** Semua pemanggilan Lean/Lake melalui timeout wrapper 180 detik dengan terminasi bertahap. Tes timeout subprocess lulus pada run 48581492131.
- **P1-B — Reproducible toolchain:** Rust 1.100.1, Lean 4.19.0, Mathlib dependency graph/manifest dan Cargo lock dipatok.  
  **Status: SELESAI dan terverifikasi CI.** Rust 1.100.1, Lean 4.19.0, Mathlib manifest/cache, dan Cargo.lock digunakan pada workflow; instalasi toolchain dan seluruh tes lulus pada run 48581492131.
- **P1-C — Workflow governance:** CI berjalan untuk commit yang memicu workflow dan tidak membatalkan job sebelumnya. Repository harus mewajibkan status check melalui branch protection/ruleset pada main, melarang force-push dan deletion serta membatasi bypass.
  **Status: WORKFLOW CODE SELESAI; RULESET BELUM AKTIF.** Audit 11 Desember 2026 menunjukkan `main.protected = false` dan daftar Rulesets kosong. Endpoint administrasi branch protection mengembalikan 403 `Resource not accessible by integration`; koneksi GitHub yang tersedia hanya menyediakan operasi baca untuk ruleset/protection. Ini bukan akibat larangan membuat branch lain: ruleset dapat diterapkan langsung ke `main` tanpa branch tambahan. Script idempotent `engine/scripts/mizan-enable-main-ruleset.sh` sudah dibuat. Pemilik menjalankannya secara lokal dengan GitHub token yang memiliki Repository Administration: Read and write:
  ```bash
  GH_TOKEN=<token-admin> MIZAN_GITHUB_REPOSITORY=karyaberkah2025/foer-Research bash engine/scripts/mizan-enable-main-ruleset.sh
  ```
  Script hanya menargetkan `refs/heads/main`, mengaktifkan ruleset, melarang deletion dan non-fast-forward/force-push, serta mewajibkan status check `Rust orchestration, Lake build, and Lean axiom audit` sebelum merge. Tidak membuat branch lain. Batas penting: required status checks GitHub adalah gate sebelum merge; tanpa PR/branch lain, ia tidak menjadi pre-receive gate untuk direct push ke main. Aturan satu-branch-main berarti CI tetap berjalan setelah direct push; jangan mengklaim direct push tertahan oleh check tersebut.- **P1-D — Trust-boundary documentation:** semua trust root, batas ancaman, kredensial, ledger limit, dan prosedur operator dijelaskan di dokumen induk ini.  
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

**Status: BRIDGE END-TO-END TERBUKTI UNTUK NEWTON FINITE-SUM DENGAN KOEFISIEN SIGNED INTEGER (i128) DAN DEGREE 0–16.** Run CI `48613809076` (#118) pada commit kode `fcf22b325aaa793abb7646878a18dc1c808d9c02` lulus; `cargo test --locked` menghasilkan 30 passed, 0 failed. Workflow juga berhasil menjalankan candidate sequence signed-Int `[3,-2,1]` dari observasi `3,1,0,0,1,3` melalui discovery → formalization → Lean 4.19.0 kernel → transitive axiom audit → ledger → readback. Bukti ini hanya mengenai model Newton eksplisit dan observasi yang dicatat, bukan keunikan sequence yang tidak diketahui. Pipeline discovery menjalankan empat tahap metodologi: TARTEEB (Al-Khwarizmi: urutan dan partisi data), ISTIDLAL (Ibn Sina: derivasi model), TAHAQQIQ (Ibn al-Haytham: holdout test), dan UMRAN (Ibn Khaldun: batas konteks dan generalisasi). Trace tiap tahap disimpan pada candidate JSON. Implementasi empat tahap dan bridge ini masih terbatas pada sequence discovery, bukan seluruh domain MIZAN.

Implementasi nyata:
- `engine/src/formalization.rs` memiliki jalur Newton signed Int yang sudah terverifikasi CI untuk koefisien dalam batas i128 dan degree maksimum 16; kandidat di luar domain ditolak.
- `engine/src/methodology.rs` menjalankan empat tahap metodologi dan `engine/src/discovery.rs` mengintegrasikannya ke sequence pipeline; setiap candidate menyimpan `methodology_trace`. Empat tahap ini adalah interpretasi rekayasa modern yang terinspirasi dari karya tokoh, bukan kutipan historis atau klaim bahwa mereka menciptakan algoritma modern. Degree 0/1 nonnegatif memakai identitas finite-sum khusus; general Newton memakai theorem Lean generik. Signature triangular `[0,1,1]` tetap memiliki formalisasi khusus yang sudah diverifikasi.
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

**Batas klaim:** yang dibuktikan adalah identitas finite-sum universal untuk model polinomial Newton eksplisit dengan koefisien signed Int dalam batas i128 dan degree paling tinggi 16, serta kecocokan observasi yang dicatat. Ini bukan bukti bahwa data berhingga menentukan satu-satunya sequence yang sebenarnya atau bahwa hipotesis merupakan penemuan baru. Koefisien rational, degree di atas 16, recurrence umum, dan sequence non-polynomial belum didukung. Kandidat di luar domain harus ditolak sebagai `FORMALIZATION_UNSUPPORTED`, bukan dipaksakan ke theorem yang tidak cocok.

## 8. Kondisi operasional terverifikasi

### Repository dan aturan kerja pada hasil audit terakhir
- Repository: `karyaberkah2025/foer-Research`.
- Revision kode terbaru yang diuji penuh: `9d74f6eef43def65324f54163b630ccf9073f776`; workflow run `48734284120` (#119) berkesimpulan SUCCESS. URL: https://github.com/karyaberkah2025/foer-Research/actions/runs/48734284120.
- Branch yang terlihat pada audit 11 Desember 2026: hanya `main`; tidak ada branch pengujian atau branch kerja lain. Branch protection metadata masih `protected = false`; ruleset belum aktif.
- Daftar Markdown recursive tetap hanya `MIZAN_CORE_MASTER_SPEC.md`; `engine/README.md` telah dihapus.
- `cargo test --locked`: 31 passed, 0 failed. Tes baru `generated_lean_source_digest_detects_mutation_before_or_after_checker` lulus. Workflow juga berhasil menjalankan instalasi toolchain, Mathlib cache download, `lake build Mizan`, keygen smoke test, source provenance/license validation, WORM/ruleset fail-closed checks, corpus ingestion, verifier, ledger, discovery/formalization/proof/axiom audit, readback, checkpoint, dan artifact upload.
- `engine/src/formalization.rs` sekarang memverifikasi ulang SHA-256 file Lean yang dihasilkan tepat sebelum dan setelah proses `lake env lean`, di ketiga jalur formalizer. Ketidaksesuaian atau file yang tidak dapat dibaca ulang menurunkan hasil menjadi `UNKNOWN`; tidak ada status `FORMALLY_PROVEN` dari jalur tersebut. Pemeriksaan ini mendeteksi perubahan byte yang bertahan sampai pemeriksaan pasca-run; ia bukan sandbox dan tidak menghapus seluruh kemungkinan race dari aktor lokal yang dapat mengubah lalu memulihkan file ketika Lean sedang membacanya.
- Signed-Int live scenario `discover-prove-sequence 3,1,0,0,1,3` tetap menghasilkan conjecture `seq-18eff741c901e9ab` dan proof report `proof-18eff741c901e9ab` dengan status `FORMALLY_PROVEN`; Lean 4.19.0 menerima finite-sum identity untuk model Newton signed-Int dan keenam observasi. Scope tetap i128/degree ≤16; finite observations tidak membuktikan keunikan sequence umum.
- Workflow masih memakai Rust `1.100.1` dan Lean `4.19.0`; log run #119 menunjukkan `lake exe cache get` dan `lake build Mizan` sukses. Tidak ada bukti bahwa runner `ubuntu-latest` menyebabkan kegagalan terakhir.

### Kegagalan workflow terakhir dan akar penyebab terverifikasi
- Run #117 `48613243763` gagal pada assertion statistik setelah korpus CC0 al-Khwarizmi diimpor; langkah Lean/Mathlib, toolchain, provenance, dan semua langkah sebelumnya sukses.
- Akar kegagalan: pengujian corpus lebih dulu mengimpor empat chunk fixture ke dalam ledger CI yang sama. Assertion lama secara keliru mengharapkan hanya satu source dan hanya menghitung chunk dari dataset baru. Log aktual setelah import menunjukkan `knowledge_sources = 3` dan `knowledge_chunks = 119` (115 chunk corpus + 4 chunk fixture).
- Perubahan workflow pada commit berikutnya memperbaiki ekspektasi menjadi tiga source dan `meta["chunk_count"] + 4`; run #118 kemudian lulus. Diff antara dua commit itu hanya satu perubahan baris assertion di `.github/workflows/mizan.yml`.
- Dengan demikian, kegagalan terbaru bukan disebabkan oleh Lean, Mathlib cache, sinkronisasi Rust/Lean, atau `ubuntu-latest`. Run #118 membuktikan bahwa pinned toolchain dan cache saat ini bekerja pada runner tersebut.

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
- [ ] **P0-B — Aktivasi operasional S3 WORM/anti-rollback:** client `engine/scripts/mizan-worm-s3-anchor.sh` telah ditambahkan untuk S3 Object Lock COMPLIANCE, latest-anchor monotonicity, signature verification, dan local-ledger comparison. Belum ada bucket produksi, IAM credentials, atau bukti publish/verify jarak jauh. Pemilik perlu menyediakan bucket yang Object Lock-enabled dan AWS credentials terbatas; jangan menyimpan credentials di repository.
- [ ] **Discovery generalization tahap berikutnya:** perluas di luar Newton signed-Int degree 0–16 ke koefisien rational, degree lebih tinggi, recurrence, dan model non-polynomial; setiap keluarga harus memiliki theorem Lean, domain formal yang eksplisit, dan rejection path adversarial.
- [ ] **Multi-domain discovery:** kembangkan pipeline formalization/proof search yang lebih luas; kemampuan sekarang belum mencakup semua cabang matematika maupun ilmu empiris.
- [ ] **Knowledge corpus:** bangun dan uji ingestion lokal yang menyimpan sumber asli di luar Git, checksum, edisi, halaman, bahasa, license, dan provenance. Empat seed sources sudah terdaftar di `engine/corpus/source_registry.json`, tetapi belum ada teks yang di-ingest. File `engine/corpus/rights_cleared_sources.json` kini mendaftarkan alternatif CC0/Public Domain untuk empat tokoh (transkripsi al-Khwarizmi, manuskrip QDL Ibn al-Haytham dan Ibn Sina, edisi 1900 Ibn Khaldun); semuanya masih `REGISTERED_NOT_INGESTED`. File ini memperbaiki pilihan lisensi, bukan membuktikan teks sudah masuk atau terkolasi. Ibn Sina source saat ini dikarantina karena metadata OpenITI menyebut banyak typo, bagian hilang, dan pagination errors. OpenITI CC BY-NC-SA 4.0 berarti commercial use belum clear; jangan ingest/deploy untuk komersial tanpa izin atau sumber alternatif yang haknya jelas. Klaim/hipotesis harus diekstrak dan diverifikasi per halaman, bukan menganggap semua karya berisi theorem formal.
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

 
### 11 Desember 2026 — Signed integer Newton dan S3 WORM anchor client
- HEAD `main` pada pembaruan ini: `8197efecd1d06b2593bb3252329fe7532889416e`; tidak ada branch lain yang dibuat.
- Commit `c4db26419803762e06f3f2cfc7268ad5d0f79f5d`: menambahkan lemma Lean `sum_newton_polynomial_int` untuk finite-sum identity Newton dengan koefisien signed Int.
- Commit `6a7d8dfd556b4f963d1d340cef8aaa859c2577d6`: formalizer Rust membuat model Newton Int dan menerima koefisien negatif.
- Commit `48a209cb6d9ef9c18bac874c55e2d49ba205aea6`: tes discovery signed coefficient `[3,-2,1]`; commit `44c8b8c6083f57979c7c23b38fdc9fbda0d18517` menambahkan live pipeline scenario.
- Commit `228d27d74f8a1300490b4be367af01b20b290c67`: generated observation terms diketik eksplisit sebagai Int.
- CI run `48605618050` pada commit `228d27d...` masih pending; beberapa run sebelumnya dibatalkan karena push commit berikutnya. Tidak ada klaim sukses untuk signed-Int extension sampai run lengkap selesai.
- Commit `7e15445e0c12ae3dd2f52f8435ca924ecb0fc57b`: menambahkan `engine/scripts/mizan-worm-s3-anchor.sh`. Commit `8197efecd1d06b2593bb3252329fe7532889416e` menambahkan pemeriksaan CI untuk sintaks dan fail-closed behavior. Ini belum membuktikan akses ke bucket AWS atau object retention produksi.
- Audit repository: branch `main` masih `protected=false`; ruleset list kosong; branch-protection GET 403; koneksi tidak menyediakan operasi admin write. Tidak ada branch lain yang dibuat.
- Audit trust anchor: `TRUSTED_PUBLIC_KEY_PEM` masih kosong. Key generation script tersedia; public key belum diterima/pinned.
- Corpus: OpenITI source registry masih berstatus non-ingested; lisensi CC BY-NC-SA 4.0 tidak dibersihkan untuk penggunaan komersial. Penelusuran sumber alternatif menemukan beberapa naskah/edisi berstatus Public Domain/CC0, tetapi belum diunduh, dikolasi, atau di-ingest.
- Qwen: plugin/konektor Qwen tidak ditemukan pada directory plugin yang tersedia; tidak ada pesan/review Qwen yang berhasil dikirim. Jangan mengklaim Qwen sudah meninjau atau menyumbang pengetahuan ke MIZAN.

 
### 11 Desember 2026 — Governance installer, four-stage methodology, and corpus source rights
- HEAD `main` pada saat catatan ini diperbarui: `a7aa3e1dfbe35dd5c0519161eb39b9a92d62a33b`; seluruh perubahan tetap langsung pada `main`, tanpa branch lain.
- `engine/scripts/mizan-enable-main-ruleset.sh` menambahkan installer idempotent Ruleset yang hanya menargetkan `refs/heads/main`, menolak deletion dan force-push, serta mewajibkan status check sebelum merge. Script memerlukan token pemilik dengan Repository Administration: Read and write; belum dijalankan karena koneksi GitHub mengembalikan 403 pada endpoint admin.
- `engine/scripts/mizan-authority-keygen.sh` sekarang menemukan OpenSSL melalui PATH agar kompatibel dengan Android Termux. Trust anchor produksi masih kosong; public PEM belum diterima.
- `engine/src/ledger.rs` mengubah checkpoint menjadi v2 dengan digest per tabel, prefix verification, dan trigger append-only untuk sequence conjectures. CLI `checkpoint-prefix-verify` menguji apakah ledger lokal merupakan append-only extension dari checkpoint eksternal.
- `engine/scripts/mizan-worm-s3-anchor.sh` menggunakan S3 Object Lock COMPLIANCE, signature verification, latest-key monotonicity, dan prefix verification sebelum publish. Retention harus dipilih eksplisit oleh operator (minimum 365 hari). Belum ada bucket produksi atau hasil publish/verify AWS.
- `engine/src/methodology.rs` dan integrasi `engine/src/discovery.rs` menerapkan empat tahap TARTEEB → ISTIDLAL → TAHAQQIQ → UMRAN pada sequence discovery; trace disimpan pada candidate. Cakupan belum mencakup semua domain.
- `engine/corpus/rights_cleared_sources.json` mencatat empat alternatif sumber CC0/Public Domain. Seluruhnya masih terdaftar saja; OCR, collation, page-level claim extraction, dan ingestion belum selesai.
- Signed-Int Newton, checkpoint v2/prefix, methodology pipeline, source-registry validation, dan dua installer masih menunggu satu CI run lengkap pada HEAD terbaru. Tidak ada klaim lulus sampai run selesai.
- Qwen belum dapat dihubungi dari tool directory/konektor yang tersedia; tidak ada pesan atau review Qwen yang berhasil dikirim.

- Commit `de623d4af9809956097731b699b118aa1b98327d` menambahkan bucket provisioner S3 Object Lock; `bd4f08961888506ec7134962c7be84cff58021fc` memeriksa dependency Python; `ecd7cebccaea1884b6db00ff25d5215ead409be7` menambahkan syntax/fail-closed CI check.
- CI concurrency group sekarang memakai triggering commit SHA agar tiap commit memiliki run sendiri dan push baru tidak menggantikan run pending sebelumnya. CI runs `48607329826`, `48607421252`, `48607445355`, dan `48607457527` sedang berjalan saat catatan ini dibuat.

### 11 Desember 2026 — Audit masukan DeepSeek dan verifikasi CI signed-Int
- Meninjau usulan DeepSeek terhadap workflow, konfigurasi toolchain, source Rust, Lean, dan log Actions aktual; tidak menerapkan patch berbasis dugaan.
- CI run #118 `48613809076` pada revision kode `fcf22b325aaa793abb7646878a18dc1c808d9c02`: SUCCESS; `cargo test --locked` 30 passed/0 failed; `lake exe cache get` dan `lake build Mizan` sukses; live signed-Int Newton scenario dan pembacaan ledger sukses.
- Akar run #117 `48613243763` adalah assertion statistik corpus yang tidak memperhitungkan empat chunk fixture yang sudah berada pada ledger CI. Perbaikannya sudah ada pada workflow sebelum audit ini; run #118 membuktikan perbaikan tersebut lulus.
- Rekomendasi mengganti runner ke `ubuntu-22.04` ditolak untuk saat ini: tidak ada bukti runner sebagai penyebab dan `ubuntu-latest` sudah lulus build Lean serta Rust pada run #118. `MATHLIB_CACHE_GET_URL` tidak ditambahkan; contoh URL dalam usulan DeepSeek adalah placeholder, sedangkan `lake exe cache get` yang dikonfigurasi sekarang berhasil. Rust `1.100.1` dan Lean `4.19.0` sudah dipatok; placeholder `1.xx.x` tidak boleh digunakan.
- Pemisahan proses generator/checker sudah sebagian diterapkan: Rust menulis source kandidat lalu menjalankan `lake env lean` sebagai child process dengan timeout 180 detik; Lean mengelaborasi proof dan melaporkan transitive axioms. Ini adalah batas proses, bukan sandbox independen penuh: proses Lean masih memakai checkout, host, filesystem, dan toolchain yang sama. Isolasi checker dari artefak generator (misalnya checkout read-only dan lingkungan bersih terpisah) tetap layak menjadi hardening lanjutan, tetapi bukan patch CI mendesak.
- Pantograph, Gödel-Architect, dan axiom-budget monotonicity belum ditambahkan. Integrasi tersebut memerlukan evaluasi kompatibilitas, threat model, dan acceptance test terlebih dahulu; nama teknologi atau strategi pencarian tidak otomatis menambah jaminan kernel. Axiom audit saat ini memeriksa seluruh transitive dependencies terhadap allowlist; tidak boleh mengklaim ada checker kedua atau budget axiom terpisah yang belum dibuat.
- Tidak ada branch baru. Perubahan saat ini hanya merekonsiliasi master spec dengan bukti CI yang sudah tersedia; path filter workflow tidak menjalankan CI untuk perubahan spec-only.
### 11 Desember 2026 — Generated Lean source integrity binding (post-check CI PASS)
- Commit `9d74f6eef43def65324f54163b630ccf9073f776` mengubah hanya `engine/src/formalization.rs`; perubahan dilakukan langsung pada `main`, tanpa membuat branch.
- Ketiga jalur formalizer (triangular specialization, general Newton signed-Int, constant/linear) kini menghitung digest source in-memory, membandingkan file yang tersimpan sebelum memanggil checker Lean, lalu membaca dan membandingkan digest lagi setelah proses Lean selesai. Mismatch atau read error menghasilkan `UNKNOWN`, bukan `FORMALLY_PROVEN`.
- Tes adversarial baru memverifikasi file asli cocok pada pemeriksaan awal dan perubahan menjadi deklarasi `axiom` terdeteksi pada pemeriksaan setelahnya. Run CI `48734284120` (#119) pada commit tersebut: SUCCESS; `cargo test --locked` 31 passed/0 failed; tes baru tercatat lulus.
- Semua step workflow #119 lulus, termasuk Elan/Rust/Lean toolchain, Mathlib cache, `lake build Mizan`, source registry/license, corpus ingestion, live Lean adversarial tests, proof-integrity verifier, ledger, discovery/formalization/proof/axiom audit, candidate/proof-report readback, checkpoint, dan artifact upload.
- Batas jaminan: pemeriksaan pre/post mengurangi risiko mismatch artefak yang menetap; bukan process sandbox atau checker host terpisah dan tidak menghilangkan seluruh race apabila aktor lokal yang sama dapat mengubah serta memulihkan file selama proses Lean. Isolasi checker pada clean/read-only environment tetap hardening lanjutan.

### 11 Desember 2026 — Checker isolation dan bounded lemma dependency graph (CI #127 PASS)
- **Status operasional terbaru (menggantikan snapshot #119 di atas):** kode `38355d6994920272c5c385f15e8122ee55d7e738`; workflow #127 `48743264265` SUCCESS. URL: https://github.com/karyaberkah2025/foer-Research/actions/runs/48743264265.
- Tidak ada branch baru; semua perubahan langsung ke `main`. Branch protection metadata masih `protected = false`; jangan mengklaim branch protection aktif.
- `cargo test --locked`: 34 passed, 0 failed; `cargo test --release --locked`: 34 passed, 0 failed; `cargo build --release --locked` sukses.
- Workflow #127: pinned Rust/Lean, Mathlib cache, clean/rebuild paket MIZAN, Bubblewrap sandbox smoke test, source registry/license, corpus ingestion, unit/live Lean adversarial tests, release build/tests, `.olean` tamper recovery, proof-integrity verifier, ledger readback, discovery/formalization/proof/axiom audit, checkpoint, dan artifact upload — seluruh step SUCCESS.
- `engine/src/verifier.rs`: checker dijalankan melalui Bubblewrap dengan filesystem checkout read-only, network namespace terpisah, `/tmp` disposable, dan timeout. Tes runtime membuktikan network namespace berbeda dari host dan penulisan ke checkout ditolak. Workflow checkout menggunakan `persist-credentials: false` agar token tidak tersimpan di `.git/config`.
- Batas isolasi: checker masih menggunakan host dan identitas pengguna host yang sama dalam namespace; root filesystem host masih dipasang read-only dan dapat dibaca. Ini bukan user separation penuh, VM terpisah, atau jaminan kerahasiaan semua file host.
- Trusted Lean package dibersihkan dan dibangun ulang dengan `lake clean mizan` + `lake build Mizan`; digest source closure dan transitive `.olean` closure dihitung sebelum/sesudah checker. CI mengubah `.olean` MIZAN dengan sentinel dan membuktikan artefak itu dibuang serta dibangun ulang dari source pinned.
- `engine/src/formalization.rs`: lemma planner memiliki graph eksplisit untuk `sum_choose_fixed`, `sum_scaled_choose_int`, termwise instances, finite-sum reconstruction, model construction, observation conjunction, dan final theorem bundle. Validator menolak ID kosong/duplikat, dependency hilang, dan siklus.
- Batas istilah: planner menjalankan urutan strategi taktik Lean terbatas (termwise reusable lemma lalu generic Newton fallback). Ini bukan autonomous lemma discovery, bukan general-purpose proof search, dan belum mengintegrasikan Pantograph/Goedel-Architect. Lean 4.19.0 kernel tetap validator akhir.
- Tiga run perantara (#124–#126) gagal pada tes graph karena referensi `sum_choose_fixed` belum dideklarasikan sebagai node. Validator baru menemukan cacat tersebut; node `sum_choose_fixed` dan `sum_scaled_choose_int` kemudian ditambahkan. Run #127 menguji koreksi final dan seluruh workflow lulus. Tes sandbox pada run #125 sendiri juga lulus.
- Status empat metodologi intelektual tetap terbatas: TARTEEB mengurutkan/memisahkan training dan holdout; ISTIDLAL menghasilkan satu model Newton, bukan skor hipotesis alternatif; TAHAQQIQ hanya satu-step holdout, bukan pencarian counterexample sistematis; UMRAN mencatat batas konteks tetapi belum menjalankan analisis kausal/kritik sumber. Jangan memasarkan keempatnya sebagai implementasi metodologi lengkap.


### 11 Desember 2026 — Trust Specification v1 dibekukan (dokumen saja; A1 belum dimulai)

Direktif pemilik secara eksplisit mengotorisasi delapan dokumen normatif tambahan meskipun aturan dokumentasi sebelumnya membatasi Markdown pada master spec. Aturan repository diperbarui agar pengecualian ini tercatat, bukan diam-diam diabaikan.

Commit dokumen (semuanya langsung ke `main`, tanpa branch baru):
- `docs/THREAT_MODEL_v1.md`: `23f15b67fb297584d4f42d5be1cb8a549ba2bcbf`
- `docs/VERIFICATION_REPORT_SCHEMA_v1.md`: `da506324734e5d935947be93ae29f4576ccb2ad5`
- `schemas/verification_report_v1.json`: `c3c40126975dd62e481aa8895b7f1f6bbc260c13`
- `docs/TRUSTED_TOOLCHAIN_MANIFEST_v1.md`: `fbff1fa0428b8f5b91635b7ceabfe0cc1909c47a`
- `docs/TRUSTED_MATHLIB_MANIFEST_v1.md`: `3c1739a40bfd192b3cb24234dd5b97047ba36b6e`
- `docs/WITNESS_PROTOCOL_v1.md`: `2b47490ff2cf9c98031f24299402eaad215a66f3`
- `docs/FAILURE_CLASSIFICATION_v1.md`: `3e278b9b5059f421b71dedabb87c2cfb4b51691d`
- `docs/TEST_MATRIX_v1.md`: `8c0dc6578a5022917dc205d2fc97ddacc5b3341e`
- `docs/MIZAN_TRUST_ARCHITECTURE_v1.md`: `e424cacd570c77a201fc08210bd67ce9c2b14b6b`

Validasi yang telah dilakukan: seluruh sembilan path artefak dapat dibaca kembali dari `main`; JSON Schema berhasil diparse sebagai JSON dan mendeklarasikan schema_version 1 serta seluruh field wajib. Contoh tanda tangan Ed25519 pada dua dokumen manifest diverifikasi terhadap key TEST-ONLY dan exact sample bytes sebelum dokumen dibuat. Kunci dan hash contoh bukan baseline produksi.

**Status CI dokumen:** belum ada workflow run yang dapat dikaitkan dengan commit spec pada saat pencatatan ini; endpoint workflow-run dan commit-status untuk commit terakhir mengembalikan daftar kosong. Karena itu tidak diklaim CI hijau. Validasi JSON yang disebut di atas adalah pemeriksaan lokal atas sintaks JSON, bukan CI, bukan validasi penuh JSON Schema terhadap fixture, dan bukan bukti keamanan.

**Yang belum dibuktikan:** release binary belum memuat production trust anchor; belum ada manifest produksi; schema belum diuji dengan validator JSON Schema penuh dan fixture; belum ada canonical JCS implementation; Witness, atomic challenge store, A1–A4 dan B belum diimplementasikan; clean-room third-party verification belum dilakukan. Tidak ada patch kode A1–B pada rangkaian commit ini.


**Pembaruan validasi Spec v1:** workflow khusus `.github/workflows/spec-validation.yml` dibuat pada commit `c5c3a339f0b062fa38fb40d434370b09e46bcb76`. GitHub Actions run `48749996951` SUCCESS: JSON Schema Draft 2020-12 meta-validation; positive dan negative report fixture; keberadaan delapan dokumen dan lima jawaban adversarial; verifikasi dua signature Ed25519 TEST-ONLY. Job tunggal dan seluruh langkahnya SUCCESS. URL: https://github.com/karyaberkah2025/foer-Research/actions/runs/48749996951. CI ini hanya memvalidasi artefak spesifikasi dan fixture; bukan A1, bukan security audit, bukan validasi signature produksi, dan bukan bukti keamanan sistem.

**Gate status:** Spec v1 COMPLETE sebagai deliverable dokumentasi + schema + validasi CI. A1 belum dimulai. File `engine/trust/trusted-toolchain.toml` dan `.sig`, `trusted-mathlib.toml` dan `.sig` belum dibuat; tidak ada production key atau baseline. Tidak ada patch implementasi A1–B dalam pekerjaan ini.


### 11 Desember 2026 — Spec v1.1 adversarial revision (DeepSeek review #1)

- DeepSeek review was treated as an adversarial claim set, not independent repository verification. GPT fetched the current files from `main` before changing them.
- A1 remains BLOCKED. No A1–B implementation code or production baseline was created in this revision.
- Trust architecture updated to version 1.0.1: Witness must be externally launched (not Generator descendant), use dedicated UID/GID, ptrace restrictions, seccomp, separate PID/mount/IPC namespaces and inaccessible key custody. Explicit residual: same-host controls are defense-in-depth; host-root/kernel compromise remains in TCB.
- Witness protocol updated: `FORMALLY_PROVEN` and Witness attestation require `REBUILD_FROM_SOURCE`; Witness rebuilds the complete pinned project + Mathlib source closure in a clean workspace and rejects/ignores untrusted prebuilt OLean inputs. `LOAD_OLEAN` cannot yield FORMALLY_PROVEN or Witness attestation.
- Challenge protocol clarified: Verifier still generates the CSPRNG challenge; Witness owns the durable challenge store and consumes challenge, inserts nonce, stores attestation/signature in one SQLite/WAL `BEGIN IMMEDIATE` transaction. Signature is not returned before commit. Crash-before-commit rollback and crash-after-commit idempotent retry are specified.
- Dependency observation strengthened in the spec: inherited FDs must be closed/inspected at exec; unexpected descriptors map to `UNDECLARED_FD`; maps are captured while process is alive at exec and controlled pre-exit stop; mmap/munmap events are traced; io_uring is prohibited or fully observed; environment is created with clearenv/allowlist semantics and hashed.
- Report schema updated with `statement_canonical_form` (JCS over exact module/declaration/UTF-8 source; no semantic whitespace or alpha normalization claimed), `proof_artifact_mode`, `proof_artifact_hash`, `elaboration_options` + digest, `artifact_store` retrieval protocol, and retrievable toolchain/Mathlib manifest and axiom-policy artifacts. HTTPS-only artifact URIs and recursive unknown-field rejection are required. Schema conditional rejects FORMALLY_PROVEN + LOAD_OLEAN.
- Architecture adds trusted-time policy (NTP UTC for persisted freshness; monotonic clock for elapsed time only; not RFC 3161), baseline rotation ceremony, and SQLite/WAL ledger durability, hash-chain and externally retained signed checkpoint/restore requirements.
- TEST_ONLY manifests now include mandatory `deployment_status = "TEST_ONLY"` and are physically separated under `engine/trust/fixtures/`. Production paths are reserved for PRODUCTION manifests and production verification must reject both TEST_ONLY status and fixture paths even if fixture signature verifies.
- Five required adversarial tests added to TEST_MATRIX: Generator→Witness ptrace EPERM; LOAD_OLEAN rejected for FORMALLY_PROVEN; inherited malicious OLean FD => UNDECLARED_FD; crash/restart challenge transaction consistency; clean-room third-party source rebuild/reproduction. Additional tests cover maps capture, io_uring, TEST_ONLY promotion, NTP and ledger.
- Each revised specification document retains a `Yang belum dibuktikan` section.

**Revised document commits (directly on main):**
- `docs/MIZAN_TRUST_ARCHITECTURE_v1.md`: `9979086f62b83a59f2b1261ea9cea7804783eaa8`
- `docs/WITNESS_PROTOCOL_v1.md`: `7acbdb2a06d34ce0ddcaaa0dad3d45a9aa5e69cf`
- `docs/VERIFICATION_REPORT_SCHEMA_v1.md`: `44bcb6330d58f4b43b1c71372d3da27572aae415`
- `schemas/verification_report_v1.json`: `09fc6caed62bc79beefcfe0b884eb9b73db07989`
- `docs/TEST_MATRIX_v1.md`: `ba23caaffbf5d28813690793d0081f6d98746dd0`
- `docs/THREAT_MODEL_v1.md`: `6817ad47bdea9384ae81da72db2b9261f39cb431`
- `docs/TRUSTED_TOOLCHAIN_MANIFEST_v1.md`: `77ed89004d9b3ff5335326be5eab9a32f53a7832`
- `docs/TRUSTED_MATHLIB_MANIFEST_v1.md`: `94f55b501c03894829bc0b8dd57d10aecc515b48`
- TEST_ONLY fixture files under `engine/trust/fixtures/`: manifest `5a785d92`, toolchain signature `8343db83`, Mathlib manifest `3aa5c20d`, Mathlib signature `8f1c7243`, fixture public key `14fa47b0`.
- Spec validation workflow changes: `cf709760e6af31a598cb7205b5186a2528c3d9d3`, followed by TEST_ONLY path/status policy assertions `699638626a37bc9049a0e4dcdd239bfb84c84cc2`.

**CI evidence:**
- Run `48752812400` (#10) SUCCESS: updated report schema positive/negative fixtures, nested unknown-field rejection, FORMALLY_PROVEN+LOAD_OLEAN rejection, required documents, TEST_ONLY fixture signature verification.
- Run `48753024338` (#11) SUCCESS: added explicit TEST_ONLY status/path policy-predicate assertions.
- Run `48753241037` (#16) SUCCESS on final specification commit `94f55b501c03894829bc0b8dd57d10aecc515b48`: JSON Schema meta-validation, positive/negative fixtures, five adversarial sections, TEST_ONLY signature checks and specification-policy gate assertions.
- CI workflow: https://github.com/karyaberkah2025/foer-Research/actions/runs/48753241037

**Scope limitation:** the CI production-gate test validates the written policy predicate and fixture separation; it does NOT test a production manifest verifier, because that verifier is A1 work and has not been implemented. Likewise, ptrace/seccomp, source rebuild, inherited-FD/maps observation, SQLite crash recovery, NTP and clean-room tests are acceptance requirements, not tests claimed to be implemented or passed here.

**Gate status:** Spec v1.1 adversarial document/schema revision committed and spec-validation CI passed. A1 remains BLOCKED pending implementation and passing of the five blocker acceptance tests. No production key, production manifest, Witness daemon, or A1 code was created.

### 12 Desember 2026 — Bounded competing-hypothesis comparison (CI #130 PASS)

- Perubahan kode langsung pada main, tanpa branch baru:
  - 57951353547d4d324559718828f943ea0489a6ad: menambahkan perbandingan kandidat Newton berderajat lebih rendah/hingga derajat model yang dipilih, dengan exact integer residual, kecocokan training, prediksi holdout, dan urutan deterministik. Identifier metode discovery lama dipertahankan agar kontrak formalizer tidak berubah.
  - 61c0972bb4110a4f330c71ac94b0ce200638386f: memperbaiki kompatibilitas deserialisasi record conjecture lama yang belum memiliki field perbandingan hipotesis.
  - a125269abf7124d6d0732c1c6eca6574f612919b: memperbaiki kontrak formalizer yang sempat gagal pada tiga tes setelah identifier metode berubah; seluruh CI run #129 akhirnya SUCCESS.
  - 7122a0cb14eaaea8269a5e83fc775c94c3ed04d2: membatasi enumerasi alternatif sampai derajat model terpilih, sehingga kandidat derajat tinggi yang tidak relevan tidak memicu overflow; menambahkan tes 128 observasi konstan.
- CI #130 run 48946682059 pada commit 7122a0c SUCCESS. Job Rust orchestration, Lake build, and Lean axiom audit selesai; tes toolchain 5/5 dan test group 38/38 lulus pada mode debug dan release. Workflow menjalankan ulang discovery/proof untuk sequence triangular dan arithmetic, Lean 4.19.0 kernel, transitive axiom audit, ledger readback, canonical checkpoint prefix verification, serta artifact upload. URL: https://github.com/karyaberkah2025/foer-Research/actions/runs/48946682059.
- Record discovery kini menyertakan daftar hypotheses; tiap derajat kandidat memiliki koefisien Newton, exact-fit flag, maximum absolute training residual, prediksi holdout dan holdout-match flag. Ranking adalah heuristic deterministik, bukan probabilitas atau bukti keunikan.
- Batas yang tetap berlaku: ini masih perbandingan model dalam keluarga polinomial Newton berkoefisien integer i128, bukan pembentukan hipotesis lintas disiplin. TAHAQQIQ masih one-step holdout, bukan pencarian counterexample sistematis. UMRAN masih mencatat batas konteks dan provenance, belum menjalankan kritik sumber atau inferensi kausal. Tidak ada klaim bahwa MIZAN telah menjadi mesin penemuan ilmiah umum.
- CI #128 dan #129 memuat regresi yang ditemukan selama perubahan. #128 gagal pada kontrak identifier formalizer; #129 menguji perbaikan kontrak dan kompatibilitas record lama dan berakhir SUCCESS. Kegagalan tersebut dicatat, bukan dihitung sebagai keberhasilan.
- Status P0/P1 yang tidak dapat diselesaikan hanya melalui perubahan kode repository: P0-B memerlukan bucket Object Lock COMPLIANCE, IAM dan kredensial AWS milik pemilik; P0-C memerlukan public key authority milik pemilik (private key/passphrase tidak boleh dibagikan); P1-C memerlukan pemilik menjalankan script ruleset dengan token GitHub berizin Repository Administration. Mekanisme dan script telah tersedia, tetapi status operasional tidak boleh dinaikkan sebelum tindakan dan verifikasi pemilik.


### 13 Desember 2026 — Koreksi klasifikasi bukti campuran pada GDR v1
- Audit kode GDR menemukan bahwa penilaian hipotesis mengutamakan bukti penyangkal dan mengabaikan bukti pendukung yang tercatat bersamaan; status keseluruhan juga dapat menyebut semua hipotesis refuted hanya berdasarkan keberadaan catatan penyangkal.
- Perbaikan mengklasifikasikan bukti pendukung + penyangkal sebagai `MIXED_SUPPORTING_AND_REFUTING_EVIDENCE_REQUIRES_HUMAN_REVIEW`, membedakan bukti inconclusive dari ketiadaan bukti, dan tidak menyatakan hipotesis refuted hanya dari hitungan catatan.
- Tes regresi ditambahkan untuk kasus bukti campuran dan bukti inconclusive-only. Validasi workflow untuk commit ini harus dicatat setelah hasil GitHub Actions selesai; tidak ada klaim GREEN sebelum hasil aktual tersedia.


### 13 Desember 2026 — Human Review GDR v1 (implementasi awal)
- Human review GDR dipisahkan dari status analisis dossier. Record dossier asli tetap immutable dan tetap menyatakan `PENDING_HUMAN_REVIEW`; keputusan manusia disimpan sebagai record append-only terpisah dan status review diturunkan dari record tersebut.
- Keputusan `ACCEPTED` atau `REJECTED` ditandatangani Ed25519, memuat actor authority ID, alasan, timestamp, dossier ID dan digest record dossier. Signature payload memakai domain separation `MIZAN-RESEARCH-HUMAN-DECISION-v1`; review chain memakai domain terpisah dan mengikat predecessor hash.
- Satu keputusan pertama per dossier; koreksi keputusan memerlukan dossier revisi baru, bukan mutasi atau penghapusan histori. Penerimaan berarti persetujuan manusia atas penanganan dossier di ledger, bukan deklarasi bahwa klaim ilmiahnya pasti benar.
- CLI menyediakan pembuatan payload untuk ditandatangani secara offline, penerimaan/penolakan signed, daftar keputusan, dan verifikasi chain/signature.
- Legacy checkpoint v3 tidak mengautentikasi tabel review baru; review chain merupakan domain integritas terpisah, bukan owner-signed external checkpoint.
- **Production gate masih BLOCKED:** `TRUSTED_PUBLIC_KEY_PEM` tetap kosong dan fail-closed. Positive cryptographic tests menggunakan key TEST-ONLY yang dibuat saat tes; owner harus memasang public key produksi yang cocok dengan private key yang disimpan di luar MIZAN sebelum keputusan produksi dapat diterima. Private key/passphrase tidak boleh dimasukkan ke repository atau dibagikan.


### 13 Desember 2026 — Ephemeral TEST-ONLY trust anchor dan source-backed Human Review E2E
- Cargo feature test-trust-anchor hanya mengaktifkan public key runtime dari MIZAN_TEST_TRUSTED_PUBLIC_KEY_PEM pada binary debug; kombinasi feature ini dengan optimized/release build ditolak saat compile.
- Workflow membuat pasangan Ed25519 baru setiap run di direktori RUNNER_TEMP di luar checkout. Private key bermode 0600, tidak dicetak, tidak diunggah sebagai artefak, dan dihapus melalui shell trap. Public PEM hanya diinjeksi ke proses debug.
- Build TEST-ONLY memakai actor ID test-authority-ci-only; build produksi tanpa feature tetap memakai human-authority-1 dan TRUSTED_PUBLIC_KEY_PEM kosong sampai pemilik memasang public key produksi.
- Dua dossier berbasis sumber nyata disediakan di engine/examples/research/: sintesis kausal merokok–kanker paru dari NCI/IARC dan dossier batas generalisasi attributable fraction. Ini merupakan evidence synthesis terkurasi dari sumber yang dirujuk, bukan pengambilan data otomatis oleh engine.
- E2E menandatangani payload ACCEPT dan REJECT dengan private key ephemeral, menguji signature invalid dan replay lintas dossier, menyimpan dua keputusan ke review ledger, lalu memverifikasi dua signature dan hash-chain.
- Keputusan CI adalah simulasi otorisasi TEST-ONLY untuk menguji jalur kriptografi dan ledger. Itu bukan keputusan manusia sungguhan, bukan persetujuan pemilik, bukan trust anchor produksi, dan bukan klaim kebenaran ilmiah.
- Private key produksi pemilik tetap tidak boleh dibagikan, dimasukkan ke repository, atau dimasukkan ke CI. Production trust anchor tetap fail-closed sampai public key milik pemilik dipasang melalui prosedur tersendiri.

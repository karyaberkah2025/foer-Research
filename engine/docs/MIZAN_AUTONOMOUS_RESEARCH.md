# MIZAN Autonomous Research

MIZAN's \`research-run\` command is the shared entry point for cross-disciplinary research exploration. It normalizes a question, discovers and deduplicates scholarly records, screens sources, extracts source-anchored findings, compares hypotheses, proposes falsification tests, optionally formalizes precise mathematical subclaims through MIZAN's existing Lean proof-search engine, writes a readable report, and records the research artifact and any generated dossier in the append-only ledger.

## 1. Runtime setup

Research inference is local-only. MIZAN does not call a hosted LLM and does not fall back to a cloud provider.

1. Install and start a local Ollama server.
2. Pull a model suitable for the available hardware and research language.
3. Set the exact installed model name:

\`\`\`bash
export MIZAN_LOCAL_MODEL="your-installed-model:tag"
# Optional; loopback only:
export MIZAN_OLLAMA_URL="http://127.0.0.1:11434"
\`\`\`

MIZAN checks the Ollama server version, installed model inventory, model name, and model digest before a run. It requests structured JSON output with deterministic decoding. The endpoint must be localhost/loopback on port 11434; remote/LAN endpoints and cloud endpoints are refused.

To select a Python interpreter when \`python3\` is not on PATH:

\`\`\`bash
export MIZAN_PYTHON="/absolute/path/to/python3"
\`\`\`

## 2. Run a research question

Run from the \`engine/\` directory after building the MIZAN binary:

\`\`\`bash
cargo build --release
export MIZAN_LOCAL_MODEL="your-installed-model:tag"

./target/release/mizan-engine research-run \
  "How does mechanism X affect outcome Y under condition Z?" \
  auto \
  .mizan/reports/research-run-001.json
\`\`\`

Optional arguments:

\`\`\`text
research-run QUESTION DOMAIN OUTPUT_JSON [PROVIDER] [MAX_SOURCES] [offline]
\`\`\`

Domains: \`auto\`, \`mathematics\`, \`medicine\`, \`pharmacy\`, \`biology\`, \`chemistry\`, \`physics\`, \`computer_science\`, \`engineering\`, \`earth_sciences\`, \`social_sciences\`, \`general_science\`, \`other\`.

Providers:
- \`auto\`: Crossref, plus Europe PMC for biomedical domains and arXiv for selected technical domains.
- \`both\`: Crossref and Europe PMC.
- \`crossref\`, \`europe-pmc\`: one provider.
- \`offline\`: local MIZAN corpus only. Local Ollama inference is still required.

Example offline run:

\`\`\`bash
./target/release/mizan-engine research-run \
  "Which assumptions are required for proposition P?" \
  mathematics \
  .mizan/reports/math-offline-001.json \
  offline 10 offline
\`\`\`

The output path must not already exist. MIZAN refuses to overwrite a prior report or evidence artifact.

## 3. What a run does

1. **TARTEEB — Al-Khwarizmi:** normalizes the question, domain, variables, units, population/system, setting, geography, time horizon, inclusion/exclusion criteria, and generalization boundary.
2. **Discovery and reconciliation:** queries selected scholarly providers with the main query and up to two model-generated subquestions; searches the local corpus; deduplicates records; retains provider response bytes and SHA-256 digests.
3. **Screening and extraction:** the local model proposes INCLUDE/EXCLUDE/UNCLEAR decisions and source findings. Each accepted finding must carry an exact quotation of at most 25 words that occurs exactly once in the supplied source text.
4. **Rights-aware full text:** Europe PMC JATS full text is retained only after DOI/PMID/PMCID identity checks and an allowlisted reuse licence check. Original JATS bytes and extracted text are stored content-addressed. Crossref and arXiv abstracts are not treated as licensed full text.
5. **ISTIDLAL — Ibn Sina:** compares hypotheses with source-linked findings, alternatives, contradictions, and evidence gaps. The output is not a calibrated probability.
6. **TAHAQQIQ — Ibn al-Haytham:** proposes counterexamples and falsification tests. Proposed tests are always marked \`PROPOSED_NOT_EXECUTED\`; this workflow does not execute physical experiments.
7. **UMRAN — Ibn Khaldun:** records population/system, setting, geography, time horizon, confounders/evidence gaps, and generalization limits.
8. **Mathematical formalization:** when a precise mathematical subclaim is present, the local model may propose up to two Lean propositions. The existing MIZAN mathematical discovery engine submits them to the Lean kernel. Outcomes remain distinct: \`FORMALLY_PROVEN\`, \`PROOF_SEARCH_EXHAUSTED\`, or \`UNKNOWN\`. Proving a proposition does not establish empirical truth or novelty.
9. **Persistence:** MIZAN validates the report again in Rust, re-reads retained provider/JATS/text artifacts, checks local corpus chunks against the active SQLite ledger, appends a research dossier when hypotheses exist, persists the report artifact, and appends a hash-bound capability assurance record.

## 4. Output and local evidence

The JSON report contains a \`human_readable_report\` Markdown section, domain/tool inventory, model name and digest, provider provenance, screened sources, rights/authentication state, source findings, hypotheses, contradictions, evidence gaps, proposed falsification tests, mathematical proof-search results, warnings, and epistemic boundaries.

Content-addressed research artifacts are stored under:

- \`.mizan/research-provider-responses/\`: exact provider response bytes.
- \`.mizan/research-source-cache/\`: original rights-checked JATS XML and exact extracted text.
- \`.mizan/autonomous-mathematical-discovery/\`: proof-search artifacts.
- \`.mizan/reports/\`: researcher output reports.
- \`.mizan/knowledge.sqlite3\`: append-only knowledge and research dossier ledger.

The Rust boundary verifies cache paths remain inside the MIZAN engine directory, rejects path traversal/symlink escapes, and recomputes byte lengths and SHA-256 digests before publication.

## 5. Domain tools and boundaries

MIZAN routes a shared research workflow across mathematics, medicine, pharmacy, biology, chemistry, physics, computer science, engineering, earth/environmental science, social science, and interdisciplinary topics. Specialist capabilities are used only where required structured inputs are available.

Existing bounded specialist tools include:

- **Mathematics:** Lean-kernel proof search, integer number theory, and bounded sequence/algebra/combinatorics discovery.
- **Medicine/clinical research:** source identity and provenance checks, evidence binding, PRISMA reconciliation, extraction validation, clinical workspaces, meta-analysis utilities, and RoB 2/ROBINS-I/GRADE worksheet validators.
- **Pharmacy/molecular discovery:** molecular enumeration, structure descriptors, and Vina docking for computational triage.

The clinical RoB 2, ROBINS-I, and GRADE modules still distinguish validated researcher/model-supplied worksheet inputs from official independent appraisal. They must not be described as fully automated official algorithms. Molecular docking/descriptors are computational triage, not proof of binding, ADMET, efficacy, safety, dose, or clinical benefit. General literature synthesis in other disciplines is bounded by provider coverage, accessible source text, and the configured local model; the report records specialist tools that were not executed.

## 6. Epistemic and operational boundaries

- A provider result is a discovery lead, not publisher authentication or proof of scientific truth.
- An exact quote verifies text anchoring, not the correctness of a model's interpretation.
- A local corpus chunk with a matching hash remains \`INGESTED_UNVERIFIED\` when its transcription status is unverified.
- A Public Domain Mark is not a reuse licence. Sources without an actual approved reuse basis remain quarantined.
- Search coverage is provider- and corpus-bounded; an empty search is not proof that no relevant research exists.
- \`UNKNOWN\` and \`INCONCLUSIVE\` are valid results.
- No in-engine human approval gate blocks research execution. People remain the final authority for interpreting findings and taking real-world action.
- MIZAN does not perform wet-lab, animal, patient-care, treatment, or other physical interventions and does not issue dosing/treatment recommendations.

## 7. Production acceptance evidence

A research-run build is accepted only when the CI workflow passes for the exact commit and exercises:

- Python unit tests for source discovery, rights checks, local inference isolation, structured output, exact quote anchors, report construction, and dossier provenance.
- Rust unit tests for report integrity, source/finding relationships, method trace, provider and source artifact hashes, local corpus chunk identity, and ledger persistence.
- The autonomous-research-to-Lean integration test with an actual Lean kernel proof.
- Existing Rust release tests, Lean axiom audit, corpus ingestion checks, molecular discovery integration, and ledger integrity checks.

A green CI run verifies the tests executed for that commit. It does not establish exhaustive literature coverage, calibrated model accuracy, clinical truth, or universal specialist-solver coverage.

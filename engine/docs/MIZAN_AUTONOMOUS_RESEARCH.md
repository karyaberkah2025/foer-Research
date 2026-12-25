# MIZAN Autonomous Research

MIZAN research execution is deterministic and requires no Ollama, LLM, model weights, model endpoint, or model credentials. It discovers bibliographic records, applies exact-token lexical matching, retains source-anchored excerpts, records provenance, and submits only explicit researcher-supplied Lean propositions to the existing formal proof tooling.

## Runtime

```bash
cargo build --release
./target/release/mizan-engine research-run \
  "How does mechanism X affect outcome Y under condition Z?" \
  auto \
  .mizan/reports/research-run-001.json
```

No `MIZAN_LOCAL_MODEL`, `MIZAN_OLLAMA_URL`, Ollama server, model download, cloud inference account, or model runtime is required. Set `MIZAN_PYTHON` only when Python 3 is not available as `python3`.

## Providers and scope

- `auto`: Crossref and supported domain-specific metadata providers.
- `both`: Crossref and Europe PMC.
- `crossref`, `europe-pmc`: one provider.
- `offline`: local MIZAN corpus only.

Analysis is deterministic lexical matching, not semantic interpretation. INCLUDE means lexical overlap, not scientific eligibility. Excerpts are text anchors and their relation to the question remains INCONCLUSIVE. No hypotheses, causal claims, clinical conclusions, or semantic synthesis are generated. Empty evidence is a valid outcome.

Source coverage is limited to configured providers and the local corpus. Metadata identity, publisher authenticity, transcription accuracy, and extraction fidelity are not automatically established by hashes. Full-text acquisition remains rights-gated.

Only explicit researcher-supplied Lean propositions may be submitted to the existing Lean proof-search engine. No theorem is invented from natural language. A proof does not establish empirical truth, novelty, or clinical value.

Clinical RoB 2, ROBINS-I, and GRADE facilities remain structured evidence worksheets and validators, not independent automated appraisals. Molecular docking and descriptors remain computational triage, not proof of binding, ADMET, efficacy, safety, dose, or clinical benefit. MIZAN performs no wet-lab, animal, patient-care, or treatment action.

## Verification

```bash
python3 -m unittest engine/scripts/test_mizan_autonomous_research.py
cargo test --manifest-path engine/Cargo.toml
```

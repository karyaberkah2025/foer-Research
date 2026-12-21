# MIZAN Medical Package CLI Integration v1

## Goal

Give researchers one clear, measurable path from package output → accuracy profile → ResearchDossierInput → (future) ledger append, without reading large Lean or Rust internals.

## Uniform flow (current)

```bash
cd engine

# 1. Generate package output
python3 scripts/mizan-rare-disease-dossier.py huntington --output-dir examples/research
python3 scripts/mizan-huntington-oral-candidate.py --max-candidates 8 --output examples/research/huntington-oral-candidates.json

# 2. Bridge into ResearchDossierInput shape + attach accuracy_profile
python3 scripts/mizan-medical-dossier-bridge.py examples/research/huntington-research-dossier.json \
  --kind rare-disease \
  --output examples/research/huntington-dossier-input.json

python3 scripts/mizan-medical-dossier-bridge.py examples/research/huntington-oral-candidates.json \
  --kind huntington-oral \
  --output examples/research/huntington-oral-dossier-input.json

# 3. Self-tests
python3 scripts/mizan-rare-disease-dossier.py --self-test
python3 scripts/mizan-huntington-oral-candidate.py --self-test
python3 scripts/mizan-medical-dossier-bridge.py --self-test /dev/null --output /tmp/x.json 2>/dev/null || true
python3 scripts/mizan-medical-dossier-bridge.py --self-test
```

(The bridge self-test does not need a real input file when `--self-test` is passed first in the script logic.)

## What the researcher sees

Every bridged output contains:

- `accuracy_profile` with explicit labels (`NOT_CLAIMED`, `HEURISTIC_NOT_CLINICAL_DOSE`, `NOT_FOR_HUMAN_USE`, …)
- Hypotheses taken from the source package
- `bridge_sha256` for later ledger binding

## Next Rust step (already designed, not yet wired in this commit)

A future `cargo run --locked -- research-dossier-from-json <bridged.json>` will:

1. Validate the input against existing `ResearchDossierInput` rules
2. Call `ResearchDossier::build`
3. Append the research dossier and technical evidence provenance to the research ledger without an approval disposition
4. Refuse any attempt to set human-use or clinical-claim flags

Until that command lands, the Python bridge already produces the correct shape and accuracy labels so researchers can inspect and continue computational research.

## Accuracy contract

See `docs/MEDICAL_PACKAGE_ACCURACY_PROFILE_v1.md`. Any medical package that omits the profile is incomplete.

# MIZAN Reproducibility Manifest v1

## Scope

The clinical research pipeline emits a deterministic manifest that binds the exact input bytes used for a run to the validated stage outputs and final pipeline artifact. It is intended to make computational provenance inspectable and replayable.

The manifest is deterministic by design: it does not include wall-clock timestamps, hostnames, or other volatile runtime fields. The CLI already re-runs the pipeline twice and rejects publication when serialized pipeline outputs differ.

## Inputs recorded

The manifest records SHA-256 and byte length for:
- the exact UTF-8 pipeline bundle bytes;
- the exact UTF-8 disease/target registry bytes;
- the exact UTF-8 verified-source-report bytes.

No whitespace normalization or JSON reserialization is applied before hashing the inputs. A one-byte input change therefore changes its recorded digest.

## Stage outputs recorded

The manifest records presence, serialized byte length, and SHA-256 for:
- PRISMA screening reconciliation;
- dual-review study extraction;
- clinical research workspace;
- optional Evidence-to-Decision record.

A stage that was not run is explicitly marked `NOT_RUN`, not represented as a successful empty result.

The final pipeline artifact has its own digest and serialized length. The outer CLI output also includes a digest of the manifest itself.

## Build revision

CI embeds the exact triggering commit in `MIZAN_GIT_COMMIT`. Builds made outside a build environment that supplies this value explicitly report `UNDECLARED_BUILD_REVISION`. MIZAN does not guess the revision from a dirty checkout.

## CLI

```bash
cargo run --locked -- clinical-research-pipeline \
  pipeline-bundle.json verified-source-reports.json output-artifact.json
```

The output JSON includes `pipeline_artifact`, `artifact_sha256`, `reproducibility_manifest`, `reproducibility_manifest_sha256`, replay status, and the pending human disposition. The existing artifact persistence path writes the complete output and records its assurance binding in the ledger.

## Interpretation and limits

The manifest establishes which bytes the program says it processed and the hashes of the deterministic stage outputs. It does not prove:
- that an upstream article or source report is authentic;
- that source extraction is faithful to a publisher's authoritative rendering;
- that a scientific claim is true, unbiased, or clinically applicable;
- that the underlying study has been independently replicated;
- that two machines, compiler toolchains, CPUs, operating systems, or dependency environments are equivalent.

v1 does not yet capture a complete software bill of materials, compiler binary digest, OS/architecture fingerprint, external service state, or independent execution attestation. These are explicit future controls, not silently implied by a SHA-256 digest.

Human disposition remains `PENDING`. A reproducible computation is not human acceptance, clinical authorization, or formal proof of empirical claims.

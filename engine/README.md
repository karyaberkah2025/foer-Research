# MIZAN trust boundary and verification contract

## What a successful verification means

A `FORMALLY_PROVEN` report means all of the following held for the recorded run:

1. The compiled MIZAN trust-root constants matched `mizan.toml` for the module, theorem, expected statement, and allowlisted axioms.
2. Lean elaborated an `example : EXPECTED_STATEMENT := TARGET_THEOREM`. A theorem with a different type cannot pass by name substitution.
3. Lean's transitive `#print axioms` report contained exactly one parseable report and every dependency was allowlisted.
4. The report records an artifact SHA-256 covering `engine/src`, Lean project source and pinned Lean inputs, `mizan.toml`, `Cargo.toml`, `Cargo.lock`, and `rust-toolchain.toml`; it separately records config and statement digests.

This is a proof relative to Lean's kernel, imported libraries, pinned toolchain/dependency graph, and the explicitly allowlisted foundational axioms. It is not a claim that the statement models every intended real-world concept.

## Runtime project discovery

The binary locates the engine root by searching the current directory and executable ancestors for `mizan.toml` plus `Cargo.toml`. When launched outside the source tree, set `MIZAN_HOME` to the engine directory. The binary no longer embeds the build machine's absolute `CARGO_MANIFEST_DIR` path.

## Trust roots and write boundaries

Human-maintained / trust-root inputs:

- `engine/src/**`: verifier, policy constants, authorization implementation.
- `engine/mizan.toml`: target declaration, project directory, and storage path; all trust-sensitive values must match compiled constants in `src/config.rs`.
- `engine/lean/Mizan/**`, `lakefile.lean`, `lean-toolchain`, `lake-manifest.json`: formal statement/proof and pinned Lean environment.
- `engine/Cargo.toml`, `Cargo.lock`, and `rust-toolchain.toml`: Rust dependency/build inputs pinned to Rust 1.100.1. The artifact digest covers all three.
- `engine/src/authority.rs`: pinned public key and authority key ID.

Engine-generated / runtime-writable data:

- `engine/lean/.mizan/**`: generated audit source only; excluded from artifact hashing.
- `engine/.mizan/**`: SQLite knowledge ledger and runtime data; excluded from artifact hashing.
- Lean's `.lake/**` and Rust build output: generated caches/build products, not source trust roots.

A generator must not write to the human-maintained paths above. The current sequence generator writes candidate records to the ledger; it does not have permission separation enforced by the operating system. Treat repository/workspace write access as privileged.

## Human decision authorization

Free-text actor names are no longer accepted. The actor is the key identifier `human-authority-1`. A decision signature covers a domain-separated JSON payload containing run ID, decision, actor key ID, rationale, timestamp, artifact digest, configuration digest, statement digest, and complete verification-report digest.

The private Ed25519 key must remain outside the engine process and repository. MIZAN verifies signatures with `/usr/bin/openssl` against `TRUSTED_PUBLIC_KEY_PEM` in `src/authority.rs`. GNU coreutils `timeout` is used to cap Lean/Lake subprocesses at 180 seconds. **The public-key constant is intentionally empty in this source revision. The system therefore fails closed and will reject all accept/reject attempts until the owner pins their own public key and rebuilds.** Do not insert a private key into the repository.

Workflow:

1. Run `mizan decision-payload RUN_ID accept|reject RATIONALE...`.
2. Save the exact `payload_hex` bytes as a binary payload (for example, decode the hex with `xxd -r -p`).
3. Sign those exact bytes offline with the operator's Ed25519 private key using `openssl pkeyutl -sign -rawin`.
4. Convert the binary signature to hex and call `mizan accept RUN_ID TIMESTAMP_MS SIGNATURE_HEX RATIONALE...` or `reject`.

A signature is bound to the exact artifact and becomes invalid for a changed workspace. The timestamp and rationale supplied at decision time must match the signed payload exactly.

## Ledger integrity limits

The application creates SQLite triggers that reject UPDATE and DELETE operations on verification reports and human decisions. This provides append-only behavior through the normal application/database interface. It is **not tamper-proof against an administrator who can replace the SQLite file, drop triggers, or modify the MIZAN binary/source**. For that threat model, export signed decision records to independent, access-controlled storage. Legacy decisions created before signed authorization are marked `LEGACY_UNSIGNED` after migration and must not be treated as authenticated human approvals.

## GitHub repository governance

The latest repository metadata audit found `main` with branch protection disabled. The Actions workflow therefore provides test evidence but is not yet an enforced merge gate. The repository owner must enable a GitHub ruleset/branch protection for `main`, require the MIZAN verification check, and prevent force-push/bypass. This setting is outside the code repository and was not changed by this implementation.

When rotating the human authority key, archive the prior public key and its key ID outside the repository so historical signatures remain independently verifiable.

## Current limitations

- Human authorization is fail-closed until an owner-controlled public key is pinned. This is deliberate; no default/demo key is trusted.
- The ledger is locally append-only by trigger, not remotely immutable.
- The generator and verifier are not yet an end-to-end discovery-to-proof pipeline.
- The verifier currently targets one compiled-in theorem/statement pair.

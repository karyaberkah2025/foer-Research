# MIZAN CORE — Trusted Toolchain Manifest v1

**Version:** 1.0.1  
**Manifest path at implementation:** `engine/trust/trusted-toolchain.toml`  
**Detached signature path:** `engine/trust/trusted-toolchain.toml.sig`  
**Signature:** Ed25519 over exact UTF-8 manifest bytes (including final LF)

## 1. Security contract

The manifest pins the executable and runtime toolchain used to elaborate and check proof terms. The public key used to verify it MUST be embedded in the trusted MIZAN release binary or another release artifact whose integrity is anchored outside the mutable repository. A key stored only beside the manifest is not a trust anchor.

The manifest's `key_id` is an identifier, not authority. CI and runtime must verify the signature against the public key/fingerprint pinned in the trusted release. Human operators verify that fingerprint through an independent channel. Baseline creation is manual and reviewed; CI must never generate or bless its own baseline.

A matching hash binds bytes to a previously trusted identity. It does not prove that the binary is benign, reproducible, vulnerability-free or correctly built.

## 2. TOML v1 format

Required top-level fields:

| Field | Type | Requirement |
|---|---|---|
| manifest_format | integer | Exactly 1. |
| deployment_status | string | Required; production manifests MUST be PRODUCTION. TEST_ONLY is forbidden in production verification. |
| key_id | string | Signing-key identifier; must resolve to approved pinned key. |
| created_at | RFC 3339 UTC | Baseline creation time. |
| lean_version | string | Exact reported Lean version/build identity. |
| lean_path / lean_sha256 | string / SHA-256 | Lean executable relative or canonical path and digest. |
| lake_path / lake_sha256 | string / SHA-256 | Lake executable and digest. |
| elan_path / elan_sha256 | string / SHA-256 | Elan executable and digest. |
| elf_interp_path / elf_interp_sha256 | string / SHA-256 | ELF interpreter path and digest; empty only for a verified static executable. |
| runtime_deps | array of tables | Every resolved runtime dependency with path, SHA-256, optional ELF build ID and loading mode. |

Each `[[runtime_deps]]` entry requires `path` and `sha256`; `elf_build_id` and `kind` are descriptive. Entries must be sorted by normalized path before signing. No wildcard digest is allowed. A dependency discovered at runtime but absent from the signed list is an integrity mismatch.

The effective runtime closure includes ELF interpreter, statically/dynamically linked components as applicable, mapped shared libraries, `dlopen` plugins, and executables invoked by the checker. Static linkage does not waive verification of the executable itself.

## 3. Example manifest (illustrative only)

The following exact bytes are a TEST_ONLY fixture signed with a dedicated fixture key. The fixture exists only under `engine/trust/fixtures/`; it is not a deployable baseline. Hashes and version are intentionally illustrative and MUST NOT be deployed as a trusted production baseline.

```toml
manifest_format = 1
deployment_status = "TEST_ONLY"
key_id = "mizan-spec-example-test-only"
created_at = "2026-12-11T00:00:00Z"
lean_version = "Lean 4.x (illustrative; not a deployable baseline)"
lean_path = "bin/lean"
lean_sha256 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
lake_path = "bin/lake"
lake_sha256 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
elan_path = "bin/elan"
elan_sha256 = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
elf_interp_path = "/lib64/ld-linux-x86-64.so.2"
elf_interp_sha256 = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
runtime_deps = []
```

Detached signature `trusted-toolchain.toml.sig` as lowercase hexadecimal Ed25519 signature:

```text
c20b42ee14606cdce3c16aff0ef5433a61100bf58c999dec17b52a21f2c19c2aabc7e1a78dd646eae4160dd4641dfaeea1b48a4bec2f0957f4024af1dcada903
```

Corresponding TEST-ONLY public key:

```pem
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAhrcC3JZVsLTezWlgiZo16jZnfUbBfC/FwpoI+QtpvHM=
-----END PUBLIC KEY-----
```

The signature was verified against the exact sample bytes using OpenSSL Ed25519 verification. This fixture key is not embedded in a MIZAN release, is not a production trust anchor, and its private key must never be used for production.

## 4. Signature verification and baseline lifecycle

1. Load the public key from the trusted MIZAN release, not from the mutable manifest directory.
2. Compute and compare its fingerprint with the human-verified out-of-band fingerprint.
3. Verify the detached signature over the exact manifest bytes.
4. Parse TOML only after signature verification; reject duplicate keys, unknown trust-bearing fields, invalid paths and malformed digests.
5. Hash Lean, Lake, Elan, ELF interpreter and runtime dependencies before execution.
6. Re-hash relevant executables/libraries after execution; mismatch => `UNKNOWN/TOOLCHAIN_INTEGRITY`.
7. A baseline change requires a new signature from the currently authorized key and a reviewed key-rotation record if key identity changes.
8. No unsigned baseline, repository-supplied replacement key, or test-key fallback is permitted.

## 5. Key rotation

- Old pinned key signs a transition statement naming new key ID, public-key fingerprint, activation time and revocation policy; where old key is unavailable, use an independently governed recovery procedure requiring human review.
- New key fingerprint is independently verified and embedded in a new MIZAN release.
- CI accepts the new baseline only when the release pin and manifest signature agree.
- Keep historical public keys and revocation records for audit; never silently rewrite old signatures.
- Prefer offline signing or hardware-backed custody (YubiKey/HSM). Record operator, ceremony, device/key identifier, approvals and timestamp.

## 6. TEST_ONLY versus PRODUCTION separation

- Production manifest paths are reserved exclusively for `deployment_status = "PRODUCTION"` and signatures from the release-pinned production key.
- Signed examples and test keys MUST live only under `engine/trust/fixtures/`, using fixture-specific filenames. They MUST NOT be copied or symlinked into production manifest paths.
- Production verification rejects `deployment_status = "TEST_ONLY"` before any baseline is loaded, and rejects any manifest resolved from a fixture path even if its signature is valid.
- CI MUST test both rejection conditions with a valid fixture signature. The field is an additional safety gate, not a substitute for key pinning or path enforcement.

## 7. Acceptance tests

- Modify `trusted-toolchain.toml` without updating signature: CI rejects.
- Sign modified manifest with a key whose fingerprint differs from the release-pinned key: CI rejects.
- Replace Lean binary after baseline: verifier returns `UNKNOWN/TOOLCHAIN_INTEGRITY`.
- Replace a runtime library such as `libgmp.so`: same result.
- Replace ELF interpreter or load an undeclared plugin: integrity/dependency audit fails closed.
- Verify the illustrative fixture signature with the included TEST-ONLY public key; reject it when checked against a different pinned key.

## 8. Yang belum dibuktikan

- The production release binary does not yet contain the final pinned trust-anchor public key.
- No production manifest or signature exists yet; the signed fixture is explicitly TEST_ONLY and is stored outside production paths.
- The actual Lean/Lake/Elan/runtime hashes have not been measured on a supported deployment host.
- Completeness of runtime dependency discovery, including all `dlopen` behavior, awaits A1/A2 instrumentation and adversarial tests.
- Offline/HSM key custody, rotation and revocation have not been operationally exercised.
- The sample hashes are placeholders and must never be treated as trusted values.

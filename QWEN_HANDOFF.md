# foer Research — Collaboration Handoff

To Qwen and every other coding/research collaborator:

- The canonical project name is **foer Research**.
- The canonical repository is **karyaberkah2025/foer-Research**.
- The only permitted working branch is **main**. Do not create, checkout, switch to, or commit to any other branch.
- The current engineering target is the Rust–Lean 4 CLI PoC for formally checking `1 + 1 = 2`.
- Do not restore the former project name as the repository/project identity.
- Preserve the distinction between a machine-checked proof and human acceptance of a result.
- Do not claim the PoC discovers proofs; the first milestone validates orchestration and proof checking.

## Audit notes on the proposed Rust/Lean implementation

1. Lean 4 supports `lean --json`; its output is structured diagnostics, not a guarantee that a particular theorem was proved.
2. A successful process exit code alone is insufficient. Check the expected theorem and its reported axiom dependencies.
3. Searching raw output for the word `sorry` is not a complete proof-integrity check. A theorem can depend transitively on `sorryAx`; use `#print axioms theorem_name` and reject `sorryAx`.
4. The initial PoC uses a checked-in, fixed Lean source file. Do not interpolate untrusted user text into Lean source.
5. The Rust verifier fails closed if JSON diagnostics cannot be parsed or the expected clean-axiom evidence is absent.
6. A compiler warning is not automatically proof success. The PoC conservatively rejects warnings.
7. Toolchain drift must be detected against the pinned `lean-toolchain`.
8. Human approval is not a mathematical proof step; it controls acceptance, persistence, and use.

The existing Qwen proposal is an input to audit, not an implementation specification to copy blindly.

# foer Research — Rust/Lake/Lean PoC 002

This proof of concept verifies the finite-sum identity

\[
\sum_{k=0}^{n} k = \frac{n(n+1)}{2}
\]

using an explicit induction in Lean 4.19.0 with Mathlib 4.19.0. The Lean development first proves the division-free identity
\(2\sum_{k=0}^{n}k=n(n+1)\), then derives the quotient form.

## Toolchain

- Lean is pinned in `lean-toolchain` to Lean 4.19.0.
- Mathlib is pinned in `lakefile.lean` to tag `v4.19.0`.
- Lake resolves the dependency and builds the `FoerResearch` library.
- The Rust orchestrator runs `lake build FoerResearch`, then invokes Lean in the Lake environment to inspect `#print axioms sum_of_naturals`.

For a fresh checkout:

```sh
lake update
lake exe cache get
cargo test
cargo run
```

The verifier allows only the foundational axioms `propext`, `Classical.choice`, and `Quot.sound`. It rejects every other reported dependency, including `sorryAx`, `admitAx`, and user-defined axioms. This is an axiom-dependency check for the named theorem, not a raw source-text keyword scan. An `opaque` declaration is not rejected merely because of its spelling; its transitive axiom dependencies are what matter.

A successful formal proof remains separate from human acceptance.

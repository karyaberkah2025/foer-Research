# MIZAN evidence synthesis — modified Hartung–Knapp confidence intervals (v1)

## Scope

This change upgrades the random-effects confidence interval produced by the clinical research workspace. The pooled point estimate and between-study variance estimator remain DerSimonian–Laird inverse-variance random effects. For the pooled confidence interval, MIZAN now uses a modified Hartung–Knapp (mKH) small-sample adjustment with a two-sided Student-t critical value.

This is a statistical computation only. It does not establish that studies are clinically exchangeable, that outcome definitions or timepoints are comparable, that the source data were extracted correctly, or that an effect is causal or clinically important. GRADE certainty remains reviewer-entered and is not automatically changed by this calculation.

## Calculation

For study-level estimates (y_i) and standard errors (s_i), the existing pipeline calculates the DerSimonian–Laird estimate of τ² and random-effects weights:

`w_i^* = 1/(s_i^2 + τ^2)`

The pooled estimate is:

`\hat\mu = \sum_i w_i^* y_i / \sum_i w_i^*`

Let (k) be the number of studies and (df=k-1). MIZAN calculates the random-effects weighted residual statistic:

`Q^* = \sum_i w_i^*(y_i-\hat\mu)^2`

The modified residual scale is:

`q^* = max(1, Q^*/df)`

and the adjusted standard error is:

`SE_{mKH} = sqrt(q^*/\sum_i w_i^*)`

The 95% interval is:

`\hat\mu \pm t_{0.975,df} SE_{mKH}`

For degrees of freedom 1–30, the implementation uses a fixed table of two-sided 95% Student-t critical values. For df above 30, it uses 2.10 as a deliberately conservative fixed fallback rather than the asymptotic 1.96. This fallback is conservative but not an exact df-specific quantile; the report exposes the selected critical value and degrees of freedom.

Ratio measures are pooled on the natural-log scale and the pooled interval is exponentiated for display. The existing safe exponentiation guard remains in force.

## One-study behavior

A single study is not a meta-analysis. MIZAN returns `SINGLE_STUDY_NO_POOLING`, does not estimate between-study variance, and does not apply Hartung–Knapp. It reports the individual study interval descriptively and marks prediction intervals as not estimable.

## Explicit limitations

- DerSimonian–Laird remains the between-study variance estimator; alternative estimators such as REML and Paule–Mandel are not implemented here.
- Prediction intervals remain approximate normal-multiplier intervals and are not upgraded by this change.
- Subgroup/meta-regression analysis, small-study effects, and publication-bias tests are not implemented by this change.
- The leave-one-out output is an influence diagnostic, not proof of robustness.
- Clinical comparability and risk-of-bias judgments require human review.
- The output is not a treatment recommendation or proof of causality, safety, or efficacy.

## Regression coverage

The Rust module tests cover a hand-calculated two-study example, the df=1 Student-t critical value, interval widening relative to the previous normal interval, critical-value table boundaries, single-study no-pooling behavior, and existing input-linkage/influence checks. The repository workflow runs `cargo test --locked clinical_research_workspace::tests -- --test-threads=1`.

## Status semantics

A successful build/test run establishes that the implemented computation and its tested invariants execute on the tested commit. It does not independently validate the scientific assumptions, study selection, extraction fidelity, or clinical interpretation. Human review remains required.

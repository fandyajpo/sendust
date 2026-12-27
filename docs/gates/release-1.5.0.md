# Release gate — 1.5.0

**Decision:** APPROVED — project owner, 2026-12-26. After the `HELO` fallback and
the error-code and signing-budget checks landed, the owner asked for them to
ship as the next release.
**Release:** `@sendust/ts@1.5.0`, dist-tag `latest`.
**Candidate commit:** the `release: prepare 1.5.0` commit on `main`; recorded in
`release/1.5.0/approved.json` once the CI facade hash exists.
**Related:** [release notes](../releases/1.5.0.md),
[1.4.1 gate record](release-1.4.1.md),
[error model](../architecture/error-model.md),
[performance budget](../qa/performance-budget.md),
[dependency policy](../engineering/dependency-policy.md),
[improvement roadmap](../../audit/code-audit/IMPROVEMENT_ROADMAP.md) §2.5, §3.5, §3.6.

## 1. Scope

| Change | Layer |
| --- | --- |
| A relay that refuses `EHLO` with a 5xx is asked `HELO`; a `HELO`-only session advertises no extensions | core |
| An unsupported `secure` value or `auth.method` reports `CONFIG_UNSUPPORTED_SECURITY` / `CONFIG_UNSUPPORTED_AUTH` | adapter |
| A peer with no common TLS version or cipher suite reports `TLS_PROTOCOL` | core |
| `scripts/check-error-codes.mjs` fails when a catalogued code has no producing path and is not marked deprecated | tooling |
| `crates/sendust-core/tests/perf_dkim.rs` and its budgets close P-09 | core tests |
| The non-blocking `advisories` CI job scans the Rust and npm lockfiles | CI |

Minor is the correct bump: `HELO` fallback is a new protocol capability, and the
three codes are documented codes whose producing paths were missing — none was
added, removed or renamed, so the append-only rule holds. No option, result,
limit or default changes.

## 2. Why this release exists

A relay that refuses `EHLO` used to fail every send at `connection_setup`, even
though RFC 5321 requires the client to try `HELO`. The fallback closes
improvement-roadmap §3.5 item 1 and pins the consequence in tests: a `HELO`-only
session has no extensions, so `STARTTLS`, `AUTH` and `SIZE` fail closed exactly
as the error model says.

The producibility gate, run for the first time, named three catalogued codes with
no producer besides the already-deprecated `PROTOCOL_REJECTED`:
`CONFIG_UNSUPPORTED_SECURITY`, `CONFIG_UNSUPPORTED_AUTH` and `TLS_PROTOCOL`.
Each had a natural point to be produced — the adapter's option parsing and the
TLS error classification — so they were wired rather than deprecated, and the
guide's forced-mechanism clause moved to `AUTH_UNSUPPORTED`, which is what the
error model and the client already did.

The two larger optimisation candidates stay out: the base64 `simd` feature
changes the pinned feature set and needs evidence on all seven targets, and
streaming composition needs an ADR. The advisory scan's first finding
(RUSTSEC-2023-0071 on `rsa` 0.9.10) is recorded rather than fixed here, because
`rsa` 0.10 changes the `digest`/`sha2`/`signature` generation.

## 3. Candidate checklist

| Check | Evidence |
| --- | --- |
| Owner approval recorded | This record, 2026-12-26 |
| Contract | `error-model.md` gains one sentence on the guard; the three codes keep their documented meaning; `PROTOCOL_REJECTED` stays deprecated |
| Rust suite | `cargo test --workspace --all-targets --locked` — no failure |
| Rust lint and format | `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all -- --check` |
| TypeScript | `tsc`, Biome lint and format, the Vitest suite against the rebuilt addon |
| Documentation guards | `npm run check` PASS at 1.5.0, including the new error-code guard |
| Secret scan | `node scripts/check-secrets.mjs` |
| Performance | All five harnesses in [the budget](../qa/performance-budget.md) §4 at the candidate commit; the printed metric lines are attached in §3a |
| Native artifacts | CI `Native artifact` and `Native artifact (musl)` jobs on the candidate commit |
| Advisory scan | the `advisories` job reports RUSTSEC-2023-0071 on `rsa` 0.9.10 and a yanked transitive `pin-project-lite`; recorded in the [dependency policy](../engineering/dependency-policy.md) §2 |
| Facade hash | from the `Facade hash` dispatch on the candidate commit; never from a laptop |

## 4. Binary verification

`release/1.5.0/approved.json` pins the approved commit, the dist-tag `latest`,
the facade hash the `Facade hash` job produced on that commit, and all seven
platform entries. No byte-reproducibility claim: each target is identified by the
approval bundle's own checksums, as in `1.4.0`. `publish-release.mjs` refuses a
facade whose digest differs from the pinned value
([reproducible build](../engineering/reproducible-build.md) §7).

## 5. Publication

To be recorded here once the CI `publish` job has run.

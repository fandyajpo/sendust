# Performance Budget and Measurement Method (P13-001)

**Status:** defined — budgets fixed before measurement
**Date:** 2026-11-15
**Scope:** every locally measurable cost the MVP owns: MIME serialization, wire-size accounting, buffer copying, attachment reads, DKIM signing, BUSY rejection, close and deadline overhead, and repeated lifecycle cycles. Out of scope: real-relay latency, throughput claims, pooling, and retry.

Budgets are set **before** the benchmarks run, so P13-002…P13-004 test them rather than define them. A budget that later proves unreachable is either remediated or explicitly revised with rationale in P13-005; it is never silently relaxed.

## 1. Measurement method

| Element | Rule |
| --- | --- |
| Build | `--release` (`lto = "thin"`, `codegen-units = 1`); no debug assertions |
| Fixtures | Local, deterministic, in-process. No network, no real relay, no credentials |
| Warm-up | 3 iterations, discarded |
| Measured iterations | 20 per metric |
| Reported values | median and p95 (p95 = the 19th of 20 sorted samples); min and max recorded for context |
| Timing | `std::time::Instant` around the measured call, after all inputs are allocated |
| Multi-run stability | The report records two full runs; a metric that moves more than 20% between runs is marked unstable and not used as a gate value |
| Environment capture | `rustc -V`, host OS/version, CPU model and core count, RAM, Node.js version for facade metrics, and the release profile |
| Harness | Ignored Rust tests (`#[ignore]`) run with `cargo test --release -- --ignored --nocapture`, so no benchmark dependency is added. Facade metrics use a standalone `node` script against the staged addon |
| CI behaviour | The harnesses do not run in CI: shared runners are not a stable measurement environment. They are the explicit release gate in [release checklist item 6](../engineering/release-checklist.md), run on a reference host with their printed metric lines attached to the candidate record. If one is ever run on a CI runner, a median above **2× its budget** is the failure threshold (noise allowance) and a correctness bound (memory, descriptors, connections) fails at any value |

Protocol latency is explicitly **not** measured: the fake relay is local, so every send is dominated by the client's own work. Results describe local processing cost, never delivery time.

## 2. Budget table

| Metric | Fixture | Percentile | Budget | Rationale |
| --- | --- | --- | --- | --- |
| Validate + serialize, small text | 4 KiB body, 1 recipient | median ≤ 0.5 ms, p95 ≤ 1 ms | 0.4% of the 120 s total budget; must stay noise-level |
| Validate + serialize, 1 MiB text | 1 MiB body | median ≤ 10 ms, p95 ≤ 20 ms | ≈100 MB/s floor for a single-pass encoder |
| Validate + serialize, 1 MiB + 10 MiB attachment | 10 MiB attachment, base64 | median ≤ 150 ms, p95 ≤ 300 ms | 13.3 MiB of output at ≈90 MB/s; below 0.2% of the total budget |
| Wire-size accounting | Runs with each serialization | — | included above | Must not double-scan: the same call reports the byte count |
| Facade buffer copy, 10 MiB | 10 MiB content attachment through `send()` | median ≤ 20 ms, p95 ≤ 40 ms | Memory-bandwidth bound; measured, never assumed free |
| Attachment read, 10 MiB | page-cached temp file | median ≤ 30 ms, p95 ≤ 60 ms | ≈350 MB/s read plus the cap check |
| BUSY rejection | second send during an active one | median ≤ 0.1 ms, p95 ≤ 0.5 ms | Fail-fast is the contract; must not dial |
| BUSY connections | same fixture | 0 new connections | Hard invariant, not a budget |
| Close, idle | 1 000 cycles | median ≤ 5 ms, p95 ≤ 10 ms | No I/O to drain |
| Close during a stalled send | 1 s close budget | ≤ budget + 100 ms | Bounded, never unbounded |
| 1 000 open/close cycles | sequential | descriptors ±2, RSS growth ≤ 16 MiB | No timer or descriptor accumulation |
| Repeated sends, 100 × 1 MiB | sequential, same message | RSS within 16 MiB of baseline after the loop | Allocator caching is allowed; retained references are not |
| Serialization scaling | 1 KiB vs 1 MiB vs 10 MiB body | ≤ 2.2× time per 10× body | Proves linearity; catches accidental quadratic work |
| DKIM sign, small text | 4 KiB body, 1024-bit fixture key | median ≤ 10 ms, p95 ≤ 20 ms | The RSA signature itself; must stay far below every deadline |
| DKIM sign, 1 MiB text | 1 MiB body | median ≤ 100 ms, p95 ≤ 200 ms | SHA-256 over the canonical body at a ≈10 MB/s floor |
| DKIM sign, 10 MiB attachment | 10 MiB attachment (13.4 MiB wire) | median ≤ 400 ms, p95 ≤ 800 ms | ≈20 MB/s floor including the output copy; still below 0.4% of the total budget |
| DKIM sign scaling | 1 MiB vs 10 MiB text body | ≤ 2.2× time per 10× body | Proves the body canonicalization stays linear |

## 3. Alignment with the contract

- Every budget is far below the 10 s / 30 s / 120 s / 125 s deadlines, so local work can never be the reason a deadline expires.
- The wire budget is expressed against the 30 MiB cap; a 10 MiB attachment plus a 1 MiB body is the largest single-part fixture that fits comfortably.
- No budget depends on pooling, retry, a queue, or a second connection: each measures exactly one send or one lifecycle operation.
- Memory budgets are bounded by the caps (10 MiB per file, 20 MiB aggregate, 30 MiB wire); no fixture allocates beyond them.
- The 2× CI allowance exists because CI runners are shared and vary; a real regression is expected to exceed 2× and a 20% drift is treated as noise.

## 4. Harness specification

| Harness | Location | Runs |
| --- | --- | --- |
| Core serialization and accounting | `crates/sendust-core/tests/perf_serialize.rs` (`#[ignore]`) | `cargo test -p sendust-core --release --test perf_serialize -- --ignored --nocapture --test-threads=1` |
| Attachment read, copy, and encode | `crates/sendust-core/tests/perf_attachments.rs` (`#[ignore]`) | `cargo test -p sendust-core --release --test perf_attachments -- --ignored --nocapture --test-threads=1` |
| DKIM signing | `crates/sendust-core/tests/perf_dkim.rs` (`#[ignore]`) | `cargo test -p sendust-core --release --test perf_dkim -- --ignored --nocapture --test-threads=1` |
| Lifecycle, BUSY, close | `tests/perf/lifecycle.mjs` | `node tests/perf/lifecycle.mjs` after `npm run build:native` |
| Facade buffer copy | `tests/perf/facade.mjs` | `node tests/perf/facade.mjs` after `npm run build:native` and `npm --workspace ./ts run build` |

Each harness prints one line per metric in a stable format (`metric, p50_us, p95_us, min_us, max_us, iterations`) so two runs can be compared without parsing prose. The Rust harnesses and the lifecycle probe were implemented in P13-002…P13-004; the facade copy probe was added in P16, because the budget had no harness of its own and the copy was only inferred from an equivalent Rust `memcpy`; the signing harness was added in 1.5.0 to close the performance audit's open finding P-09, which had left the signing path unmeasured. `check-doc-claims` fails when a row here names a file that does not exist or a `--test` name that has no ignored test.

The signing metrics measure `DkimSigner::sign` over an already composed wire, so they include the RSA signature, the SHA-256 body and header hashing, and the output copy. The fixture key is the 1024-bit test key the conformance suite uses: the numbers are the floor of the signing cost, not a 2048-bit provider key.

## 5. Regression thresholds

| Threshold | Value | Where enforced |
| --- | --- | --- |
| Gate budget | the table above | The five harnesses in section 4, run as [release checklist](../engineering/release-checklist.md) item 6 at the candidate commit |
| CI noise allowance | 2× budget median | Only if a harness is ever run on a shared runner |
| Cross-run instability | > 20% between two runs | The release-gate run records two full runs; an unstable metric is reported but not gated |
| Correctness bounds | memory, descriptors, connections | Always gated, independent of timing noise |

## 6. Limitations

- Local loopback only: no DNS, TLS handshake across a real network, or provider latency is measured. No throughput or delivery-time claim is made.
- Allocator caching means RSS may not return exactly to baseline; the budget allows a bounded delta and distinguishes it from retained references by repeating the loop.
- Shared CI hardware is not a stable measurement environment; budgets are defined for the reference host recorded by each run.
- No pooling or retry exists, so no throughput-per-connection metric is meaningful.

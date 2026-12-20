# Delivery status

**Aiv 0.2.0-dev.18 · Edition 3.** This inventory separates default guarantees, opt-in experiments and intended outcomes. The [roadmap](roadmap.md) defines the exit tests. The [changelog](../../CHANGELOG.md) records each version.

The [dev.18 changes](../../CHANGELOG.md) add a [redacted evidence record](evidence.md#collect-a-record), [Boolean decision witnesses](reference.md#compare-a-boolean-decision) and [inbox reconciliation](dispatch.md#inspect-without-delivery). Use `just acceptance` to exercise the [local comparisons](evidence.md#what-counts-as-text) and [revised queue policy](../../bench/priority/README.md). Run `just chapter changelog 0.2.0-dev.18` before comparing a local binary to a published one.

## What runs now

[Live controls](evidence.md#verification-for-this-snapshot) include a two-host grant change, a sealed-history upgrade and per-request evidence for the four public review cases. Issuer latency and the independence of the next trial remain open.

The [review observer](../../bench/observer/README.md) accepts sequential decisions for one guarded profile. A public calibration and a precommitted trial have different evidentiary value. Billable cost, independent requirements and protected evaluation remain open.

| Area | Available | How to check |
|---|---|---|
| Compiler | Nominal types, parameter contracts, import restrictions, transitive effects, discarded result checks | [Language examples](reference.md) and `just aiv-check` |
| Core maintenance | Removed redundant copies in the compiler. Strict Clippy check on the core library. | `cargo clippy --locked --offline -p aiv-core --lib --no-deps -- -D warnings` |
| Revision tracking | Scoped edits and document approvals bind [Kit source inputs](reference.md#which-kit-issued-a-ticket) at build time | [Old and new identifiers](../../tests/kit_revision.rs) and [input selection](../../tests/kit_sources.rs) |
| Author workflow | Focused lessons, type-directed discovery, scoped tickets and batch checks | [Typed operations](operations.md), [ticket tests](../../tests/compose.rs) |
| Change review | Finite Boolean comparisons with actual compiled functions | [Witness tests](../../tests/witness.rs) |
| Operator review | Pinned input, storage, product, optional database and delivery checks | [Record tests](../../tests/assurance.rs) and [live delivery checks](../../tests/dispatch.rs) |
| Product review | 20 standalone findings and 6 additional checks against an earlier specification | [Unsafe fixture](../../examples/review/unsafe.toml), `advise --explain ID02` and [comparison tests](../../tests/review_delta.rs) |
| Service generation | One approved document profile, quorum delta and pinned verification | [Decision workflow](advice.md) |
| Runtime | Typed vote, encrypted PostgreSQL history, retry, key changes and audit | [Persistence](storage.md) and `just test` |
| Evaluation | Operation-level rejection, saved author trials and replay of failed attempts | [Author experiments](../../bench/cold/README.md), `just bench-check` and `just cold-check` |

## Opt-in boundaries

| Selected feature | Enforced here | Outside that guarantee |
|---|---|---|
| [Guarded records](access.md) | Top-level field access, author per revision, current actor on retries, SQL-ordered grant activation, deliberate SQL exposure | Identity proof, non-reassigned subjects, instantaneous revocation across providers |
| [Protected email](storage.md#owner-only-email-replies) | One opaque reply to the verified owner on a private pipe | Arbitrary decrypted values in generic programs |
| [Local handles](protocol.md) | Single-use votes and view-bound requests | Freshness across arbitrary processes and remote sessions |
| [Dispatcher](dispatch.md) | Bounded admission, leases, local marker recovery | External recipient acknowledgement and sustained-load recovery |
| [Impact](impact.md) | Conservative review set for supported changes | Permission to skip tests or proof of behavior |

## Still unproven

Aiv has no general natural-language compiler, independent acceptance service, remote authentication stack or production failover claim. The two [application trials](evidence.md) cover selected workflows. Neither replaces a whole product. Aiv still needs a measured improvement over a credible library and equivalent host, using unseen work and total cost per accepted change.

Use [the handoff](handoff.md) to pick up the first unresolved guarantee.

# Delivery status

**Aiv 0.2.0-dev.15 · Edition 3.** This inventory separates default guarantees, opt-in experiments and intended outcomes. The [roadmap](roadmap.md) defines the exit tests. The [changelog](../../CHANGELOG.md) records each version.

## What runs now

| Area | Available | How to check |
|---|---|---|
| Compiler | Nominal types, parameter contracts, import restrictions, transitive effects, discarded result checks | [Language examples](reference.md) and `just aiv-check` |
| Author workflow | Focused lessons, type-directed discovery, scoped tickets and batch checks | [Typed operations](operations.md), [ticket tests](../../tests/compose.rs) |
| Product review | 20 findings over explicit identity, publication and document decisions | [Unsafe fixture](../../examples/review/unsafe.toml) and `advise --explain ID02` |
| Service generation | One approved document profile, quorum delta and pinned verification | [Decision workflow](advice.md) |
| Runtime | Typed vote, encrypted PostgreSQL history, retry, key changes and audit | [Persistence](storage.md) and `just test` |
| Evaluation | Operation-level rejection, saved author trials and replay of failed attempts | [Author experiments](../../bench/cold/README.md), `just bench-check` and `just cold-check` |

## Opt-in boundaries

| Selected feature | Enforced here | Outside that guarantee |
|---|---|---|
| [Guarded records](access.md) | Top-level field access, author per revision, live actor for retries, deliberate SQL exposure | Identity proof, non-reassigned subjects, instantaneous revocation across providers |
| [Protected email](storage.md#owner-only-email-replies) | One opaque reply to the verified owner on a private pipe | Arbitrary decrypted values in generic programs |
| [Local handles](protocol.md) | Single-use votes and view-bound requests | Freshness across arbitrary processes and remote sessions |
| [Dispatcher](dispatch.md) | Bounded admission, leases, local marker recovery | External recipient acknowledgement and sustained-load recovery |
| [Impact](impact.md) | Conservative review set for supported changes | Permission to skip tests or proof of behavior |

## Still unproven

Aiv has no general natural-language compiler, independent acceptance service, remote authentication stack or production failover claim. The two [application trials](evidence.md) cover selected workflows. Neither replaces a whole product. Aiv still needs a measured improvement over a credible library and equivalent host, using unseen work and total cost per accepted change.

Use [the handoff](handoff.md) to pick up the first unresolved guarantee.

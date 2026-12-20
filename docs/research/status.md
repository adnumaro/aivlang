# Delivery status

**Aiv 0.2.0-dev.27 · Edition 4.** This inventory separates default guarantees, opt-in experiments and intended outcomes. The [roadmap](roadmap.md) defines the exit tests. The [changelog](../../CHANGELOG.md) records each version.

The [dev.20 changes](../../CHANGELOG.md) generate finite decision functions, enforce separately supplied invariants and test [ownership after transfer](dispatch.md#transfer-and-recovery-under-load). The [operator record](evidence.md#collect-a-record) remains a point check. Use `just acceptance` for local checks and `just dispatch-load` for bounded interruptions on PostgreSQL. Run `just chapter changelog 0.2.0-dev.27` before comparing a local binary to a published one.

## What runs now

A [synthetic reply check](ui.md#replay-out-of-order-replies) compares Aiv snapshots after delayed or duplicated replies. It exercises logical focus, unsaved edits, remounts and two live owners sharing a local ticket. Reusing an emptied queue remains unsafe while an old producer can address its replacement. No transport, service or UI component uses this experiment.

The [incremental update check](ui.md#replay-a-moving-control) reorders the same four controls, drops a stale press and removes conditional content. The pure oracle detects positional identity, key-only identity and a skipped write. A separate browser replay exercises the actual adapter, including keyboard focus. The native check compares complete frames.

[Aiv UI 0.1.0](ui.md) is an opt-in source package for Edition 4. A calendar selector uses the component layer and checks the revision of each action. Prisma also uses portable rules, layout and hit testing. Its Aiv tests cover 19 controls, two designs and two display sizes on OTP, JavaScript and Linux ARM64. The browser derives DOM updates. The generic pixel adapter accepts 64 taps per session. The portable subset covers containers, single-line text and actions. Native text editing, accessibility services, general font shaping and GPU scenes are open.

The unreleased [Savia experiment](savia.md) uses a standalone edition 4 client. Aiv defines the model, view and localized action updates. The web build emits a single HTML file and a directory with minified JS, CSS and separate notices. A browser adapter persists a local snapshot. A [Linux ARM64 pixel renderer](../../bench/savia/frame/README.md) draws five reproducible frames and accepts taps. The terminal accepts keyboard commands. Native use is limited to the fixed demo, with no editor or persistence. A production graphics toolkit, service connection and WebAssembly output remain open.

The unreleased [Linux ARM64 target](arm64.md) accepts standalone Edition 4 programs. It emits machine instructions for calls, cases, integer and binary32 operations, NEON reductions, memory access and Linux system calls. The compiler resolves and writes the ELF internally. A pinned Qwen checkpoint runs with an Aiv tokenizer and a 512-token context. The embedded runtime implements value operations in Aiv. Its memory arena and machine grant require trusted code. Server features and general OTP compatibility remain separate.

The [collections preview](related.md) supports a single aggregate with checked links and atomic batches. [Independent documents](documents.md) use the same project grants and separate encrypted histories. A write protects external references and can update one document. Each vote sees only immutable project metadata and the local lists. [Live rooms](collaboration.md) announce revisions and temporary presence. Additional servers can share one PostgreSQL primary.

Existing applications must keep their current storage shape. A [key migration](storage.md) cannot repartition a project, rebuild derived indexes or transfer old receipts into a different contract. Cross-document votes, multi-primary storage and durable replay of cursor movements remain outside this preview.

The [edition 4 transaction entry](operations.md#derive-the-vote-signature) derives the key and prior types from its host contract and the proposed record. The compiler checks the completed signature. The task template protects unlisted fields by comparing the proposal with the old record after one allowed update. Other programs still choose their own transition rules.

The [optional adapter set](external.md) exposes three operations in edition 4 console programs. The `External` grant covers an imported adapter, with a matching effect on each caller. Strict builds require complete, clear Hex metadata. An unverified release cannot produce a passing external evidence control. A protected transaction cannot import this set.

[Private collections](owned.md) let an authenticated owner create up to 64 records per namespace without a grant file edit for each new key. The operator still provisions the subject and fixes the quota. There is no public signup, reassignment, deletion or quota migration.

The [HTTPS listener](transport.md) uses OTP TLS 1.3 when a deployment explicitly supplies an address, certificate and host. Plain HTTP stays on loopback. This is a controlled-network preview with operator-managed identities. The storage connection still requires local PostgreSQL.

The [Linux image](linux.md) compiles and runs Aiv. A [service bundle](bundle.md) carries the Postgrex driver and Elixir runtime modules inside one OTP archive. The application author writes the rules in Aiv. [A shared VM](../../bench/beam/README.md) does not make arbitrary packages importable. A new [collection route](collection.md) requires explicit approval and filters discovery by the caller's current grants.

The [dev.24 starter](starter.md) runs outside the Kit checkout. Aiv handles the application logic. The Kit builds the server and manages temporary PostgreSQL, access, encryption and receipts. The default starter provisions one key per invocation. Private collections begin with a pair of owners and no records. Use the deployment commands for persistent storage. The driver is installed once by the Kit builder.

The [dev.23 compiler](../../src/equations/canonical.rs) checks the source spelling, then resolves typed functions and constructors. A project can keep its earlier edition. [Tests](../../tests/chains.rs) exercise linear chains and a final print on BEAM. Single expressions stay inline. Only bindings, decision rows and pattern arms introduce more lines in a function. P007 reports conflicting forms at source coordinates.

The [dev.22 service form](web.md#start-with-two-modules) fixes the domain module and derives the service entry, imports, exports and POST bindings. It has no effect grants or implicit queries. Use explicit modules for a different architecture. In the [inventory exercise](../../bench/web/stock.md) one unedited project passed 23 HTTP probes. Four others failed to compile.

The [dev.21 web service](web.md) binds one resource to a protected PostgreSQL history. Aiv defines the vote and each typed read-only calculation. The host generates HTTP dispatch, filters fields, distinguishes typed rejections and bounds each calculation. The service listens only on loopback.

[Live controls](evidence.md#verification-for-this-snapshot) include a two-host grant change, a sealed-history upgrade and per-request evidence for the four public review cases. Issuer latency and the independence of the next trial remain open.

The [review observer](../../bench/observer/README.md) accepts sequential decisions for one guarded profile. A public calibration and a precommitted trial have different evidentiary value. Billable cost, independent requirements and protected evaluation remain open.

| Area | Available | How to check |
|---|---|---|
| Compiler | Nominal types, parameter contracts, import restrictions, transitive effects, discarded result checks | [Language examples](reference.md) and `just aiv-check` |
| Core maintenance | Removed redundant copies in the compiler. Strict Clippy check on the core library. | `cargo clippy --locked --offline -p aiv-core --lib --no-deps -- -D warnings` |
| Revision tracking | Scoped edits and document approvals bind [Kit source inputs](reference.md#which-kit-issued-a-ticket) at build time | [Old and new identifiers](../../tests/kit_revision.rs) and [input selection](../../tests/kit_sources.rs) |
| Author workflow | Focused lessons, type-directed discovery, scoped tickets and batch checks | [Typed operations](operations.md), [ticket tests](../../tests/compose.rs) |
| Change review | Pure Boolean decisions with up to 256 combinations of Boolean and nominal enum inputs | [Witness tests](../../tests/witness.rs) |
| Decision generation | Total policies, baseline deltas, optional invariant coverage and pinned output | [Compiled decisions](../../tests/decision.rs), [scale control](../../tests/decision_scale.rs) |
| Operator review | Pinned input, storage, product, optional database and delivery checks | [Record tests](../../tests/assurance.rs) and [live delivery checks](../../tests/dispatch.rs) |
| Product review | 20 standalone findings and 6 additional checks against an earlier specification | [Unsafe fixture](../../examples/review/unsafe.toml), `advise --explain ID02` and [comparison tests](../../tests/review_delta.rs) |
| Service generation | One approved document profile, quorum delta and pinned verification | [Decision workflow](advice.md) |
| Runtime | Typed vote, encrypted PostgreSQL history, retry, key changes and audit | [Persistence](storage.md) and `just test` |
| Guarded HTTP | Typed resources, pure POST queries, offline OpenAPI generation, redacted HTTP status | [Task application](../../examples/tasks/), `just tasks-check` |
| Evaluation | Operation-level rejection, saved author trials and replay of failed attempts | [Author experiments](../../bench/cold/README.md), `just bench-check` and `just cold-check` |

## Opt-in boundaries

| Selected feature | Enforced here | Outside that guarantee |
|---|---|---|
| [Guarded records](access.md) | Top-level field access, author per revision, current actor on retries, SQL-ordered grant activation, deliberate SQL exposure | Identity proof, non-reassigned subjects, instantaneous revocation across providers |
| [Protected email](storage.md#owner-only-email-replies) | One opaque reply to the verified owner on a private pipe | Arbitrary decrypted values in generic programs |
| [Local handles](protocol.md) | Single-use votes and view-bound requests | Freshness across arbitrary processes and remote sessions |
| [Dispatcher](dispatch.md) | Bounded admission, fenced leases, durable local receipts and repeated process loss in four waves | External recipient acknowledgement, continuous load and bounded history cost |
| [Impact](impact.md) | Conservative review set for supported changes | Permission to skip tests or proof of behavior |

## Still unproven

Aiv has no general natural-language compiler, independent acceptance service, remote authentication stack or production failover claim. The two [application trials](evidence.md) cover selected workflows. Neither replaces a whole product. Aiv still needs a measured improvement over a credible library and equivalent host, using unseen work and total cost per accepted change.

Use [the handoff](handoff.md) to pick up the first unresolved guarantee.

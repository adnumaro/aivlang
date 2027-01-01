# Design decisions

The [original design record](decisions.md) explains why Aiv moved beyond its first verifier. These decisions apply to the current version. Each one has a cheaper alternative and an observation that could change the decision.

## Core and optional components

- **Share compiler inputs and select a Kit profile.** The [workspace](workspace.md) keeps common type and policy checks in every build. Include the profile in the source identity. Exclude service crates from the console graph and select [optional adapters](external.md#prepare-a-project) by checked references. The server Kit embeds the PostgreSQL client. Revisit the boundary if optional components enter a plain installation or two builds disagree about a plan.

- **Derive common behavior once.** Record operations need one project lock, a trusted clock, checked input and durable receipts. The service generator owns these steps. The application still decides the deadline and which actors may approve.
- **Group reads without weakening exclusion.** Fetch [bounded groups](records.md#read-a-batch) of requested revisions in order. Preserve the parent lock, authorization check and exact retries. If measured memory or tail latency outweighs the saved statements, reduce the group size in the host without changing the application.
- **Name the unit of a limit.** A quota of ten might cover ten shipments or ten units of cargo. Keep record count as the original contract. A declared [quantity field](records.md#count-records-or-units) lets the host derive the update and the balance without inferring the intention from a field name.
- **Preserve a single placement contract.** Keep the [online handoff protocol](rebalance.md) and add tests for incoming links, actor separation and revoked subscriptions. A second assignment algorithm with incompatible database identity would need its own verified migration.
- **Use a precise unit.** Equal code point and UTF-16 counts can still produce different byte counts. A [pure byte count](reference.md#measure-text) removes a manual Unicode classification pass without imposing a size policy, changing the string or exposing raw memory.
- **Keep platform behavior optional.** A pure library can express view state without a new keyword. A renderer or a native memory operation needs its own capability boundary. A candidate for the standard library needs the same observable result and failures across its supported targets. Never normalize an authenticated identifier or replay key implicitly.

## What goes into the language

| Decision | Current evidence | Revisit when |
|---|---|---|
| Maintain a local compiler core | [Upstream origin and local ownership](../../compiler/README.md) allow direct changes to syntax and checking | A simpler library achieves the same guarantees and lower total delivery cost |
| Keep nominal parameters and a final expression | [Type tests](../../tools/cli/tests/typed_records.rs) reject equal-shape substitutions and malformed records | An unseen task exposes frequent attribution mistakes or a lower-cost equally strong alternative |
| [Prefer one concise spelling](principles.md#4-prefer-one-concise-spelling) | [Refused spellings](../../tools/cli/tests/syntax.rs) and [call-depth measurements](innovation.md#call-order-and-token-cost) check syntax and source length | Unseen tasks require more explanation or repairs than the rule saves |
| Put [effects](../guide/pages/effects.md) next to the function name | The list stays in place when the last parameter or its type changes. The [source count](evidence.md#where-effects-go) rose by one token in each encoding | Long lists separate the name from its inputs enough to cause more mistakes on matched tasks |
| Enforce authority in the typed call graph | [Tests](../../tools/cli/tests/resources.rs) distinguish approved stores and indirect effects | A rule rejects legitimate code without preventing the corresponding failure |
| Keep local single-use handles opt-in | [Checks](protocol.md) catch duplicate consumption but also reject valid delegation | Representative workflows justify more control-flow analysis |
| Keep general architecture out of folder names | A directory cannot attest to a commit or decide who may read a record | A specific profile removes material ambiguity without expanding grants |
| Keep [lists and rooms](web.md#choose-a-transaction-boundary) in the optional web profile | The [compiler](../../tools/cli/src/web/related.rs) can check record fields, permissions and creation order. The host can guarantee links inside a transaction. The application still decides which data must change together | An invariant spans independent documents, a migration loses a receipt, or listing costs outweigh the benefit of local writes |

### Why the author chooses the revision boundary

The same types can model an editor that must approve several scenes together and an editor that saves each one independently. Inferring this choice from record names would change which rules the vote can enforce. The manifest keeps that decision explicit. After the author selects the roots, the compiler infers a child owner only from a unique required link. The [smaller vote](evidence.md#what-a-document-boundary-removes) demonstrates where the application can safely omit repeated checks.


## Package interoperability

The [BEAM probe](../../bench/beam/README.md) checks two distinct properties. An Erlang caller can pass a compatible value between compiled modules. The Aiv checker still refuses an application import of the installed module. [Gleam's external function guide](https://gleam.run/documentation/externals/) describes the trust placed in manually supplied signatures. [Elixir's Erlang library guide](https://hexdocs.pm/elixir/erlang-libraries.html) shows how the languages share VM facilities.

The [first adapters](external.md) cover one release in each language. The Kit fixes signatures, versions and call targets. Modules declare imports and the `External` effect. `discover` exposes the approved operations. A type declaration alone cannot attest to the behavior of third-party bytecode. A package policy chooses how to handle published advisories. It cannot grant permissions or relax the compiler. Keep foreign code out of guarded votes and collect evidence of skipped checks.

## What the Kit can derive

Product intent is an input. An agent may translate it into structured decisions but cannot use its own translation to establish correctness. The [advisor](advice.md) can surface a concrete counterexample before code exists. The generator expands one approved contract. Proposed general state tables remain in [research](innovation.md). The dense representation grew faster than conventional code on larger synthetic tables.

The Kit binds an edit to checked inputs. [Composition tests](../../tools/cli/tests/compose.rs) invalidate a ticket when only the product text or generated evidence changes. No requirement or credential is added to the author card. The controller checks each proposed body, then the batch. A successful type check still allows a constant function with the correct signature.

## How much context to send

For one missing call, start with the argument types and the required result. If a guessed name has no match, remove only the name. An empty answer can mean missing authority. Never infer permission from a requested name. Check process success before parsing `--json`. Review a proposed function's behavior even when its type is unique.

One exploratory inventory used `main.main` in the [intent](../../examples/intent/) and [errors](../../examples/errors/) examples and `main.route` in the [sorter](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/discovery/project). We took each of the 44 visible signatures, withheld its name and queried the known argument types with and without the known result type. These queries measure the best case when the types are already known.

| Search | One match | Signatures returned across 44 lookups | Visible response tokens |
|---|---:|---:|---:|
| Arguments | 10 | 134 | 1,188 |
| Arguments and result | 26 | 80 | 742 |
| Repeat the full list each time | 0 | 1,330 | 11,529 |

The useful control is caching. Across a whole inventory the same signatures can be read once in three requests for 433 visible tokens. Repeated searches are an inappropriate baseline for that task. A cache needs the project revision and authority. Seven of 15 sample entry signatures shared their spelling with another project. All 22 swaps of tickets within these groups failed with C006. These are local o200k_base observations with no author or provider billing.

## What the runtime must own

The host can attest a committed revision or an existing receipt. A pure application function can vote on a proposal. A separate [local inbox](dispatch.md) can attest materialization. None of these by itself establishes receipt by a remote user.

The [guarded host](access.md) uses the approved role map on disclosure. Its SQL projection needs distinct permission. PostgreSQL can enforce the service's grants and revision constraints. It cannot evaluate private business fields it cannot read. External identity and live revocation remain explicit dependencies. See [the next exit tests](roadmap.md).

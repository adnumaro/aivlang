# Delivery status

**Aiv 0.3.0-dev.9.** This inventory separates default guarantees, opt-in experiments and intended outcomes. The [roadmap](roadmap.md) defines the exit tests. The [changelog](../../CHANGELOG.md) records each version.

The Kit generates [finite decision functions](reference.md#generate-a-finite-decision) and enforces separately supplied invariants. The dispatch tests check [ownership after transfer](dispatch.md#transfer-and-recovery-under-load). The [operator record](evidence.md#collect-a-record) remains a point check. Use `just acceptance` for local checks and `just dispatch-load` for bounded interruptions on PostgreSQL. Read the changelog entry of a published binary with `just chapter changelog VERSION` before comparing it to a local one.

## Unreleased work

[Contracts](contracts.md) are an experiment that a project opts into. The tests cover the forms, the recordings, forged and stale approvals and every command that makes or starts a program. One live test on PostgreSQL 19 delivers under an approval. A random test tells stories about a contract through the command line and compares what a fill, a check and a listing say. Another one changes one thing between two signatures and looks for its old and new text in [the review](contracts.md#the-approver). No fresh reviewer has tried that review yet. What five reviews found is in the [record of escapes](escapes.md#a-contract-that-nobody-approved). One case is open: `aiv.toml` can declare a real place where no key is trusted, and `check` says so. [Two fresh authors](evidence.md#two-fresh-authors-of-a-contract) completed the path in pilots, one with forms as text and one with the Kit's own file. The second needed half the rounds of `check` and read a fifth more output of the Kit. No audited trial has run, and nobody has decided who holds the keys.

## New in 0.3.0-dev.9

[Private terms](terms.md) are searched in a project, in what it builds and in the book and the site of this repository. One table lists [every way out](terms.md#every-way-out) and whether it is searched. Encoded text, images and Git history are [not found](terms.md#what-is-not-found).

## What runs now

[Entity projections](storage.md#entity-projections) accept `PII` on a data field and reject plaintext exposure or indexing of that field. The PostgreSQL adapter checks the classification against the installed contract. The projection omits the value entirely. [Operation consent and a history of access](roadmap.md#protect-confidential-fields-and-audit-access) remain service requirements under investigation.

[Adaptive form layout](ssr.md#adapt-a-form-to-its-container) covers the single-record SSR profile. The Kit reports the selected target in JSON and OpenAPI. Browser coverage is limited to the versions exercised for each Kit. The [upgrade checks](ssr.md#review-each-kit-upgrade) cover reflow, keyboard order, form submission and fallback behavior.

[Repair](reference.md#repair-a-failing-project) covers names and spellings. A name that exists elsewhere gets its qualified form or the import to request. It was checked with broken projects, a change between preview and apply, concurrent repairs and killed processes. A name that exists only inside text is not found.

[Rule check](records.md#check-the-rule-with-independent-cases) runs offline with `just rule-check`. It catches a removed and an inverted actor check, a deleted check on a stored owner, an actor copied into a record and a changed authority setting. Against an approved project it also requires a case for every difference in the rule, and for each new row, alternative and comparison. A new way to allow that needs two values at once still passes when both arrive as data, and [one input](../../bench/escapes/README.md) shows it. Without an approved project only comparisons of the actor get variants.

[Server lists](ssr.md#list-records-across-pages) passed three live tests on PostgreSQL 19: 21 records in pages of 20 and 1 during an insert, identical replies with hidden records, and edits after a restart. Response time as a signal of hidden records is not measured. The standalone bundle is not tested.

[Outbound calls](outbound.md) passed 13 live delivery tests on PostgreSQL 19 with a local provider, including a lost reply, a killed dispatcher and a conclusion that asks for a second send. No real provider was contacted. Nothing schedules a pass or reports an escalation. When the dispatcher delivers, the program's `request` and `settle` run in [another process](outbound.md#keep-the-program-away-from-the-credentials) that starts without the credential, the keys and the connections. That process still runs as the same operating system user, and each one adds about 235 ms. The vote on the conclusion runs in the dispatcher's own process.

[Recorded replies](outbound.md#compare-the-declaration-with-recorded-replies) are compared with the outbound declaration by `aivk check`, offline, with the client that the host runs. The tests reject 25 replies and 15 requests that disagree with their declaration and accept both examples. 20 replies of the local TLS provider land where their recordings land. The manifest states the count and digest of each approved sample file. The review record lists [nineteen defects](escapes.md#thirteen-more-in-the-comparison-with-recorded-replies) in this comparison and its description, and S19 is open: the Kit reads a sample file of any size before a limit counts. Every sample is synthetic. `aivk run` and a delivering `aivk dispatch` pass refuse a tree whose samples fail, which one live test on PostgreSQL 19 confirms. No reply of a real provider was recorded and no fresh author has repaired an N104.

[Request reading](ideas.md#read-a-request-before-implementing-it) was tried on six stored replies, which gave three open decisions. They are [at the tag](../../bench/readings/README.md) of dev.3, and the tests use replies written for them. Thirteen spellings of one rule gave the same three in review. The Kit compares rules and never judges them: six equal answers can all be wrong. Replies whose limits cross give more decisions than a person counts. No new author has used the ticket.

The [review record](escapes.md) keeps the cases that passed their authors' tests and failed afterwards. A diagnostic can still [repeat a text of `aiv.toml` without quotes](escapes.md#three-more-in-what-the-kit-prints), so a forged verdict can stand inside its line.

The [Linux ARM64 experiment](arm64.md) uses an optional Rust backend and a separate Aiv runtime. `just kit-for` selects it for standalone Machine programs. `just native-kit` enables explicit cross-compilation. The console and server Kits compile without either set of sources. It uses explicit raw memory and kernel access. Test it with standalone programs and keep service credentials away from the experiment. Patterns have [one list of supported forms](arm64.md#supported-patterns). Every other one stops a native build or the running process and never answers. A sweep of 102,889 patterns found no different answer. For a pattern that explodes or needs more than 16 MB [OTP gives up and answers `False`](arm64.md#where-otp-gives-up) where ARM64 can match, which is open. [`aivk check-targets`](arm64.md#compare-a-rule-on-both-targets) runs the cases of a pure rule on OTP and ARM64 and lists each case where they do not both print the same answer. The [twelve escapes](escapes.md#comparing-two-targets) that reviews found in it are fixed. Nineteen of 21 rule projects compile under it and agree on 97 cases. It reports eight planted differences, and all of them stop on ARM64. [Float](arm64.md#the-float-of-a-rule) has the same bits on both targets for a program without the `Machine` grant. Float inputs and a failed `machine.parse` are outside it, and no fresh author used it.

The [Aiv UI 0.1.0](ui.md) library is an opt-in source package. A calendar selector uses the component layer and checks the revision of each action. Prisma also uses portable rules, layout and hit testing. Its Aiv tests cover 19 controls, two designs and two display sizes on OTP, JavaScript and Linux ARM64. The browser derives DOM updates. The generic pixel adapter accepts 64 taps per session. The portable subset covers containers, single-line text and actions. Native text editing, accessibility services, general font shaping and GPU scenes are open.

The [source installer](../../packages/ui/INSTALL.md) works on a detached copy without browser tools. The [JavaScript backend](../../backends/javascript/README.md) is an optional Rust dependency. The [console and server Kits](workspace.md#select-a-kit) omit it. Run `just javascript-kit` to enable it in `bin/javascript/aivk` or [select a client Kit](workspace.md#build-a-browser-client) with `just kit-for PROJECT DESTINATION javascript`. The compiler fingerprint records the enabled features and their sources. The console, server and JavaScript Kits can all check a UI model on OTP.

[Activation checks](ui.md#check-activation) exercise buttons with rounded paint in Chromium and Linux ARM64. The target is the whole rectangle, except where a corner shows another control. That corner belongs to nobody. The shared layout gives each point of a view [one owner or none](ui.md#covered-controls), from boxes, fills and order, and both surfaces accept a press only there. `layout.faults` lists the controls that own nothing and the pairs that share points. A view with a [control that paints nothing](ui.md#controls-that-paint-nothing) is refused. Two lists of 61 taps pass on both surfaces. An oracle that shares no code with the layout agreed on 7,970 random views. In Chromium a press also needs the [painted pixel](ui.md#the-painted-pixel) to show the same control, at 28 combinations of window and scale. A control that shows one pixel still works, and its focus mark can be [out of sight](ui.md#limits-of-the-rule). A cover between two joined projections is not detected on the native surface. A separate editor replay checks that typing before a reply cancels the pending request. Keyboard input is tested in Chromium only.

The [Savia experiment](savia.md) uses a standalone client. Aiv defines the model, view and localized action updates. The web build emits a single HTML file and a directory with minified JS, CSS and separate notices. A browser adapter persists a local snapshot. A [Linux ARM64 pixel renderer](../../bench/savia/frame/README.md) draws five reproducible frames and accepts taps. The terminal accepts keyboard commands. Native use is limited to the fixed demo, with no editor or persistence. A production graphics toolkit, service connection and WebAssembly output remain open.

The [incremental update check](ui.md#replay-a-moving-control) reorders the same four controls, drops a stale press and removes conditional content. The pure oracle detects positional identity, key-only identity and a skipped write. A separate browser replay exercises the actual adapter, including keyboard focus. The native check compares complete frames.

A [synthetic reply check](ui.md#replay-out-of-order-replies) compares Aiv snapshots after delayed or duplicated replies. It exercises logical focus, unsaved edits, remounts and two live owners sharing a local ticket. Reusing an emptied queue remains unsafe while an old producer can address its replacement. No transport, service or UI component uses this experiment.

The [language tour](tour.md) compares 172 operation contexts across 76 complete lessons. The [inventory](tour.md#inventory) separates equivalent spellings from formatting and changes in behavior. The 678 inputs cover program output, worker streams, service routes, generated files and diagnostics. Nine guides include separate adapter and native transition replays. Live UI and database checks remain separate.

[Server-rendered Aiv UI](ssr.md) supports one existing guarded record on one PostgreSQL primary. Browser edits require a session, a same-origin form and the original revision. The application owns the view, update and transaction vote. Shared forms can merge independent changes by field. The host checks up to 16 intervening revisions and asks the writer to review conflicts. A shared page streams committed revisions and cursor positions. Optional autosave stops on a network interruption or conflict. A draft can survive a network cut and a reload of the same authenticated tab. The [browser trial](../../bench/live/README.md) covers two clients on one listener. Simultaneous character merging and graph interactions remain open.

All BEAM database profiles use Aiv's [PostgreSQL client](../../packages/postgres/README.md). Generated services require OTP 29. The Kit retains its separate Rust administrative client.

The stable release is [0.2.0](release.md). The [revision trial](../../bench/revision/README.md) exercises decisions over a fixed domain. Run `just issuer-load` to measure revocation and reconnection under load. Run `just publication-check` to verify [who can recover a receipt](publication.md) after a role change and [which readers get a notice](followers.md#reconnect-two-senders-for-three-chapters) after an outage.

The [multi-project workspace](workspace.md) builds a console Kit without database and service dependencies. A checked plan selects the profile and optional libraries. The [release review](release.md) tracks independent acceptance, current authority, publication and delivery.

The [preparation command](external.md#prepare-a-project) installs verified optional components beside a trusted Kit. The [Linux targets](linux.md#choose-an-image) separate console and server builders. Only the server Kit includes server templates and Rust database dependencies.

The [BEAM emitter](evidence.md#literal-emission-and-string-guards) identifies the use of corrected literal aliases during generation. For [record services](records.md#activate-a-new-rule) the host binds that change to deployment authority. This check covers one known compiler behavior change. It cannot certify two arbitrary compiler outputs as equivalent.

[Text measurements](reference.md#measure-text) distinguish byte limits from code point limits. The Kit exposes both through the existing pure text module. The experimental machine target remains separate.

The [capacity rule](records.md#count-records-or-units) can count children or sum one stored integer field. The compiler also exposes [necessary actor conditions](records.md#discover-who-can-act) for simple typed decisions. A missing hint is inconclusive.

The [record service](records.md) accepts typed commands for one child family per project. The host supplies actor and time, assigns keys and positions, persists encrypted decisions and checks the active rule. [Live tests](evidence.md#record-commands) cover quotas, archive races, failed batches and additive defaults. Project-level locks serialize editors. The host reads [up to eight current children](records.md#read-a-batch) at a time, keeping the project locked across the batch. Arbitrary joins, automatic deletion and distributed record batches are outside this profile.

The [role lists](access.md#group-approved-reads-by-role) produce the same field map as a reviewed flat policy. The compiler has no rule that turns a field use, query, link or room into a grant. [Checks on four services](evidence.md#grouping-read-approvals) compare the generated host and API. Collection writers and SQL exposure need independent decisions.

The [collections preview](related.md) supports a single aggregate with checked links and atomic batches. [Independent documents](documents.md) use the same project grants and separate encrypted histories. A write protects external references and can update one document. Each vote sees only immutable project metadata and the local lists. [Live rooms](collaboration.md) announce revisions and temporary presence. Additional servers can share one PostgreSQL primary.

The host [authenticates revisions](indexes.md) separately from document bodies. A [key migration](storage.md) rotates an existing history. A distinct [offline split](repartition.md) checks both votes and reconstructs document membership and inbound links on one primary. Original receipts stay with the aggregate. A database constraint blocks reactivation of the retired namespace. Rollback transfers this constraint after verifying an untouched copy.

A new deployment can [distribute projects](shards.md) across 2–8 PostgreSQL endpoints. The compiler fixes the topology and derives the initial placement. The optional [controller](rebalance.md) moves projects while the application runs. It balances grant counts, including keys without data. [Cluster audit](shards.md#deploy-and-verify) checks each endpoint. Active audit also checks current ownership in the movable profile. Operators must coordinate grant changes. Changing the server set online, replica promotion, cross-document votes and durable replay of cursors remain open.

The [two-module web service](web.md#generate-the-query-record) can bind a separate list of member fields to each named query. Adding a readable field leaves the query closed. The compiler copies nested nominal types. A compatible change of type can pass compilation and still invalidate the approved directory. [Offline controls](evidence.md#generating-query-records) compare the generated reports, run query codecs and check a stale directory against the packaged executable. Directory activation and independent review remain operator responsibilities.

The [transaction entry](operations.md#derive-the-vote-signature) derives the key and prior types from its host contract and the proposed record. The compiler checks the completed signature. The task template protects unlisted fields by comparing the proposal with the old record after one allowed update. Other programs still choose their own transition rules.

The [optional adapter set](external.md) exposes three operations in console programs. The `External` grant covers an imported adapter, with a matching effect on each caller. Strict builds require complete, clear Hex metadata. An unverified release cannot produce a passing external evidence control. A protected transaction cannot import this set.

[Private collections](owned.md) let an authenticated owner create up to 64 records per namespace without a grant file edit for each new key. The operator still provisions the subject and fixes the quota. There is no public signup, reassignment, deletion or quota migration.

The [HTTPS listener](transport.md) uses OTP TLS 1.3 when a deployment explicitly supplies an address, certificate and host. Plain HTTP stays on loopback. This is a controlled-network preview with operator-managed identities. PostgreSQL supports loopback or a DNS endpoint with a private trust file and verified TLS.

The [Linux image](linux.md) compiles and runs Aiv. A [service bundle](bundle.md) contains the generated Aiv modules and the embedded PostgreSQL client in a single OTP archive. The application author writes the rules in Aiv. [A shared VM](../../bench/beam/README.md) does not make arbitrary packages importable. A new [collection route](collection.md) requires explicit approval and filters discovery by the caller's current grants.

The [starter](starter.md) runs outside the Kit checkout. Aiv handles the application logic. The Kit builds the server and manages temporary PostgreSQL, access, encryption and receipts. The default starter provisions one key per invocation. Private collections begin with a pair of owners and no records. Use the deployment commands for persistent storage. Deployment needs no separate database driver.

The [compiler](../../tools/cli/src/equations/canonical.rs) checks the source spelling, then resolves typed functions and constructors. [Tests](../../tools/cli/tests/chains.rs) exercise linear chains and a final print on BEAM. Single expressions stay inline. Only bindings, decision rows and pattern arms introduce more lines in a function. P007 reports conflicting forms at source coordinates.

The [two-module service form](web.md#start-with-two-modules) fixes the domain module and derives the service entry, imports, exports and POST bindings. It has no effect grants or implicit queries. Use explicit modules for a different architecture. In the [inventory exercise](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) one unedited project passed 23 HTTP probes. Four others failed to compile.

The [web service](web.md) binds one resource to a protected PostgreSQL history. Aiv defines the vote and each typed read-only calculation. The host generates HTTP dispatch, filters fields, distinguishes typed rejections and bounds each calculation. Plain HTTP listens only on loopback.

[Live controls](evidence.md#verification-for-this-snapshot) include a two-host grant change, a sealed-history upgrade and per-request evidence for the four public review cases. Issuer latency and the independence of the next trial remain open.

The [review observer](../../bench/observer/README.md) accepts sequential decisions for one guarded profile. A public calibration and a precommitted trial have different evidentiary value. Billable cost, independent requirements and protected evaluation remain open.

| Area | Available | How to check |
|---|---|---|
| Compiler | Nominal types, parameter contracts, import restrictions, transitive effects, discarded result checks | [Language examples](reference.md) and `just aiv-check` |
| Core maintenance | Strict Clippy check on the core library. | `cargo clippy --locked --offline -p aiv-core --lib --no-deps -- -D warnings` |
| Revision tracking | Scoped edits and document approvals bind [Kit source inputs](reference.md#which-kit-issued-a-ticket) at build time | [Old and new identifiers](../../tools/cli/tests/kit_revision.rs) and [input selection](../../tools/cli/tests/kit_sources.rs) |
| Author workflow | Focused lessons, type-directed discovery, scoped tickets and batch checks | [Typed operations](operations.md), [ticket tests](../../tools/cli/tests/compose.rs) |
| Change review | Pure Boolean decisions with up to 256 combinations of Boolean and nominal enum inputs | [Witness tests](../../tools/cli/tests/witness.rs) |
| Decision generation | Total policies, baseline deltas, optional invariant coverage and pinned output | [Compiled decisions](../../tools/cli/tests/decision.rs), [scale control](../../tools/cli/tests/decision_scale.rs) |
| Operator review | Pinned input, storage, product, optional database and delivery checks | [Record tests](../../tools/cli/tests/assurance.rs) and [live delivery checks](../../tools/cli/tests/dispatch.rs) |
| Product review | 20 standalone findings and 6 additional checks against an earlier specification | [Unsafe fixture](../../examples/review/unsafe.toml), `advise --explain ID02` and [comparison tests](../../tools/cli/tests/review_delta.rs) |
| Service generation | One approved document profile, quorum delta and pinned verification | [Decision workflow](advice.md) |
| Runtime | Typed vote, encrypted PostgreSQL history, retry, key changes and audit | [Persistence](storage.md) and `just test` |
| Guarded HTTP | Typed resources, pure POST queries, offline OpenAPI generation, redacted HTTP status | [Task application](../../examples/tasks/), `just tasks-check` |
| Evaluation | Operation-level rejection, saved author trials and replay of failed attempts | [Author experiments](../../bench/cold/README.md), `just cold-check`, and the older trials at [their tag](../../bench/README.md#replay-an-old-trial) |

## Opt-in boundaries

Run `just publication-check` for the [issuer cutoff](issuer.md), [publication race](publication.md) and [in-app delivery](followers.md). These tests use independent clients and a disposable primary. The [acceptance operator](independent.md) covers a fixed guarded service with an external approver.

| Selected feature | Enforced here | Outside that guarantee |
|---|---|---|
| [One syntax](reference.md#functions-and-decisions) | Bare unique names, fields by name, declarations without parameters as values unless they act, `print`, `trace` and `Error` instead of sigils, chains with constructors, patterns that never repeat a name in scope, one declaration of a name in scope, refusals that print the finished rows or both readings, holes that never build, skeletons, one form for every type, annotations only where the signature needs them, String and explicit decimal slots in pipe templates | Automatic migration, generic formatting or lower total authoring cost |
| [Guarded records](access.md) | Top-level field access, author per revision, current actor on retries, SQL-ordered grant activation, deliberate SQL exposure | Identity proof, non-reassigned subjects, instantaneous revocation across providers |
| [Protected email](storage.md#owner-only-email-replies) | One opaque reply to the verified owner on a private pipe | Arbitrary decrypted values in generic programs |
| [Local handles](protocol.md) | Single-use votes and view-bound requests | Freshness across arbitrary processes and remote sessions |
| [Dispatcher](dispatch.md) | Bounded admission, fenced leases, durable local receipts and repeated process loss in four waves | External recipient acknowledgement, continuous load and bounded history cost |
| [Impact](impact.md) | Conservative review set for supported changes | Permission to skip tests or proof of behavior |
| [Repair](reference.md#repair-a-failing-project) | One prechecked source edit, refused without writes if the project changed | The intent behind a missing name, names inside text |
| [Rule check](records.md#check-the-rule-with-independent-cases) | Supplied cases on the compiled rule, removed and inverted actor comparisons, settings against an approved copy | Conditions that no case reaches, whether the cases match what the operator meant |
| [Request reading](ideas.md#read-a-request-before-implementing-it) | A reason for every row, no row that never decides, the same decisions for equivalent spellings of one rule | Whether a cited sentence supports its row, whether the replies were written independently |
| [Contracts](contracts.md) | No address of a real place in a program without a trusted signature over its contracts and sources, one basis for each statement about the provider | Rollback to an older approval, limits on values, a process of the same account, a real provider |
| [Outbound calls](outbound.md) | Approved destination and request template, bounded time and size, `Unknown` visible on every path, one send per delivery, recorded replies compared with the declaration | Provider behavior beyond the recorded samples, inbound events, schedules and escalation notices |

## Still unproven

Aiv has no general natural-language compiler, independent acceptance service, remote authentication stack or production failover claim. The two [application trials](evidence.md) cover selected workflows. Neither replaces a whole product. Aiv still needs a measured improvement over a credible library and equivalent host, using unseen work and total cost per accepted change.

The vote on the conclusion of a [delivery](outbound.md#keep-the-program-away-from-the-credentials) runs the program's entry module in the dispatcher's process, which holds the credential, the keys and the connections. Only `request` and `settle` run apart from them. The process that computes `request` or `settle` has a memory limit that [does not count texts](escapes.md#thirteen-more-in-the-comparison-with-recorded-replies): a rule of the deployed program that doubles a text took more than 3 GB within one second. The vote, record, query and page workers of a service set the same limit without counting texts, and nobody has measured them.

The Kit's own checks have no independent attack record. `T004` promises that a function cannot discard a `Result`, and `aivk check` accepts [three small programs](../../bench/escapes/README.md) that do. The other released checks have not been attacked. See the [review record](escapes.md#where-the-defects-lived).

These timings of a service on PostgreSQL have not been measured with the [client of this version](../../packages/postgres/README.md): delivery under load, protected reads, a cipher change, transaction rates, a cutover, the issuer's operations, a move of projects while the service runs, a listing of large documents and two primaries. `just dispatch-load`, `just cutover-bench`, `just publication-check`, `just issuer-load`, `just moves-bench`, `just pages-bench` and `just shards-bench` print them and start their own disposable PostgreSQL 19. `just postgres-bench`, `just postgres-privacy-bench` and `just postgres-migration-bench` need `AIV_TEST_DATABASE_URL` for a disposable database.

Whether [generating information on demand](principles.md#5-generate-information-on-demand) reduces total work remains open. A smaller first response can lead to more lookups and repairs.

Use [the handoff](handoff.md) to pick up the first unresolved guarantee.

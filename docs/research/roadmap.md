# Aiv roadmap

**Current development build · 0.3.0-dev.6.** The [workspace version](../../Cargo.toml) identifies the compiler. The numbers below group the questions it has to answer. Each exit test applies to a declared profile. Evidence for one profile cannot establish a general guarantee.

[Review the 0.2 evidence](release.md) before starting a new [autonomous change](#0-3-autonomous-changes). The [workspace split](workspace.md) separates toolchain and application dependencies.

The [freestanding compiler experiment](arm64.md) has its own acceptance tests. Check the console and server profiles without native sources. Verify [native Kit selection](../../tests/native-kit.sh) and compare the emitted ELF before and after backend changes. Require bounded memory tests and negative capability checks. Extend the differential test corpus before increasing language coverage. Recheck the [string corpus](arm64.md#string-parity) on each OTP or regex engine upgrade. Close [the matches that OTP gives up](arm64.md#what-still-differs) only in a way that keeps the patterns on which both targets agree. Investigate a recoverable result for dynamic patterns before using the [bounded matcher](arm64.md#pattern-limits) in long-lived processes. Extend the [memory comparison](arm64.md#memory-comparison) to long-running input with per-request reclamation. Recheck the [literal and JSON cases](arm64.md#erlang-string-literals) and [prefix guards](arm64.md#regression-cases) on each supported OTP version. Measure arena growth for repeated suffix extraction. Keep normalization explicit. For Qwen, keep the [Candle comparisons](../../bench/qwen/parity/README.md) and [NFC tests](../../bench/qwen/nfc/README.md) passing as the implementation changes. Extend coverage of Unicode category boundaries and long generations. Measure energy, memory, response times and accuracy on physical mobile devices. Raw machine access is for trusted system modules only.

**The product test** is whether an agent can turn a requirement into an accepted change, explain the result and recover from failure without a person editing code. Product engineering decides what should happen and who may authorize it. The [design principles](principles.md) require the compiler to derive mechanical decisions and keep the agent's reading bounded whenever the contracts permit. Test whether [generating information on demand](principles.md#5-generate-information-on-demand) reduces total work without hiding a changed obligation.

| Milestone | Evidence available | What still decides it |
|---|---|---|
| 0.1 | Working compiler and in-memory example | Preserve the baseline on every change |
| 0.2 | [Independent acceptance](independent.md) and guarded publication | Require the trusted pins and live results on every new candidate |
| 0.3 | A document service and verified generation for finite predicates | Complete an unseen request and a revision autonomously |
| 0.4 | Local protocol checks and executable controls | Justify the added cost and test freshness beyond one invocation |
| 0.5 | Recoverable delivery to a local inbox | Bound recovery and queue growth under sustained failures |
| 0.6 | Local HTTP, PostgreSQL, migration and restore experiments | Demonstrate a safe rollout and recovery across deployments |

## Independent web applications

Use the [syntax inventory](tour.md#inventory) as a baseline for syntax changes. Before removing a spelling, test it, its expansion and a case where an apparently similar expression changes a binding or result. Extend the sample as new operations appear. The measured counts apply to the sampled contexts only.

Track [Aiv source, manifests and infrastructure](tour.md#inventory) separately. Keep the [parenthesis probes](Aiv-tour.html#tour-syntax-review) and [annotation cases](Aiv-tour.html#tour-explicit-parameters) reproducible when testing a change of the grammar.

**0.2.0 distribution.** [Component selection](external.md#prepare-a-project) avoids installing the full library set. Compare cold download bytes, advisory traffic, warm verification and final executable size separately. Before separating Rust features, verify that compiler identities distinguish different capabilities and retain all policy checks. The optional [JavaScript backend](../../backends/javascript/README.md) has a distinct [compiler identity](../../tools/cli/tests/kit_sources.rs).

**Shared UI experiment.** [Savia](savia.md) drives three presenters. [Aiv UI 0.1.0](ui.md) extracts the contract and adds shared components and styles. The [moving selector](ui.md#replay-a-moving-control) now checks retained identity, stale presses, DOM focus and final frame equivalence. Prisma demonstrates a responsive web layout, native pixels and an optional 3D presentation of the same layers. Next, carry one editable field through keyboard focus, composition, reordering and restoration on both targets. Require native accessibility semantics, diagnostics that locate failed rules, and bounded memory and redraw cost over long sessions. Measure complete edits before claiming lower authoring cost.

Keep the [activation checks](ui.md#check-activation) when adding text input. Test a focused field that loses all visible area during composition and receives an older reply before it returns. A [covered control](ui.md#covered-controls) is now retired for the pointer and the keyboard. The next step is a [modal layer](ui.md#next-step-a-modal-layer) for dialogs, once the owner has decided on it after the review. A build that refuses [a control that nobody can reach](ideas.md#a-control-that-nobody-can-reach) waits for a measurement. The [reply replay](ui.md#two-owners-with-identical-local-tickets) now covers edits during a pending request, two concurrent editors, discarded queues and late deliveries in memory. Before generalizing it, check whether a real transport retires the old route and prevents delivery into a replacement after reconnecting.

**Dev.34.** The compiler [reports a change in emitted guard behavior](evidence.md#literal-emission-and-string-guards) to the record policy. The first release check uses the same source with two Kits, a fresh command, a stored receipt and a matching storage layout. Extend this test when another compiler correction can change a decision. A general proof that two releases have equivalent behavior remains open.

**Dev.33.** [Byte length](reference.md#measure-text) lets application rules check explicit input limits. Require equivalence on multi-byte inputs and recovery after repeated refusals before accepting a new runtime target. The [contention trial](evidence.md#project-contention) compares creation under a shared quota with independent projects. The host [groups current reads](records.md#read-a-batch) without changing the rule. Next measure time waiting for a project lock separately from time waiting for a database connection. Include a cold project while another project retries. Require recovery and a bounded memory measurement before widening the read window.

**Dev.32.** The compiler [derives a weighted limit](records.md#count-records-or-units) using the final accepted values, and [reports simple author requirements](records.md#discover-who-can-act). Test the next proposed invariant against concurrent requests, partial failure and exact retries. Independent limits for several pools, overlapping time ranges and converting a populated count-only namespace remain open.

**Dev.31.** [Record operations](records.md) introduce context-bound decisions, parent-scoped batches and additive readers. The [scale trial](evidence.md#record-commands) checks the number of rows touched by one edit. Evaluate support for independent child edits only if a design preserves the archive, quota, replay and activation tests. Preserve the separate document placement contract.

**Dev.30.** [Verified network connections](transport.md) support address changes for the same database. Recovery still depends on the network and primary.

**Dev.27.** [Related lists](related.md) cover atomic changes across resource types within one aggregate. [Independent documents](documents.md) separate revisions when votes can stay local. An editor can change a sibling document while the first is locked. [Room updates](collaboration.md) share the same grant and revision boundary. These are opt-in profiles of the existing service contract.

**Dev.28.** A [reversible split](repartition.md) preserves the source and its receipts while deriving a fresh set of documents, catalogs and incoming links. [Page proofs](indexes.md) bound the frame data required to verify indexed revisions. [Placement](shards.md) distributes new projects across a fixed set of PostgreSQL primaries. See [measurements](evidence.md#document-pages-and-placement) for the controls and operating limits.

**Dev.29.** An opt-in [online controller](rebalance.md) moves existing projects and resumes interrupted transfers. It uses the approved directory to balance project counts across a fixed primary set. [The crash trial](evidence.md#online-project-moves) checks acknowledged writes, old receipts and availability by owner.

**Dev.30.** [Database transport](transport.md) separates PostgreSQL identity and trust from the public listener. Validate a move to a new address under the same certified name, in addition to loopback recovery.

**Next storage experiment.** Bound the bytes read per move without exposing project membership to SQL. Compare the full scan with a sealed per-project inventory. Include deleted records, a very large project, unequal write rates, multiple network delays and a primary restart during catch-up. Require evidence before adding automatic load-based weights, a change to the primary set or a replica promotion protocol. A separate open question is which edits can safely be reassembled after a split.

**Dev.26.** The compiler derives the two fixed transaction parameter types. The [task template](starter.md) states the allowed change and compares the entire resulting record. A [schema extension test](../../tools/cli/tests/task_update.rs) distinguishes this rule from a list of checks that silently becomes incomplete.

**0.2.0 query generation.** The [manifest selection](web.md#generate-the-query-record) fixes each query's fields. The compiler supplies their nominal types. [Two controls](evidence.md#generating-query-records) keep the same signatures, grants and OpenAPI. A field added to the stored record stays out of existing top-level selections. A compatible type change requires a new directory policy.

**0.2.0 read approvals.** [Role lists](access.md#group-approved-reads-by-role) expand to the existing `access.read` map. [Four comparisons](evidence.md#grouping-read-approvals) cover ordinary services and both collection revision models. SQL exposure stays separate. A single exposed field costs more with lists. Preserve the map for existing contracts and reassess on independent author trials.

**Next generation experiment.** Both collection examples repeat eight capacities and seven editor write declarations. First measure a Kit expansion of explicitly enumerated collections that share a capacity and a writer. Keep the existing manifest and host as controls.

1. Freeze every list name, capacity, writer, read role, reference, document root, room and placement. Keep an owner-only list and a second capacity in the controls. Never infer membership or edit rights from a read list, a room or a domain type.
2. Compare the full input, diagnostics and repairs on both encoders. Require identical storage, grant identities, OpenAPI and worker output. Add a new list, duplicate a name and separate a child from its root. Refuse ambiguous membership and require new approval for any new editor write.
3. Replay authorized edits, hidden references, denied retries and revocation on both revision models. Retain the current form if the complete input fails to shrink or an approval becomes harder to audit.

**Dev.24.** The [starter](starter.md) removes the application-specific setup script. The operator still chooses the deployment policy, identity source and storage credentials. A local demo uses a temporary database with synthetic identities and grants.

**Dev.25.** [Private collections](owned.md) cover bounded creation, concurrent allocation, retries, revocation and listing for preauthorized owners. Separate [BEAM adapters](external.md) cover two pinned libraries in console programs. General Hex import and external code in protected operations remain outside the boundary.

**Next acceptance tests.** Verify changes spanning two independent resources when a shared aggregate would exceed the size budget. Keep rollback and old receipts valid through a schema change. Before widening the adapter catalog, require an independently maintained test of each boundary, authenticated dependency metadata for the full selected graph and a policy for deployed artifacts after a new advisory.

## 0.1 Working compiler

The local baseline now includes packaging with names that overlap OTP and a strict compiler library lint run. These preserve the build while work on later milestones proceeds. Assess any performance improvement with equivalent workloads before claiming it.

The [first snapshot](releases.json) records 30 tests for version 0.1.0. The compiler checked module boundaries, types and effects and generated code for BEAM. Keep running a [valid program](../../examples/hello/src/main.aivl) and checking that the [forbidden operation](../../examples/rejected/src/main.aivl) fails before execution.

The [original experiment](results.md) found two programs with the same permissions that reported different outcomes after a denial. This is why later acceptance checks compare stored state and receipts as well as replies.

## 0.2 Authority and acceptance

**0.2.0.** The [operator](independent.md) freezes the service, evaluator and approved policy before the custodian opens the cases. A separate [blind change](../../bench/acceptance-020/README.md) tests the new refusal and its exception. Compare the signed observation and two controls in the [release record](release.md).

**Dev.20 checkpoint.** [Invariants](reference.md#generate-a-finite-decision) supplied by a separate file can now block both a new rule and an exact edit that carries an old mistake forward. The preview counts distinct protected rows and shows one gap. The next step is an independently retained policy and oracle with authority over release. Matching a self-authored file cannot establish that control.

**Dev.18 checkpoint.** [Operator evidence](evidence.md#collect-a-record) records strict declarations, compiler checks, intended storage and optional live probes. A previously retained ticket can block drift before a live check. The next control must bind an independent acceptance result to the artifact actually served. Keep target identity, collection gaps and human review separate.

**Dev.17 checkpoint.** The observer can remove one membership and restore it during a case. [Directory checks](access.md#verify-the-local-directory) make a stale local copy observable to the service login. The independent trial still requires a separate evaluator and a frozen requirement. Monitoring other hosts and retaining access review records remain operator responsibilities.

**Dev.16 checkpoint.** The local revocation order is exercised on PostgreSQL 19, including independently running hosts and both lock orders. [The observer](evidence.md#testing-the-observer) caught a deliberately missing check only after adding a third case. Retain the independent product acceptance gate and repeat the experiment on an unseen change.

**Dev.16 evidence.** `just acceptance` compares [declared changes to observed behavior](evidence.md#checking-the-reported-change). The queue exercise passes the same typed operation through four executables and reveals an obsolete rule despite a fresh ticket. The next requirement is to protect the evaluator and bind release to the artifact that passed on independent cases. A public regression test cannot meet that criterion on its own.

The [approval comparison](evidence.md#checking-both-directions-of-an-approval-change) now looks in both directions. Its finite reference covers 520 voting policies. An email comparison also identifies new collection and changes of purpose. Future work must check the actual identity provider, storage and release path against those declarations.

The [source fingerprint](reference.md#which-kit-issued-a-ticket) detects a change of Kit inputs under the same package version. An independent release path must still identify the exact compiler, deployed program and approving authority. The compiler cannot attest to its own trustworthiness.

**Decision.** Keep the application vote pure. A trusted host owns the proposed record, the live authorization check and the write. [Nominal resources](../../tools/cli/tests/resources.rs) distinguish stores. A [protected access contract](../../tools/cli/src/access.rs) binds the publication field and read roles to a typed record. SQL visibility requires its own approval. The separate [protected email entry](../../tools/cli/tests/privacy.rs) restricts how a stored address can be released. General information flow after arbitrary decryption remains open.

The original [publication requirements](specification.md) still govern the test.

| Requirement | Evidence in the current design | Scope and limitations |
|---|---|---|
| PUB-01 · Current approvals | The [host](../../packages/server/access.hrl) checks the revision, intersects distinct reviewers with active editors and excludes both the stored author and the current owner. The [HTTP tests](../../tools/cli/tests/access_postgres.rs) cover transfer, staged file changes and both orders of [local activation](access.md#activate-a-directory) against a transaction. | [Online issuance](issuer.md) orders revocation against transactions on one primary. Identity proofing is the operator’s responsibility. |
| PUB-02 · One publication | The host derives the published value from the stored draft. Only the same currently authorized subject can replay a receipt, including after a quorum change. [Independent observations](../../tools/cli/tests/intent.rs) distinguish replay from another write. | [Race two editors](publication.md) on independent listeners sharing a primary, including both policy orders and a lost reply. Recovery still requires a valid identity. |
| PUB-03 · Recoverable work | The authenticated commit is itself the source of [pending work](dispatch.md). A later scan can recover it. | [Per-follower delivery](followers.md) covers durable in-app notices, opt-out and replay. Reading the notice and external channels are separate. |

**Exit test.** Put the issuer, approved policy and acceptance cases outside the author's write access. Reject omitted writes, a substituted target, widened authority and false success after denial. Accept equivalent policy representations within the declared comparison. If a valid receipt and the observed history disagree, stop delivery and preserve the discrepancy for review.

## 0.3 Autonomous changes

### Proposed dev.3 sequence

Use one application for these trials. Freeze the manifest, projections, trusted identity source, types, independent Aiv tests and author budget before each change. The 0.3 exit test below remains open.

1. **Make diagnostics actionable.** On a broken project, identify the failing location, expected contract and next valid action. Let the agent select and apply one prechecked repair in a single step. Change the source or contract between preview and selection and require rejection without writes.
2. **Check the agent's business rule.** Test an allowed action and its refusal under a different actor using independent cases. Remove or invert the ownership check and require the tests to catch both errors. Preserve existing grants and reject any new disclosure outside the approved projection.
3. **Render a collection on the server in Aiv.** With JavaScript disabled, page through 21 authorized records in groups of 20 and 1. Check for omissions, duplicates and hidden records. Enforce authorization on the server for reads and edits. Reject forged writes with missing or invalid CSRF tokens. Verify a saved edit in PostgreSQL after restart.
4. **Reconnect two writers.** Verify live updates without reloading. Edit text offline while the other writer replaces a picture online. Require both changes to survive reconnection in both browsers. Then edit the same field on both sides and require explicit conflict resolution. Repeat with optional local CSS and verify the same behavior without it.

**State on 22 December 2026.** Steps 1 to 3 are built and released in 0.3.0-dev.3. Each was checked by replay and by reviewers in separate sessions. None was tried with a fresh author, so the cost per accepted delivery is not measured. Step 1 is `aivk repair`. Step 2 is `aivk check-rule`. It still needs a trial where one author writes the rule and another writes the cases. Against an approved project every difference now needs a case. A project without one still gets variants for the actor comparison only. Step 3 is `[web.ui] row`. Step 4 is not started. Outbound calls and `aivk reading` merged with them. The [review record](escapes.md) keeps the 73 cases found on the way and proposes what could prevent each pattern.

**Later.** Share control definitions with a native client only after the same inputs produce equivalent actions, validation and accessible labels on both targets.

**Measure each step.** Divide total trial cost, including failed attempts, by independently accepted deliveries. Report zero acceptances explicitly. Separate source tokens, guidance, repairs, verification and elapsed time. Keep fresh author trials separate from replays.

#### Experimental imports across web frameworks

Study components from any web framework or standard JavaScript against one framework-independent typed contract. Aiv should render the HTML on the server and ship only the behavior and assets the page needs. Keep npm optional. Reject an import explicitly if the contract cannot be preserved. The 0.3 goal is to test whether a bounded profile transfers across ecosystems. General compatibility is neither promised nor required for release.

Freeze the profile and acceptance cases before revealing a pinned component from a third ecosystem, Svelte. Derive behavior without package-specific rules. Compare keyboard actions, focus, accessible names, roles and states, ordered event traces and the submitted form field name and value with the original. Reaching the same state with an extra click must fail. Reject undeclared effects and require a fresh review after a version change.

Measure build time, dependencies and build downloads separately from bytes transferred to the browser. Report the incremental cost when the page already shares some of the code.

### Parallel service research

These proposals can run alongside the 0.3 trials. They add no release requirements. Use synthetic data and freeze the expected outcomes in independent Aiv tests.

#### Find projects and move a resource

Extend [key listing](collection.md) with typed filters to find aggregate roots such as projects. Restrict candidates and filter fields to what the caller may read. Vary hidden data and require identical results, ordering, counts and page boundaries.

A [batch of children](records.md#atomic-batches) belongs to one project. Try moving a resource between two projects and reserving the last destination slot atomically on one PostgreSQL primary. Lock both roots in key order and recheck each permission and expected revision. Race two moves, revoke one grant and inject failure after the first write in separate runs. Readers using one snapshot must see either the entire move or none of it. [Retry the whole transaction](https://www.postgresql.org/docs/current/mvcc-serialization-failure-handling.html) on serialization failure. If the reply is lost, replay the same request and require the original receipt without reserving twice.

#### Search encrypted text

Study full-text search separately from typed filters. Keep content encrypted at rest. On the trusted Aiv server, restrict candidates by access before decrypting only the fields the caller may read. Compare a scan with an ephemeral in-memory positional index partitioned by access scope and projection. Keep plaintext terms out of SQL and persistent storage. Use [GIN](https://www.postgresql.org/docs/current/textsearch-indexes.html) only as a separate plaintext reference. Never enable [`Exp`](access.md) implicitly.

Compare an optional [PostgreSQL extension](https://www.postgresql.org/docs/current/extend-extensions.html) with equivalent parameterized SQL for batch reads of opaque, versioned index pages. The extension would fetch encrypted pages. Only Aiv would decrypt and search them. Have Aiv verify coverage and freshness against authorized revisions and fall back to a scan on gaps or stale pages. Preserve the extension-free path for managed databases. Compare exact terms, phrases, prefixes, relevance, pagination and counts against the scan. After revocation or deletion, repeat with an old cursor and check for leaks. Measure accuracy, end-to-end p50, p95 and p99 latency, memory, update and rebuild costs before accepting a dependency.

#### Protect confidential fields and audit access

The [entity projection](storage.md#entity-projections) records `PII` and omits the value from SQL. The separate [protected email profile](storage.md#owner-only-email-replies) returns the address to its verified owner over a private pipe. Elsewhere, code can copy an [actor reference](records.md#actor-and-time) into a visible string.

Test a service that requires encryption, verified consent and a durable access record for each protected operation. Deny use, search and disclosure by default. Bind each authorization to the authenticated principal, operation, purpose, record and destination. An agent may propose the contract. Only an independent operator may activate it. Reject changes that weaken the classification without review, even when the SQL stays identical.

Log approvals and denials with the time, policy revision, purpose, field and opaque record reference. Identify the executing service and any principal it represents. Record the authenticated reader or mark the identity unknown if authentication fails. Omit values and search terms. Require a durable entry before the host decrypts and another before it releases data to a named channel. Record each attempt and its outcome separately. Delivery cannot establish that a person read the data. Give the history separate custody and revocable read permissions. Audit reads of the history itself.

Send a verification message to a synthetic owner through a fake mailer. Expect one delivery and a generic acknowledgement. Drop the mailer's reply and require an unknown outcome. In separate runs, revoke access after the host read or interrupt the audit write. Require zero deliveries in both.

Measure the ordinary path before and after the change on the same workload. Require unchanged database round trips and no reproducible regression in throughput or tail latency. On the protected path, measure the cost of each safeguard separately. Accept only unavoidable overhead tied to a required guarantee.

#### Limit exposure after a compromise

Deny access by default for people, agents and services. Run isolated trials with synthetic records. Give each actor only the permissions needed for one operation.

- **Account or session.** A stolen session may still exercise valid grants. Require independent confirmation for sensitive releases. Check that another account's records stay private and that revocation blocks the next request.
- **Database.** Test direct SQL, a restored backup and a [superuser exempt from row policies](https://www.postgresql.org/docs/current/ddl-rowsecurity.html). Keep keys outside PostgreSQL and exclude plaintext copies from tables and indexes. Record visible metadata, including sizes and revisions.
- **Independent evidence.** Aiv alone cannot observe direct SQL or reads of a stolen copy. Correlate independent database access, export and key use records by opaque IDs. Exclude values and query text. Restore an older backup and require [external checkpoints](storage.md#generated-postgresql-policies-and-audit) to reveal the rollback before reopening access.
- **Application server.** [Today a host holding the key can read the record](access.md#limits-of-trust). Test a separate service that holds the keys, independently verifies a short-lived, revocable grant for the exact operation, record and destination, and delivers directly to the approved channel. Require a compromised application to receive only an acknowledgement and have no authority over audit history. Compromise of the key service or recipient remains a risk.

#### Resolve an uncertain payment

**Capability.** A service outside our control can fail to answer. The program must keep that outcome apart from a confirmed failure and decide what it means. The payment below is one example of it. [Outbound calls](outbound.md) build the general part: a call returns `Answered`, `Refused`, `Unsent` or `Unknown`, the compiler keeps `Unknown` visible, and a delivery is sent once. During a delivery the program's operations run in [a process without the credentials](outbound.md#keep-the-program-away-from-the-credentials). Next, check the modules of that process against a short list of permitted calls before they load, and attack the check with the [three probes](escapes.md#three-probes-that-need-no-model). Inbound events, duplicates out of order and key expiry are still open.

Persist the payment intent and bind a stable idempotency key to its exact payload. Call the provider outside the transaction. Drop the reply after a successful charge. Record the outcome as unknown, distinct from a confirmed failure. Reconcile through an authenticated lookup or verified webhooks. Deliver duplicate events out of order. Require the host to deduplicate them and preserve confirmed outcomes. Verify a single charge. Escalate unresolved payments for review if the key expires or the [provider’s retry guarantees](https://docs.stripe.com/error-low-level) are insufficient.

#### Restrict outbound HTTPS

Test typed clients separately from the [inbound HTTP server](web.md) and [local dispatch](dispatch.md). Deny outbound traffic by default. Allow only [approved destinations](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html), methods and request templates. Check resolved addresses, validate TLS certificates and hostnames, and refuse redirects. Inject secrets in the host outside model inputs and outputs. Bound time and response size. Use a local test double to verify typed errors and prevent [blind retries of writes](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2).

`aivk check` now compares the declaration with [recorded provider replies](outbound.md#compare-the-declaration-with-recorded-replies) before anything is deployed. [Every command that reads the project](outbound.md#one-verdict-for-every-command) refuses a tree whose samples fail, and a declared field needs a sample that fills it. The manifest states each approved sample file, and the report names the calls without a sample. Still open: require a sample for every declared call and status, and try N104 with a fresh author.

**Combined trial.** Find a project by text, commit the move and payment intent together, then lose the payment reply. Restart and reconcile through the test double. Check one reservation, one receipt and one charge in the [0.5 recovery](#0-5-concurrency-and-recovery) and [0.6 adapter](#0-6-adapters-and-deployment) trials.

### Existing evidence and open experiments

**SSR layout.** Compare the [two compatibility targets](ssr.md#adapt-a-form-to-its-container) on the same single-record form. Require a usable edit at narrow widths with scripts and container queries disabled. Record browser versions and repeat the [upgrade checks](ssr.md#review-each-kit-upgrade) when the Kit changes its layout rules. Collection paging and picture updates remain separate exit tests.

**Open grammar trial.** The [one syntax](reference.md#functions-and-decisions) replaced four editions without a fresh author. Give the same hidden edits to authors who use this Kit and to authors who use [dev.3](https://github.com/adnumaro/aivlang/releases/tag/v0.3.0-dev.3) with edition 4. Keep the project, author model, reviewer and behavioral oracle fixed apart from the required spellings. Track the first attempt, repair count, input and output tokens and authority violations separately. The [five source examples](../../bench/edition5/printpipe.md) of an earlier candidate with sigils total 112 tokens in each edition. Each word that replaces a sigil costs the same or one token less. If authors do worse, change the syntax that failed. There is no older one to go back to.

Evaluate [pipe templates](reference.md#pipe-templates) separately. Include typed integer suffixes, reordered inputs with visible effects, tuple paths and literal data from worker requests. Compare the first submission, time to repair and semantic errors against an executable baseline. A shorter source example alone cannot establish a reduction in model cost.

The [HTTPS editor](ssr.md#edit-together) reconciles separate fields on save. Two writers can compare the original, local and stored values before resolving an overlap. The [live test](../../tools/cli/tests/access_postgres/ssr.rs) checks revocation and verifies the committed record after restart. The [0.3.0-dev.2 browser trial](../../bench/live/README.md) adds live updates, cursor positions, opt-in autosave, a disconnected writer, draft recovery and two-browser convergence after review. Use the same acceptance path for a separate implementation and collect independent author costs before comparing languages.

**0.3.0-dev.1.** The [two-stage trial](../../bench/revision/README.md) checked 810 initial decisions and 2,430 revised decisions against an independent Aiv oracle. An explicit handoff gave a second author context the first submission. The next trial should carry one unseen change from the request through the running service and independent acceptance. The [0.2.0 evidence](release.md) remains pinned to the original build.

The [permission checks](advice.md#keep-a-quorum-change-in-scope) distinguish five proposals with identical voting behavior. Separately, `just publication-check` changes the [approval threshold](publication.md) from two to three and back, revokes and restores publishing rights and checks [each inbox after reconnect](followers.md#reconnect-two-senders-for-three-chapters). These are service regressions with known fixtures.

**Finite results.** A Boolean summary can miss a change between two different outcomes on the same side of a decision. For an operation returning a closed enum, try generating a test-only equality check against each constructor, then compare the two revisions with `witness`. Keep this check outside the shipped application. Compare the number of cases, changed inputs and author cost with a direct result comparison. The existing limit of 256 combinations applies to the complete test signature. Require an independent specification to decide which changes are correct.

**Dev.23 checkpoint.** [The compiler and the generator](reference.md#functions-and-decisions) share one spelling. A scoped edit can switch between expressions, matches and decisions without the agent reproducing the header or choosing indentation after it. Next, compare unseen tasks with fixed models, contracts and semantics. Record first-pass failures, P007 repairs and all input and output tokens. A source-token improvement alone cannot justify a new spelling.

**Open experiment.** [Six missing transformations](evidence.md#can-a-shorter-chain-hide-a-missing-step) survived ordinary String typing. Try generating ordered type obligations from an independently approved sequence. Test omissions, reordering, duplicated steps and an implementation that returns its input unchanged. A compiler cannot infer the need for a transformation from a candidate that omitted it.

The [parcel author](../../bench/web/README.md) needed six repairs to deliver a second small application. The [two-module form](web.md#start-with-two-modules) derives the entry, exports, imports and route targets. Types determine the codecs. Test generalization across independently specified domains and measure total cost. Keep the credential source, permitted fields and permitted writes explicit. Never infer a permission from the implementation that requests it.

**Dev.20 checkpoint.** The [generator](reference.md#generate-an-exact-change) accepts a policy or a reviewed change. It reproduced 256 gallery decisions without a model writing the function. Updating a nominal domain forces review of generated patterns. The [cost comparison](evidence.md#decisions-without-an-author-body) still charges for the input specification. Test new product requests where the cost of obtaining those decisions is observable.

**Dev.19 checkpoint.** [Exact decision changes](reference.md#authorize-one-exact-change) catch a one-row substitution even when the number of additions is correct. The [five-input experiment](evidence.md#what-an-approved-change-can-miss) also preserves eight inherited errors until a second reference checks the whole rule. Next test an independently authored invariant and a new requested change on the same operation.

**Dev.18 experiment.** [Decision witnesses](reference.md#compare-a-boolean-decision) compare actual compiled pure functions across the complete domain of up to eight Boolean inputs. Next, require a separately controlled list of the exact authorized changes. Reject any missing or unexpected decision even if the total number of changes matches.

**First measurement tools.** Compare [compiled decisions](evidence.md#comparing-actual-votes) in both directions. Use [the review observer](../../bench/observer/README.md) to freeze an executable before revealing case bytes. Four public cases calibrate the runner. Before scoring a change, require a witness that distinguishes the old implementation or a deliberate omission from the intended behavior. The next trial needs a new requirement, an independent observer and a separate disclosure process. Score the first submission before repairs. Classify disagreements about the requirement separately.

**Current experiment.** Distinguish an empty title from a whitespace-only title before writing a rule. The [independent cases](evidence.md#what-counts-as-text) found 16 disagreements in 36 combinations with the default rule. Explicitly rejecting blank values in both fields closed those cases. The [field comparison](advice.md#distinguish-two-policies) also separates the quorum from newly disclosed information. The exit test still needs external cases and a running deployment. An earlier writer can retain the old vote during a rollout.

**Decision.** Generate only what a reviewed requirement determines. The [review example](../../examples/review/product.toml) separates prose from explicit product choices. Before application code exists, `aivk advise` can report questionable account linking, password handling, email exposure or voting rules with a concrete case and a suggested action. These [checks](../../tools/cli/tests/advice.rs) examine declarations. They cannot certify an identity provider, password service or live deployment.

[Derivation](../../tools/cli/src/derive.rs) supports one document profile and a narrow English or Spanish quorum change. It previews the changed decision, binds the approved revision and checks the resulting files for drift. The executable change from two to three approvals preserves the earlier receipt. A digest alone cannot establish that an independent reviewer approved the interpretation.

Try the preview after `just build`. These commands require no database and write no service files. With two independent current approvals, a fresh publication changes from allowed to denied.

```sh
bin/aivk advise examples/review --strict --json
bin/aivk derive examples/review --change "Require 3 approvals."
```

For an existing operation, use `discover` to find authorized calls, `teach` for missing syntax and `ticket` for a scoped edit. The [impact experiment](impact.md) selected every function with an observed change among 32 candidate signatures in four finite comparisons. It also selected an unreachable case. Keep full verification even when the reading list shrinks. A changed policy requires broader review. Work on a partly broken tree and reliable explanations of missing context remain open.

**Exit test.** Give an agent a new requirement followed by an unannounced change, including the quorum revision and a response to a reopened view. Require a plan, checked implementation, tests, formatted artifact and a report connecting each requirement to an observation. A business clarification is allowed. A manual code repair disqualifies the run. A confidently generated service that contradicts the prose must fail independent acceptance.

### Ideas beyond the roadmap

The [ideas chapter](ideas.md) collects experiments that move away from objects and functions as the unit of a program. The first one [keeps every reading of a request alive](ideas.md#keep-every-reading-alive) and acts where they agree. It adds no release requirement. Run `just readings-check` at [its tag](../../bench/README.md#replay-an-old-trial) to replay its prototype. `aivk reading` now [issues the task, checks each reply and compares them](ideas.md#read-a-request-before-implementing-it) without a model. Its value for an author is not measured.

### The Kit directs the agent

**Direction.** Aiv is a programming language that works directly with an agent through its Kit and compiler. Starting from an operator's requirements, they tell the agent what to implement and check what it delivers. The aim is to keep data secure and traceable and to verify the agreed contracts.

Today the steps that make a change safe live in each agent's own instructions. An agent can skip a step and nobody sees it. This line moves those steps into the Kit. The Kit issues each instruction when it applies and checks the reply. It applies principles 2 and 3 of the [design principles](principles.md). It adds no release requirement. No part of it has been measured.

The Kit already issues [one ticket per operation and checks the replies together](../../README.md#try-one-scoped-change). Study three kinds of ticket.

1. **Implement.** Name the operation, its contract and what the author may change. After a failed check or attack, issue the next ticket with the failing case, the outstanding obligation and the permitted change.
2. **Attack.** Derive attacks from the approved contract and run them against a disposable service. Act as another person. Read a field without a grant. Retry a request with different content. Refer to another project. Write from two clients at once. Use an instance that kept the previous rule. For a risk that the Kit cannot check deterministically, issue a ticket to an agent in a separate session that did not write the code. Name the points to probe. Supply credentials that work only on the disposable service.
3. **Explain.** List the facts of a change from the checked program: who can now do what, which fields each role can read and which protected values become visible. Let an agent write the report in the operator's language. Reject a report that omits a required fact or adds a claim that no fact supports.

Keep every deterministic check in the Kit. Use an agent only for the remainder. Turn each finding of an agent into a fixed Kit case. Accept a finding only as a request that the Kit can replay, with the expected and the observed result. Record an attack without findings as the attempts made, never as proof of safety. Keep record values out of every ticket, so that text found in data cannot reach an agent as an instruction. Only the Kit marks a change complete. Record the tickets, the accepted replies and the attacks in a form that the author cannot write. Build the operator's report from that record.

**Evidence so far.** On 22 December 2026 reviewers in separate sessions found 16 defects in five branches whose own tests passed. The [review record](escapes.md) sorts them into five patterns. Each one is a fixed input under [`bench/escapes`](../../bench/escapes/README.md) that any Kit can replay. Three moves that need no model found most of them by hand: say it another way, give it nothing, take away what it guards. They are a candidate for the deterministic half of the attack ticket.

**Limit.** An attack compares the service with its contract. It cannot show that the contract is the right one. The report exists so that the operator can see a wrong grant. A person still decides what the product should do. An attacker that shares code with the generator can share its blind spots. Let the attacker read only the published contract and use the public interface.

**Test.** Use one small application. Before the run, plant known defects in the host and in the contract: a skipped permission check, a disclosed field, an accepted client key and a grant to the wrong role. Count the planted defects that the Kit finds and the ones that the agent finds, separately. Give the report to a reader who is not an engineer and count the wrong grants that the reader identifies. Run a control in which the same agent follows only its own instructions on the same host. Include the attack and report sessions in the cost per accepted delivery. If the control finds as many planted defects for less, keep these steps outside the Kit.

## 0.4 Types and lifetimes

**Dev.20 checkpoint.** The [dispatcher](dispatch.md#transfer-and-recovery-under-load) now distinguishes a committed delivery, an existing matching receipt and a lost grant across real processes. This is a runtime guarantee for a particular resource. Before extending the local checker, test whether an operation contract can generate the same obligations for a second resource with different cancellation rules.

**Dev.19 checkpoint.** [Direct local moves](protocol.md#move-a-handle) now work with live loans and requests. The compiler rejects references hidden inside guarded containers and values exported through a nested final binding. Future delegation needs proof that every path in the callee consumes exactly the transferred authority.

**Decision.** Keep [single-use votes and view requests](protocol.md) optional. The local checker rejects a second vote, a borrowed handle escaping through a closure and an old request applied to a reopened view. Correct cancellations and matched replies run on BEAM. A named callback now appears on the operation card without satisfying a requirement to call it directly.

The original [controls](../../tools/cli/tests/protocol.rs) exposed two safe patterns the checker rejected. Dev.19 admits the local move. Delegating a final vote is still excluded. In one debug run the direct vote grew from 60 to 69 source tokens and the median check from 10.16 to 13.83 ms. A supplied current generation still needs a trustworthy owner.

**Exit test.** Repeat valid and invalid transfers on unseen code. Apply a delayed reply already waiting when the view closed. Require the current owner to check freshness at application time. Expand the type system only when a measured reduction in escaped errors warrants the added rejections, compilation time and author effort.

## 0.5 Concurrency and recovery

**Dev.20 checkpoint.** [Four overlapping batches](dispatch.md#transfer-and-recovery-under-load) exercised repeated loss, concurrent producers, ownership transfer, queue age and memory sampling. Scanning prior history remains a cost. Compare an incremental scan with the full authenticated replay after late commits, cancellation, restoration and concurrent key changes. A simple maximum identifier could skip a late commit.

**Dev.18 experiment.** [Inbox inspection](dispatch.md#inspect-without-delivery) checks actual ownership and delivery pairs. It identifies exhausted jobs, expired leases and retries without making progress on behalf of a worker. Queue age and behavior under sustained contention still need measurement.

**Decision.** Use monitored BEAM workers with bounded admission, expiring leases and a retry limit. The [dispatcher tests](../../tools/cli/tests/dispatch.rs) interrupt workers before and after the local inbox commit, force reassignment and reject late acknowledgements. Two dispatchers produced 128 distinct inbox rows for 128 eligible commits in one run. The ownership trail survives process loss.

The [dispatcher](dispatch.md) runs in batches and scans the entire source history. Persistent history grows. A recipient outside the database needs its own duplicate handling. The current scheduler exercises selected interleavings. General typed actor messaging and supervision remain open.

**Exit test.** Reproduce failures on both sides of publication and delivery. Explain every pending, completed and exhausted job from durable evidence. Under continuous load, measure backlog, age of the oldest job, retries, memory and recovery time. Any lost obligation, second publication or unauthorized completion blocks expansion. Replace the full scan if it cannot keep up while preserving recovery after a crash.

## 0.6 Adapters and deployment

**Dev.22 checkpoint.** The [inventory change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) still requires the owner to supply every protected field on an update. A smaller request should name the operation, include the expected version and carry only the fields it can change. Bind the operation and its exact input to the authenticated receipt. Keep the existing host in charge of all unchanged values. Exercise collisions between an old replacement and a new command, including identical final states, and close alternate update paths before granting a narrower role.

**Dev.21 checkpoint.** The [task service](web.md) demonstrates one guarded record family, generated HTTP routing, typed query results and offline OpenAPI output. Compare the next two changes against [Phoenix routing](https://hexdocs.pm/phoenix/routing.html) and [Wisp on Mist](https://hexdocs.pm/wisp/wisp/wisp_mist.html) using the same product cases. Count the code and operational setup outside the language too.

1. Let an authorized editor finish a task without reading or resending its private fields. Start with a declared transition, a pure predicate, a host-owned copy and a receipt bound to the exact operation, actor, inputs and revision. Reject changes outside the one authorized field and verify replay through an upgrade. This needs a reviewed change to the stored intent.
2. The [collection route](collection.md) lists keys within one family. [HTTPS](transport.md) accepts a private deployment file. Add related resource families and test how joins, counts and cursors behave under revocation. Stress restart, concurrent writes and permission changes across instances. Deletion, secret provisioning, certificate renewal, monitoring and deployment failover remain separate work.

**Decision.** Continue pre-1.0 work on the existing BEAM and PostgreSQL boundary. Local authenticated HTTP, [mandatory encryption settings](../../tools/cli/tests/storage_policy.rs), [key and cipher changes](../../tools/cli/tests/access_postgres.rs) and [transport measurements](../../bench/postgres/combined.json) cover parts of this milestone. A [logical restore](../../bench/postgres/restore.sh) recovered a receipt in a second database on the same cluster. The [native experiment](native.md) covers a pure integer transfer. It does not establish an application speedup.

**Exit test.** Change a provider or storage format while old and new clients overlap. Preserve each guarantee or block rollout with a specific incompatibility. Rehearse independent restoration of keys, identities, source and inbox together. Exercise interrupted migration, rollback and cluster failover. Test non-local clients with authenticated transport and bounded revocation. Measure latency percentiles, memory, copying, blocking, cancellation and tracing against a matched reference. Keep native calls isolated until equivalent checks hold across their boundary.

## Later 0.x work

Version the language specification, format compatibility rules, dependency resolution, diagnostics and reproducible packages. A new request and an update to an existing application must each survive independent review, authorized deployment, observation and recovery. An incompatible request should surface the product decision it requires before any write. Stable distribution remains a future decision.

## What would change the investment

Two local trials used synthetic data for a small bilingual publication service and a larger graph editor. Both exercised versioned publication and authorization. The graph trial also highlighted the cost of translating nested variants into the narrower [storage types](../../tools/cli/tests/typed_records.rs). The trial applications are outside this repository. Treat these observations as design feedback until independently reproducible application tests cover the same workflows.

The [earlier author data](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/results.json) show why a smaller prompt is insufficient. On one sorter, a type query led to two correct Aiv edits in three attempts. A complete inventory led to three. Go with equivalent helpers also delivered three at lower visible token cost. These were small samples without complete provider billing.

1. Freeze a small service and a larger application with interacting rules. Protect independent cases and capture the agent's prediction before revealing the change. Compare Aiv with an established language using equivalent helpers and the same host. Include a control that isolates what the compiler adds.
2. Hold model, effort, authority, repair budget and workload constant within each comparison. Count failures, setup, lessons, tool traffic, billed usage and elapsed time per accepted delivery. Report zero deliveries explicitly. Record clarifications, unintended behavior, false rejections, operational incidents and time to recovery.
3. Set acceptance and cost limits before authoring. A critical escaped violation rules out the corresponding guarantee. Keep a language feature when it removes a required failure or lowers total delivery cost at matched quality. If a library and the same host do as well for less, move the mechanism there. Use the [research controls](innovation.md) to challenge that decision on new cases.

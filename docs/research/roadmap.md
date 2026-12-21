# Aiv roadmap

**Current development build · 0.3.0-dev.2 · Edition 4.** The [workspace version](../../Cargo.toml) identifies the compiler. The numbers below group the questions it has to answer. Each exit test applies to a declared profile. Evidence for one profile cannot establish a general guarantee.

[Review the 0.2 evidence](release.md) before starting a new [autonomous change](#0-3-autonomous-changes). The [workspace split](workspace.md) separates toolchain and application dependencies.

**The product test** is whether an agent can turn a requirement into an accepted change, explain the result and recover from failure without a person editing code. Product engineering decides what should happen and who may authorize it. The [design principles](principles.md) require the compiler to derive mechanical decisions and keep the agent's reading bounded whenever the contracts permit.

| Milestone | Evidence available | What still decides it |
|---|---|---|
| 0.1 | Working compiler and in-memory example | Preserve the baseline on every change |
| 0.2 | [Independent acceptance](independent.md) and guarded publication | Require the trusted pins and live results on every new candidate |
| 0.3 | A document service and verified generation for finite predicates | Complete an unseen request and a revision autonomously |
| 0.4 | Local protocol checks and executable controls | Justify the added cost and test freshness beyond one invocation |
| 0.5 | Recoverable delivery to a local inbox | Bound recovery and queue growth under sustained failures |
| 0.6 | Local HTTP, PostgreSQL, migration and restore experiments | Demonstrate a safe rollout and recovery across deployments |

## Independent web applications

**0.2.0 distribution.** [Component selection](external.md#prepare-a-project) avoids installing the full library set. Compare cold download bytes, advisory traffic, warm verification and final executable size separately. Before separating Rust features, verify that compiler identities distinguish different capabilities and retain all policy checks.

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

The [HTTPS editor](ssr.md#edit-together) reconciles separate fields on save. Two writers can compare the original, local and stored values before resolving an overlap. The [live test](../../tools/cli/tests/access_postgres/ssr.rs) checks revocation and verifies the committed record after restart. The [0.3.0-dev.2 browser trial](../../bench/live/README.md) adds live updates, cursor positions, opt-in autosave, a disconnected writer, draft recovery and two-browser convergence after review. Use the same acceptance path for a separate implementation and collect independent author costs before comparing languages.

**0.3.0-dev.1.** The [two-stage trial](../../bench/revision/README.md) checked 810 initial decisions and 2,430 revised decisions against an independent Aiv oracle. An explicit handoff gave a second author context the first submission. The next trial should carry one unseen change from the request through the running service and independent acceptance. The [0.2.0 evidence](release.md) remains pinned to the original build.

The [permission checks](advice.md#keep-a-quorum-change-in-scope) distinguish five proposals with identical voting behavior. Separately, `just publication-check` changes the [approval threshold](publication.md) from two to three and back, revokes and restores publishing rights and checks [each inbox after reconnect](followers.md#reconnect-two-senders-for-three-chapters). These are service regressions with known fixtures.

**Finite results.** A Boolean summary can miss a change between two different outcomes on the same side of a decision. For an operation returning a closed enum, try generating a test-only equality check against each constructor, then compare the two revisions with `witness`. Keep this check outside the shipped application. Compare the number of cases, changed inputs and author cost with a direct result comparison. The existing limit of 256 combinations applies to the complete test signature. Require an independent specification to decide which changes are correct.

**Dev.23 checkpoint.** [The compiler and the generator](reference.md#functions-and-decisions) share a project-wide edition. A scoped edit can switch between expressions, matches and decisions without the agent reproducing the header or choosing indentation after it. Next, compare unseen tasks with fixed models, contracts and semantics. Record first-pass failures, P007 repairs and all input and output tokens. A source-token improvement alone cannot justify a new spelling.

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

### The Kit directs the agent

**Direction.** Aiv is a programming language that works directly with an agent through its Kit and compiler. Starting from an operator's requirements, they tell the agent what to implement and check what it delivers. The aim is to keep data secure and traceable and to verify the agreed contracts.

Today the steps that make a change safe live in each agent's own instructions. An agent can skip a step and nobody sees it. This line moves those steps into the Kit. The Kit issues each instruction when it applies and checks the reply. It applies principles 2 and 3 of the [design principles](principles.md). It adds no release requirement. No part of it has been measured.

The Kit already issues [one ticket per operation and checks the replies together](../../README.md#try-one-scoped-change). Study three kinds of ticket.

1. **Implement.** Name the operation, its contract and what the author may change. After a failed check or attack, issue the next ticket with the failing case, the outstanding obligation and the permitted change.
2. **Attack.** Derive attacks from the approved contract and run them against a disposable service. Act as another person. Read a field without a grant. Retry a request with different content. Refer to another project. Write from two clients at once. Use an instance that kept the previous rule. For a risk that the Kit cannot check deterministically, issue a ticket to an agent in a separate session that did not write the code. Name the points to probe. Supply credentials that work only on the disposable service.
3. **Explain.** List the facts of a change from the checked program: who can now do what, which fields each role can read and which protected values become visible. Let an agent write the report in the operator's language. Reject a report that omits a required fact or adds a claim that no fact supports.

Keep every deterministic check in the Kit. Use an agent only for the remainder. Turn each finding of an agent into a fixed Kit case. Accept a finding only as a request that the Kit can replay, with the expected and the observed result. Record an attack without findings as the attempts made, never as proof of safety. Keep record values out of every ticket, so that text found in data cannot reach an agent as an instruction. Only the Kit marks a change complete. Record the tickets, the accepted replies and the attacks in a form that the author cannot write. Build the operator's report from that record.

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

**Dev.22 checkpoint.** The [inventory change](../../bench/web/stock.md) still requires the owner to supply every protected field on an update. A smaller request should name the operation, include the expected version and carry only the fields it can change. Bind the operation and its exact input to the authenticated receipt. Keep the existing host in charge of all unchanged values. Exercise collisions between an old replacement and a new command, including identical final states, and close alternate update paths before granting a narrower role.

**Dev.21 checkpoint.** The [task service](web.md) demonstrates one guarded record family, generated HTTP routing, typed query results and offline OpenAPI output. Compare the next two changes against [Phoenix routing](https://hexdocs.pm/phoenix/routing.html) and [Wisp on Mist](https://hexdocs.pm/wisp/wisp/wisp_mist.html) using the same product cases. Count the code and operational setup outside the language too.

1. Let an authorized editor finish a task without reading or resending its private fields. Start with a declared transition, a pure predicate, a host-owned copy and a receipt bound to the exact operation, actor, inputs and revision. Reject changes outside the one authorized field and verify replay through an upgrade. This needs a reviewed change to the stored intent.
2. The [collection route](collection.md) lists keys within one family. [HTTPS](transport.md) accepts a private deployment file. Add related resource families and test how joins, counts and cursors behave under revocation. Stress restart, concurrent writes and permission changes across instances. Deletion, secret provisioning, certificate renewal, monitoring and deployment failover remain separate work.

**Decision.** Continue pre-1.0 work on the existing BEAM and PostgreSQL boundary. Local authenticated HTTP, [mandatory encryption settings](../../tools/cli/tests/storage_policy.rs), [key and cipher changes](../../tools/cli/tests/access_postgres.rs) and [transport measurements](../../bench/postgres/combined.json) cover parts of this milestone. A [logical restore](../../bench/postgres/restore.sh) recovered a receipt in a second database on the same cluster. The [native experiment](native.md) covers a pure integer transfer. It does not establish an application speedup.

**Exit test.** Change a provider or storage format while old and new clients overlap. Preserve each guarantee or block rollout with a specific incompatibility. Rehearse independent restoration of keys, identities, source and inbox together. Exercise interrupted migration, rollback and cluster failover. Test non-local clients with authenticated transport and bounded revocation. Measure latency percentiles, memory, copying, blocking, cancellation and tracing against a matched reference. Keep native calls isolated until equivalent checks hold across their boundary.

## Later 0.x work

Version the language specification, format compatibility rules, dependency resolution, diagnostics and reproducible packages. A new request and an update to an existing application must each survive independent review, authorized deployment, observation and recovery. An incompatible request should surface the product decision it requires before any write. Stable distribution remains a future decision.

## What would change the investment

Two local trials used synthetic data for a small bilingual publication service and a larger graph editor. Both exercised versioned publication and authorization. The graph trial also highlighted the cost of translating nested variants into the narrower [storage types](../../tools/cli/tests/typed_records.rs). The trial applications are outside this repository. Treat these observations as design feedback until independently reproducible application tests cover the same workflows.

The [earlier author data](../../bench/discovery/results.json) show why a smaller prompt is insufficient. On one sorter, a type query led to two correct Aiv edits in three attempts. A complete inventory led to three. Go with equivalent helpers also delivered three at lower visible token cost. These were small samples without complete provider billing.

1. Freeze a small service and a larger application with interacting rules. Protect independent cases and capture the agent's prediction before revealing the change. Compare Aiv with an established language using equivalent helpers and the same host. Include a control that isolates what the compiler adds.
2. Hold model, effort, authority, repair budget and workload constant within each comparison. Count failures, setup, lessons, tool traffic, billed usage and elapsed time per accepted delivery. Report zero deliveries explicitly. Record clarifications, unintended behavior, false rejections, operational incidents and time to recovery.
3. Set acceptance and cost limits before authoring. A critical escaped violation rules out the corresponding guarantee. Keep a language feature when it removes a required failure or lowers total delivery cost at matched quality. If a library and the same host do as well for less, move the mechanism there. Use the [research controls](innovation.md) to challenge that decision on new cases.

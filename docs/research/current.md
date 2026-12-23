# Aiv today

**0.3.0-dev.6 · 23 December 2026**

**New in this build** · The comparison with recorded replies has [limits of memory and time](outbound.md#limits-of-the-comparison). One recorded reply of 200 KB could take all the memory of a machine, in `aivk check` of dev.3, dev.4 and dev.5. Past a limit the answer is `N104`, and the script ends when the Kit ends. The Kit still reads a file of any size before that.

**New in 0.3.0-dev.5** · On ARM64 a pattern outside [one list of supported forms](arm64.md#supported-patterns) no longer answers. A literal is refused at build time and a computed one stops the program. A rule computes with [the same Float](arm64.md#the-float-of-a-rule) on OTP and on ARM64. On OTP `matches` accepts long texts that it used to refuse, within [16 MB for one match](arm64.md#where-otp-gives-up), and `!=` is the opposite of `==` for every number.

**New in 0.3.0-dev.4** · Every point of an Aiv UI view has [one owner or none](ui.md#covered-controls). A press, Tab and Enter reach a control only where nothing else is over it and no other control shares the point. The shared layout decides it from boxes, fills and order, for the browser and for Linux ARM64, and `layout.faults` tells the author which controls own nothing and why. In Chromium the [painted pixel](ui.md#the-painted-pixel) must show the same control, which fixes two wrong presses of `v0.3.0-dev.3`.

**New in 0.3.0-dev.3** · [Server-rendered forms](ssr.md#adapt-a-form-to-its-container) can place adjacent short controls side by side when space permits. The default `baseline` layout needs no manifest change. Choose `modern` for additional container queries.

`aivk repair` prints each diagnostic of a failing project with its contract and [prechecked repairs](reference.md#repair-a-failing-project), and applies one on request. [`aivk check-rule`](records.md#check-the-rule-with-independent-cases) runs cases written by somebody other than the author and fails if they would miss a removed or inverted actor check, or any difference from the approved rule. A service can [list records across pages](ssr.md#list-records-across-pages) with plain links. A program can [call an approved external service](outbound.md) and must give `Unknown` its own row. During a delivery its operations run in a process that starts without the credential, the keys and the connections. [`aivk reading`](ideas.md#read-a-request-before-implementing-it) compares several replies to one vague request and reports each decision that the request left open. None of the five was tried with a fresh author. The [review record](escapes.md) lists what review found in them before they merged and what is still open.

Keep recorded provider replies in `samples/DESTINATION.toml` and `aivk check` [compares them with the outbound declaration](outbound.md#compare-the-declaration-with-recorded-replies). A sample that lands on another outcome than the one stated fails with N104, which names the call, the sample and the first place that disagrees. The manifest states the approved file, so a sample cannot be edited or removed unnoticed. An operator reviews a new one with `aivk inspect --samples`. The verdict comes from the host's own client, which reads each sample as the bytes of a response. A declared field that no sample fills fails too. [Every command that reads the project](outbound.md#one-verdict-for-every-command) refuses such a tree, and nothing is sent from it. A provider that changes after the recording and a reply that nobody recorded stay invisible.

In an [entity projection](storage.md#entity-projections), write `contact_email String PII` to require stronger protection. The compiler keeps the address out of SQL and records its classification for review. Review changes even when the generated SQL stays identical.

Read the [language tour](tour.md), browse [types and calls](Aiv-tour.html#tour-reference) or filter the [syntax inventory](tour.md#inventory). Of 147 sampled Aiv source operations, 26 have several counted spellings. Four of 21 manifest rows and none of four infrastructure rows have several. Run `just tour-check` to replay the examples and `just docs` to build the book and `docs/research/Aiv-tour.html`.

**Unreleased work** · Aiv has [one syntax](reference.md#functions-and-decisions) and no editions. A record is `Order(id String, total Int)` and alternatives are `Stage = Paid | Held(String)`. `print(text)` and `trace(value)` are functions that give their argument back, and a failure is `Error(reason)`. `let s = "Aiv" |> print` stores the String and prints it. A `?` marks a missing expression, and `aivk skeleton` drafts an equation up to its decisions. Start with `bin/aivk teach`. A project from an earlier Kit has to be rewritten: remove its `edition` line and follow `bin/aivk check`, which prints the finished rows. Published binaries keep their own grammar.

`f"$name owes $total:d"` takes a String and an Int. A pipe can also build a String from fields and other expressions and pass it on, as in `label,n |> f"$0 ($1:d)" print`. Number inputs and tuple elements from zero. The `:d` suffix is mandatory for Int.

**Development build** · [0.2.0](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0) is the stable release. This branch starts the [autonomous revision trials](roadmap.md#0-3-autonomous-changes). Read the [two-stage decision trial](../../bench/revision/README.md). Both answers matched the reference. The wider 0.3 exit test remains open.

Run `just editor` for a [shared notebook](ssr.md#edit-together) rendered by the Aiv HTTPS server. Open two browser profiles. Committed changes and cursors appear without reloading. Turn on autosave in a clean tab to share changes after a pause. Test an offline draft, reconnect and compare overlapping changes. Run `just live-check` to repeat the [browser trial](../../bench/live/README.md). Use `aivk new notebook --ui` to generate your own project. Run `just editor-check` to verify sessions, edits, conflict handling and restart.

All generated database services use the [embedded PostgreSQL client](../../packages/postgres/README.md). Rebuild older bundles with the server Kit. The driver needs no separate download.

[Check a quorum revision](advice.md#keep-a-quorum-change-in-scope) against both reader and SQL permissions. Use `just issuer-load` to [measure publication under contention](issuer.md#publication-under-contention).

[Choose a Kit](workspace.md) with `just kit-for PROJECT DESTINATION`. The [0.2 release record](release.md) connects a [blind change](../../bench/acceptance-020/README.md) to [independent acceptance](independent.md).

Run `just publication-check` on PostgreSQL 19 to exercise the [online issuer](issuer.md), [concurrent publication and quorum changes](publication.md) and [two senders reconnecting to distinct audiences](followers.md#reconnect-two-senders-for-three-chapters).

[Prepare a project](external.md#prepare-a-project) with `aivk prepare PROJECT`. Preview with `--plan`. Plain console programs need no extra package. [Linux images](linux.md#choose-an-image) separate the Kit, server and full toolchain.

[Group approved reads by role](access.md#group-approved-reads-by-role) and [select each query's fields](web.md#generate-the-query-record) separately. The compiler builds the field map and nominal views. The [two changes](evidence.md#grouping-read-approvals) bring the task starter from 335 to 325 to 318 source tokens. Check policy identities even when OpenAPI stays identical.

**Experimental** · `just kit-for` selects the optional [native backend](../../backends/native/src/lib.rs) for standalone Machine programs. The console and server Kits omit it. After `just native-kit`, [build a static Linux ARM64 program](arm64.md) with `bin/native/aivk build examples/arm64 --target aarch64-linux --freestanding`. The [native matcher](arm64.md#supported-patterns) has one list of forms. It refuses every other pattern at build time or stops the program, and never answers for it. With the native Kit, `aivk check-targets` [runs the cases of a pure rule on OTP and on Linux ARM64](arm64.md#compare-a-rule-on-both-targets) and reports each case where the two disagree. The target supports a subset of Aiv for trusted programs. Existing services keep their OTP runtime.

**UI experiment** · [Aiv UI 0.1.0](ui.md) is separately installable from `packages/ui`. Check the model on OTP or use [`just kit-for PROJECT DESTINATION javascript`](workspace.md#build-a-browser-client) for the [optional browser target](ui.md#choose-the-dependencies). Run `just ui` for two standalone Prisma pages and `just ui-native` for Linux ARM64 pixels. Run `just savia` and open `examples/savia/build/index.html` to try the [Savia task manager](savia.md) with synthetic data.

Use `just ui-chromium` with a local browser to [test keyboard access, clipping and rounded corners](ui.md#check-activation). A [covered control](ui.md#covered-controls) takes no press and no focus, and the shared layout decides it for both surfaces. With an existing Kit and OTP, use `just ui-equivalence` to [compare retained controls with a fresh view](ui.md#replay-a-moving-control) and `just ui-replies` to [check delayed replies](ui.md#replay-out-of-order-replies) during editing, remounts and concurrent sessions.

**[What the measurements support](evidence.md#which-objectives-have-evidence)** · Run `just guard-check` to test decisions and deliberately incorrect programs. The evidence still leaves total delivery cost and general throughput open.

**Dev.34** · The [string guard correction](evidence.md#literal-emission-and-string-guards) restores 39 missed matches in the shared comparison. U+FFFE and U+FFFF work both in source and in JSON input. For record services, check `aivk inspect PROJECT --json` for `.web.rule_features` and compare the policy before upgrading. [Activate the corrected rule](records.md#activate-a-new-rule) when it differs, even with unchanged application source.

**Dev.33** · [Measure UTF-8 bytes](reference.md#measure-text) with `text.bytes(s)` when a contract limits storage or input size. [Record writes](records.md#read-a-batch) need fewer database queries without changing the application. The host reads up to eight child revisions together. Use `just records-contention` to [compare one busy project with eight separate projects](evidence.md#project-contention) on two services.

**Dev.32** · [Count units instead of rows](records.md#count-records-or-units) in a fresh project. The compiler derives the balance update from the stored value. For actor restrictions, inspect [the generated contract](records.md#discover-who-can-act). A requirement can explain a denial. It cannot grant permission. [Read the controls](evidence.md#capacity-and-actor-discovery).

**Dev.31** · [Build a project with independently stored tasks](records.md). Specify what an operation accepts and how it decides. The host derives allocation, actor binding, time, atomic batches, replay and the rule change boundary. Start with `aivk new app --records`. Use `aivk teach --records=types,context` and [check the measurements](evidence.md#record-commands). This profile uses one PostgreSQL primary.

**Dev.30** · [Deploy across hosts](transport.md) using a DNS name in the PostgreSQL URL and an absolute CA file in `AIV_PG_CA_FILE`. The client-facing HTTPS authority is a separate setting. Run `just remote-check` for the [three-instance network trial](evidence.md#database-address-changes).

**Dev.29** · [Rebalance a live service](rebalance.md) across the declared PostgreSQL primaries. Add `rebalance = true` beside `shards` before deploying a fresh document service. Run `aivk teach --rebalance` for the operator command. Only the active owner can serve a project. A handoff can delay requests. A primary outage can still interrupt its projects. See the [sustained load and crash trials](evidence.md#online-project-moves).

**Measured** · In two final local trials the hosts completed 5,340 requests during redistribution without a refusal. After PostgreSQL restarts all 23,247 acknowledged edits replayed without extra writes. The observed edit rate after balancing changed by +5.2% and −12.9%. No consistent speedup was established.

Aiv is an experimental language for software written by an agent from product requirements. The test is whether the agent can deliver a correct change, including recovery and verification, with less total work. A general advantage is still unproven.

- **Working today** · A checked operation can become a typed PostgreSQL service. The host owns the exact write, encryption, revision checks and retry receipt.
- **Syntax evidence** · [Deleting a function name](evidence.md#can-a-shorter-chain-hide-a-missing-step) silently changed six outputs in each spelling. Distinct intermediate types caught all six omissions, at a cost of 71 additional tokens in the helper definitions.
- **First use** · [Two new sessions](evidence.md#first-use-of-a-parameterized-chain) passed the same small task with 73 and 102 tokens of guidance. The unguided answer failed on line one. Run `just chain-check` at [its tag](../../bench/README.md#replay-an-old-trial).
- **New evidence** · [Two hosts](evidence.md#verification-for-this-snapshot) denied 48 of 48 probes started after disable. [One missing rule](evidence.md#testing-the-observer) survived the first 11 public steps. A third case detected it. [Gleam matched 288 vote decisions](evidence.md#replacing-one-vote-under-the-same-host) under the same packaged host.
- **Next experiment** · Can an agent handle a changed quorum and a late reply to a reopened view without manual code repair? [Calibrate the runner](../../bench/observer/README.md) with `just observe`.
- **Start** · Run `just build`, `bin/aivk run examples/approval` and `bin/aivk advise examples/review --strict`. Use `just brief offline docs-check` with cached dependencies or `just test` with disposable PostgreSQL.
- **Read only what changed** · [Agent handoff](handoff.md) · [Roadmap](roadmap.md) · [Changelog](../../CHANGELOG.md) · [Language](reference.md) · [Evidence](evidence.md) · [SOC 2 and operator responsibilities](evidence.md#evidence-for-a-service-operator).

```diagram
Product owner | Defines outcomes, authority, permitted visibility and independent acceptance cases
Product advisor | Finds contradictions in explicit choices and shows a concrete case
Aiv agent | Implements an operation or asks the Kit to derive a supported contract
Compiler | Checks syntax, imports, nominal types, transitive effects and selected lifetime rules
Decision generator | Fills only determined rows, checks separate invariants and preserves the selected body boundary
Decision witness | Runs each supported Boolean and domain enum combination on the compiled function
BEAM host | Authenticates guarded requests, checks current state and runs the pure Aiv vote
PostgreSQL | Stores an encrypted proposal with its revision and any approved plaintext fields
Dispatcher | Reconstructs local obligations after interruption
Operator | Retains a redacted point check and a separate receipt for later verification
Independent observer | Compares actual replies, writes, receipts and delivery with the original expectation
```

## Earlier development milestones

**Dev.28** · [List large documents](indexes.md) using an authenticated revision prefix. [Rehearse a split and rollback](repartition.md) on one PostgreSQL server. For new distributed services, [route each project to one primary](shards.md). Run `aivk teach --repartition` or `--shards` for the specific deployment step. [Measurements](evidence.md#document-pages-and-placement) separate the cost of a page, a cutover and a concurrent edit.

On one ARM64 Mac, the median time to list 100 large documents fell from 162.03 to 28.09 ms. With eight writers, balancing projects across two PostgreSQL primaries reduced median batch time by 10.3%. Concentrating all eight on the first cost 3.2% more than using one server. [Scope and workload](evidence.md#one-or-two-postgresql-primaries) matter when choosing a deployment.

**Dev.27** · [Update related lists atomically](related.md) or [give each document a revision](documents.md) in a new namespace. Choose the smallest state that can decide the whole rule. [Live rooms](collaboration.md) add cursors and revision updates. Try `aivk teach --related` or `aivk dev examples/documents`. [Verification](evidence.md#verification-for-this-snapshot) covers PostgreSQL on one primary.

**Dev.26** · [Declare the proposed record once](operations.md#derive-the-vote-signature) with `main key next:domain.Task prior =`. The compiler supplies the other two types. The [web starter](starter.md) checks an exact status change, including fields added later. [Source measurements](evidence.md#deriving-a-transaction-signature) distinguish the eight tokens saved by the compiler from the sixteen saved by the rule.

**Dev.25** · [Use Gleam and Elixir packages](external.md) from an Aiv console program with `just beam-libs` and `bin/aivk run examples/external`. The Kit pins two releases, checks Hex by default and enforces Aiv types and effects in all modes. Web services can [create private records](owned.md) for preauthorized owners.

**Verification** · [Workspace and opt-in results](evidence.md#verification-for-this-snapshot) separate the Kit, inherited core and optional jobs. [Linux checks](linux.md#verify-amd64) identify the exact tested snapshot. See the [cost of two advisory lookups](evidence.md#cost-of-checking-two-releases) before running them repeatedly.

**Dev.24** · [Start a web application](starter.md) with `aivk new workshop --web` and `aivk dev workshop`. [Build on Linux](linux.md), publish a [collection](collection.md) explicitly and [package the service](bundle.md) to run on OTP without a separate application host. `just beam-check` tests [which values cross languages](../../bench/beam/README.md).

**Dev.23** · [Prefer one concise spelling](principles.md#4-prefer-one-concise-spelling) for each [operation shape](reference.md#functions-and-decisions). Try `bin/aivk teach --pipe`. Run `just acceptance` for the [rules of the language](../../tools/cli/tests/rules.rs) and [executable chains](../../tools/cli/tests/chains.rs). [Two tokenizers](innovation.md#call-order-and-token-cost) show a one-token cost on the short example and three saved on the longer one. Two further examples remove six and four levels of nested calls respectively.

**Dev.22** · [Build a two-module service](web.md#start-with-two-modules) with `bin/aivk teach --service --encryption`. Declare which operations to publish. The compiler derives the module graph from that declaration. [One of five inventory authors](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/web/stock.md) delivered working code on the first attempt.

**Dev.21** · [Run the task service](web.md) using `just tasks` or run `just tasks-check` for a disposable HTTP and PostgreSQL exercise. Generate its API with `bin/aivk inspect examples/tasks --web`. [Compare pipe spellings](innovation.md#call-order-and-token-cost) and see why the shortest two-stage program still uses nested calls.

**Dev.20** · [Generate a typed decision](reference.md#generate-a-finite-decision) or [apply a reviewed change](reference.md#generate-an-exact-change) with `aivk decide`. The Kit compiles the result and runs every supported input. It reports separately how many outcomes have additional obligations. [Check what that saved](evidence.md#decisions-without-an-author-body) and [what survives a worker transfer](dispatch.md#transfer-and-recovery-under-load).

## What the product owner decides

A requirement can be in any language. The owner chooses the policy and the acceptance criteria. The agent turns them into a narrow contract, checks the consequences and implements what the contract leaves open. Aiv still needs an independent source of truth for intent. It cannot infer whether a reviewer should retain access after a transfer.

In the [worked example](advice.md), the owner requests three approvals for future publications. A preview identifies the change in behavior with exactly two independent reviewers. Earlier receipts must remain recoverable. A new publication must fail until the third approval arrives. That distinction is observable after a restart.

## Choose a path

| Goal | Start with | What it establishes |
|---|---|---|
| Run your first program | [Setup](../../README.md), [syntax](reference.md) | Build, check and execute an Aiv operation |
| Run a typed HTTP service | [Task tracker](web.md), [second author trial](../../bench/web/README.md) | Exercise permissions, retries, projections and typed calculations with PostgreSQL |
| Review one requirement | [Product decisions](advice.md), [change impact](impact.md) | Find explicit risks and affected callers |
| Understand the design | [Principles](principles.md), [architecture](diagrams.md), [decisions](choices.md) | Boundaries, [context on demand](principles.md#5-generate-information-on-demand), evidence owners and alternatives |
| Evaluate a promise | [Use cases](use-cases.md), [requirements](specification.md), [observability](observability.md) | Supported behavior, counterexamples and evidence still needed |
| Write a function | [Typed operations](operations.md), [single-use handles](protocol.md) | Types, calls, errors and a local lifetime check |
| Operate a service | [Identity](access.md), [storage](storage.md), [delivery](dispatch.md) | Trust assumptions, key changes, audit and local recovery |
| Decide what to build next | [Roadmap](roadmap.md), [research](innovation.md) | Open tests, tradeoffs and criteria for removing a feature |
| Judge the results | [Applications](evidence.md), [authors](../../bench/cold/README.md), [baselines](measurements.md) | Replays, observed failures, sample sizes and missing comparisons |

## Recent milestones

**Dev.19** · [Authorize only the requested decisions](reference.md#authorize-one-exact-change) and [check inherited mistakes separately](evidence.md#what-an-approved-change-can-miss). [Replay two new submissions](evidence.md#a-fresh-decision-edit) at [its tag](../../bench/README.md#replay-an-old-trial) with `just decision-check`. [Transfer a handle](protocol.md#move-a-handle) with an ordinary local binding. The compiler tracks the current owner without additional annotations.

**Dev.18** · [Compare a decision](reference.md#compare-a-boolean-decision) across compiled projects. [Collect a record](evidence.md#collect-a-record) of the compiler, product, storage and optional live controls. [Inspect delivery](dispatch.md#inspect-without-delivery) without advancing the queue. No new application syntax is required.

**Dev.17** · [Verify the local directory](access.md#verify-the-local-directory) with `audit --active`. The [observer](../../bench/observer/README.md) can revoke and restore membership for one document while the same host is running.

**Dev.16** · [Grant activation](access.md#activate-a-directory), [Ticket validity](reference.md#which-kit-issued-a-ticket), [diagnostic lessons](reference.md#ask-for-one-lesson-or-edit), [email, approval and access changes](advice.md#distinguish-two-policies), [BEAM module names](reference.md#module-names-on-beam) and [queue priority](../../bench/priority/README.md). Run `just acceptance` for local cases and `just chapter changelog 0.2.0-dev.16` for changes since the [dev.15 preview](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0-dev.15).

## Limits that matter

The guarded service requires an activated local directory. SQL orders local changes. External identity changes can lag. Ordinary transaction services trust their clients. The owner-only email profile prevents a narrow class of leaks. There is no general confidentiality guarantee for arbitrary strings. The default inbox records a local marker. The optional follower channel stores individually retrievable notices. External channels, general online schema evolution and automatic failover remain open.

The examples exercise parts of milestones 0.3 through 0.6. 0.3 is in development. The [version history](../../CHANGELOG.md) tracks delivered changes. The [roadmap](roadmap.md) tracks what would justify advancing.

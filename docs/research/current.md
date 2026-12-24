# Aiv today

**0.3.0-dev.27 · 24 December 2026**

**New in this build** · Messages about a wrong type in a chain, about an `if` that the Kit cannot rewrite and about a second mistake in the same program say what is wrong and what to write. `aivk check` refuses definitions without effects that always use each other. A [measurement](evidence.md#counting-the-uses-of-a-function) in `bench/uses` gives what it would cost to count the calls of a function while a program runs. With one process, the cheapest way made the rules of three examples take 1.3 to 2.3 times as long, and with all 10 cores busy 4 to 6 times. In four examples no function spent 5 % of the time in repeated calls. So Aiv does not count them. The [changelog](../../CHANGELOG.md) lists each change.

**Unreleased work** · `aivk check` refuses definitions without parameters that need each other through a condition too, and `T006` says what to write in each case. The page [What is computed and when](../guide/pages/what-is-computed-and-when.md#when-a-value-fails) has examples. A program whose reader has closed the output ends quietly with the status 141, and a service with a fixed port goes on. Values that need each other when the program runs are named in one sentence. `aivk teach` names the lessons for each kind of program and lists the functions of Aiv by module, and `T001` and `aivk discover --name` say when only an import is missing. The guide on [learning on demand](../guide/pages/learning-on-demand.md) shows them. The book says [why nine authors read the documents and not only the lessons of the Kit](evidence.md#why-the-authors-read-documents-and-not-lessons) and what the Kit answers today to each of their needs. The roadmap [ranks the changes](roadmap.md#what-an-author-needs-from-the-kit) that follow.

Aiv is an experimental language for software written by an agent from product requirements. The test is whether the agent can deliver a correct change, including recovery and verification, with less total work. A general advantage is still unproven. The compiler checks module boundaries, types and transitive effects. Programs run on Erlang/OTP.

**Start** · Run `just build`, `bin/aivk run examples/approval` and `bin/aivk advise examples/review --strict`. Read the [language tour](tour.md) or the [reference](reference.md). Before a change, read the [agent handoff](handoff.md). Use `just brief offline docs-check` with cached dependencies or `just test` with disposable PostgreSQL. The stable release is [0.2.0](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0).

**Work on a program**

- [Find permitted calls](reference.md#find-permitted-calls) by type with `aivk discover` and ask for [one lesson or edit](reference.md#ask-for-one-lesson-or-edit) with `aivk teach`.
- [Repair a failing project](reference.md#repair-a-failing-project). `aivk repair` prints each diagnostic with its contract and prechecked repairs, and applies one on request.
- [Generate a finite decision](reference.md#generate-a-finite-decision) or [an exact change](reference.md#generate-an-exact-change) with `aivk decide`. The Kit runs every supported input. [Compare two versions](reference.md#compare-a-boolean-decision) with `aivk witness`.
- [Check a rule](records.md#check-the-rule-with-independent-cases) against cases written by somebody other than the author with `aivk check-rule`. It fails if the cases would miss a removed or inverted actor check.
- [Read a vague request](ideas.md#read-a-request-before-implementing-it) with `aivk reading`, which compares several replies and reports each decision that the request left open.
- [Review a requirement](advice.md) before code exists with `aivk advise`.
- Console programs can use two pinned [Gleam and Elixir packages](external.md).

**Run a service on PostgreSQL**

- Start [a guarded web service](starter.md) with `aivk new workshop --web` and `aivk dev workshop`. The host owns the exact write, encryption, revision checks and retry receipt.
- Start [records under a project](records.md) with `aivk new app --records`. The host derives allocation, actor binding, time, atomic batches and replay. A quota can [count records or units](records.md#count-records-or-units).
- Start [a server-rendered editor](ssr.md) with `aivk new notebook --ui`, or try it with `just editor`. Committed changes and cursors appear in other browsers without reloading. Forms work without scripts. A service can [list records across pages](ssr.md#list-records-across-pages).
- Choose what changes together: [related lists](related.md) in one revision or [independent documents](documents.md). Add [live rooms](collaboration.md) or [private records](owned.md) for each owner.
- [Group approved reads by role](access.md#group-approved-reads-by-role). Mark a field of an [entity projection](storage.md#entity-projections) with `PII` to keep it out of SQL.
- [Package the service](bundle.md) in one OTP archive with the [PostgreSQL client](../../packages/postgres/README.md) and [deploy it across hosts](transport.md) with verified TLS. Place the projects of a document service on [several primaries](shards.md) and [move them online](rebalance.md).

**Call an external service** · A program can [call an approved destination](outbound.md) and must give `Unknown` its own row. Keep recorded replies in `samples/DESTINATION.toml` and `aivk check` [compares them with the declaration](outbound.md#compare-the-declaration-with-recorded-replies). A provider that changes after the recording stays invisible. The comparison has [limits of memory and time](outbound.md#limits-of-the-comparison), but reading the files has only one, 64 MiB for each. Several large files, or one that is hard to parse, can still take gigabytes of memory.

**Send a committed decision** · `aivk dispatch` [sends each decision once](outbound.md#what-the-queue-promises) and gives every answer of the provider a place.

- One queue holds [several calls](outbound.md#several-calls-in-one-queue), and an answer can [lead to the next call](outbound.md#follow-an-answer-to-its-end) up to an approved number.
- A guarded web service can [send what its people decide](outbound.md#serve-people-and-send-from-one-project).
- The program runs in [a process without the credentials](outbound.md#keep-the-program-away-from-the-credentials) and loads only modules that cannot act.
- A new queue [names the open deliveries](outbound.md#replace-a-queue) that it would forget. An operator starts each pass and closes what needs a person.

**Publish and deliver** · An optional [online issuer](issuer.md) controls current approvals. [Publication](publication.md) survives races and lost replies, and [follower inboxes](followers.md) recover notices. Run `just publication-check` on PostgreSQL 19.

**Build a client or a standalone program** · These targets are experimental, and `just kit-for` [selects a Kit](workspace.md#select-a-kit) for each one.

- [Aiv UI](ui.md) gives each point of a view [one owner or none](ui.md#covered-controls), for the browser and for Linux ARM64 pixels. Run `just ui` for two standalone pages and `just savia` for the [Savia task manager](savia.md).
- The [native backend](arm64.md) builds static Linux ARM64 programs from a subset of the language and refuses every pattern outside [its list](arm64.md#supported-patterns). `aivk check-targets` in the native Kit [compares a pure rule on both targets](arm64.md#compare-a-rule-on-both-targets).

**What the evidence supports** · Read [which objectives have evidence](evidence.md#which-objectives-have-evidence) and [what review found](escapes.md) after the authors' tests passed. `aivk repair`, `aivk check-rule`, `aivk reading`, server lists and outbound calls were not tried with a fresh author. Total delivery cost and general throughput remain open.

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

## Limits that matter

The guarded service requires an activated local directory. SQL orders local changes. External identity changes can lag. Ordinary transaction services trust their clients. The owner-only email profile prevents a narrow class of leaks. There is no general confidentiality guarantee for arbitrary strings. The default inbox records a local marker. The optional follower channel stores individually retrievable notices. An operator starts each delivery pass. Inbound events, general online schema evolution and automatic failover remain open. Aiv has had no security audit. Use disposable data.

The examples exercise parts of milestones 0.3 through 0.6. 0.3 is in development. The [version history](../../CHANGELOG.md) tracks delivered changes. The [roadmap](roadmap.md) tracks what would justify advancing.

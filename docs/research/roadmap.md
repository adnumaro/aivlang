# Aiv roadmap

**Our first goal is to fulfill a real request without anyone writing code by hand.** We will start with chapter publication and a second task with different rules. Starting with 0.2, each release must demonstrate which error it prevents, how much it costs the AI and what the product engineer can observe.

## 0.1.0 · Working compiler

**Delivered.** A Rust compiler with Gleam types, explicit architecture, effect analysis, Aiv Kit and Erlang code generation. The [record for this release](changelog.md) contains 30 passing tests. The publishing demo runs in memory.

**Limitations.** An AI that controls the manifest can grant itself broader permissions. A generic write cannot distinguish a chapter from a membership. A well-typed program can still misrepresent its outcome.

### Before 0.2 · Test the case for a language

**First pilot complete.** [Six agent attempts](evaluation.md) tied on three tasks. All six deliberate defects compiled and the external observer found every one. These observations justify further checks on storage. They provide no evidence that one syntax is better. The larger comparison will follow a working request contract in both implementations.

## 0.2 · Authority, requirements and acceptance

**In development.** Named stores arrived in 0.2.0-dev.1. The [0.2.0-dev.2 preview](status.md) adds an optional library that binds a publication to the original request, checks the current revision and recovers the first receipt on retry. It reuses the existing type system, contracts and call permissions.

**Measured in 0.2.0-dev.3.** [Six languages](benchmarks.md) passed the application trial after at most one repair each. With a shared dictionary, six new Aiv and Gleam submissions all passed immediately. The contracts improved two specific rejections. That trace establishes a baseline for the later paired study.

**Decision in 0.2.0-dev.4.** Use checked ordinary Gleam as the baseline. The [paired workflow and recovery trials](delivery.md) produced no advantage for separate syntax. Maintain the local core for compatibility and analysis. At this point we held further grammar changes pending a more specific comparison.

**Experiment in 0.2.0-dev.5.** The editor now handles both profiles. [Thirteen author trials](teaching.md) and a separate change replay warrant an opt-in transfer grammar for further study. The independent [native compiler](native.md) exercises the same typed plan. It currently has no actor, storage or supervision runtime of its own. Keep the existing BEAM path. Require a second application and a test of integrated latency before expanding the native target.

**Trial in 0.2.0-dev.6.** A [headless backend](service.md) runs with a pure Aiv decision layer and a trusted host. A mechanical port to checked Gleam produced the same rule-token count and passed the same host trials. Next, measure an independently specified change on both sides. Count adapter work and failed attempts. Include held-out cases.

**Next.** Protect the issuer, manifest and acceptance cases outside the editable service. Check the original requirement against the actual write and the response. A service that omits the write, a wrong target chosen at issuance or a caller that prints success after rejection must fail the acceptance check. Verify editorial approval at execution time before expanding the example to notifications.

| Status | Deliverable | Exit criterion |
|---|---|---|
| Model only | Original request, positive and adversarial examples, rules PUB-01 through PUB-03, version and external observations | A change that only prints “published” fails even if it compiles |
| External check only | Protect the input to the [working comparison tool](lab/policy.py) outside the patch | Reject both a direct expansion of authority and removing a call restriction when it widens access. Allow equivalent policies |
| Available in preview | Distinct key types, scoped permissions and delegated calls | A helper cannot write memberships with chapter authority. The interface can invoke the operation without acquiring access to the store |
| Available on one node | Bind receipts to requests and commit against the current draft | A retry retrieves its original receipt, including after an edit. A different request cannot claim it. The [observer](../../tests/intent.rs) detects repeated writes |
| Local experiment | Check one pure decision against a trusted SQLite host | Four process exits, four race shapes and six faulty responses tested per full implementation. Recheck under protected execution |
| Pending | Record pending notifications with publication and recover after an interruption | The change and pending notification become visible together. Recovery avoids a second dispatch |
| Next | Give a low-effort model a new feature with a compiler-selected edit boundary | Preserve prior behavior and reduce total work per accepted change, counting all failures |

**Next product trial.** Freeze a second domain and the language version before running the authors. Use protected evaluation, the same low-effort model, one repair per stage, at least one unannounced change, and independent review. Meter actual input, output, tool traffic, elapsed time and billing.

**Decision at the end of this stage.** Promote syntax only when the complete change gets cheaper or the compiler excludes a required defect. Compare competing Aiv lessons on identical tasks. Historical source compatibility does not determine the design.

**Trial in 0.2.0-dev.7.** [Typed infrastructure](infra.md) removes authored SQL and Python from a small read service and reduces both in the larger trial. The reusable implementation costs more than the first service saved. Before expanding its vocabulary, price real edits across unrelated services. Include a migration, a failed rollout, authorization changes, cold readers, live traffic and both language controls. Require independent cases and a rollback plan.

**Trial in 0.2.0-dev.8.** [Equation modules](equations.md) shipped. [Luna](luna.md) completed all three changes with a presence lesson after three initial repairs. Reduce the size of the replacement requested from the agent. Treat the results as exploratory until the task and compiler are frozen in advance.

**Trial in 0.2.0-dev.11.** [Contract inference and layout](topics.md) preserved the measured interfaces. Shorter matches helped slightly. Half of the nominal submissions used an unavailable function. Next compare a single compiler-supplied list of approved callable signatures with a plain equation on a new task. Freeze the available API, evaluator and repair budget before authoring. Charge for the initial contract, lookups, retries and every failed attempt. Do not silently grant a dependency to rescue a score.

**Trial in 0.2.0-dev.10.** [Typed inputs and inferred returns](equations.md) now have executable approval checks. [Reading without lessons](topics.md) identified two compiler defects and a separate sigil comparison found no reduction in total text. Retain the single declaration form. Next, hold the compiler fixed while testing nominal record changes on unseen requirements. Keep failure codes stable and compare the value of trace events with their effect and runtime costs.

**Trial in 0.2.0-dev.9.** [Lesson selection](topics.md) and compact data syntax now have paired model trials. The costs depend strongly on the author and the instructions. Next, freeze an unseen requirement and compare scoped edits with whole programs at fixed effort. Measure provider usage and tool traffic before choosing a cheaper delivery strategy.

## 0.3 · Autonomous development in a test environment

Test the full experience for the first time. A person provides free-form text and answers questions that affect behavior. The AI produces the interpretation, plan, contracts, program, tests, canonical formatting and delivery report. A separate tool evaluates the result against held-out cases and cost budgets.

- Retrieve context for the pending outcome even when another part of the project has errors. Identify unknowns and the source revision.
- Save only the differences when revising requirements and dependencies. Recheck the patch against the current policy.
- Return structured diagnostics identifying the obligation and the path that violates it. Limit retries, time and repair costs.
- Link the requirement, artifact version, test and operational signal. The person reviewing the evidence must be able to do so without reading technical logs.

**Exit criterion.** Run the publication flow, change the minimum approval count with a sentence and preserve the validity of past publications. Also handle the reopened screen. A business question is acceptable. A manual code edit disqualifies the run from counting as autonomous.

## 0.4 · Type system and lifetimes

Incorporate only mechanisms that have passed the trials. Explore effects in function types, higher-order functions, captures, consumable permissions, borrowed resources, cancellation and finite protocols. Continue to reject unverifiable calls conservatively in restricted areas.

**Exit criterion.** Reject a transaction used twice, a borrow that escapes through a closure and a response to an expired view. Accept the corresponding legitimate uses and measure false rejections and compilation costs. Reopen the earlier compatibility decision only if a measured guarantee requires it.

## 0.5 · Concurrency, supervision and recovery

Use BEAM for actors with typed messages, isolation and supervision. Define per-process authority, protocols, queue backpressure, cancellation, retry limits and external recovery. Record when ownership of an operation changes.

**Exit criterion.** Interrupt a process before and after commit. Recover responsibility for pending work, prevent a second publication and explain the outcome without relying on a single volatile record. Reproduce interleavings with a test scheduler. Measure under real load as well.

## 0.6 · Production adapters and performance

Specify typed serialization, persistence, networking, HTTP and a limited interface to Rust. Evaluate copying, blocking, ownership, cancellation and telemetry cost per operation. Test gradual rollouts, compatible migrations and version retirement.

**Exit criterion.** Verify that a provider change preserves the guarantees or blocks delivery with an explanation of the incompatibility. Compare latency percentiles, memory usage and observability costs with a reference implementation. Native code needs checks at its own boundary.

## 1.0 · Stable contract and distribution

Publish a versioned specification of the language and its guarantees, format compatibility rules, testing tools, generated documentation, incident diagnostics, dependency management and reproducible distribution. The formatter, language server and extensions serve agents and anyone who needs to inspect the system. Product engineers must be able to complete the entire workflow without an editor.

**Exit criterion.** Take a new request and a change to an existing application through interpretation, implementation, external review, authorized deployment, observation and recovery without human programming. The system must recognize an incompatible goal and explain which decision it requires. Set quality criteria before the trial.

## How we will decide whether the investment is worthwhile

| Metric | Calculation and condition |
|---|---|
| Autonomy | Accepted deliveries without manual code edits divided by all requests in the held-out set. Report clarifications and justified blocks separately |
| Fidelity | Cases that meet the agreed behavior, missed contradictions and later corrections to the interpretation |
| Reliability | Violations that pass checks and valid solutions rejected, classified by severity. A critical violation rules out claiming that guarantee for the system |
| AI cost | Total tokens and spending, including failures, divided by valid deliveries. If none succeed, report spending and zero successes |
| Performance | Time to make a change, execution latency, memory, incremental compilation and overhead with observability enabled |
| Operations | Incidents traceable to a rule, time to containment, gaps in evidence and recurring cases |

Use the same behavioral contract, model and repair budget across independent implementations. Charge for the scaffolding and tools each needs. Preserve the earlier paired data as historical evidence. Reassess the new syntax against Python and Go on unfamiliar tasks before claiming a delivery advantage.

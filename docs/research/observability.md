# Observability · From a requirement to what happened

> “Revision 7 was published once. The first response did not arrive in time. On retry we recovered the confirmation. The notification entered the queue. We still don't know how many followers received it.”

A product engineer should be able to get this explanation without reading code. Each claim should expose its source and limits. **This is a simulation of a proposed capability.** [Aiv 0.1.0](../status-0.1.0.md) already explains call paths at compile time. In 0.2.0-dev.3 the [conditional store](../../runtime/aiv_rt.erl) shares an owner between callers. Run `AIV_TRACE=1 ./bin/aivk run examples/intent` to see operation, outcome and write evidence on standard error. Draft values are excluded. The [concurrency trial](benchmarks.md) measured the separate in-memory listener. Traces come from the same trusted runtime and can be lost. They cannot establish persistence, approval or delivery.

**Observed in dev.4.** The [reservation experiment](delivery.md) compares status, event kind, write flag and loaded module digest with a separate read of both SQL tables after each request. When both response and trace falsely indicate success, only the database reveals the missing write or wrong account. The trace is volatile. Receipts retain identifiers. This is a separate host experiment.

## 1. What product engineering should see

For each approved sentence, Aiv would retain the requirement version, acceptance example and source for operational verification. The person responsible could ask “What happened to this publication?” or “Which change made this more frequent?” The AI would consult only the data authorized for that person and project.

| Commitment | What can be checked | What remains open |
|---|---|---|
| PUB-01 · At least two different people approved the current revision | The commit record refers to the revision and the approval decisions valid at that instant | Whether the identities represent different people depends on how the product verifies them |
| PUB-02 · One publication per revision | Exactly one transition committed for that project, chapter and revision. Both attempts refer to the same receipt | An incomplete history for the requested scope leaves the count unverified |
| PUB-03 · Notify followers | The transaction included a recoverable job for those following the chapter at publication time | Opt-outs must still be checked before dispatch. Individual delivery requires channel evidence |

The dashboard would distinguish **confirmed**, **violated** and **insufficient evidence**. For each status it would show the observation window, last update and any gaps in coverage. An absence of errors in traces cannot certify compliance.

## 2. Following a request across processes

Consider the [publication acceptance case](specification.md). In this reconstruction, alias S4 represents test request `r17` for chapter 42. The rows show client, service and storage perspectives. The times are illustrative.

| Time | Source | Observation | Link |
|---|---|---|---|
| 0 ms | Client | Sends intent S4, attempt 1 | Trace A |
| 8 ms | Service | Checks two distinct approvals for revision 7 | A · PUB-01 |
| 12 ms | Store | Confirms current revision, authorizations, publication, receipt R2 and notification Q8 in one transaction | S4 · PUB-01, 02 and 03 |
| 500 ms | Client | Times out without a response. Displays “Checking publication” | A · S4 |
| 840 ms | Client | Repeats intent S4, attempt 2 | Trace B |
| 851 ms | Service | Verifies the request scope and returns R2 without publishing again | B · PUB-02 |
| 900 ms | Dispatcher | Q8 is still pending in the queue | Q8 · PUB-03 |

At timeout, the client does not know the outcome. A later reconstruction reveals what happened. Committed versions and causal links take precedence when establishing order. Clocks on different machines can disagree.

**Request identity must survive a change of trace.** The adapter would maintain a protected link between request, attempts, receipt and pending work. For interoperability, Aiv could use [W3C Trace Context](https://www.w3.org/TR/trace-context/) in transport and [OpenTelemetry span links](https://opentelemetry.io/docs/specs/otel/trace/api/#specifying-links) on retries and asynchronous tasks. A tracing header would never grant permissions or determine whether two requests were equivalent.

## 3. What Aiv would generate

At build time the compiler would emit a map searchable in both directions. A signal would lead to the requirement in effect when the event occurred. When editing a sentence, the AI could find the operations, tests and metrics to revisit. This excerpt illustrates the internal format.

```text
publish@1  → PUB-02 · lost_response scenario
           → Publish.commit / Publish.recover
           → build B17 · policy P5 · adapter A2
           → narrative/publish.aivl · symbol run · branches 4 and 6
           → tests retry_same_request and two_request_race
           → signals confirmed, uncertain, recovered
```

Each generated step would retain the rule's origin, source span and template version. If several rules merge, keep all mappings. An explanation of a past incident would use the map for the deployed binary. If that map is missing, flag the gap.

The runtime would observe operation entry and exit, adapter boundaries, cancellations and transfers of responsibility between processes. Pure functions would still lack permission to print or read the clock. Where the profile allows it, the runtime would measure their calls from outside.

## 4. What to retain and how much it costs

**Business record.** Preserve all evidence required by contract without sampling, with restricted access, defined retention and independent change control. If required evidence is missing inside a transaction, abort it. When the commit outcome is unknown, keep the request pending and query before retrying. An audit would also record which AI version proposed each change, which policy authorized deployment and which tests accepted it.

**Operational diagnostics.** Emit schema, requirement, operation, deployed version, typed outcome, duration and permitted correlation references. The [OpenTelemetry logs data model](https://opentelemetry.io/docs/specs/otel/logs/data-model/) distinguishes event time from observation time. That distinction reveals delayed reports. Exclude chapter text, original instructions, names, credentials, retry keys and free-form error messages by default. Apply a field allowlist before export, including in external libraries. See the [sensitive data guide](https://opentelemetry.io/docs/security/handling-sensitive-data/).

**Bounded cost.** Count every operation locally and [sample traces](https://opentelemetry.io/docs/concepts/sampling/) within a memory and time budget. Prioritize anomalies if their details are still available. During a collector outage, drop optional diagnostics once the queue fills, count losses and mark the interval incomplete. Keep mandatory evidence on a separate path. In audio or XR, test preallocated counters with export outside the critical loop.

| Question | Proposed measurement |
|---|---|
| Was it published twice? | Revisions with more than one committed transition, verified in the business record |
| How long does uncertainty last? | Time to resolve an uncertain request and age of requests still open |
| Is distribution stuck? | Number of pending notifications and age of the oldest |
| Can we trust the dashboard? | Last reconciliation with the store, dropped signals and gaps in coverage |
| How much does observation cost? | Differences in p95 and p99 latency, CPU, memory and bytes per operation against the same trial without optional diagnostics |

Use a limited set of metric labels such as operation and outcome. Keep individual identifiers in restricted records. Set a cost budget per profile and measure it on the target device.

## 5. Turning an anomaly into a fix

If the same revision appears to have been published twice, the AI would first distinguish a duplicated trace from two actual commits. It would then reconstruct a minimal case using synthetic data, the deployed version and the observed order. The [concurrency and lost response trial](results.md) provides a local starting point.

1. Reproduce the failure before patching. When evidence is missing, report the uncertainty and limit additional diagnostics to the authorized budget.
2. Add the case to the independent tests. Also simulate collector failure, event redelivery and exhaustion of the diagnostic queue.
3. Require one publication, one notification, the same receipt on retry and zero prohibited fields in exports. Verify equivalent behavior with and without tracing.
4. Roll out gradually within the granted authority. If the violation recurs or the observations needed for evaluation become unavailable, halt expansion. Roll back the binary where compatible. Correcting completed external effects requires a specific decision.

The repair agent would lack the authority to weaken the requirement, disable its check or erase the incident. The closing report would explain what was reproduced, what was fixed and what remains pending.

# From natural language to a verifiable delivery

**The product engineer describes the desired behavior. The AI handles all programming and maintenance.** This includes exploring the existing system, writing code, preparing data, building tests, instrumenting the application, checking outcomes and fixing problems. The product engineer can direct the work without opening a source file or interpreting a compiler error.

This is a proposal for Aiv. [Aiv 0.1.0](../status-0.1.0.md) already checks programs and exposes context to the agent. The complete journey from conversation to observed delivery remains future work. The AI interprets the text. The compiler works with the precise obligations that follow from that interpretation.

## 1. Start with a sentence and look for an observable difference

> Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.

The AI first checks existing product decisions. Suppose there is already a definition of a follower, a policy governing who can publish and a rule invalidating approvals after an edit. The request leaves open whether the second approval should trigger immediate publication. Both readings would produce programs that compile and pass numerous examples.

A conversation might go like this.

**AI** · Ana and Luis approve revision 7. Nobody presses “Publish.” Is the chapter public yet?

**Product engineer** · It stays private until an authorized editor publishes it. Two or more approvals suffice.

**AI** · The editor publishes while the notification service is down. What should the editor see, and who should we notify once the service recovers?

**Product engineer** · Show that the chapter is published and notifications are pending. Include people who followed the chapter at publication time and respect any opt-outs before sending.

**AI** · I'll keep approvals specific to their revision. If the editor loses the connection during publication, the screen will show “Checking publication” until we recover the result. Repeating the same request will not create another notification.

These answers illustrate **decisions for this particular product**. Another application might require automatic publication. An example that distinguishes those behaviors does more for the product engineer than asking them to approve an architecture.

## 2. When to ask and when to continue

The AI looks for the smallest case where two interpretations change what someone sees, loses, pays or may do. It checks prior decisions and groups the remaining questions that affect the outcome.

| Situation | Proposed action |
|---|---|
| An approved rule already resolves the issue | Apply it and identify its origin |
| Two current requirements conflict | Show the case where they disagree and pause only the affected work |
| A decision is missing on recipients, authority, cost or irreversible effects | Ask for a product decision before enabling the action |
| Several implementations meet the guarantees within budget | Choose one, verify it and record how to change it |
| The external environment offers insufficient guarantees | Explain which promise remains unmet and which alternative needs approval |

Each condition retains its origin. It may come from the request, an answer, a prior policy or a technical guarantee. An unsupported inference remains a hypothesis. The AI can explore it in an isolated simulation. Turning it into a requirement requires resolving the uncertainty.

## 3. A specification we can check

The product engineer sees examples and expected outcomes. The AI maintains the original text, its clarifications and a versioned contract linking each commitment to an independent observation.

| Rule | Version 1 commitment | Verification |
|---|---|---|
| PUB-01 | At commit time the revision is still current and has at least two valid approvals from different people | Two votes from Ana count as one. A vote on revision 6 cannot complete the approvals for 7. An intervening edit invalidates the old attempt |
| PUB-02 | One publication per project, chapter and revision | Two editors race. Observe a single change and inspect both responses. After a lost response the same request can recover its receipt |
| PUB-03 | Publication records a recoverable pending notification in the same operation | A mid-operation failure leaves both records or neither. Verify the authorized audience and distinguish a pending notification from confirmed delivery |

This excerpt represents an acceptance case generated for a test project. The evaluator prepares an unpublished revision, sends the request, drops the response after commit and repeats the same request. The format is illustrative.

```json
{
  "contract": "publish@1",
  "covers": ["PUB-01", "PUB-02", "PUB-03"],
  "given": {
    "chapter": 42, "current": 7, "published": [],
    "approvals": [[7, "Ana"], [7, "Luis"]],
    "authorized": ["Eva"]
  },
  "request": {"actor": "Eva", "revision": 7, "id": "r17"},
  "steps": ["commit_drop_reply", "retry_same_request"],
  "expect": {
    "responses": ["Pending", "Published"],
    "commits": 1, "notice_jobs": 1,
    "receipt_for": ["r17", 42, 7]
  }
}
```

The evaluator pauses dispatch during the case. It counts changes in the store, reads pending work and checks the public response. A program that prints the expected messages without storing the chapter fails. A separate trial resumes dispatch, introduces an opt-out and checks who receives the notification. Actual delivery requires evidence from the corresponding channel.

## 4. How the AI works toward the goal

1. **Fix the baseline.** Keep the accepted version, policies, examples, spending limits and delivery permissions outside the implementation's editable area. An independent review derives additional cases from the original text. If it disagrees with the interpretation, it returns the conflicting example.
2. **Build.** The AI creates or modifies every necessary component. For each rule it records the operation that implements it, associated tests and the signal that will allow runtime verification.
3. **Try to disprove the solution.** A separate evaluator runs held-out tests and regression tests. It also introduces deliberate faults, such as removing the revision check. If that change passes, the evaluation has a gap. Two agents can share a misunderstanding, which is why the original product baseline stays available.
4. **Repair.** The AI receives the smallest failing case, fixes the program and runs verification again. If it needs more authority, exhausts the budget or repeats the same failure without progress, it preserves the last valid version and reports the blocker. Acceptance criteria remain in force.
5. **Deliver and observe.** Deployment policy determines how far the AI may proceed automatically. A verified version may still await production authorization. If duplicate notifications appear, pause the affected dispatch, preserve receipts and investigate before resuming. Rolling back a version cannot recall messages already sent.

## 5. What “done” means and what happens when the request changes

**Verified** means every required commitment has current evidence, regressions pass and no blocking decisions remain. **In production** requires confirming which version is running. **Observed** requires sufficient signals over the agreed window. If nobody has published yet, the report says “Insufficient activity.” Silence cannot establish success.

Suppose product engineering asks tomorrow to “require three approvals for new publications.” The AI shows what changes for pending and previously published revisions. Once the effective date is resolved, it creates a new version of PUB-01. It preserves historical receipts, retests dependent PUB-02 and PUB-03 scenarios with valid inputs and adds a case where two votes no longer suffice. A product engineer can understand the change by comparing two user stories without reviewing code.

The [outcome contract](proposal.md) describes what the language could check. The [lab](results.md) shows what has been tested. The [comparative evaluation](evaluation.md) proposes measuring total cost per accepted delivery, including failed attempts.

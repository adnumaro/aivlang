# Edge cases · What product engineering must decide and what Aiv can handle

**The best product question presents two outcomes a person can distinguish.** If two implementations meet every approved commitment and only an internal detail differs, the AI can choose. If the choice changes who receives a notification, what someone pays or what they lose, it needs a product rule.

This is a proposal for the autonomous development cycle. [Aiv 0.1.0](../status-0.1.0.md) checks types, effects and module permissions. It still accepts a function that [announces publication without confirming it](results.md). The additional guarantees described here require changes to the tools, types and adapters.

## Four ways to handle an exception

| Approach | Required condition | Example |
|---|---|---|
| Eliminate by construction | The program has no authorized way to construct the invalid state | A `Published` outcome requires a private receipt for that request, resource and revision |
| Resolve automatically | An approved rule exists, its preconditions are checked and recovery has a limit | Recover the receipt for an identical request to avoid writing twice |
| Ask for a decision | Two visible outcomes fit the text and no current rule distinguishes them | A reader unfollows the chapter between publication and dispatch |
| Reject the plan | Two commitments conflict or the environment lacks a required guarantee | Requiring an atomic change and pending notification when only two independent writes with no recovery are available |

An opaque receipt restricts who can create it. Preventing the use of a valid receipt for a different request also requires checking its identity. When identity is only known at runtime, the adapter must validate it before constructing the result. An annotation in AI-generated code cannot establish that relationship.

## How to find missing decisions

> Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.

The AI starts by looking for examples where two interpretations produce different outcomes. For “only once,” take two successive approved revisions of the same chapter. If the first has been published, may the second be published too? For “notify,” consider a messaging service that is down when publication commits.

The tool first checks current product decisions. If one is missing, it groups the examples that depend on it and asks a natural-language question. It keeps the answer, examples and rule version. Work independent of that choice can proceed. A material ambiguity blocks delivery of the affected part until resolved.

### Which errors require an explicit response?

Require a policy for any failure that could change permissions, expose information, lose data, cause an irreversible effect or break a visible promise. Many operations may share a policy. In each case specify **what the user will see, what change may persist, who resolves outstanding work and by when**. The AI proposes choices in product terms and handles technical details.

For example, “If the response is lost, show that we're checking and recover the original publication” allows automatic lookup. Repeating the write also requires the provider to recognize the same request and its data throughout the retry window. If that protection expires, stop resending. The outcome remains pending and passes to the agreed owner. A timeout alone never proves that a change failed.

## Tests the AI should derive

Start with [product decisions PUB-01 through PUB-03](specification.md). An authorized editor asks to publish an unpublished revision with at least two valid approvals from distinct people. Pause dispatch except where the test requires it. Each row changes those conditions and defines what an independent evaluator should check.

| Adversarial scenario | Required result | Observable evidence |
|---|---|---|
| Nobody requests publication after the second approval | The revision stays private | No automatic publication or notification |
| Zero, one, two and three eligible people approve | Only the last two cases allow publication | Below two, zero changes and zero new notifications |
| Ana votes twice, or she votes once and Luis votes on another revision | Insufficient approvals | The valid count is one |
| The revision changes during the decision | Conflict | The old request never publishes the new revision |
| Permission is revoked before commit | Attempt denied | Zero new changes and no restricted data in the response |
| Two distinct requests compete for the same revision | One commits and the other receives a conflict | One change and exactly one notification job |
| Two projects each have chapter 42 at revision 7 | Authorized requests are independent | One receipt per project with no overlap caused by mixing follower lists |
| An authorized request repeats with identical data | The same receipt is recovered | A single change even though both responses indicate success |
| The identifier is reused with different data | Reuse rejected | No second write or disclosure of the previous receipt |
| A crash occurs after the state change and before the notification is recorded | The transaction rolls back | Neither change remains after storage recovery |
| The response is lost after commit | Pending until lookup | An authorized query retrieves the receipt. Only the original notification exists |
| A reader opts out and another follows after publication | Neither receives this notification | The recipient record excludes both before dispatch |
| The messaging provider accepts the notification and loses the response | Delivery uncertain | Publication remains confirmed. Dispatch needs its own duplicate policy |

The [local SQLite reference](lab/confirmation.py) already exercises some of these races and interruptions. It omits followers and external delivery. Each version should distinguish cases already run, cases still pending and cases dependent on external guarantees.

## Composing operations without hiding failures

Publication and notification have different lifecycles. The transaction stores the change, receipt and obligation to notify. Each recipient may then have a different outcome. The interface could say “Published. Two notifications pending.” Retrying the whole publication after one failed delivery would be incorrect.

The proposed verifier would traverse the declared variants of each operation, including cancellation and lost responses where applicable. Each branch must discharge its obligations, return them explicitly or transfer them to an owner that has accepted the work. Failures may be grouped only when they share the same authorized handling and retain enough information for investigation. A catch-all branch that swallows future variants would fail the check.

To limit combinations, explore related operations together when they share a resource or condition. Interrupt each effectful step immediately before and after commit. If the analysis exhausts its budget, record the unexplored section and block any required guarantee that depends on it. The report must identify which sequence failed, what product engineering expected and what the verifier observed.

## Another application · Canceling a frame

In a virtual reality headset, a task acquires an image and is canceled before presentation. The runtime could return it automatically if it knows its owner, verifies that the GPU has finished using it and still holds responsibility for releasing it. If the headset loses tracking, choosing whether to freeze the image, hide it or display an indicator requires a policy specific to the experience.

The [borrowing model](lab/protocols.json) detects double returns and exits with an outstanding image loan. It also accepts a loop that retains the image indefinitely. Test separately that each exit is valid and that an external owner detects and handles an overdue loan. Real deadlines require [on-device measurements](interaction.md).

# How Aiv could verify operations

In the [confirmation test](lab/confirmation.py), two programs declare that they can write. When authorization is denied, one prints `denied` and the other `published`. [Their effect reports are identical](lab/confirmation.json). Even if the compiler required a write on every successful path, writing an audit message would satisfy that check. What evidence should a program provide before announcing that chapter 42 has been published?

The hypothesis worth testing in Aiv is that **one description of an operation could let us verify the response, generate the mechanical parts of the plan, and explain to the AI which decision remains open**. All three tasks have direct precedents. The value of integrating them depends on the errors prevented and the work required to specify, maintain, and query that description. This chapter proposes how to measure that trade-off. The mechanisms discussed here are outside Aiv 0.1.

## From permission to confirmation

[Long, Liu, and Rajan](https://lab-design.github.io/papers/OOPSLA16/TR.pdf#page=2) already represent effects using two bounds. The upper bound captures possible effects and the lower bound captures guaranteed effects. Their calculus also allows runtime inspection of effects. [Aiv's](../../tools/cli/src/effects.rs) current effect propagation provides a basis for the upper bound. Adding the lower bound would require preserving the relationship between each result and the paths that produce it.

Suppose one branch denies the request before touching storage while another commits the change and returns success. The intersection of their write sets is empty. A global obligation to write would reject that legitimate denial. Grouping paths by result lets us require **a valid receipt on every path that returns success**. What matters is a confirmation tied to the request. A retry can recover the receipt without performing another write.

The [Java Called Methods Checker, chapter 7](https://checker-framework.org/manual/) illustrates the distinction precisely. A method counts as called even if it throws an exception. This allows a check that a particular step was attempted before another. If an adapter loses its connection during commit, the change may already have taken effect. Classifying that outcome as a denial would prompt the client to start a new operation.

| Proposed outcome | What the path must establish | Insufficient evidence |
|---|---|---|
| Published | The adapter confirmed this operation on this chapter and revision, or recovered its receipt | Calling `put` or displaying the expected title |
| Denied before submission | A mandatory condition failed and the path stopped before submission | Inferring denial from the server's silence |
| Conflict | The adapter reported that the update condition failed | Holding an old copy of the chapter |
| Unresolved | An identifiable request has an unknown outcome | Retrying with a new identity |

The publication contract should specify whether the receipt also covers recording the pending event. The [storage model](data.md) explains which authority could attest to each subsequent step.

Only the adapter would construct receipts. The identity would include the operation, resource, expected version, requester, and request. Accepting a retry would also require comparing the data that determines the change. The right to commit a publication can expire or be consumed. A historical receipt can be copied without publishing twice. Restricting the receipt to a single use would make it harder to recover a lost response.

## Closest precedents

**Traces tied to data.** [Hoare Automata Types by Zhou et al.](https://www.cs.purdue.edu/homes/suresh/papers/pldi24.pdf#page=2) express preconditions and postconditions using symbolic automata. Transitions describe calls to stateful libraries, including their arguments and results. The authors verify client invariants over opaque storage. This is a close precedent for relating the key read to the key updated. It raises the question of what behavior we assume for the primitives and who validates that assumption.

**Facts that remain true.** [Dijkstra Monads for All](https://bentnib.org/dijkstra4all.pdf#page=8) shows how to specify results together with input and output traces and incorporate prior history. In F*, [Recalling a Witness](https://fstar-lang.org/papers/monotonicity/) allows reuse of a verified fact when state changes preserve that property. In an append-only history, “request X published revision 7” can remain true after withdrawal. “The chapter is still published” and “Ana still has permission” require other guarantees. The type of a receipt should prevent its use as current authorization.

**State and shared references.** [Plaid](https://www.cs.cmu.edu/~aldrich/papers/ftfjp10-plaidcore.pdf) combines object states with permissions on references. If two variables refer to the same file, closing it through one invalidates assumptions the other might retain. In [Idris 2, section 4.3](https://drops.dagstuhl.de/storage/00lipics/lipics-vol194-ecoop2021/LIPIcs.ECOOP.2021.9/LIPIcs.ECOOP.2021.9.pdf#page=13), an ATM protocol ties the next state to the result of PIN verification. Linear usage forces the resource through the permitted operations. The [demo implementation](https://drops.dagstuhl.de/storage/05darts/darts-vol007/darts-vol007-issue002_ecoop2021/DARTS.7.2.10/DARTS.7.2.10.pdf#page=5) simulates dispensing cash through the console. It illustrates how much can be guaranteed without communicating with the device.

**Lifetime of rights.** [Austral](https://austral-lang.org/tutorial/borrowing) marks borrowed references with a region whose type is available within a scope. In Aiv, we could test an image borrow that cannot escape even inside a record, message, or deferred task. If a device can invalidate the image before the scope ends, the adapter must also check its generation at the point of use. Counting uses, limiting lifetime, and detecting external invalidation are three separate checks.

**Multiparty protocols.** A [Scribble extension](https://www.doc.ic.ac.uk/~rhu/scribble/index.html) generates Java interfaces for each session participant. Channel types represent local states, and runtime checks enforce linear use. [P](https://p-org.github.io/P/) combines communicating state machines, specifications, execution exploration, and log monitoring. It is particularly useful for distinguishing [testing several execution schedules](https://p-org.github.io/P/getstarted/usingP/) from [exhaustively exploring a finite instance](https://p-org.github.io/P/advanced/pex/). Aiv should report what it explored, which bounds it used, and which guarantees depend on the environment conforming to the model.

## Limits of automatic decisions

The [protocol experiment](lab/protocols.py) visits pairs of program points and resource states. A finite graph with `N` points and a protocol with `S` states have at most `N × S` pairs for one fixed identity. Breadth-first search can return a shortest path to a violation. Tracking several resources at once requires considering combinations of states. Tracking ten borrows separately, each with four possible states, already allows over a million combinations per point.

Two objections deserve testing before extending the language.

1. **The graph may omit a response.** Given only `prepare → confirmed → ok`, the verifier accepts all three points. The traversal checks the branches it receives. To apply that result to the program, graph construction must also cover conflicts, lost responses, and every other adapter outcome. The labels that establish results must come from the primitive's actual branches. Allowing a program author to draw a transition named `confirmed` would nullify the guarantee.
2. **Success may be unreachable.** In the [lab results](lab/protocols.json), an infinite loop holds an image and passes the exit check. A program that always denied publication would also satisfy the condition on success. For a time-limited borrow, the checker could reject every cycle that retains it, at the cost of excluding legitimate loops. Publication also requires tests that demand success under favorable conditions.

To reproduce the first case, run the following from `aivlang`. The result `('accepted', 3)` indicates that the verifier visited all three reachable pairs in the supplied graph.

```sh
python3 -B - <<'PY'
from docs.research.lab.protocols import PUBLISH, verify

key = "chapter 42 / rev 7 / request X"
graph = [("prepare", key, 1), ("confirmed", key, 2), ("ok", None)]
grants = {op for _, op in PUBLISH.steps}
print(verify(PUBLISH, key, graph, grants, PUBLISH.requires))
PY
```

For dynamic data, we could start by comparing resolved identities and requiring an explicit equality check when they come from independent reads. [Zhou et al., section 5.1](https://www.cs.purdue.edu/homes/suresh/papers/pldi24.pdf#page=15) show how to decide inclusion between symbolic automata when satisfiability is decidable for the necessary combinations of predicates. Even a small number of states per participant is insufficient. [Pachl](https://arxiv.org/abs/cs/0306121) documents the general undecidability of reachability problems with unbounded FIFO channels and studies tractable restricted classes.

## What plan could the AI receive?

[Mishra and Jagannathan](https://aegis-iisc.github.io/assets/pdf/OOPSLA23.pdf) already synthesize compositions of effectful operations by searching from both the preconditions and the desired result. [Hazel and ChatLSP](https://arxiv.org/abs/2409.00921) use the expected type and names in scope at a program hole to select useful context even in the presence of errors. In Aiv, [`context`](../../tools/cli/src/context.rs) works on a checked project. The [local probe](lab/context.py) found that an error outside the queried module [blocked all eight queries tested](lab/context.json).

We could test a representation that tracks authorized operations, established facts, and outstanding obligations per outcome at each program point. Permissions and facts would propagate forward from the entry point. Working backward from each exit would reveal what evidence is still missing. For chapter 42, revision 7, and request X, the compiler could generate the confirmation, conflict, and uncertainty branches and leave a hole for the editorial rule. The AI would receive the data that rule can inspect, its expected result, and a case it must reject. All information derived from an incomplete check would be marked provisional.

**Falsification criterion.** Compare three versions with identical authorized operations and hidden tests. The first would use a library of opaque receipts and signatures. The second would add a protocol checker. The third would also generate the partial plan and context for each hole. Measure errors accepted, valid programs rejected, contract maintenance time, total tokens, and repairs per task. Include revoked authorization, a receipt for another request, permanent denial, and an adapter that reports success before committing. The last case requires checking the receipt against independently observed state. If the library achieves the same correctness with less work, keep these rules outside the language core.

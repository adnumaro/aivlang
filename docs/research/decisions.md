# Design decisions and open questions

This page distinguishes product direction, mechanisms under evaluation and technical choices already present in Aiv 0.1.0. The record explains why a feature enters the language, stays in a library or is rejected.

## Product direction

| Decision | Rationale | When to revisit |
|---|---|---|
| Specify the product in natural language | The person who understands the problem describes the outcomes they need | Requiring code, formal contracts or compiler instructions to complete a task indicates an interface gap |
| Give the AI all programming work | Success means a verified, maintainable delivery | Record each manual intervention and why it was necessary |
| Preserve the original intent | A formal translation can change the request | When an example contradicts a sentence, show the difference before applying the decision |
| Discover and classify edge cases | Omissions in the text grant no authority | Review repeated questions and incidents caused by assumptions |
| Design observability with the operation | An apparently correct state can hide an incorrect effect | Mark any obligation without independent evidence as unverified |

## Engineering proposals

**Keep Gleam as a dependency.** The current system already supports experiments on typed code. A structural compiler change must justify its cost against an equivalent library. The [prior art review](prior-art.md) identifies techniques we can reuse.

**Separate intent from editing permissions.** The AI can propose new conditions. A proposal cannot itself change the baseline that judges it. An evaluator must receive the original policy and expectations outside the editable area. For sensitive operations, check current authorization again at execution time.

**Generate only what the contract determines.** Directory layout depends on the profile. At a minimum, each promised result needs an authorized path, the program must follow that path and a test must be able to expose a faulty adapter. A compiler cannot infer independently whether a business accepts a duplicate payment or lost data.

**Bound autonomous repair.** A compilation failure allows further edits under the same authorization. A product contradiction, exhausted budget or incompatible provider stops that part of the work. An incident involving external effects requires checking state before retrying or compensating. Rolling back a version cannot undo a dispatch or charge.

## Questions that shape the next versions

| Question | Decisive test | Consequence |
|---|---|---|
| Does an opaque type suffice for confirmations? | Exchange receipts from different requests and repeat the legitimate attempt | Keep the library if it prevents misuse at the same cost |
| What does the tool contribute to the AI? | Repeat held-out tasks under identical permissions with and without goal-specific context | Keep it if it reduces cost per correct task without sacrificing reliability |
| Is obligation analysis affordable? | Measure time, memory and valid programs rejected as module count grows | Reduce scope before introducing an impractical general check |
| Can the system recover from an incident without technical intervention? | Lose a response and revoke permission during recovery | Separate the historical outcome, current access and available safe action |
| What does observation cost? | Compare latency, memory and signal loss under equivalent load | Move work off critical paths or change providers |

## How this guide evolves

Each product change should update the original sentence, accepted and rejected examples, affected rules and verification procedure. Record the rationale and effective version. A new decision preserves earlier history. When an executable example changes, repeat the trial and update its evidence.

The December 19, 2026 edition brings together the comparative study, the 0.1.0 inventory and the autonomous development proposal. The [research index](README.md) preserves the initial study for context. The [roadmap](roadmap.md) is the current reference for implementation priorities.

The [change log](changelog.md) links each language revision to its tests. The [handoff guide](handoff.md) describes how to maintain one product reference. Our sources and data, including editable chapters, are in the [built-in archive](archive.md). Only external research destinations require connectivity.

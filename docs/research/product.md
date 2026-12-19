# From intent to software

The person responsible for the product describes **what should happen** in natural language. The AI writes all the software, tests it, delivers it within its granted permissions and maintains it. Aiv must make it possible to verify that the result meets the agreement.

## What we are building

Aiv is a programming language with a compiler and tools for autonomous development. Product engineers interact through a conversation about observable examples. The AI receives a precise contract covering permitted resources, possible outcomes, tests and runtime evidence.

The design hypothesis is that **one person can direct the entire product lifecycle without writing or reviewing code**. In the first trial, that person should be able to request a feature, resolve a behavioral question, see what shipped, report an incident and validate the fix. The trial fails if completing it requires interpreting a technical trace or correcting a line of code.

| Who | Responsibility | Limit |
|---|---|---|
| Product engineering | Express goals and examples, resolve competing interests and decide acceptable risks, permissions and costs | No need to choose patterns, libraries or concurrency mechanisms |
| AI | Analysis, derived contracts, architecture, code, migrations, tests, documentation, instrumentation, authorized deployment and repair | Cannot redefine the goal, grant itself authority or discard an acceptance test in order to pass |
| Compiler and Aiv Kit | Restrict operations, check code, locate obligations and explain failures | Can only check represented properties and the guarantees declared by trusted components |
| Evaluation and operations | Test behavior independently of the change, compare actual outcomes and limit exposure to failures | Must report what they could not observe and when they stop delivery |

## A behavior is the unit of work

> Publish the current revision of a chapter only once when two different people have approved it. Notify its followers.

“When” could mean that the second approval publishes the chapter automatically or enables the publish button. The AI must find an example that makes the difference visible. Once clarified, it should retain that decision and avoid asking again on every change.

The specification facing product engineering stays in natural language. Aiv Kit would link each sentence to its clarifications, the conditions the program must satisfy, its tests and the observations that enable ongoing verification in production. The product engineer can inspect those links and correct the expected behavior with another example.

## What counts as done

| Request state | Evidence required to advance |
|---|---|
| Interpreted | Examples explain the request and applicable decisions. Material differences have been resolved |
| Implemented | The AI produced all changes. They compile under the approved policy |
| Verified | Independent acceptance examples and adversarial tests pass. Cost and performance meet agreed limits |
| Available | The authorized version is active, with a tested way to stop it and restore service |
| Observed | Sufficient evidence exists for the agreed interval. Missing data and incidents are reported separately |
| Reopened | An observation contradicts a commitment. Contain the damage, reproduce the case and verify the fix again |

A compiled program can still violate the request. A feature with no traffic provides no evidence of quality in use. An individual operation may remain pending even when deployment succeeded. The interface must distinguish the state of development from the state of each operation.

## Where the product starts

The first end-to-end task will be publishing chapters. It starts with real business rules and ends in a result that can be checked without reading the program. The second will handle a late response that tries to update a reopened screen. If we can only solve the first, we will have built an editorial tool.

The [technical status](status.md) describes the working foundation. The [roadmap](roadmap.md) proposes a path from the compiler to autonomous delivery. The [experiments](results.md) and [evaluation protocol](evaluation.md) explain what remains to be measured.

## How to use this definition

This guide is the source of truth for Aiv. The [project handoff](handoff.md) identifies the latest verified revision, outstanding work and next step. The [release record](changelog.md) preserves changes and tests. The [principles](principles.md) guide decisions. The [history](history.md) and [diagrams](diagrams.md) explain how we got here.

Research and proposals document the rationale and intended design. A simulated example cannot establish that a capability exists. When program behavior contradicts the documentation, keep the discrepancy open until a test resolves it.

The guide works offline. Its [built-in archive](archive.md) contains our sources and evidence. Interactive examples run locally. They do not interpret free text, transmit data or modify applications. The experimental compiler remains a separate program.

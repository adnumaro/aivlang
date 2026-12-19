# Aiv · What can the compiler decide?

See [the current product chapter](current.md) and run `just brief`. This original research overview is archived through dev.11.

**This research is worth doing now.** How we represent identity, authority, time, and errors will affect the compatibility of future code. Mandating a particular pattern before studying several applications would tie us to one family of problems. I recommend a small, reversible investment.

Changing a single Boolean gave us the clearest example. [Two Aiv programs](results.md) declare the same operations, receive the same permissions, and produce identical compiler reports. When access is denied, one reports “denied” and the other “published.” Neither writes anything on that branch. What evidence should a function need to return success?

> Our hypothesis is that a single contract can guide the code an AI writes, verify execution paths, and specify the evidence each outcome requires. If a Gleam library and tool achieve the same result with less effort, we should keep them and narrow the language extension.

## Three decisions to make now

1. **Express the relationship between an action and its outcome.** Distinguish requesting, proposing, committing, observing, and delivering. Give intermediate states and confirmed actions distinct outcomes. Record uncertainty when a reply goes missing.
2. **Make authority and its lifetime explicit.** Sessions, revisions, turns, views, and buffers each have different validity conditions. A decision can become stale in transit. Only the owner of the change can confirm it still applies.
3. **Use compiler analysis to bound the AI's task.** Start from the result to be produced and find operations that could justify it under current permissions. Generate mechanical steps only when the contract determines them. Keep separate approval processes for policy, editable code, and acceptance tests.

## A recurring problem with different solutions

| Application | Failure | Missing evidence |
|---|---|---|
| Two editors publishing | Reporting two successful changes with only one stored row | A receipt per operation, version control, and observations from both clients |
| [Native editor and mobile app](interaction.md) | Applying an old result to a reopened window | Identity, generation, and revision at the point of use |
| [Kernel or device](systems.md) | Using a reference after a service restart | Authority and resource generation |
| [Augmented and virtual reality](interaction.md) | Treating an old image as current frame state | Time, frame of reference, and borrow lifetime |
| [Scientific computing](science.md) | Accepting a solution just because the computation finished | Unit, convergence criterion, and tolerance |
| [Transfers, data, and collaborative editing](data.md) | Assuming replica convergence makes a reservation valid | Appropriate invariant and coordination scope |
| [Agent edits](implementation.md) | Applying a patch validated against yesterday's contract | Dependencies and constraints that still hold |

An audio tool may discard an old control sample if the product allows it. A payment order needs persistent identity and a retry policy. Putting both through a durable queue or always dropping stale input would introduce different failures. The operation description should include the delivery contract. Infrastructure can choose a compatible implementation.

## Suggested reading

- **For language decisions**, start with [the proposal](proposal.md), read [the prior art that limits novelty claims](prior-art.md), and consider [the comparison with Gleam](evaluation.md).
- **For a large architecture**, see [functional programming](functional.md) and [data and coordination](data.md). They separate domain decisions, concurrency control, read models, and history retention.
- **For applications outside enterprise software**, see [systems](systems.md), [native applications and XR](interaction.md), and [science and robotics](science.md).
- **To audit the results**, see [the lab](results.md), [scripts and data](lab/), and [staged integration](implementation.md).

## Findings and open questions

- **Original local measurements.** With 1,024 helper modules and one call in `main`, the JSON context measured 49 tokens when one function was authorized and 18,487 when all 1,024 were authorized. The policies differ. This measures the size of the exposed interface. Task-level savings remain unknown.
- **Local evidence.** An opaque type prevented publishing a scientific report without going through a rule. An incorrect rule still compiled. Two concurrent operations that looked correct in isolation needed a shared commit point.
- **Model evidence.** A finite analyzer identified invalid paths in publishing and image release. It also accepted a loop that never returns a resource and a graph that hid branches. These failures delimit the proposal.
- **Open questions.** Can agents complete more tasks with fewer tokens? Does the benefit justify maintaining the contracts? Is runtime cost competitive under load? Local trials cannot answer these questions yet.

## What to try in the next release

**First experiment.** Use an opaque receipt library in Gleam and Aiv, introduce a nominal resource type, retain `Pending`, and confirm that the same test detects a receipt from another request. Protect the permission baseline outside the editing task. Keep directory changes optional.

**Second experiment.** Test bounded analysis of return paths and context queries on an incomplete program. Repeat with a window and a late response. Needing a new business keyword for every problem would indicate the wrong level of abstraction.

**Later decision.** Compare Aiv, Gleam, and Gleam with equivalent tools on held-out tasks. Keep only features that offer a measurable advantage or a guarantee a library cannot enforce in the core. Defer a permanent fork, a full native backend, and a universal architecture system.

## Study scope

This exploratory study took place on December 19, 2026, with six GPT-6.3 Astra agents using ultra reasoning and a shared synthesis. The selection deliberately spans software with durable histories and loops that discard data. It combines implementations, design documents, academic studies, and identified teaching examples. It makes no claim to statistical representation of the industry. Each chapter links sources next to the relevant claims.

The evaluation starts from [Aiv 0.1.0](../status-0.1.0.md) and the [earlier comparison of project structures](../architecture-by-goal.md). Tests use the local binary or separate models. The proposed commands, profiles, and guarantees remain outside the compiler.

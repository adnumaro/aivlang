# Aiv research and evidence

Read the [documentation](../guide/pages/introduction.md) for the current language. Start with [Aiv today](current.md) or run `just brief` for current research. Read the [agent handoff](handoff.md) before changing an operation.

| Question | Current chapters |
|---|---|
| Where do I start? | [Introduction](../guide/pages/introduction.md), [Kit](../guide/pages/introduction-to-the-kit.md), [examples](../../examples) |
| Which Kit and release should I use? | [Workspace](workspace.md), [release readiness](release.md) |
| How do I ship a service? | [Starter](starter.md), [Linux](linux.md), [collections](collection.md), [deployment](bundle.md), [BEAM compatibility](../../bench/beam/README.md) |
| How can I build a standalone program? | [Freestanding Linux ARM64](arm64.md), [optional inference example](../../examples/qwen/README.md) |
| How can a service reserve a key, apply a deadline and evolve a task? | [Typed commands](records.md), [transaction boundaries](web.md), [scale and recovery](evidence.md#record-commands) |
| What must change together? | [Related lists](related.md), [independent documents](documents.md), [collaboration](collaboration.md) |
| How are documents stored and moved? | [Authenticated pages](indexes.md), [split and rollback](repartition.md), [project placement](shards.md), [online moves](rebalance.md) |
| What works and what comes next? | [Status](status.md), [roadmap](roadmap.md), [changelog](../../CHANGELOG.md) |
| Which unusual ideas could make Aiv a different kind of language? | [Ideas to explore](ideas.md), [first prototype](../../bench/readings/README.md) |
| What did review find that the authors' tests missed? | [Review record](escapes.md), [reproductions](../../bench/escapes/README.md) |
| What belongs in the language? | [Principles](principles.md), [architecture](diagrams.md), [decisions](choices.md), [research](innovation.md) |
| What can a product require? | [Use cases](use-cases.md), [worked requirements](specification.md), [observability](observability.md) |
| How can an agent implement a request? | [Specification review](advice.md), [language](reference.md), [typed operations](operations.md), [impact](impact.md) |
| Can I run a complete example locally? | [Typed HTTP services](web.md), [task operations](../../examples/tasks/src/task.aivl) |
| Who controls the result? | [Local handles](protocol.md), [identity](access.md), [storage](storage.md), [delivery](dispatch.md) |
| How can a program call an external service and survive an unexpected answer? | [Outbound calls](outbound.md), [adapter example](../../examples/payments/src/adapter.aivl), [the same with people in front](../../examples/checkout/aiv.toml), [a list read page by page](../../examples/feed/aiv.toml) |
| Who approves what a program may send? | [Contracts](contracts.md), [gateway example](../../examples/gateway/contracts/outbound/gateway.seal) |
| Does it work on real tasks? | [Applications](evidence.md), [authors](../../bench/cold/README.md), [earlier measurements](measurements.md), [verification](changelog.md) |

The [documentation](../guide/pages/introduction.md) says what the current version does. Most chapters under Build and Run are frozen at an earlier version. The first lines of each name that version and the page of the documentation to read instead. The others are current.

Use `just chapters` to list the chapters and `just chapter changelog 0.3.1-dev.1` to read one version. Run `just docs-check` after editing.

## Research history

The earlier product proposal, architecture alternatives, use cases, platform research and measured failures through dev.11 belong to their original versions. See [the evidence index](changelog.md) to trace an older result to a version.

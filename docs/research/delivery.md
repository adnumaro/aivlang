# What reduced delivery cost?

**Historical decision in dev.4.** Use the verifier and shared libraries for ordinary Gleam as the baseline. See the [later trial](teaching.md) for the narrow exception tested in dev.5. Keep the local core editable, preserve existing Aiv applications and leave edition 2 experimental. The most useful improvements worked in both languages. The evidence still weighs against requiring a separate syntax.

## A decision about the core

[The original application](benchmarks.md) cost Aiv 3,548 submitted tokens in two attempts. Rust, Go, C++ and Elixir each needed one submission of 675–760 tokens. Gleam used 1,411 in one. This was a real disadvantage for Aiv in the task as offered. Language familiarity, data structures, instructions and compiler behavior all contributed to the comparison. Adding libraries later cannot erase the original result.

The six crates under [core](../../compiler/README.md) give us a versioned type checker and access to resolved calls. Maintaining that code requires tracking upstream fixes, diagnostics, snapshots and compatibility. Ownership of the code is a maintenance decision. It supplies no evidence that users need another grammar. Aiv-specific declarations already require conversion to ordinary Gleam. Parentheses would add a further conversion cost.

The [normal Gleam path](../../tools/cli/src/gleam.rs) now checks the actual files. With an explicit policy, a supported project can keep its source and build with the stock compiler. Aiv Kit still uses our local core for analysis, so this experiment does not show that we can discard the local core yet.

## What twelve new submissions cost

Three fresh authors per language and library condition received the same [publishing requirements](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/brief.md). The [plan](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/agents/plan.json) allowed two repairs. **All twelve passed on the first attempt** across 70 batches and 15,203 events each. All twelve source hashes differed. This is one product task under one model configuration. It provides no measured first-pass error reduction between these four groups.

| Profile | Three submissions in tokens | Median source | Median visible total |
|---|---|---:|---:|
| Aiv + dictionary | 801, 821, 815 | 815 | 1,520 |
| Aiv + flow | 571, 531, 571 | 571 | 1,419 |
| Gleam + dictionary | 805, 779, 818 | 805 | 1,500 |
| Gleam + flow | 566, 536, 537 | 537 | 1,375 |

[The shared library](../../packages/core/flow.gleam) takes over partitioning, revisions, retry history and order. The agent defines the key, gate, transition and rendering. With flow, median submitted source fell **29.9% in Aiv and 33.3% in Gleam**. Adding the 569-token brief and the language and library cards reduced the savings to **6.6% and 8.3%**. The flow card adds 143 tokens. A generated manifest for flow costs another 37 or 39 tokens respectively, outside the agent exchange.

[Raw submissions and timings](../../bench/agents/results.json) count visible components separately with `o200k_base`. No provider billing, hidden reasoning, cache, orchestration, tool traffic or library development cost is included. These new arms used shorter instructions than the original trial. Compare within this table. Comparing 3,548 directly with 571 would mix distinct experiments.

## Which failures disappeared?

**Unchanged source.** [The stock Gleam experiment](../../bench/agents/overlay.py) built six original Gleam files with Gleam 1.19.2 and passed each file through `aivk check-gleam` with policy outside the program. No declaration was rewritten. Each program retained the correct outputs. The subset requires approved modules, explicit contracts, checked library copies and no application-level foreign calls.

| Eight controlled changes on one workflow | Gleam alone | Gleam with policy | Aiv |
|---|---:|---:|---:|
| Type mismatch | Reject | Reject | Reject |
| Logging without permission, logging in a pure function or in a flow step | Accept all 3 | Reject all 3 | Reject all 3 |
| Panic, anonymous callback or prohibited import | Accept all 3 | Reject all 3 | Reject all 3 |
| Incorrect authorization gate | Accept | Accept | Accept |
| Total rejected | 1/8 | 7/8 | 7/8 |

[The control report](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/agents/overlay.json) includes policy violations. Some rejected code is valid general-purpose Gleam. These are selected controls, not frequencies of mistakes in practice. The authorization mutant produced **6,929 wrong observations out of 15,203** in 67 batches under both compilers. Only comparison with the intended behavior exposed the defect. Keep this study separate from the earlier seven credit-operation controls.

**Known syntax failures.** [Replaying seven archived Aiv first drafts](../../bench/edition/README.md) accepted three in edition 1 and seven in edition 2. All 51,203 observations then matched. Four malformed, type and permission controls remained rejected. On the three tasks with repair history, the most this could have saved is 1,947 of 4,307 submitted tokens and 141 feedback tokens. The rule was designed after observing these errors. Just using the existing checked brace suggestions is a cheaper compatibility alternative. New projects stay on edition 1.

## What a single edit needs

[The operation editor](../../tools/cli/src/operation.rs) reads one annotated public operation, keeps its signature and module policy fixed and checks a proposed body against the entire project. Three private application slices exposed 50 operations. One lacked a complete signature. All 49 eligible bodies round-tripped with only the enclosing newlines added.

- Across 49 separate edits, sending the module each time took **37,144 tokens**. The operation plus policy took **7,135**, a drop of 80.8%. Three very small modules were cheaper whole.
- Adding all public types and context each time raised the cost to 34,160. Sending the original definition alone took 4,311 but omitted the policy. Request types only when needed. Cached or targeted diffs could be cheaper.
- Two separately authored body changes passed 450 checked values per version. Always-success alternatives still compiled and failed 41 of 60 and 202 of 210 test vectors. Wrong types and sibling declaration injection were rejected. Only aggregate private results are public. These are selected changes in synthetic replicas, without full product or production coverage.

## What survived an interruption?

A separate author derived the [reference chronology](../../bench/durable/oracle.py) from a [stock reservation requirement](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/durable/brief.md). Two other authors supplied complete decision functions. Another supplied a single expression reused by both languages. The [runner](../../bench/durable/trial.py) admits that expression through the same scoped Aiv envelope before building each version. The Gleam module uses its own ordinary declaration and policy.

| Delivery | Source tokens | Brief and card | Total visible |
|---|---:|---:|---:|
| Aiv function | 65 | 268 | 333 |
| Gleam function | 61 | 260 | 321 |
| Shared expression | 40 | 264 | 304 |

Each of the four builds passed **2,034 requests**, with 328 writes, 349 historical replays and 1,357 rejections. An independent database connection compared every balance and receipt after every request. The [host](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/durable/HOST.md) enforces authority, identity, revision and arithmetic. The agent supplies the pure decision. The host checks some of the same rules as the submitted code. Its cost and trust are real.

For each complete function, four child processes exited at specified points. Three interruptions rolled back. After commit, the reply could be lost and the next retry recovered the original receipt. Eight independent clients issued 32 requests across four races and committed exactly eleven writes. Six malformed worker behaviors left both tables empty. Six deliberately misleading outcomes were detected, including a fabricated success and a write to the wrong account. The answer and trace could both look correct while the database was wrong.

[Recorded outcomes](../../bench/durable/results.json) cover process exit on a local SQLite database. This experiment uses reviewed code, a serialized writer and an in-memory trace. It offers no OS sandbox, protected secret corpus, hardware failure test or distributed durability. Ordinary `aiv/flow` and `aiv/once` remain in memory.

## Six-language rerun

The [five rerun reports](../../bench/runs/check.py) preserve the baseline inputs, expected outcomes and non-timing measurements. The table shows milliseconds for a batch of 2,000 events, taking the median of 33 warmed samples per program. It excludes compilation, startup and transport.

| Original accepted program | Long path | 200 projects |
|---|---:|---:|
| Rust | 0.573 | 0.136 |
| Go | 0.587 | 0.181 |
| C++ | 0.691 | 0.195 |
| Elixir | 1.398 | 0.764 |
| Gleam | 2.362 | 1.222 |
| Aiv | 18.391 | 14.372 |

[Switching compilers](../../bench/runs/dev4/speed.json) kept the original Aiv algorithm near 18 ms. The [earlier dictionary implementations](../../bench/runs/dev4/indexed.json) brought the Aiv path to 1.383 ms and Gleam to 1.387 ms across three programs each. In the **new** matched set, Aiv dictionary and flow both took about 1.405 ms on the long path. With 200 projects Aiv rose from 0.817 to 0.918 ms. Gleam rose from 1.267 to 1.447 ms on the long path and from 0.831 to 0.889 ms across projects. Flow saved code, with a measurable overhead in some workloads. Keep the low-level dictionary available.

Also inspect the rerun [function throughput](../../bench/runs/dev4/results.json), [shared owner contention](../../bench/runs/dev4/contention.json) and [growth](../../bench/runs/dev4/scale.json). A fixed 226-byte root context across the growth test says nothing about the cost of a new domain contract.

## What would justify another language?

Use the same scoped editor, host, libraries, permissions, model configuration and stopping budget on both sides. Hold out fresh changes in a second domain and a schema migration. Run candidates without access to the evaluator, issuer or stored answers. Reject missing writes, incorrect targets, unsafe recovery and false success even when the response looks right. Capture provider usage, failed attempts, human interventions, elapsed time and maintenance cost. Publish paired differences over independent tasks and uncertainty, including failures.

Until that comparison shows a meaningful advantage for separate syntax or a necessary guarantee unavailable to checked Gleam, prioritize the shared verifier. A result favoring Gleam is a useful outcome of this work.

Reproduce with `just bench-check` at the [tag of dev.11](../../bench/README.md#replay-an-old-trial) after installing its toolchains. Code and cases are public regression evidence now. The authors worked under separate instructions in a common environment. Passing checks establish local reproducibility. Independent audit and generalization remain open.

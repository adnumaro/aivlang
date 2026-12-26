# Does Aiv earn its own language?

**Historical baseline from 0.2.0-dev.3.** See the [dev.4 decision and retest](delivery.md) for updated measurements. The original recommendation was to freeze syntax. Six languages solved the same application. Aiv caught two extra effects, but the same check on Gleam caught both. Giving both languages the same dictionary changed the outcome more than switching compilers. This is a decision about the next experiment, based on a single machine and a single agent configuration.

## Product test · from a brief to a running application

The [brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/brief.md) asks for a publishing application with project isolation, revocable editors, replayable request IDs, mutable graphs and immutable publication snapshots. A separate agent implemented the [reference](../../bench/workflow/oracle.py) from the brief. The runner compared five fields after **every one of 15,203 events** across 70 batches. These included 7,683 successful mutations, 5,102 rejected requests, 1,213 retries and 1,205 public reads. The application stores everything in memory.

| Language | Attempts | Accepted source tokens | All submitted tokens | Long path, ms | 200 projects, ms |
|---|---:|---:|---:|---:|---:|
| Aiv | 2 | 1,775 | 3,548 | 18.43 | 13.99 |
| Gleam | 1 | 1,411 | 1,411 | 2.33 | 1.24 |
| Elixir | 1 | 760 | 760 | 1.40 | 0.73 |
| Rust | 1 | 675 | 675 | 0.60 | 0.14 |
| Go | 1 | 737 | 737 | 0.58 | 0.17 |
| C++ | 1 | 725 | 725 | 0.68 | 0.19 |

The two rightmost columns time **2,000 events per batch**. Each value is the median of 33 samples across three processes after warmup. Timing excludes compilation, startup, fixture preparation, transport and verification. Every timed call returned the expected observations. The [raw attempt record](../../bench/workflow/results.json), [timing series](../../bench/workflow/speed.json) and [workloads](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/speed.md) distinguish code quality from execution speed.

**Why was Aiv slow?** The submitted solution scanned a growing list of past grants and successful requests. The Gleam submission maintained indexes. Compiling the first algorithm with Gleam still took 17.94 ms on the long path. Compiling the second with Aiv took 2.24 ms. Both were valid. The requirements imposed no response-time budget. A compiler cannot infer the expected traffic, workload or retention policy from the data types.

**Why was Aiv verbose?** Both Aiv and Gleam lacked a collection library under the original task rules. Other languages had standard maps and sets. Aiv also needed a second submission after using parentheses to group a Boolean expression. The first table measures what these environments delivered. It cannot isolate syntax.

## Change one capability · a typed dictionary

We added [an immutable dictionary](../../packages/collections/dict.gleam) backed by Erlang maps. Aiv permits it through the manifest, while the Gleam build receives the identical module. Three fresh agents per language received the same application brief plus a matching API description. All six submissions passed all 15,203 observations on the first attempt. No changes were made to the original submissions or their scores.

| Compiler | Three source token counts | Median tokens | Median long path, ms | Median 200 projects, ms |
|---|---|---:|---:|---:|
| Aiv | 1,296 · 1,269 · 1,295 | 1,295 | 1.45 | 0.77 |
| Gleam | 1,147 · 1,269 · 1,234 | 1,234 | 1.36 | 0.88 |

Aiv's median submission was **27% shorter** than the first accepted Aiv solution and its median long path took about **one thirteenth** of the time. This is an observed difference between new implementations. The API guidance, algorithms and authors also changed. The [six new submissions](../../bench/workflow/indexed.json) do not establish an Aiv advantage over Gleam. Keep the library and add workload and latency criteria to future requests. Forcing a specific collection into the grammar would overfit this trial.

## Simpler programs · cost and iteration

The [shared requirements](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/base.md) cover a delivery fee and an inventory ledger with five operations, ordering rules, version checks, retries and conservation of stock. The [change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/change.md) adds direct shipment in bundles of three. All six accepted implementations passed 3,000 fee cases, 9,000 base ledger cases and 9,900 extended ledger cases, including reruns of earlier inputs. Every agent completed the change in one submission.

| Language | Fee attempts | Fee tokens | Ledger tokens | Changed ledger tokens | Total submitted | Lines added / removed |
|---|---:|---:|---:|---:|---:|---:|
| Aiv | 2 | 172 | 415 | 457 | 1,216 | 4 / 1 |
| Gleam | 2 | 176 | 430 | 483 | 1,265 | 6 / 2 |
| Elixir | 1 | 120 | 483 | 544 | 1,147 | 5 / 1 |
| Rust | 1 | 116 | 370 | 414 | 900 | 5 / 1 |
| Go | 1 | 132 | 339 | 380 | 851 | 6 / 1 |
| C++ | 1 | 153 | 454 | 500 | 1,107 | 7 / 1 |

Fee and ledger columns count accepted source. Total includes the complete first files, repairs and a complete changed ledger. It excludes the 426-token brief, 77-token change, language-specific signatures, feedback and tools. The graph brief was 569 tokens. Counts use `o200k_base`. They measure delivered text, not total model consumption, financial cost or time to delivery.

In [three first-draft trials](../../bench/repeats.json) per language, all 18 ledgers passed. The six Aiv and Gleam fee drafts all failed on grouping parentheses. The other twelve fee drafts passed. Some generated files were byte-identical across sessions. This is a repeatable failure mode under this prompt, not an estimate of population error rates.

**Tooling response.** After seeing the failures we implemented [checked suggestions](language.md). Replaying the three Aiv fee drafts repaired four delimiter bytes in each. The same approach, extended to nested Boolean conditions, repaired four bytes in the original Aiv application and all 15,203 events passed. The [fee replay](../../bench/equivalence.json) and [application replay](../../bench/workflow/results.json) are retrospective. A prospective trial must test unseen defects and charge for failed suggestions.

## Performance · useful work per second

Median million calls per second on an Apple M1 Pro. Each sample calls one accepted function 8,388,608 times over 2,048 preloaded inputs. One warmup precedes nine measurements. The table shows one and eight workers. The interactive view includes four workers.

| Language | Fee · 1 | Fee · 8 | Ledger · 1 | Ledger · 8 | App build, ms |
|---|---:|---:|---:|---:|---:|
| Aiv | 37.28 | 173.13 | 19.89 | 101.67 | 492.7 |
| Gleam | 37.44 | 205.51 | 19.80 | 110.38 | 282.1 |
| Elixir | 40.41 | 203.67 | 19.01 | 86.35 | 357.7 |
| Rust | 824.34 | 3,467.03 | 171.21 | 942.46 | 355.9 |
| Go | 556.26 | 1,978.23 | 50.04 | 310.77 | 188.0 |
| C++ | 817.10 | 3,289.01 | 181.89 | 857.57 | 640.2 |

The [full results](../../bench/results.json) include raw samples, medians, deviations, launch times, versions and hashes. These are CPU-bound loops with no shared state. Native calls may inline. BEAM uses dynamic dispatch and tuples. The caller, data layout and checksum contribute to the cost. Build medians cover three application builds with different harness work. Escript drivers compile at launch. A small difference on one machine is inconclusive.

As a control, both updated programs from each of Aiv and Gleam were compiled in both systems, changing only the declaration. All four comparisons produced [identical BEAM instructions](../../bench/equivalence.json) after removing line metadata. The timings do not establish a compiler speed penalty for Aiv in these functions.

## Which failures were detected?

[Seven seeded defects](../../bench/mutations.json) exercise a separate credit operation, outside the agent tasks. Each system first accepts the clean program. Aiv rejected four defects at compile time. Gleam, Go, Rust and C++ rejected two. Elixir rejected one. The additional rejections came from a forbidden print and a deliberate abort under a purity contract. Applying that Aiv contract to the same Gleam operation also rejected four. This control reuses the Aiv checker and Gleam runtime results.

| Observation | What it exposed | What it missed |
|---|---|---|
| Compiler and declared permissions | Wrong call shape, types and disallowed effects in Aiv | A plausible but false answer |
| Public response | The wrong reported amount | A dropped update that still reports success |
| Next state | The dropped balance update | A threshold never reached by the original input |
| Larger witness | Rounding down an unintended 10% fee finally changes the balance | Unknown rules and untested boundaries |

The original threshold error escaped every system until the amount increased from 3 to 10. These are deliberately selected examples. Four out of seven must never be reported as a general defect detection rate.

## Concurrency and observability

The [Aiv contention trial](../../bench/contention.json) covers 1, 4 and 8 BEAM clients on four schedulers with shared and distinct keys. It exercises one real owner for all conditional writes. Across five measured samples per profile, 133,120 calls produced 40,960 first successes, 40,960 successful retries and 51,200 duplicate responses. Outcomes matched expectations. First calls overlapped in 10,237 of 10,240 multi-client rounds.

At eight clients with a shared key, the median batch of 4,096 calls took 10.55 ms without the in-memory listener and 12.92 ms with it. For separate keys the medians were 13.38 and 16.08 ms. This measures roughly 20–23% extra elapsed time for these profiles. The separate JSON Lines stream to standard error was disabled. The listener observes a trusted owner and cannot independently prove durable effects. All keys still serialize. Process supervision, retention limits, multiple nodes and restart recovery remain open.

## Growth and real application boundaries

[Unchanged callers](../../bench/scale.json) compiled at 1, 32 and 256 call sites before and after the shipment change in all six languages. Five aggregate reserve probes passed. The API deliberately stayed stable. A breaking schema change or distributed migration could give a very different result.

With 0, 32, 256 and 1,024 unrelated Aiv modules, the same context response stayed at 226 bytes. Median CLI time rose from 7.03 to 74.86 ms. Context size can remain bounded while analysis time grows. A separate module with ten public types exposed the opposite failure. A tiny answer omitted the information needed to construct data. The optional `--types` response expanded it from 72 to 1,096 bytes.

Two additional local application trials used private reference code and synthetic data. Only aggregate observations are recorded here. They are outside the publicly reproducible set.

- A public catalogue reader passed 16 HTTP tests and the original delivery checker on synthetic assets. The host still handled HTTP, serialization and compression. A five-connection backlog lost 453 of 512 requests at eight clients. Raising the host backlog to 64 yielded 512 matching replies. Aiv code was unchanged. A separate editorial trial uses Aiv for validation and state decisions. Eight groups included 1,200 transitions with a separate same-author reference and two competing writers. A SQLite host recovered from two terminations before commit and replayed the same receipt after a commit with a lost response. That protocol is implemented by the host.
- A separate isolated run passed seven original framework tests with 152 assertions. Direct comparison with the original validator and model used synthetic data and two stubbed projection hooks. Strict inputs agreed on 211 of 249 validations and 18 of 26 lifecycle states. An optional host conversion matched all 275 observations. The strict profile stays the default because accepting a Boolean as the integer one is a product choice. Passing reference tests on the original system cannot establish replica parity.
- A graph editor slice matched 48 access decisions, 168 pin checks, 162 structural cases and 1,501 debugger steps in 130 sequences. A separate disabled-choice case intentionally diverged from a direct debugger call. The structural report matched on a chain of 50,000 nodes. The trial also rejected 13 compiler mutations. No full collaboration service or client was replicated.
- Replacing the editor’s AVL tree with the dictionary changed one of 15 handwritten modules and one import. All four consumer contexts stayed byte-identical. Application and manifest fell from 9,770 to 9,319 tokens. Building the debugger index improved from 43.50 to 33.01 ms in a nine-sample run. Playback with 50,000 undo frames increased from 15.81 to 62.66 ms. A second harness confirmed the direction with a smaller gap. Structural equality for identical entries inserted in opposite orders changed from false to true. Unchanged signatures alone cannot certify behavioral compatibility. Keep both implementations and test history-heavy workloads before choosing.

## How to reproduce and what to decide next

See [tool versions and replay commands](../../bench/README.md). At the tag of dev.11, run `just bench-check` for correctness and `just bench-run /tmp/aiv-fresh-run` for fresh timings. The public submissions, prompts, reference programs and timing series are embedded in this guide.

The design follows [Anthropic's distinction between transcripts and outcomes](https://www.anthropic.com/research/demystifying-evals-for-ai-agents), [OpenAI's use of shared outcome checks across languages](https://openai.com/index/low-resource-programming-languages/) and [DeepMind's evaluation of generated programs on tests](https://deepmind.google/blog/competitive-programming-with-alphacode/). [OpenAI's review of public benchmarks](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/) motivates checking ambiguous cases and avoiding reuse of exposed tasks as hidden evaluation. No provider scores were imported. No cross-provider model comparison was performed.

**Next decision.** Keep separate Aiv syntax on hold. Run the same independently protected specification against ordinary Gleam with equivalent checks, an Aiv service and a conventional implementation. Include durable writes across termination, incompatible changes and a host that lies about success. Charge all tool and model calls. Compare accepted deliveries under fixed budgets across agents and domains. Any expanded authority or false success fails the task. If the Gleam solution matches the protection at equal or lower total cost, ship the smaller kit and library.

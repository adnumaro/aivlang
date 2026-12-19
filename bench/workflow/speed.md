# How the publishing application scales

All six accepted submissions passed the original correctness trial. Their running times diverged as the history grew. In the 2,000-event path test, **the Aiv submission took 18.43 ms and the Gleam submission took 2.33 ms**. Swapping the compilers preserved most of that gap. The [follow-up experiment](indexed.json) gives both languages the same indexed collection and checks how new agents use it.

## Reproduce the comparison

Use the same toolchains as the [application trial](trial.py) and build Aiv first. From the repository root, run the following commands.

```sh
uv run bench/workflow/speed.py --check
uv run bench/workflow/speed.py > /tmp/workflow-speed.json
```

The check validates the saved sources, traces, checksums and statistics, then rebuilds all eight configurations and checks every output on each workload once. The second command produces a new timing report. The [recorded report](speed.json) contains tool versions, execution order, hashes, raw timings including warmups, medians and median absolute deviations.

## Median milliseconds per complete batch

Each size is an event count. Rows identify the submitted implementation and the compiler used. The bottom two rows are controls.

| Submission | Compiler | Path 100 | Path 500 | Path 2,000 | Interleaved 100 | Interleaved 500 | Interleaved 2,000 |
|---|---|---:|---:|---:|---:|---:|---:|
| Aiv | Aiv | 0.0429 | 0.6830 | 18.4336 | 0.0329 | 0.5948 | 13.9897 |
| Gleam | Gleam | 0.0495 | 0.4050 | 2.3323 | 0.0166 | 0.1780 | 1.2408 |
| Elixir | Elixir | 0.0437 | 0.2343 | 1.3980 | 0.0193 | 0.1321 | 0.7341 |
| Rust | Rust | 0.0115 | 0.1064 | 0.5966 | 0.0044 | 0.0276 | 0.1411 |
| Go | Go | 0.0162 | 0.0951 | 0.5797 | 0.0088 | 0.0423 | 0.1745 |
| C++ | Clang | 0.0144 | 0.1280 | 0.6813 | 0.0080 | 0.0435 | 0.1930 |
| Aiv | Gleam | 0.0473 | 0.6934 | 17.9442 | 0.0310 | 0.5961 | 14.0771 |
| Gleam | Aiv | 0.0460 | 0.4157 | 2.2433 | 0.0173 | 0.2179 | 1.2775 |

The [Aiv solution](solutions/aiv/repair1/workflow.aivl) indexes graph nodes, but searches lists of successful operations to check editor grants and prior request IDs. Consecutive fresh edits after one grant force repeated scans of a growing history. The [Gleam solution](solutions/gleam/first/workflow.gleam) uses binary trees for project, editor, node and receipt lookup. The controls change only `pub pure run(` and `pub fn run(` in temporary copies. Both compilers can express both algorithms. The experiment isolates the overall choice of implementation, including differences in cycle detection and memory allocation. It cannot attribute a precise fraction of the delay to one function.

## Protocol

* **Path.** An owner grants one editor access. The editor inserts a chain of 98, 498 or 1,998 distinct nodes with randomized identifiers and signed scores. The owner publishes from the head.
* **Interleaved.** The same six node identifiers are reused across 10, 50 or 200 isolated projects. Each receives a grant, six edits, an exact historical retry, a stale deletion and a publication. The test visits every project for one operation before moving to the next operation.
* **Correctness.** The [generator](speed.py) uses the [reference evaluator](oracle.py). Every call starts from empty application state. Each driver compares every observation field against the expected vector after stopping the timer, then emits a checksum that the runner verifies independently.
* **Measurement.** Each of three rounds launches a fresh process for every configuration in seeded shuffled order. Within a round all configurations see the same shuffled order of six workloads. Each workload receives four warmup calls followed by eleven measured calls. The table gives the median of 33 measured calls per cell. Each clock brackets the application call on preloaded input, including result construction. Compilation, process startup, decoding, copying the input, verification and reporting fall outside the timed interval. The native drivers use an indirect call or an optimization barrier and consume all output.
* **Limits.** One Apple M1 Pro, one accepted implementation per language, a single application caller and synthetic data bounded by the 2,000-event specification. Memory reclamation can occur inside or outside timed intervals. Scheduler effects, short call durations and heap reuse contribute to variation. The median absolute deviation reaches about 22% of the median in one cell. Small differences between implementations should be treated as inconclusive. The trial measures local computation without storage, network traffic, durability or concurrent writes.

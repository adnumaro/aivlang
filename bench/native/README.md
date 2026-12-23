# Extended ledger on BEAM and native C++

The question is how much execution and build time changes when the same
[edition 2 rules](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/rules/1/changed.aivl) and
[schema](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/contract.toml) target a checked signed 64-bit C++
function. The six [original submissions](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/submissions) implement the same
[ledger](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/base.md) after the [requirement change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/change.md).
Ordinary Aiv, rules on BEAM and the two checked native code generation strategies have separate entries.

## Results

All nine programs matched all nine returned fields on 9,900 cases. At one
worker the default generator delivered 1.59 times the compact throughput
and 8.06 times the throughput of the same rules on BEAM. It reached 93.1%
of handwritten C++ throughput. Units are million calls per second.

| Program | 1 worker | 4 workers | 8 workers | Median build (ms) |
|---|---:|---:|---:|---:|
| Aiv, specialized i64 | 170.160 | 674.386 | 907.383 | 636.931 |
| Aiv, compact i64 | 107.184 | 414.360 | 653.562 | 642.111 |
| Aiv rules, BEAM | 21.109 | 75.366 | 122.601 | 482.159 |
| Aiv function, BEAM | 19.258 | 74.056 | 113.428 | 492.394 |
| C++ | 182.761 | 708.477 | 988.339 | 632.192 |
| Rust | 182.742 | 704.047 | 1,065.665 | 364.657 |
| Go | 52.279 | 199.815 | 312.056 | 153.350 |
| Gleam | 20.441 | 75.885 | 118.872 | 270.449 |
| Elixir | 18.589 | 62.653 | 108.379 | 357.274 |

The median native build paired 5.943 ms for header generation and writing
with 630.988 ms for Clang (individual stage medians). The native compiler
specializes small route tables. Its `--compact` control shares the transfer
block and keeps the original checked arithmetic. The [first run](initial.json)
and [its runner](initial.txt) predate specialization. Replay checks that the
original header, program inputs, row outputs and checksum still match. Timing
comparisons above use the [new interleaved run](results.json) only.

Eight-worker dispersion is substantial. The median absolute deviation of
batch time reached 16.4% of median duration for Rust, 10.3% for C++ and
6.4% for the specialized path. Avoid ranking closely spaced high-worker results.

The recorded host used an Apple M1 Pro with 10 logical CPUs and macOS 27.2.1.
Tools were aivc and aivk 0.2.0-dev.5, Apple Clang 21.0.0, Rust 1.100.1,
Go 1.27.5, Gleam 1.19.2, Elixir 1.20.5, Erlang/OTP 29 with ERTS 17.0.6
and Python 3.13.12.

## Reproduce

Use the [benchmark toolchains](../README.md) from the repository root.

```sh
just build
export PATH="$PWD/.tools/bin:$PATH"
uv run bench/native/run.py --check
uv run bench/native/run.py > /tmp/aiv-native.json
```

The first run recompiles all nine programs once, checks all outputs, runs
one warm-up and one measured batch per worker count, and audits the stored
timing statistics. The second collects new timings. [The runner](run.py)
records machine details, raw samples and summaries separately from the
reproducible source, header, input and observation hashes. Changes in elapsed
times alone do not fail a replay.

## Comparison protocol

1. Build each program in a fresh directory in each of seven shuffled rounds.
   The build timers include compiler process startup. Project setup, toolchain
   installation and building the compilers themselves are excluded. Shared
   toolchain caches remain enabled. Native drivers compile at build time.
   The BEAM driver compiles at startup.
2. All three C++ programs use the same [driver](../drivers/native.cpp), fee source
   and `clang++ -std=c++23 -O3 -pthread` command. The new path times
   `aivc cpp ledger.step input` through writing the header, then times the
   C++ compile and link. Total build times pair both stages within each round.
   [The adapter](adapter.cpp) passes twelve inputs and returns nine outputs.
   Business rejections return a status. Arithmetic overflow aborts this trial.
3. Check every field of the final builds against the [Python oracle](../oracle.py)
   on all 9,900 distinct extended cases. The bounded corpus stays within the
   native integer range. Equivalence on these inputs does not establish
   equivalence to BEAM's arbitrary precision arithmetic for all inputs.
4. Reuse the [original sampling plan](../plan.json) and
   [dataset generator](../run.py). The 2,048 preloaded inputs include 766
   successful transfers, 255 exact retries and 1,027 rejections. All six
   routes and all eight statuses occur. Each batch repeats these rows
   4,096 times for 8,388,608 calls total, split evenly across 1, 4 or 8
   workers. Every batch, including each warm-up, must produce the oracle's
   weighted sum of all nine output fields, 1,396,521,574,400.
5. Shuffle all program and worker combinations in each of three blocks with
   seed 19122026. Each combination starts a fresh process per block with one
   warm-up and three timed batches. Throughput divides total calls by the
   median of nine batch times. The recorded MAD is the median absolute
   deviation of the durations.

Times include worker creation, input lookup, calls and checksum accumulation.
They exclude process startup, input parsing and external I/O. Native compilers
can inline operations. The BEAM driver dispatches via module names and uses
tuples. Workers execute independent calls on supplied state. There is no
shared ledger, storage, lock contention, service boundary or BEAM-to-native
bridge. These measurements cannot establish end-to-end application speed,
correctness under contention or authoring cost.

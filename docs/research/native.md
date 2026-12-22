# What an independent compiler buys us

**Aiv can now compile the same transfer into a BEAM application or a standalone native function.** One worker performed 170.16 million native calls per second, compared with 21.11 million for the same rules on BEAM. Handwritten Rust and C++ both exceeded 182 million. The comparison covers one pure integer operation on supplied state. Application throughput remains an open question. The [freestanding Linux ARM64 experiment](arm64.md) is a separate output path for whole standalone programs and excludes transitions.

## What was built from scratch

The [independent Rust crate](../../compiler/transition/Cargo.toml) reads the manifest, tokenizes the selected body, parses typed expressions, checks fields and routes, and builds a single plan. Its build graph contains no Gleam compiler or Erlang dependency. The source language is intentionally narrow. It can express movements between balances, status returns, arithmetic checks and simultaneous metadata updates. It cannot compile an arbitrary Aiv module.

| Stage | Responsibility |
|---|---|
| Input | The [manifest](../../compiler/transition/src/manifest.rs) fixes names, argument order, state layout and optional movement authority. The [scanner](../../compiler/transition/src/lexer.rs) preserves original byte offsets |
| Typed plan | [Expression typing](../../compiler/transition/src/expression.rs) separates Boolean guards and integer terms. The [parser](../../compiler/transition/src/lib.rs) requires one movement and rejects illegal writes |
| Application | Kit lowers the plan to a pure function. The existing core checks the complete application, effects and exports, then emits Erlang for BEAM |
| Native | [aivc](../../compiler/transition/src/main.rs) compiles one declared transition. The [emitter](../../compiler/transition/src/native.rs) writes a C++23 header. Clang does machine code generation and linking |
| Review | A bounded [interpreter](../../compiler/transition/src/witness.rs) can compare two bodies. A separate [runner](../../bench/native_validation/witness.py) verifies the reported outputs in the actual native executables |

Building a new machine-code generator, modifying the Erlang VM and maintaining a separate scheduler would each introduce a new maintenance and validation problem. The prototype reuses Clang and its [checked arithmetic builtins](https://clang.llvm.org/docs/LanguageExtensions.html#checked-arithmetic-builtins). It leaves the normal runtime intact. Erlang already [generates native instructions with BeamAsm](https://www.erlang.org/doc/apps/erts/beamasm.html). The different data layouts, dispatch paths and integer representations all contribute to this result. The trial cannot isolate the cost of the virtual machine.

## Reproduce the two outputs

```sh
cargo tree --locked -p aiv-transition --depth 1
just build
./bin/aivk run examples/transfer
./bin/aivc check inventory.step examples/transfer
./bin/aivc cpp inventory.step examples/transfer
./bin/aivc build inventory.step examples/transfer -o bin/stock
printf '10 0 0 9 2 1 4 9\n' | ./bin/stock
```

The [input](../../examples/transfer/aiv.toml) gives ten free units and none held or sent. Action 1 requests four units at the current revision, 9. The output is `6 4 0 10 9 0`. It includes the previous revision, 9, and success code zero. Each line stands alone. The program does not save that result as the next input. The output executable must have a new name. The [CLI tests](../../bench/native_validation/cli.py) verify 28,224 rows, six rejected inputs and the overwrite guard.

**Numeric contract.** BEAM supports integers larger than a signed 64-bit machine word. The native profile checks every evaluated arithmetic intermediate. A representable final answer can still require an unrepresentable temporary. Guards short-circuit in source order. The native target evaluates the selector after the stops and the quantity after it finds a route. Each failure status returns the initial state. Overflow returns `false` from the generated function without publishing even one output field. A caller must treat this as a failed evaluation. It cannot interpret an old output buffer as a reply.

The header defines `aiv_input_count`, `aiv_output_count` and `aiv_step(in, out)`. The host must supply correctly sized buffers, with the input row in contract order. The buffers may overlap. The C++ driver is for a trusted host. The generated function has no storage, callbacks, network access or scheduler. Aiv does not validate unrelated application code in this standalone mode.

## What changed between the two native versions?

The first version selected two array indices at runtime and reused the transfer code. On one worker it measured 107.09 million calls per second in the [initial run](../../bench/native/initial.json). Profiling the same source suggested a narrower question. Could the compiler exploit its knowledge of the complete route table?

The default generator now specializes small tables. Each branch has constant source and destination offsets. It requests inlining and keeps checked arithmetic and staged metadata writes. Above 32 input slots, 16 routes or 16 KiB of expanded source, the compiler falls back to the shared block. These thresholds are heuristics. `aivc cpp --compact` emits the original control. The [paired replay](../../bench/native/run.py) verifies that control's original header digest and tests both strategies together.

| Program | One worker | Four workers | Eight workers | Build ms |
|---|---:|---:|---:|---:|
| Aiv native | 170.160 | 674.386 | 907.383 | 636.931 |
| Aiv compact | 107.184 | 414.360 | 653.562 | 642.111 |
| Aiv rules on BEAM | 21.109 | 75.366 | 122.601 | 482.159 |
| Aiv ordinary function | 19.258 | 74.056 | 113.428 | 492.394 |
| Rust | 182.742 | 704.047 | 1,065.665 | 364.657 |
| C++ | 182.761 | 708.477 | 988.339 | 632.192 |
| Go | 52.279 | 199.815 | 312.056 | 153.350 |
| Gleam | 20.441 | 75.885 | 118.872 | 270.449 |
| Elixir | 18.589 | 62.653 | 108.379 | 357.274 |

**Units and scope.** Million calls per second on one Apple M1 Pro. The [trial](../../bench/native/README.md) checked nine output fields on each of 9,900 distinct cases for every program. Each timed batch repeated 2,048 inputs for a total of 8,388,608 calls. Every warm-up and timed batch matched the expected checksum. Worker creation and checksum accumulation are included. Process startup, input parsing, storage, network and the cost of crossing a runtime boundary are excluded. Inputs are independent.

Each cell uses nine timed batches in three processes. With one worker the specialized result ranged from 167.24 to 173.99 million calls per second, versus 103.12 to 110.28 for the compact control. The median gain was 58.8%. It achieved 93.1% of the handwritten C++ throughput. The eight-worker results fluctuate substantially. The median absolute deviation reached 16.4% of median duration for Rust. Repeating on another machine and workload matters more than ranking close results here.

Build time is the median of seven fresh project builds with warm toolchain caches. The native path spent 5.943 ms generating and writing the header and 630.988 ms compiling and linking it, measured as separate stage medians. Go built this driver in 153.350 ms. The [full archive](../../bench/native/results.json) retains raw samples. None of these timings estimate the cost of training a model or writing an application.

## Which errors still survive?

**A wrong destination.** The original free-form mutation sent stock to shipped instead of reserved. Both moves conserve stock. It compiled and produced [881 discrepancies in 9,000 cases](../../bench/transfers/README.md). With a trusted fixed movement, `R011` now prevents the author from restating the selector, amount or destinations. A wrong policy or a caller that supplies the wrong quantity can still cause the same product failure.

**A change that compiles.** Try this from the repository root. The command leaves the example untouched.

```sh
sed 's/free -> held/free -> sent/' examples/transfer/src/inventory.aivl |
  ./bin/aivc witness inventory.step examples/transfer
```

A request for one unit in state `3 3 3 0 0` changes the held and sent fields. The original reports `2 4 3 1 0 0`. The candidate reports `2 3 4 1 0 0`. Both statuses are zero. The [saved comparisons](../../bench/native_validation/witness.json) also include a stale revision, an incorrect metadata update, an unchanged body and a one-probe budget that misses a real error. The interpreter samples constants, routes and nearby values. A difference needs a product decision about which version is correct. Absence of a difference proves nothing outside the tested rows.

**Backend errors.** An [independent generator](../../bench/counterexamples/README.md) produced 96 programs, 234 routes and 15,360 program-input pairs. Each result matched a separate reference across BEAM, default and compact emission, for 46,080 tuple comparisons. [Boundary tests](../../bench/native_validation/README.md) added 6,027 inputs. In 6,016 the default native and BEAM results matched Python exactly. In eleven, native execution correctly rejected overflow. The native replay exercised output overlap and disjoint buffers under UBSan. No sample proves full correctness.

## Can concurrent requests lose a write?

Yes. Two successful commands based on the same initial state can overwrite each other. In the [negative control](../../bench/native_stream/README.md), both requests returned zero. The last result left balances `91, 0, 9, 0`. Serial validation would have returned zero then 13, preserving the first reservation in `90, 10, 0, 0`.

The test scheduler assigns a single owner per account and preserves input order for each owner. Two streams of 32,768 requests exercise a single hot account and 257 interleaved accounts. The default native rules and handwritten C++ each ran with one, four and eight workers. All 393,216 responses and 1,548 final states across those repetitions matched a serial model. A single hot account still runs on one active owner. The scheduler belongs to the test. This trial contains no crash recovery, distributed coordination or multi-account transaction.

## Decision

Retain BEAM for application coordination. Keep the independent compiler as a bounded experiment with explicit arithmetic limits. Explore a supervised external worker first, with batching and a pure fallback. Measure queue delay, serialization, tail latency, memory, recovery and replay under load. A native function linked into the VM would need to respect [Erlang scheduler constraints](https://www.erlang.org/doc/apps/erts/erl_nif.html). Direct [LLVM IR emission](https://llvm.org/docs/tutorial/MyFirstLanguageFrontend/index.html) is another option if the C++ stage becomes a measured obstacle.

The next acceptance test must use a complete service and a different computation. Compare a checked library, the BEAM path and the native path under the same failures and realistic input rates. Keep the simplest option that meets the product budget and recovery contract. The results here do not justify rewriting the entire language, VM, build system or revision history.

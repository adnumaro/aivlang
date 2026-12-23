# Checked C++ transition replay

This public regression suite checks whether the generated C++23 function preserves the behavior of an Aiv transition on BEAM within the signed 64-bit arithmetic contract. It measures correctness only.

Run from the repository root with Python 3.9 or later, Erlang/OTP, and Clang with C++23 and UndefinedBehaviorSanitizer (UBSan) support.

```sh
just build
python3 -B bench/native_validation/check.py
python3 -B bench/native_validation/check.py --check
```

The first invocation prints a report. The second rebuilds all fixtures and compares the evidence with [results.json](results.json), including generated header hashes. Tool versions describe the archived run and may differ on replay. A header change requires reviewing the observations before refreshing the archive. Temporary projects contain all generated code and executables.

## What runs

The [onboarding submissions](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/onboarding/submissions) supply the original worker pool and spaceship power rules. For each task, the harness creates one project and sends the same transition to `aivc cpp trialop.apply_event .` and `aivk build .`. The [Python models](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/onboarding/tasks) predict the complete result independently using net flows for workers and pulse-by-pulse accounting for energy. The [BEAM driver](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/driver.escript) calls the compiled function. The [C++ runner](runner.cpp) calls the header under Clang at `-O2` with fatal UBSan checks.

| Fixture | Inputs | Exact matching tuples | Expected native overflows | Native calls |
|---|---:|---:|---:|---:|
| Pool | 3,000 | 3,000 | 0 | 42,000 |
| Power | 3,000 | 3,000 | 0 | 45,000 |
| Integer boundaries and evaluation order | 27 | 16 | 11 | 378 |
| Total | 6,027 | 6,016 | 11 | 87,378 |

Each input runs once with separate buffers and once at every overlapping offset, including identical pointers. This accounts for the higher call count. The runner checks the ABI, the return flag, the full output, guard words and preservation of unaffected slots. In the archived run, every input matched the expected outcome and UBSan raised no errors.

## Arithmetic and control flow

[Edge rules](edges.aivl) and [hand-computed answers](edges.py) distinguish a normal refusal from native overflow. A stop, invalid selector or insufficient balance returns true, preserving state and writing the status. Evaluated overflow returns false and leaves the entire destination untouched. BEAM uses unbounded integers, so its expected answer is checked separately in those eleven cases. One intermediate overflows even though the final mathematical value would fit.

The checks exercise early stops, skipped Boolean operands, selector and amount evaluation, negative remainder, exact drains, zero movement, simultaneous updates from the original state, and failures during late updates. Runtime inputs include both signed extrema. Four additional compilations require diagnostic `N001` and empty standard output for oversized status, route, expression and unary-minus operand literals. The positive magnitude in `-9223372036854775808` exceeds the accepted literal range even though the resulting integer fits at runtime.

These fixtures exercise three public programs on one native toolchain. They do not establish exhaustive equivalence, portability, speed or model success rates.

## Standalone CLI and behavior comparison

`python3 -B bench/native_validation/cli.py` compiles the inventory example, verifies 28,224 signed input rows and checks six invalid inputs plus refusal to overwrite an existing executable. `python3 -B bench/native_validation/witness.py --check` compares the recorded behavior changes with the compiler and replays all three concrete examples against the original and modified executables. The unchanged operation and a one-probe budget demonstrate two reasons for a negative result. [Full report](witness.json).

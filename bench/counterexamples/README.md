# Generated transition counterexamples

Run from the repository root with Python 3.9 or later, Erlang/OTP and Clang with C++23 and UndefinedBehaviorSanitizer support.

```sh
just build
python3 -B bench/counterexamples/check.py
```

The check runs offline and uses a temporary project. Each program has its own seed. To reproduce a single program or explore another range, run either command.

```sh
python3 -B bench/counterexamples/check.py --seed 6901 --programs 1
python3 -B bench/counterexamples/check.py --seed 0 --programs 192
```

A tuple mismatch reports the seed, manifest section, source, input, expected tuple and observed tuple. For a build error in module `trialN` or header `dN.hpp` or `cN.hpp`, add the zero-based index N to the starting seed.

## Coverage

[The generator](programs.py) builds typed expression trees and evaluates them in Python before rendering the source. It varies field names, 2–5 balances, 0–5 metadata fields, 1–5 inputs, 1–4 routes and 0–2 ordered stops. Expressions include unary minus, arithmetic, signed remainder, comparisons, integer and Boolean equality, and short-circuit operators. The printer varies parentheses, spacing, leading zeros and line endings.

The Python model gives a remainder the sign of its dividend and reads every simultaneous assignment from the original state. Each program has 160 distinct inputs. One quarter are random. The rest target route labels and amounts near zero or the available balance. The generator requires every route to succeed and every stop to fire. It also requires an unknown selector, negative amount, insufficient stock, zero movement, partial movement and an exact drain for every program. A guard set that hides an outcome is regenerated before compilation.

[The check](check.py) batches the programs into one `aivk build` and calls the compiled modules with [an Erlang driver](driver.escript). It runs `aivc cpp` and `aivc cpp --compact` for each program and includes the resulting headers in separate namespaces in [one C++ runner](runner.cpp). Clang checks the input and output widths at compile time. The runner uses `-O2` and fatal UBSan checks. All three outputs must match the full Python tuple, including preserved fields and status.

## Observed results

Seeds 6901–6996 produced 96 distinct schemas and 234 routes. All 15,360 program and input pairs matched on BEAM, default C++ and compact C++ for 46,080 tuple comparisons. The two native headers differed for all 96 programs. No sanitizer errors were reported.

| Outcome | Inputs |
|---|---:|
| First stop | 4,492 |
| Second stop | 1,106 |
| Unknown selector | 4,437 |
| Negative amount | 1,112 |
| Insufficient stock | 1,116 |
| Zero movement | 1,004 |
| Partial movement | 1,106 |
| Exact drain | 987 |

The run used Aiv 0.2.0-dev.5, Rust 1.100.1, CPython 3.9.6, Erlang/OTP 29.0.6 and Apple Clang 21.0.0 on arm64 macOS. The generator uses Python's seeded `random.Random`. Use the recorded Python version for the same sample.

These public cases cover valid, free-form transitions with small integers. They cannot establish general equivalence. [Native validation](../native_validation/README.md) separately covers signed limits, intermediate overflow and overlapping buffers.

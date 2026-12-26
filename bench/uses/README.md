# What it costs to count the uses of a function

This measurement asks whether Aiv should count the calls of a program's functions while it runs, and look for functions that compute the same result many times. It changes nothing in the compiler, the Kit or the runtime.

The figures below include the graphical programs from [v0.3.0-dev.38](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.38/bench/uses). Check out that tag for the full input set. The current scripts retain the call counters, the source scan and the workloads without a graphical interface.

`sh bench/uses/run.sh` runs all parts, and `sh bench/uses/run.sh cost` one of them. It needs `just build` and Erlang, and it downloads nothing. Set `AIVK` to use another Kit. The original run took about four minutes, excluding `places.sh`.

A small `escript` on the `PATH` keeps the Erlang that `aivk build` generates. [measure.escript](measure.escript) adds something at the start of each function of that Erlang, compiles it with the options of the Kit and loads it. So the numbers come from the code that the Kit really generates.

The results below are from 24 December 2026, with the Kit 0.3.0-dev.26 and OTP 29.0.6 on an Apple computer with 10 cores. The computer was not idle: its load was between 5 and 15. Each time is the best one. The script goes through all variants three times and also prints the worst of the three passes.

## The cost of one call: `cost`

| Way of counting | 1 process, small call | 10 processes, the same function | 1 process, table of 200 fares |
|---|---|---|---|
| None | 1.4 ns | 1.1 ns | 34.8 µs |
| `call_count` of OTP | 6.7 ns | 693 ns | 36.9 µs |
| `call_time` of OTP | 81.7 ns | 193 ns | 44.7 µs |
| `atomics` in the generated code | 15.8 ns | 771 ns | 39.4 µs |
| `counters` with `write_concurrency` in the generated code | 20.0 ns | 38.7 ns | 41.0 µs |

`call_count` and `atomics` have one number for all cores, and the cores wait for each other. The generated code finds its counters with `persistent_term`, which is a part of the last two rows. Without the option `inline` the program ran as fast as with it.

`call_time` keeps a row for each process and function. After 100,000 short processes had ended, OTP still held 100,000 rows for one function and about 20 MB more memory, and reading one function took 12 to 56 ms. This is the part `memory`.

## The share of the rules: `request`

The script calls the pure rules of three examples and one slow program directly. There is no HTTP, no JSON and no database, so the share of a real request should be lower. That was not measured.

| Rules | Calls | Time | Cheapest way, 1 process | Cheapest way, 10 processes |
|---|---|---|---|---|
| `narrative`, `project.main`, 64 items in each list | 10,596 | 81 µs | `call_count`, 43 % | `counters`, 78 % |
| `savia`, `app.restore`, `app.update` and `app.view`, 300 tasks | 67,898 | 857 µs | `call_count`, 25 % | `counters`, 75 % |
| `prisma`, `app.draw`, one picture | 83,664 | 365 µs | `call_count`, 56 % | `counters`, 83 % |
| [slow](slow/src/price.aivl), `price.sum` | 10,402 | 767 µs | `call_count`, 8 % | `counters`, 27 % |

The share is the part of the longer time that counting adds. An Aiv function is short, because a loop is a function that calls itself. A step takes 4 to 13 ns in the three examples. With one process the cheapest count adds between a third of the time of the rules and a little more than all of it.

`examples/values` is not in this table. It has to forget the values that it keeps before each run, and that stops every process of the virtual machine.

## Repeated arguments: `hash` and `repeats`

| Arguments | One `erlang:phash2` |
|---|---|
| Two integers | 17 ns |
| A record of 9 fields | 98 ns |
| A dictionary of 100 entries | 1.8 µs |
| A dictionary of 1,000 entries | 17 µs |
| 300 tasks of `savia` | 28 µs |

A function that goes through a list passes the rest of the list in each call. A hash of the arguments goes through that rest again, so the cost grows with the square of the length.

| Way | What it keeps | `narrative` | `savia` | `prisma` | `values` | slow |
|---|---|---|---|---|---|---|
| Every call | all hashes | 676 times as slow | 4,141 | 1,446 | 919 | 45 |
| `zeros` | hashes that end in seven zero bits | 327 | 2,038 | 696 | 456 | 22 |
| `nth` | one call in 101 | 6.4 | 27 | 13 | 8.3 | 1.6 |
| `burst` | 64 calls in a row of every 6,400 | 3.5 | 22 | 11 | 4.5 | 1.4 |
| Trace messages of OTP | every call, sent to a process | 259 | not run | not run | 43 | 22 |

The first way knows the answer, and the others are compared with it. The table shows how many of the functions that repeat arguments in one request each way finds.

| | `narrative` | `savia` | `prisma` | `values` | slow |
|---|---|---|---|---|---|
| Functions that repeat | 1 | 17 | 63 | 2 | 2 |
| `zeros` finds | 1 | 6 | 14 | 2 | 0 |
| `nth` finds, in one request and after 100 equal ones | 0 and 1 | 0 and 17 | 6 and 61 | 0 and 2 | 1 and 2 |
| `burst` finds, in one request and after 100 equal ones | 1 and 1 | 10 and 17 | 60 and 63 | 0 and 2 | 2 and 2 |
| Calls that repeat | 20 % | 6 % | 36 % | 37 % | 97 % |
| Time in repeated calls | 4.9 % | 2.8 % | 12.2 % | 8.7 % | 94.9 % |
| The function with the most of it | 4.9 % | 0.6 % | 1.8 % | 4.5 % | 94.9 % |

- `zeros` keeps both calls of a pair, but it needs the hash of every call. It misses a function with few different arguments if none of their hashes ends in zeros. In the slow program it finds neither function.
- After many requests, a sample also sees calls that repeat because two requests are equal. That says nothing about one request.
- A repeated call is mostly cheap. In `prisma` more than a third of the calls repeat, and no function has 2 % of the time in them.
- Only the slow program, which was written to waste work, has a function worth a change: `fares` builds the same table 100 times, and once is enough.

The time in repeated calls counts the outermost repeated call once. It leaves out the time of the hashes, and it still includes a few nanoseconds of the measurement in each call, so it is a little too high for short functions.

## The same question asked of the source: `places.sh`

A call can also be wasted in a way that the source shows: a loop calls a function, and the loop never changes the arguments. `sh bench/uses/places.sh` counts such calls in the projects of this repository. It takes about a minute and a half. A loop here is a function that calls itself. The called function has parameters and no effects, and each argument is a parameter that the loop passes on as it is, a definition without parameters or a constant. The script reads the Erlang that the Kit generates, and it takes the effects from `aivk inspect` and from the headers.

It read 84 programs with 200 loops. 20 more projects do not build, and almost all of those are samples in `bench/escapes` that the Kit has to refuse.

| Where the call is | Calls | How many repeat |
|---|---|---|
| In the loop, before the loop goes on | 0 | |
| In the loop, only where it ends | 4 | None, because the loop ends once |
| In a function that each step of the loop calls | 26 | 6 |

The slow program of this folder is in the last row, because `add` calls `fare`, and `fare` calls `fares(each)`. The other calls that repeat are `bright` twice and `rule` twice in the interface library, and `fill` inside `fares`. The 20 that do not repeat are colours in `prisma`. Each stands in a row that the loop takes once.

`sh bench/uses/run.sh places` is a part of the other script. It measures the time of these functions with everything that they call: `fares` has nearly all of the slow program, `bright` at most 0.4 % of a picture of `prisma`, `rule` 0.2 % and `rgb` 0.8 %.

The count leaves out 63 loops of several functions that call each other. It also leaves out an argument that is an expression, such as `n + 1`, and the runtime for Linux ARM64, whose functions read memory that changes.

## Not measured

- A program under HTTP with its database.
- A JavaScript client and a program for Linux ARM64.
- Trace messages for `savia` and `prisma`. Each message would copy the arguments of its call, and in `savia` these are lists of hundreds of tasks.

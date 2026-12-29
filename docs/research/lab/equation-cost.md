# Edition 3 in project mode

The [console example](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/hello.3.aivl) prints `Hello, Aiv!` followed by a newline. Its complete source takes **25 tokens** under both encodings. In project mode the manifest adds 33 tokens with `o200k_base` and 32 with `cl100k_base`.

```aiv
main!Print = console.println(greeting("Aiv"))
greeting name = "Hello, " <> name <> "!"
```

The [manifest template](../../../examples/hello/aiv.toml) selects the entry module, exports `main`, permits `aiv/console` and grants `Print`. Change only the edition to 3. Qualified use selects the approved import. The helper stays private and pure. The compiler infers its input and result from the expression. Writing `name:String` costs one additional source token in this example.

## What ran

The three tasks use separate projects. Each cell gives the count for `o200k_base` followed by the count for `cl100k_base`. The middle column charges each project's full manifest once.

| Edition 3 task | Source | Manifest | Project |
| --- | ---: | ---: | ---: |
| [Greeting](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/hello.3.aivl) | 25 / 25 | 33 / 32 | 58 / 57 |
| [Parking charge](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/parking.3.aivl) | 47 / 47 | 22 / 22 | 69 / 69 |
| [Ticket worker](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/tickets.3.aivl) | 93 / 92 | 26 / 26 | 119 / 118 |
| **Three projects** | **165 / 164** | **81 / 80** | **246 / 244** |

- The console check compares the exact output bytes.
- The [parking driver](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/parking.escript) loads the compiled module, checks its entry result and calls the exported charge function for 247 durations and six rates. All 1,482 charges matched an independent count of billable intervals. The first 15 minutes are free. Each additional started hour costs one rate.
- The ticket worker accepts one to six tickets. A Boolean true gives a price of 700 cents per ticket. Other membership values give 900 cents. All 100 JSON frames matched, including a decimal integer string, invalid quantities and missing fields.

## Where inference stops

The ticket worker reads fields through `json.get`, which constrains its input type. An identity function supplies no such information. The compiler rejected `main value = value` as an entry with `A009`. The explicit `main value:json.Value = value` returned all six test values unchanged.

Removing `!Print` from the greeting failed with `E201`. Removing the corresponding manifest grant failed with `E301` in every executable greeting variant. Removing the import permission left the qualifier unresolved with `T001`. Annotating the helper parameter as `Int` also produced `T001` because concatenation requires a string.

## Historical controls and the sketch

| Greeting text | Source | Manifest | Project |
| --- | ---: | ---: | ---: |
| [Original example, edition 1](../../../examples/hello/src/main.aivl) | 47 / 46 | 33 / 32 | 80 / 78 |
| [Compact edition 2](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/hello.2.aivl) | 39 / 38 | 33 / 32 | 72 / 70 |
| [Notation sketch](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/sketch.txt) | 33 / 33 | — | — |
| [Edition 3 with explicit parameter](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/typed.3.aivl) | 26 / 26 | 33 / 32 | 59 / 58 |
| [Edition 3 with inference](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/hello.3.aivl) | 25 / 25 | 33 / 32 | 58 / 57 |

The sketch is a text estimate only. It retains the proposed three lines and omits commentary, pasted escapes and imports. The name `cns.line` has no binding in the sketch. No compilation or policy cost is attributed to it.

```text
pub command main :-> cns.line greeting "Aiv"
|-> prop name: String
pure greeting :-> "Hello, " <> name <> "!"
```

The compact control already uses inferred types, one definition per line and no comments. Each expression is byte-identical across its edition 2 and 3 pair. The [parking](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/parking.2.aivl) and [ticket](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/tickets.2.aivl) controls used 58 / 58 and 110 / 109 source tokens. Together with the compact greeting this gives 207 / 205 source tokens and 288 / 285 project tokens. Across the three pairs, edition 3 saved 42 / 41 tokens. The relative reduction was 20.3% / 20.0% for source and 14.6% / 14.4% including manifests.

The tasks were written for this experiment. They favor short function declarations. Even here, the substantial expressions in the ticket worker leave less scope for savings than the greeting. These file counts exclude prompts, examples shown to an author, retries, tool traffic, generated code, test drivers and compiler maintenance. They cannot establish a change in total model usage, billing or the probability of a successful delivery. The separate single-program CLI has a different input boundary.

## Replay

From the repository root with Erlang/OTP, Rust, `just` and `uv` installed, run

```sh
just build
uv run bench/equations/replay.py --check
```

The [runner](../../../bench/equations/replay.py) invokes `bin/aivk` in disposable project directories. It checks, inspects, builds and executes the eight measured programs. It compares module permissions, effects and output hashes within each task. The identity probe runs separately. The [saved results](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/results.json) include source, manifest, runner and driver hashes. Counts use `tiktoken` 0.14.0 with `encode_ordinary` on each complete UTF-8 file including the final newline. The recorded run used Aiv Kit 0.2.0-dev.8 and Erlang/OTP 29.

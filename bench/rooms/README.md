# One local service, three unedited first drafts

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/rooms), with the Kit of that tag.

Three separate GPT-6.3 Astra author contexts used Ultra effort and received the same [service brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/brief.txt). Each was asked to read only its assigned files, submit once without running the result and leave no commentary in the files. The coordinator wrote the evaluator outside the submission directories. Authors ran in a shared workspace without the parent conversation. File separation relied on instructions. There was no technical sandbox. These trials cannot establish what a model had seen during training.

| Arm | Additional material | Invocation |
|---|---|---|
| [Aiv notebook](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/rooms/aivroom) | Five source files from [the notebook](../../examples/notebook/), excluding build outputs | `aivk serve . --state DIR` |
| [Aiv compact](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/rooms/tinyroom) | [One short card](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/tiny.txt), also printed by `just read-card` | `aivk serve . --state DIR` |
| [Python](pyroom/) | Python 3.13 and its standard library including sqlite3 | `python3 -B main.py --state DIR` |

The runner supplies a temporary state path and checks HTTP outcomes and the file directly. It edits one room, adds enough rows to exceed the limit and restarts the server. It then verifies continued persistence, empty related lists, the maximum response length and rejection of a query's attempt to select unlisted fields. Each Aiv author knew the runner supplied database initialization and loopback transport from declarations. Compare a Python framework with the same support before making a general claim about Python.

Run `just build` then `uv run bench/rooms/replay.py --check` from the repository root. The [first-draft record](results.json) uses o200k_base across supplied and returned files, tokenized individually. It omits orchestration, paths, command instructions, private reasoning and protocol overhead. The model's actual billed consumption is unknown. A single draft per condition cannot separate sampling variation from the effect of the shorter lesson.

Run `uv run bench/rooms/timing.py` separately to capture new loopback timings and `uv run bench/rooms/timing.py --check` to audit the [archived samples](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/timing.json). Each service stays up across all six possible orders. Per order, measure 40 requests after three warmups per server. The timer includes a new client connection, request and JSON decoding. All requests must return the two original rooms. Exclude builds and startup. This trial uses one client and different host implementations.

[Boundary totals](boundary.json) are a separate aggregate of a larger private application port. They feed the interactive source-cost chart. The smaller service does not use or require any private data. See the [product guide](../../docs/research/infra.md) for scope and interpretation.

# Selecting a lesson and measuring delivery

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/topics), with the Kit of that tag.

Run `uv run bench/topics/replay.py --check` from the repository root after `just build`. This executes the saved source. It never invokes a model. Review source before running external submissions. A disposable directory provides no OS sandbox. See [findings and limits](../../docs/research/topics.md).

## Small request

All 15 console sessions received the first two paragraphs of [the original request](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/drafts/rows.txt), a blank line and the lesson below. Fresh contexts returned plain source in chat with no tools. The captured files have a final newline. The replay uses the [console evaluator](../drafts/replay.py), its fixed profile and a separate probe manifest for 400 calls. A rejected or wrong draft receives no correction.

| Files under `bands` | Model | Lesson |
|---|---|---|
| old1–3 | GPT-5.6 Luna low | Original rows prompt, unchanged |
| raw1–3 | GPT-5.6 Luna low | [Fragments only](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/band.txt) |
| short1–3 | GPT-5.6 Luna low | [Selected with layout](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/short.txt) |
| deep1–3 | GPT-5.6 Luna xhigh | Selected with layout |
| astra1–3 | GPT-6.3 Astra Ultra | Selected with layout |

## Transfer service

All 24 sessions use the earlier [warehouse protocol](../luna/README.md) and [evaluator](../luna/replay.py). Each context received the exact [specification](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/spec.txt), a blank line and one lesson in a file named `brief`. Only a fully passing base response could receive the [change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/change.txt), a blank line and [presence lesson](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/change.txt). In each phase at most one full correction followed the compiler report or the first mismatched response. A rejected program counts as zero correct cases. Each pair of phases stayed in the same context. Programs and recorded feedback are under `authors`.

| Lesson | Luna low | Luna xhigh | Astra Ultra |
|---|---|---|---|
| [Fragments](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/base.txt) | compact1–3 | — | — |
| [Batch example](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/batch.txt) | batch1–3 | — | — |
| [Typed field paths](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/typed.txt) | typed1–3 | deep1–3 | astra1–3 |
| [Explicit reader calls](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/explicit.txt) | lookup1–3 | clear1–3 | pro1–3 |

Each `.args` file holds the flags after `aivk teach`. The two initial selections were tuning rounds. Their prompts are archived in `base.txt` and `batch.txt`. Their layout and field instructions have since changed. All other prompts are compared with live output. The current [results](results.json) include hashes of the combined brief, submissions and correction inputs. The command inventory also checks that each unfiltered group is the concatenation of all its individual selectors.

The orchestration instructions match those in the [earlier study](../luna/README.md). Two exploratory batch responses were written to the same launch path. Both authors were instructed to repeat the original write unchanged at the assigned absolute path. Batch 3 matched the surviving bytes. Batch 1 has no independently verifiable original, so treat it as a reconstruction. All paired sessions specified absolute paths up front. Sessions had no parent conversation and were instructed to access only assigned files and avoid execution, browsing and delegation. No external party controlled the evaluator.

The dev.10 replay accepts the lowercase Boolean fallback in `batch3/repair.txt`. Its first diagnostic changes from P004 at 3:19 to a Bool versus json.Value mismatch at 9:30 (T001). That submission still fails. The original [dev.9 report](https://github.com/adnumaro/aivlang/blob/ab58ea3769258698c974e1466f338b01a5f8321d/bench/topics/results.json) preserves the historical diagnostic. No author text, eligibility, feedback, delivery or cost changed.

## Counts

Use o200k_base for model messages and both o200k_base and cl100k_base for source pairs. The totals count the task, lesson, saved feedback, change and full submissions once each. Per-success costs include every unsuccessful session. A second column charges for one `aivk teach` invocation with its flags and newline per lesson. The old console prompt was supplied directly. Selector choice, orchestration, hidden reasoning, tool outputs, repeated reads, billing and elapsed inference time are unmeasured. The paired report also subtracts lesson text and command costs with the original replies held fixed. This arithmetic does not measure a trained model. Equal tokens at different effort settings need not have equal prices. This is a small adaptive trial on public tasks. Duplicate answers and a shared test suite limit generalization.

# Editing a nested traversal without a lesson

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/layout), with the Kit of that tag.

Six fresh GPT-5.6 Luna xhigh contexts each receive [one request](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/layout/task.txt) followed by the same recursive function, three with [explicit braces](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/layout/braced.aivl) and three with [indented arms](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/layout/layout.aivl). The supplied equations differ only in the two pairs of braces and their surrounding whitespace. The end of the inner match returns to a sibling arm in the outer match. Authors predict the old result and replace the function without feedback. The existing function demonstrates the syntax. No separate lesson is supplied.

The [frozen inputs](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/layout/frozen.txt) include an [independent iterative evaluator](oracle.py). Authors share a host and are isolated by instruction, without OS isolation. The case set is now public.

> Author trial. Work only in ABSOLUTE_DIR. Read only the file brief there. Write the prediction in predictions and the complete replacement in answer. Use absolute paths. No other reads, no tools except reading brief and writing predictions and answer, no testing, no internet or delegation. Reply only Done.

Each original must agree with the evaluator on the prediction and all 9,341 test sequences. Each replacement runs against the modified rules on the same sequences. The grid includes every command sequence of length zero through five over six symbols, nine ignored-value probes and one long traversal. It covers both error codes, termination before later inputs, the depth bound and resets. It cannot prove correctness on every input.

The replay checks the unchanged header, direct recursive call, inferred signature, absence of additional functions or effects and exact integer replies. A separate style heuristic requires at least two case lines with the assigned use of braces. This check is specific to the submitted examples and cannot verify arbitrary nesting. Delivery requires these checks and correct execution. The prediction is scored separately.

Visible tokens include the brief, prediction and complete replacement once per attempt, including failures, using o200k_base with tiktoken 0.14.0. They exclude orchestration, reasoning, tool traffic, setup and provider charges. Three submissions per style on one task cannot establish a change in general model reliability. Shorter prompts and copying shorter source both affect the measurement.

## Reproduce

From the repository root, run `just build` then `uv run bench/layout/replay.py --check`. The replay compares the full report with `results.json` without any model calls.

To prepare a new run use `python3 -B bench/layout/briefs.py OUTPUT`. Review submissions before execution. In a clean fixture directory `uv run bench/layout/replay.py --import-answers OUTPUT` verifies the six brief files and saves both responses. It refuses to overwrite a different submission. Run without options to print a report.

## Results

| Existing style | Correct predictions | Delivered | Median answer | Median visible | All visible per delivery |
|---|---:|---:|---:|---:|---:|
| Braces | 3/3 | 3/3 | 136 | 380 | 382 |
| Indentation | 3/3 | 3/3 | 131 | 370 | 370 |

Both originals and all six edits passed their respective oracles. The [report](results.json) shows five fewer tokens in the supplied equation and a five-token reduction in median answer length. Identical predictions and several similar edits limit what this task can establish. The 2.6% median visible saving applies only to this change.

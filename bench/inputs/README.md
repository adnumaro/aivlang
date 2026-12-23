# Editing a nominal operation without a lesson

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/inputs), with the Kit of that tag.

## Protocol

Six fresh GPT-5.6 Luna xhigh contexts receive the same [change request](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/task.txt) and [public records](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/domain.aivl). The supplied old equation is [explicit](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/explicit.aivl) in three sessions and [inferred](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/inferred.aivl) in three others. Only the first line differs. The compiler, [input contract](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/aiv.toml), [worker](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/worker.aivl), feedback budget and [oracle](oracle.py) are shared. [Frozen hashes](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/inputs/frozen.txt) identify the files fixed before the sessions. The requester provides the protected contract in both arms. Agents see the public declarations and the equation, without access to the manifest or any teaching material.

Each context predicts one return value and writes one complete replacement equation with its original first line, without feedback. The original prediction is scored separately from the changed behavior. The author instructions allow reading only the assigned brief and writing only the prediction and answer files. The agents share a host and are isolated by instruction. The evaluating program is separate from the author sessions. It is public now and cannot serve as a hidden test in a future experiment.

> Author trial. Work only in ABSOLUTE_DIR. Read only the file brief there. Write the prediction in predictions and the complete replacement in answer. Use absolute paths. No other reads, no tools except reading brief and writing predictions and answer, no testing, no internet or delegation. Reply only Done.

## Acceptance and measurement

The original implementations must have the same nominal signature, purity, visibility and prediction result. The inferred header must fail when the input contract is removed. Both headers under the contract must refuse the five erroneous calls on the worker line. These include two records with identical fields in reversed positions and an unrelated third record with the same shape. A valid replacement retains the exact header and checked signature, introduces no extra functions and matches all 11,201 JSON replies. The cases cover all ten outcomes, negative values, priority conflicts and inclusive boundaries. The test grid is finite.

The report counts visible text in o200k_base using tiktoken 0.14.0. Each brief, prediction and complete replacement is counted once. The figures include failed submissions. The manifest is outside the author context. The report shows its full source size and the increment over the same file without the input contract. A new project that would otherwise use inline types alone must charge this increment once to the inferred version before claiming a net saving. Repeated edits can share that cost. The common worker and repository setup, orchestration, reasoning, elapsed time, tool traffic and provider charges are excluded. Copying a shorter header directly reduces this measure. Repeated answers and one small task provide limited evidence about reliability or comprehension.

## Original one-shot results

| Supplied header | Header tokens | Correct predictions | Accepted edits | Median answer | Median visible | Visible per accepted edit |
|---|---:|---:|---:|---:|---:|---:|
| Explicit | 19 | 2/3 | 2/3 | 145 | 466 | 696 |
| Inferred | 6 | 3/3 | 1/3 | 126 | 434 | 1,312 |

The last column divides all visible tokens, including failed attempts, by the number of accepted edits. The shorter header saves 13 tokens each time it appears. It appears twice in this task, once in the brief and once in the answer. The 31-token contract increment exceeds that 26-token saving on a first edit if the operation previously had only inline annotations. Some submissions are identical within each group. The observed difference in delivery rates is too fragile to attribute to either header style.

## Post-hoc controls

The [report](results.json) keeps these checks in `post_hoc`, separate from the original scores. Both were designed after viewing the submissions. Neither involved a new model call.

1. **Switch only the first line.** The replay holds each submitted body and the manifest fixed. Across all six pairs it reproduces the complete diagnostic on rejection, or the same checked interface, exit status, frame count and output digest on execution. The same three bodies pass with either header. This comparison checks the compiler on these bodies. It cannot tell us which bodies another model would write.
2. **Supply a missing dependency.** All three rejected submissions called an unavailable `abs`. The replay inserts the exact 19-token definition from `aivk teach --conditions=guard` in the common worker and repeats every pair. It verifies the helper is private, pure and typed `Int -> Int`. All six bodies then pass the 11,201 cases with either header. Supplying this definition changes the project. Original edit and prediction scores remain fixed. This result suggests testing dependency discovery prospectively.

## Replay

From the repository root, build the compiler with `just build` and run `uv run bench/inputs/replay.py --check`. The replay compares the full report with `results.json` and never invokes a model. Review source before running external submissions. Temporary build directories provide no OS sandbox.

For new author sessions, `python3 -B bench/inputs/briefs.py OUTPUT` creates six separate directories. To collect an original run into a clean fixture directory, `uv run bench/inputs/replay.py --import-answers OUTPUT` checks the brief bytes and preserves both responses for each participant. It refuses to overwrite a different submission. Run without options to print a fresh report.

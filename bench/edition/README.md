# Can the same first drafts pass by changing only the project edition?

**Retrospective replay.** Edition 2 enables parenthesized expressions. The feature was designed after observing these failures. No model generated new code in this experiment.

## Reproduce

From the repository root, build the current `bin/aivk` using the [project instructions](../../README.md). With Erlang/OTP, `uv` and Python 3.11+ available, run

```sh
export PATH="$PWD/.tools/bin:$PATH"
uv run bench/edition/replay.py --check
```

Omit `--check` to print the complete JSON for comparison with [results.json](results.json). The script uses temporary projects. It checks SHA-256 hashes against the archived submissions, drivers, scoring scripts and feedback, verifies the copied sources after each build, and records the input and answer hashes. A changed result or hash fails `--check`. It never rewrites the original trials.

## What ran

The same compiler builds each unchanged file with explicit `edition = 1` and `edition = 2` in `aiv.toml`. The [first-draft trial](../replicate.py) isolates fee and ledger with a validated, unused counterpart. The [workflow trial](../workflow/trial.py) checks complete sequences across 70 batches. Every accepted file runs against its original BEAM driver and reference answers.

| First submissions | Edition 1 passed | Edition 2 passed | Checks per accepted file |
| --- | ---: | ---: | ---: |
| Fee | 0/3 | 3/3 | 3,000 |
| Ledger | 3/3 | 3/3 | 9,000 |
| Workflow | 0/1 | 1/1 | 15,203 |
| Total | 3/7 | 7/7 | |

Edition 1 rejected all three fee drafts at `6:17` and workflow at `133:30` with `P001`. All 27,000 executed observations matched in edition 1 and all 51,203 matched in edition 2. The repeats reuse the same inputs. Counting them as independent tasks would overstate the evidence. Four separate edition 2 controls check that malformed tuples, invalid types, effects in pure functions and function values still fail with `P001`, `T001`, `E201` and `E203` respectively.

## Cost of the recorded repair rounds

Only the original fee, ledger and workflow runs recorded a repair protocol. Both archived repairs also pass under edition 1. The table counts complete submitted source files and visible feedback separately with `o200k_base`.

| Original task | First file | Repair file | Recorded file total | Feedback |
| --- | ---: | ---: | ---: | ---: |
| Fee | 172 | 172 | 344 | 46 |
| Ledger | 415 | 0 | 415 | 0 |
| Workflow | 1,773 | 1,775 | 3,548 | 95 |
| Total | 2,360 | 1,947 | 4,307 | 141 |

With these exact first drafts, stopping at the first successful result would have avoided **at most 1,947 of 4,307 submitted file tokens (45.2%)** and two feedback messages totaling 141 tokens. The first drafts themselves are the same size. This assumes full-file resubmission. A local edit or an automated suggestion could cost less. The estimates exclude prompts, manifests, tool output, hidden reasoning, billing and later feature changes. The two additional repetitions had no recorded repairs, so they contribute no estimated savings. A fresh blinded trial is needed to measure future model behavior.

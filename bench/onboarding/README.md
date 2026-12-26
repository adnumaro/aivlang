# Can the compiler teach one operation?

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/onboarding), with the Kit of that tag.

With the full `aivk teach` card, all eight first submissions passed. Guided
Gleam matched guided Aiv on correctness. The clearest saving came from the
two tasks that fit Aiv's single-transfer grammar.

## What the authors saw

[The plan](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/plan.json) pairs [worker reassignment](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/tasks/pool/brief.md),
[energy routing](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/tasks/power/brief.md) and [radio scoring](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/tasks/signal/brief.md)
with different levels of instruction. Only the first two tasks move balances.
[The harness](projects.py) supplies the project, policy, signature or transition
schema and asks for a body or clauses. The product rules and field order stay
fixed within each task.

| Profile | Instruction | First pass | Final pass | Prompt | Feedback | All answers | Visible tokens |
|---|---|---:|---:|---:|---:|---:|---:|
| bare | Aiv signature and return instructions | 2/3 | 3/3 | 713 | 217 | 849 | 1,779 |
| guided | Aiv signature and expression guide | 3/3 | 3/3 | 875 | 0 | 683 | 1,558 |
| gleam | Stock Gleam with Aiv policy and Gleam guide | 3/3 | 3/3 | 881 | 0 | 715 | 1,596 |
| rules | Aiv transition schema and full grammar | 2/2 | 2/2 | 716 | 0 | 200 | 916 |
| outline | Transition schema and clause names | 0/2 | 2/2 | 510 | 455 | 405 | 1,370 |

Each task and profile pair had a fresh author instructed to use only
[`task.md`](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/onboarding/submissions). The same author could correct a failed
`first.txt` once. The harness returns the compiler diagnostic or first failing
vector plus the full card if initially withheld. The archive includes the exact
`feedback.txt` and complete `repair.txt` for all three retries.

## Where the savings came from

| Visible tokens including repairs | bare | guided | gleam | rules | outline |
|---|---:|---:|---:|---:|---:|
| pool | 502 | 554 | 564 | 449 | 668 |
| power | 553 | 600 | 613 | 467 | 702 |
| **Transfers only** | **1,055** | **1,154** | **1,177** | **916** | **1,370** |
| signal | 724 | 404 | 419 | — | — |

- For ordinary functions, guidance cost 99 extra tokens across the transfers.
  The entire net saving came from `signal`, where the bare draft used an
  unsupported `if` expression (`P001`).
- For transfers, `rules` used 20.6% fewer visible tokens than `guided` and 22.2%
  fewer than `gleam`. Both `outline` drafts failed parsing (`R002`). Both
  repairs matched the corresponding `rules` answer byte for byte.
- All compiled submissions matched their oracle. The three observed failures
  were syntax errors. This run cannot estimate a reduction in business errors.

Visible cost sums each archived task packet, feedback packet and submitted
answer once, including failures, using `o200k_base` from tiktoken 0.14.0.
The first discovery file reproduced below cost 107 tokens. The shipped `aivk teach --bootstrap`
costs 51 tokens per read. The authors received the task directly. Charging
discovery to `rules` alone would raise 916 to 967 for one shared read or 1,018
for two separate reads. The replay measures the installed file separately.
The totals exclude setup, selecting a schema, tool calls, repeated context,
hidden reasoning and provider overhead. They cannot establish billing savings.

## Replay

From the repository root, with [benchmark prerequisites](../README.md)
including Gleam, Erlang/OTP and uv available, run

```sh
just build
export PATH="$PWD/.tools/bin:$PATH"
uv run bench/replay_onboarding.py --check
```

[The replay](trial.py) regenerates packets, checks archived answers with
`aivk fill --emit`, then builds accepted programs with Aiv or with
`aivk check-gleam` and stock Gleam. Each must match every output field on
3,000 distinct inputs per task, including boundaries and seeded random cases.
The Python oracles were authored separately. Access was restricted by
instruction only. The cases are now public.

[The BEAM driver](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/onboarding/driver.escript) runs one worker on one scheduler. After a
warm-up, each of seven samples covers 40 passes over all inputs, or 120,000
calls. Times include dispatch and a checked sum over every field. They exclude
compilation, startup and I/O. [Results](results.json) retain raw durations and
medians for passing programs. The replay compares deterministic evidence and
checks the timing series and medians for internal consistency. Omit `--check`
to print a fresh report.

Replay verifies fixed submissions. It does not rerun authors. One model
configuration, one author per cell and two deliberately suitable transfers
leave generalization to unfamiliar projects, other models and full application
development open.

## Earlier discovery file

Count the following block including its final newline. The installed version is measured in every replay.

```md
# Aiv

Use the project's aivk. Run `aivk teach` for the basics or `aivk teach MODULE.FUNCTION` for one operation. Read existing code with `aivk focus MODULE.FUNCTION`. Pipe only the proposed body to `aivk fill MODULE.FUNCTION` to validate it in memory. Keep the approved policy and tests fixed. Run `aivk check --json` after edits. For a diagnostic, use `aivk teach --error CODE`. Verify behavior separately.
```

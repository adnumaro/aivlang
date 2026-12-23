# Inventory transitions in the compiler

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/transfers), with the Kit of that tag.

This is a replay of a known stock transfer task. Each of three earlier author sessions per variant received the inventory section of [the brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/base.md), the [shared field names](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/schema.txt) and one card for [plain Aiv](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/plain.txt), [Aiv with helpers](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/helpers.txt) or [transfer rules](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/rules.txt). The same author then saw [the change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/change.md) and their previous answer. They returned a complete replacement without compiler feedback. All eighteen body files retain their original bytes.

The [runner](replay.py) adds the same [signature](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/signature.aivl) to the plain and helper bodies and supplies [local helpers](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/api.aivl) in the second arm. Edition 2 now compiles the rules directly as a dedicated module with [a fixed schema](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/contract.toml). The earlier prototype used an external translator. This replay never invokes that translator or a model.

All nine initial submissions passed 9,000 input cases each. All nine changed submissions passed 9,900 each, including earlier cases. The [oracle](../oracle.py) checks all eight state fields and the status. Duplicate routes, self-transfers and direct balance assignments failed with R007, R006 and R008 respectively. Changing the first destination from reserved to shipped compiled but caused 881 errors in 9,000 cases.

| Variant | First body | Changed body | Both bodies | Visible total | Million calls/s |
|---|---:|---:|---:|---:|---:|
| Plain Aiv | 326 | 369 | 695 | 1,185 | 19.792 |
| With helpers | 222 | 259 | 481 | 1,045 | 16.883 |
| Transfer rules | 154 | 177 | 331 | 892 | 20.143 |

Token counts are medians using o200k_base. Visible totals count each component once including the original instructions, both bodies and the change. They exclude repeated retrieval, tools, reasoning, infrastructure development and billing. The helper bodies were identical across all three authors at each stage. The rules bodies also repeated exactly. These public, task-specific samples provide no estimate of general error rates or the effect of the new compiler lessons.

The [reported throughputs](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/results.json) use changed submissions only. Each sample covers 2,097,152 calls on one BEAM worker with 2,048 preloaded inputs. Three processes per submission each perform one warm-up, then three, two and two measured samples respectively. The order rotates across variants and submissions. All checksums must match. The table uses the median of three per-submission median durations. Driver and checksum overhead is included. Compilation, startup, data preparation and external I/O are excluded. Small differences on one machine are inconclusive.

From the project root, run `just build` then `uv run bench/transfers/replay.py --check` with Erlang/OTP, escript and uv installed. The check recompiles all submissions, reruns the controls and one warmed sample per changed submission, and audits the saved statistics. Omit `--check` for fresh timing data on standard output.

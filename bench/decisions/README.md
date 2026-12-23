# Gallery decision pilot

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/decisions), with the Kit of that tag.

On 20 December 2026 two fresh GPT-5.6 Luna sessions at xhigh received the same [request](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/requirement.md), [baseline](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/old/src/main.aivl), [manifest](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/old/aiv.toml) and a dev.19 Kit. Each was allowed to edit only the body, use `teach` and run `check`. The clock budget was 150 seconds for each first submission. The sessions had no prior conversation. Folder separation was by instruction on a shared machine.

A separate GPT-6.3 Astra session at ultra wrote [a reference predicate](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/reference-first.aivl). The coordinator separately enumerated the 256 decisions and wrote [a change list](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/review.json) before reading the candidates. The reference agreed on every input. This is a new small public calibration. The coordinator and evaluator shared a workspace and there was no protected prior commitment.

| Candidate | Checked | Correct decisions | Model output tokens |
|---|---|---:|---:|
| [First session](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/one-first.aivl) | Yes | 256/256 | 1,556 |
| [Second session](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/two-first.aivl) | Yes | 255/256 | 1,317 |
| [Second session after one repair](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/two-repair.aivl) | Yes | 256/256 | 2,387 cumulative |

The second submission treated paying as sufficient to qualify for the special preview rule. A paying nonmember with both credentials could see a preview. The repair received W007, the ordered parameter names, counts and one unexpected row. It received no replacement code. The other submission needed no repair. Session output includes reasoning and tool use. The repair added 1,070 output tokens. Billed cost is unknown. A single corrected example cannot isolate the effect of feedback from that of another attempt or establish an advantage over another language.

## Reproduce

At the [tag of dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3) run `just decision-check` with Rust, OTP, `jq` and `shasum`. [The replay](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/replay.sh) verifies the files, issues fresh Kit bases for these frozen examples and checks each candidate twice. The first comparison allows exactly 24 grants and one denial relative to the old code. The second requires zero changes relative to the Aiv reference. The saved [answer string](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/decisions/answers.txt) uses the parameter order in `review.json`, false before true with the final argument varying fastest. It has 63 true results. The old rule has 40.

The replay first compares an all-false operation with the reference using all 256 recorded bits. It then requires both comparisons to reproduce the initial mistake and both passing submissions. It does not call a model. Keep the approved baseline and change file under separate control on a real review. Rebinding a candidate to its own behavior would invalidate the experiment.

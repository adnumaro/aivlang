# A publication decision and a reopened view

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/revision), with the Kit of that tag.

An author received the [initial assignment](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/base.txt) to decide publication attempts and view replies from trusted, well-typed facts. After saving the [entire first answer](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/initial.json), the operator checked it and ran the twelve proposed examples. Only then did a fresh author context receive that assignment, the verbatim first submission, its passing check result and the [unannounced revision](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/change.txt). The second [complete answer](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/revised.json) includes a revised plan, source, fourteen examples and a prediction. No manual source edits, tools or diagnostic repairs were used by the author. The operator ran the checks.

## Scope

The [protocol](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/contract.txt), [manifest](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/app.toml), assignment, revision and [independent Aiv oracle](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/oracle/src/main.aivl) were fixed before generation. The [input hashes](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/frozen.sha256) and [answer hashes](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/revision/answers.sha256) are separate. The evaluator checked its reference using 25 hand probes on 0.2.0. Both candidate workers and the reference then ran on 0.3.0-dev.1.

The trusted host supplies the editor bit, identity-bound receipt classification, current revision and distinct eligible review count. Those facts must never come from an untrusted request body. A client supplies the visit generation for a reply. This worker advises its caller. The live host must still authorize and commit each operation.

## Observations

At the [tag of dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3) run `just revision-check` with cached crates and OTP. The [offline replay](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/autonomous_revision.rs) compares JSON observations with the reference for each input, then compares every proposed test with both workers. Test generation takes a Cartesian product over the fixed domains. The first generation has 810 inputs. The revised generation adds older, current and future view generations for 2,430 inputs. Each author also supplied examples outside or overlapping that product. Both first answers matched all expected outcomes. The replay is deterministic verification of archived answers.

| Requirement | Observation |
|---|---|
| A new publication needs three reviewers | With a current revision, active editor and no receipt, two now fail and three still pass. |
| A prior receipt survives a changed quorum | A currently authorized editor recovers the same command even with an older revision and zero current approvals. A foreign receipt or inactive editor cannot recover. |
| Reopening a view invalidates earlier work | An equal request number cannot make an earlier or future view current. A current view still discards a superseded request. |
| The reference detects plausible defects | Keeping the first answer caused 189 disagreements. Changing only quorum caused 180. Changing only generation caused nine. Denying every request caused 963. |

## Author effort

| Episode | Source tokens | Repairs | Session input | Cached input | Session output | Approximate response time |
|---|---:|---:|---:|---:|---:|---:|
| Initial | 136 | 0 | 18,600 | 11,648 | 1,040 | 27 s |
| Revised | 150 | 0 | 19,658 | 17,280 | 1,173 | 28 s |

Source counts use `o200k_base` on the exact decoded source string including its final newline. The session counts include surrounding context, plans, tests and reports. The author client warned that it had shortened skill descriptions. The second episode used an explicit handoff between isolated read-only contexts. Monetary cost, orchestration effort and a comparable baseline were unavailable. This is one decision exercise. It does not establish that an agent can deliver an arbitrary service or a production UI unaided.

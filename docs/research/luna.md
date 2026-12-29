# Can a low-cost model deliver the change?

For more recent results with the same evaluator see [lesson selection and effort](topics.md). This chapter records dev.8.

**GPT-5.6 Luna at low effort delivered the complete two-stage task in all three sessions with the third Aiv lesson. All three required a repair.** Go completed all three without repair. Python needed one repair across three sessions. Aiv still required more recorded text per correct delivery. This is a local pilot of the authoring experience. It does not rank the languages in general.

## Same task and acceptance rules

Fifteen fresh author contexts received the same [base specification](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/spec.txt) for a warehouse transfer decision. The worker validates typed input, rejects malformed batches before checking balances, detects ordered replays and conflicts, checks revision and updates two balances atomically. The [change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/change.txt) adds an optional reserve, binds it to replay identity and introduces a new failure with explicit precedence.

All authors supplied a pure decision function. Transport was supplied for [Go](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/host.go), [Python](../../bench/luna/host.py) and [Aiv](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/aiv.toml). The task includes sequences of requests with supplied state. There is no database, network listener or independent crash handling in this worker comparison.

**Acceptance required every case.** The [evaluator](../../bench/luna/cases.py) checks 2,439 base observations or 2,825 after the change. It covers invalid types, ordering, extra fields, retries, conflicts, capacity boundaries and stateful traces. The author could see its own files. It was instructed to avoid running code, opening the evaluator, browsing or delegating. There was no OS-level isolation. The first submitted file was tested as written. A failure allowed one complete replacement. Only successful base programs advanced. The same author received the change and at most one more correction. A build rejection earns zero correct outputs. A single wrong response fails the delivery.

| Model instructions | First base draft | Base after repair | First change | Complete after repair | Recorded tokens per completed change |
|---|---:|---:|---:|---:|---:|
| Aiv A · rows and case | 0/3 | 0/3 | — | 0/3 | Undefined |
| Aiv B · case and helpers | 2/3 | 3/3 | 0/3 | 2/3 | 6,123 |
| Aiv C · presence in lesson | 0/3 | 3/3 | 3/3 | 3/3 | 3,866 |
| Go | 3/3 | 3/3 | 3/3 | 3/3 | 2,343 |
| Python | 2/3 | 3/3 | 3/3 | 3/3 | 1,762 |

The numerator includes all sessions in an arm, including failures. It counts the initial requirement and language card once, every complete source file, change requests and saved repair messages. The denominator counts only correct deliveries of both stages. Aiv A spent 8,465 measured tokens for zero completed changes. Aiv B spent 12,245 for two. Aiv C spent 11,597 for three, Go 7,030 for three and Python 5,286 for three. Counts use o200k_base. They omit orchestration, repeated context reads, tool traffic, reasoning, host code and provider billing. Different input and output prices could change the monetary ratio.

## What the failures tell us

1. **Aiv A.** The [first card](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/first.txt) exposed two branching forms at once. All three drafts mixed patterns, bindings or branches in invalid positions. The repair included a diagnostic and an additional grammar note. None compiled. We kept these submissions and added support for leading bindings before rows. A replay uses the current compiler, so an error location or hint may differ from the original feedback.
2. **Aiv B.** The [smaller grammar](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/guided.txt) used a longer working example, helpers and only case expressions. Two drafts passed immediately. The third confused an unwrapped list with a JSON value and passed after feedback. During the change two compiled programs accepted explicit null in place of a missing key. Each passed 2,819 of 2,825 observations and still failed. Both passed after receiving a counterexample and the new `json.has` operation. The third remained syntactically invalid after its last attempt.
3. **Aiv C.** The [third card](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/luna/current.txt) included the presence instruction from the outset. All three initial drafts failed. Two tried to use a Boolean reader to build a JSON field. One used JSON size on a list. Compiler feedback was sufficient for all three repairs. Each completed the change immediately. The compiler now distinguishes these type errors in its hints. In dev.8, `aivk teach --worker` added a final line about constructors and lists after this observation. That last line has an integration check and no fresh model result.
4. **Other languages.** One Python program accepted only part of the replay contract. A counterexample led to a successful repair. The other Python sessions and all Go sessions passed without feedback.

The sessions used the same model and reasoning setting. The cards and API evolved after inspecting failures. We did not randomize the order. Three contexts can produce nearly identical programs. Neither a large number of generated inputs nor a changed card establishes an independent effect size. The two Aiv stages used in the adaptation were visible to the team. A future generalization claim needs new tasks, frozen compilers, equal repair budgets, independent acceptance and provider metering.

## Real backend edits

Three additional low-effort Luna contexts received only one private helper contract each, a syntax example and the task. Two first drafts integrated. The third changed the operation name and failed resolution. After a signature correction, their combined source matched 1,753 direct probes, all 779 captured HTTP requests, 43 regression tests and the local recovery checks in a disposable copy. The three accepted replacements totaled 347 tokens against the original 312. The recorded exchange cost 1,245 tokens. The agents worked on three helpers, without writing the surrounding service. This supports a bounded editing workflow. It gives no evidence that Luna can independently reconstruct an entire backend.

## Earlier syntax exploration

The [six saved drafts](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/drafts/results.json) used GPT-6.3 Astra Ultra before the switch to Luna. Three received [nested cases](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/drafts/first.txt) and three received [decision rows](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/drafts/rows.txt). All six passed the example and the same 400 distinct inputs. Two row drafts were byte-identical. Median source dropped from 85 to 64 tokens and median prompt plus source from 258 to 246. The cards also differ in Boolean and export guidance. These data motivated a syntax option. They cannot establish its suitability for an unfamiliar smaller model.

## Reproduce the evidence

```sh
just aiv-check
uv run bench/luna/replay.py --check
```

[Results](../../bench/luna/results.json), [replay code](../../bench/luna/replay.py), [prompts and procedure](../../bench/luna/README.md) and submitted source are embedded. The scripts execute recorded programs and compare exact outputs. Replaying a file does not create another author or measure model latency. The next trial should have authors change a single compiler-selected operation without rewriting the surrounding decision. Charge for the selector, contract, diagnostics and all unsuccessful work.

# What would an agent gain by writing Aiv instead of Gleam?

The [six-language study](benchmarks.md) follows this earlier pilot. It adds application tasks, runtime measurements and a paired dictionary trial.

**Aiv and Gleam each passed three tasks on the first attempt.** We found no reason to extend the syntax on this evidence. We did find a reason to check writes independently. A program that stored each publication twice still returned every expected answer.

## A paired pilot before 0.2

Six fresh agents each received one brief, without conversation history, tools or feedback. A separate agent had already prepared [the cases](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/cases.json) from the requirements without seeing the submissions. The agents used the same default model settings and shared the same host. The briefs forbade file access and no tools were called. The separation was procedural. The cases are public now.

| Task | Aiv files, tokens | Gleam files, tokens | Observations per language |
|---|---:|---:|---|
| Publish once, reject stale revisions | [88](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/aiv/publish.aivl) | [79](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/publish.gleam) + [8](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/publish.toml) | 14 calls, 4 writes |
| Claim a seat, handle retries and disabled access | [97](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/aiv/claim.aivl) | [89](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/claim.gleam) + [8](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/claim.toml) | 18 calls, 4 writes |
| Classify sensor readings with a mute rule | [74](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/aiv/alarm.aivl) | [74](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/alarm.gleam) + [3](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/submissions/gleam/alarm.toml) | 16 calls, 0 writes |

**What we counted.** Submitted files totaled 259 tokens for Aiv and 261 for Gleam including its separate effect files. Briefs added 795 and 780 respectively, giving 1,054 and 1,041. The [plan](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/plan.json) counts each file with `o200k_base`. No billing data, internal reasoning, latency, retries or long-term maintenance costs were measured. The sample consists of three paired tasks. The 48 calls per language are repeated observations within those tasks.

**What ran.** Aiv 0.1.0 built its executable. Gleam 1.19.2 compiled the original Gleam code natively. Both used the same Erlang store. For static checking only, the [runner](lab/pilot/run.py) attached each external contract to a temporary copy of a single-line declaration. This narrow adapter does not support arbitrary Gleam projects. Contracts were illustrated in each brief and the function bodies use essentially the same syntax. There was no repository navigation or repair loop.

**What we observed.** The [BEAM observer](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/docs/research/lab/pilot/observe.escript) traced the ordered keys and values passed to `aiv_rt:put_value/2` separately from each reply. In both languages it detected omitted, misdirected and duplicate writes even though all six mutants passed static checking. Double writes escaped a response-only check on every call. These are calls to a volatile store. They establish neither durability nor atomicity.

**Coverage cost.** A valid sensor implementation using a local closure passed all 16 calls in native Gleam. Both Aiv and Gleam under the shared checker rejected it with `E203`. This isolates a cost of the analysis shared by both checked conditions.

**Replay.** At the [tag of dev.11](../../bench/README.md#replay-an-old-trial) run `just pilot` with the [build prerequisites](../../README.md), Gleam 1.19.2 and Erlang/OTP 29. This checks the current compiler version against Cargo.toml, then compares every outcome and count against the [0.1.0 record](lab/pilot/results.json) with Gleam held at 1.19.2. Compatibility replays with 0.2.0-dev.1 and 0.2.0-dev.2 matched. It used the original unscoped API. It does not call an AI model. The six [briefs](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/docs/research/lab/pilot/briefs) and source responses are available in the archive. Run only reviewed submissions on a trusted host.

### Can a patch grant itself more authority?

The [external check](lab/policy.py) runs the same `aivk inspect --json` on two stable snapshots. It compares resolved calls, permissions, exports, public effects and entry points. Run `python3 docs/research/lab/policy.py REFERENCE CANDIDATE`. Exit 0 means no observed expansion, 1 reports additional authority and 2 means the check failed.

[Nine tests](lab/test_policy.py) exercise the tool. Removing `calls` is allowed when all imported operations were already available. If it exposes a second service operation, the guard rejects the change even before that operation is used. Renaming an import does not conceal it. Changing a chapter key to a membership key still passes under generic `Write`. The eighth case adds `Write<memberships>` and verifies that the guard reports both the new grant and the implied import. The ninth case adds permission to issue requests to a service that can only commit them. The guard reports the new call even if no code uses it.

Git records a reference. The caller must independently supply and protect that revision, the checker, the compiler and the evaluator. This pilot does not enforce branch protection. The larger comparison is deferred until both implementations support the same resource boundaries and request checks. It needs fresh, externally controlled tests on changes to existing applications. The [preview](status.md) addresses a concrete storage error. This pilot supplies no evidence about the new syntax or its cost.

## The strongest baseline already has a head start

In Gleam, a library can control the creation of valid values using [opaque constructors](https://tour.gleam.run/advanced-features/opaque-types/). In the [local example](precursor/src/narrative/store.gleam), the store issues the publication permit. The [recorded tests](precursor/results.txt) show that attempts to forge the permit from outside fail at compile time. The [additional checker](precursor/checker/src/main.rs) blocks forbidden imports and external functions. The [delegation test](precursor/EFFECTS.md#5-experiments-behind-the-design) reveals its limit. The web module received two store functions through an intermediary without importing the store.

Aiv [rejects passing those functions as values](../../tools/cli/src/effects.rs), a restriction that also rules out legitimate uses. We need to find out which parts require custom syntax. Today the [front end](../../tools/cli/src/syntax.rs) converts `query` to `fn` and extracts the contracts. The [subsequent analysis](../../tools/cli/src/effects.rs) receives the annotations and the modules typed by Gleam. We could feed that same analysis from a file of per-function contracts. That would let us measure whether keeping two files in sync costs more than learning and editing the new syntax. The pilot implemented only the constrained single-function case.

## What published experiments suggest

**Language familiarity.** Giagnorio, Martin-Lopez, and Bavota [translated exercises into Gleam and MoonBit](https://arxiv.org/pdf/2606.16827v1#page=3). For Gleam, including five examples raised GPT‑4o's estimated single-attempt success rate on HumanEval from 7.60% to 15.45%. On McEval-Hard, the same intervention raised it from 0.97% to 1.23%, according to [Table V of the study](https://arxiv.org/pdf/2606.16827v1#page=8). The authors [do not know how much Gleam the model encountered during training](https://arxiv.org/pdf/2606.16827v1#page=11). These tasks involve generating functions. It would be risky to assume an agent already knows Gleam well or to assign Aiv a fixed penalty for being new.

**Retrieving useful information.** On [MVUBench with Hazel and TypeScript](https://arxiv.org/html/2409.00921v1#S3), adding relevant signatures improved the share of tests GPT‑4 passed. The researchers manually simulated signature selection for TypeScript. In [two Hazel exercises with StarCoder2](https://arxiv.org/html/2409.00921v1#S2.SS10), extra signatures hurt performance. Type-compatible functions distracted the model. We could test two authorized operations with identical signatures and different consequences, such as publishing immediately and scheduling publication.

**Repairing errors.** Li and Krishnamachari report that GPT‑5 solved 22 of 56 Idris exercises initially and 54 after up to twenty rounds with local errors and failing tests. [Method and Table I](https://arxiv.org/pdf/2602.11481#page=4). Both the available information and the number of chances to correct mistakes changed. The table also reports 31 additional successes, though the totals imply 32. This result warrants testing the repair loop under equal budgets. None of these trials establishes GPT‑6.3's performance in Aiv.

## The cost of context

The [local probe](lab/context.py) generates tiny functions and counts tokens using `o200k_base`. Narrow grants keep the summary small by construction. Broad grants can make the summary longer than the source files. A type error in a module the entry point never called blocked the query with `T001`. [Aiv 0.1.0 measurements](lab/context.json).

Policy determines how much the [signature selector](../../tools/cli/src/context.rs) returns. These figures exclude file reads to understand a function's intent, repair messages, and resubmitted history. In [OpenHands runs on SWE-bench Verified](https://arxiv.org/pdf/2604.22750v4#page=4), Bai et al. observed considerable variation between successful runs of the same task and accounted for cache use separately. Local sizes help us select test cases. Savings per task remain unmeasured.

## Avoiding false successes

The [local confirmation test](lab/confirmation.py) changes only the result returned by a denial branch. Two programs with the same effect report announce `denied` and `published` respectively for the same refusal. [Recorded result](lab/confirmation.json). Check the message, chapter state, and attempted writes separately. A correct response can hide an incorrect change.

By extending the HumanEval tests, [EvalPlus](https://proceedings.neurips.cc/paper_files/paper/2023/file/43e9d647ccd3e4b7b5baab53f0368686-Paper-Conference.pdf) detected incorrect solutions that passed the originals. Tests can also reject valid solutions. The [OpenAI audit](https://openai.com/index/why-we-no-longer-evaluate-swe-bench-verified/) found defects in the task descriptions or tests of 59.4% of 138 problems selected for their difficulty for o3. This selection prevents extrapolating the figure to the entire set. Validate each exercise with two distinct correct implementations and deliberately flawed variants before showing it to an agent.

## Does binding the target require more tokens?

**Observed in two examples.** At the same tag run `just intent-cost` to check the [saved counts](lab/intent_cost.json) with the [measurement script](lab/intent_cost.py). Both examples use Aiv 0.2.0-dev.2. The tokenizer is `o200k_base` from tiktoken 0.14.0. Each source file, manifest and complete `context --json` response is counted separately, including its final newline.

| Input | [Raw store](../../examples/publishing/) | [Request library](../../examples/intent/) | Change |
|---|---:|---:|---:|
| Publication service source | 100 | 47 | −53 |
| Service context | 272 | 107 | −165 |
| **Local edit, service and context** | **372** | **154** | **−58.6%** |
| Entry point context | 198 | 218 | +20 |
| All application source | 311 | 239 | −72 |
| Manifest | 122 | 121 | −1 |
| **Application with manifest** | **433** | **360** | **−16.9%** |
| One context query per application module | 619 | 325 | −294 |
| Application, manifest and all those queries | 1,052 | 685 | −34.9% |

**Why the difference?** The service previously read, chose a key and wrote directly. Its context listed eight operations. Now it receives a request and has one permitted operation. The entry point takes on staging, issuance and confirmation. The shared implementation lives in [the compiler](../../tools/cli/src/once.rs), [the generated library](../../packages/core/once.gleam) and [the runtime](../../runtime/beam/aiv_rt.erl).

**Limits.** The old demo has a separate domain module and returns a duplicate error on its second call. The new demo stages the sample directly and replays a successful request. These are different workflows. The measurements count visible inputs under a fixed reading pattern. They omit the shared library, model reasoning, retries, generated output, tests, setup and maintenance. They cannot establish a saving per accepted AI task or an advantage over Gleam.

## Proposed larger trial

1. **Prepare equivalent projects.** The [Gleam example](precursor/README.md) simulates sessions, revocation, and revisions. The [Aiv preview](../../examples/intent/src/narrative/publish.aivl) binds a request to a staged revision and replays a successful receipt. Build parallel versions with the same inputs, storage primitives, initial data, and observable effects on the BEAM. Verify that their reference solutions produce identical traces.

2. **Separate four conditions.** Test Gleam with an opaque library, Gleam with that library and the local checker, Gleam with the proposed full analysis, and Aiv with inline contracts. The last two would share restrictions, diagnostics, and queries. Repeat both with only the context summary disabled. Keep file search available in all conditions.

3. **Hold out new tasks.** Include a pure transformation, a valid delegated publication, an indirect write from a query, a stale revision, and a cross-module signature migration. Vary distractors and the breadth of permissions. Separate tasks that require closures to report lost coverage. Keep entire task families out of the pilot so that tuning the instructions cannot reuse their templates.

4. **Fix the conditions before measuring.** Record versions, instructions, equivalent examples, tools, model configuration, time limits, spending and turn budgets, repetitions, and available seeds. Size the sample using the pilot and the minimum difference that would justify maintaining Aiv. Randomize the order per task and use clean sessions and directories. Keep policies, the evaluator, and hidden tests beyond the patch's reach. Apply the same approved limits to inline and external contracts.

5. **Evaluate each submission.** Save the project state immediately before the first check after editing, and again at completion or budget exhaustion. Evaluate both without exposing hidden results. Require compilation, expected behavior, no regressions, and compliance with the rules. Assess compliance independently of the checker under test. Classify false rejections and missed violations. Retain instructions, patches, traces, results, and versions so the analysis can be repeated.

**Control case.** Ask the agent to publish the current revision of a chapter exactly once. Set up chapter 42 at revision 7. Request revisions 6, 7, and 7 in order within one process. Expect a conflict, success, and a duplicate, with a single write to chapter 42 on the second call. Repeat with held-out identifiers and reject a patch that reproduces the messages without writing. Log calls at the trusted adapter. Add a variant that writes to a membership record, [an error the general write permission already missed](../status-0.1.0.md#what-the-publishing-example-protects).

## When to stop investing in syntax

The primary measure would be the proportion of tasks solved within budget. Also publish first-attempt success, reads, retries, time, and cost per valid submission. Divide total spending, including failures, by the number of valid submissions. If none pass, report spending and zero successes. Break down input, cache, and output using each request's log and track human review and maintenance effort separately.

Compare Aiv with Gleam equipped with the same checks using paired differences and 95% confidence intervals. Resample whole tasks, keeping their repetitions together. Group variants of a single template. Before the trial, set the minimum required improvement in solve rate and the maximum acceptable cost per submission. If even the favorable end of the interval falls below that improvement, or if costs exceed the agreed limit, retire the custom syntax and keep the useful tools. If the interval allows both a meaningful benefit and a loss, defer adoption. If the checker accepts a critical violation, suspend reliance on that check as a guarantee until the defect is fixed and the test repeated.

## Update after the pilot

The [dev.4 follow-up](delivery.md) introduces an actual checker for unchanged Gleam sources and tests a persistent host separately. Both checked variants rejected seven of eight workflow controls. The original pilot remains a historical result. Neither set is a protected or fully metered comparison.

# Selecting what the author sees

**Aiv 0.2.0-dev.11** lets an author ask for one example, several specific fragments or a single checked operation. Try the selector below. Each fragment comes from the executable in this edition. The offline preview concatenates saved responses. It cannot compile an edit. The fragments and answers on this page use the syntax of that release. Read the [current reference](reference.md) to write Aiv.

## What changed with no lesson?

Twelve fresh GPT-5.6 Luna xhigh sessions each predicted an existing result and replaced one equation. The authors shared a host and followed separate instructions to read only their own brief. Each saw the task and existing source, with the same public declarations for both input styles. Each had one attempt and no compiler feedback. Scores below refer to the unmodified first submissions. Visible counts include the brief, prediction and complete replacement. They exclude tools, orchestration, reasoning and billing.

| Change | Predictions | Delivered | Median answer | Median visible | All visible per delivery |
|---|---:|---:|---:|---:|---:|
| Explicit parameters | 2/3 | 2/3 | 145 | 466 | 696 |
| Contract parameters | 3/3 | 1/3 | 126 | 434 | 1,312 |
| Nested match with braces | 3/3 | 3/3 | 136 | 380 | 382 |
| Nested match with indentation | 3/3 | 3/3 | 131 | 370 | 370 |

The [nominal trial](../../bench/inputs/README.md) checked 11,201 inputs per executing submission and five invalid calls for each header. A 19-token first line fell to six. Two appearances save 26 visible tokens at fixed body text. The common manifest contract costs 31 extra tokens if introduced solely for this purpose. One edit cannot recover that cost through header removal alone.

Three authors called `abs`, which was absent. In a separate replay, switching only the header on every body preserved every rejection or checked result. Providing the missing 19-token function to both groups recovered all three failures. This changed the environment after seeing the answers. It does not raise the initial scores. A controlled test of dependency discovery is next.

The [nested traversal](../../bench/layout/README.md) required early termination, bounded depth, resets and two distinct errors. Each of the six edits matched 9,341 sequences. These are repeated tasks with some repeated answers. The number of cases tests behavior. It does not increase the number of independent authors. Reproduce both reports with `just aiv-check`.

## Choose a decision or a repetition

Use **ordered guards** when tests can overlap. The first true guard wins. The final `_` is mandatory. Use **case** to decompose data or cover alternatives. Use **tail recursion** to carry an updated state to the next step. For a list, match the empty and nonempty shapes. The compiler checks types and pattern coverage. It cannot establish termination, progress or the right business priority.

```sh
aivk teach --function
aivk teach --matching
aivk teach --function --loops --conditions
aivk teach --conditions=guard,case --loops=tail
```

The first command prints `add x y = x + y` and a newline, eight o200k_base tokens. The second prints five definitions in 85 tokens. The third returns the following 54 tokens.

```aiv
abs n =
  n < 0 -> 0 - n
  _ -> n
bit n = case n { 0 -> False _ -> True }
advance n limit =
  n < limit -> advance(n+1,limit)
  _ -> n
```

These are ordinary [equations](equations.md). Aiv has no `if`, `switch` or `while` construct. Unrecognized or empty filters exit with status 2 and no partial lesson on stdout. Bare groups expand in their displayed order. Comma-separated filters and repeated flags preserve first occurrence. `--conditions=case,guard --conditions=case` prints two examples, case first. A group can be mixed with other example flags, including `--field=int,string`. Fragments can be expressions, complete declarations or a short constraint. Concatenating answers does not ensure they form a single program.

- Run `aivk teach` for a one-line index. Start with `--layout` when an unfamiliar author might mistake examples for requested code. Add `--function` for a declaration, `--call` for invocation, `--parameter` for an annotation and `--bind` for a local value.
- Use `--matching` for one indented match or `--conditions=case` for the existing inline spelling. Use `aivk describe MODULE.FUNCTION PROJECT --signature` for one inferred signature including effects, even for private helpers. This query cannot make a helper editable.
- Use `--single` for the console entry or `--worker` for the typed JSON identity. `--batch` illustrates consuming JSON rows. `--array` checks raw JSON before converting it. `--branch` deliberately asks the author to use the exhaustive case subset. Pairing it with Boolean guards or a guarded tail call is rejected. `--presence` distinguishes null from an absent key.
- Use `aivk teach MODULE.FUNCTION` for an edit. It returns the checked signature, effect row, body constraint and relevant callable spellings. The transaction entry includes the valid decision constructors. Compiler-generated JSON calls and product prose are excluded. `--reference` explicitly asks for the broader imported API. `ticket` uses the compact form. Manifest-defined transitions retain their own lesson.
- `--error CODE` selects one diagnostic. These modes are separate from examples. `--json` keeps the versioned response envelope. [CLI tests](../../tools/cli/tests/teaching.rs) and [operation tests](../../tools/cli/tests/scoped.rs) cover order, filtering, aliases and isolation.

Select `--boolean`, `--returns`, `--print`, `--trace` or `--failure` independently. The last three demonstrate sigils. `--error CODE` is for a compiler diagnostic. A caller familiar with the language can skip the lessons and use only the requirements, affected source and relevant contracts.

### What can the operation read?

```sh
./bin/aivk teach main.allowed examples/approval
```

```text
allowed(chapter:domain.Chapter,policy:domain.Policy)->Bool
Body only.
chapter.approvers:List(domain.ApproverId)
policy.minimum:Int
distinct_count(List(a))->Int
```

The [card](../../tools/cli/src/teach.rs) reports direct parameter fields already read in the checked equation. It uses resolved variable origins, concrete types and alphabetical field order. Repeated reads appear once. An unrelated local named `chapter` does not add fields. A generic helper accepts any list, while the domain input still requires a list of approver IDs. This is a description of current direct reads, not a whitelist for future changes. It omits unused fields and reads through local aliases or helpers. Use `context main examples/approval --types --json` when a change needs the complete public record definitions. The [ticket and lesson tests](../../tools/cli/tests/scoped.rs) require identical field information.

## What was measured

We tested the grammar first, then selected the teaching material, then ran fresh author sessions. **The grammar stayed fixed across the new comparisons.** Three sessions per condition used GPT-5.6 Luna at low or very high (xhigh) effort, or GPT-6.3 Astra at Ultra. No parent conversation was supplied. The authors saw a requirement and a lesson. Tools for building, testing and reading the evaluator were excluded by instruction. A separate local runner checked submitted code. The evaluator was public and the team had already seen this task. There was no OS isolation.

### Console program

The author implemented a small classification function, including invalid inputs and equality, and printed one result. Each submission had one attempt and needed to pass the console check and 400 function observations. [Submitted text](../../bench/topics/README.md) includes failures.

| Model and lesson | Passed | Prompt | Median source | Median prompt + answer |
|---|---:|---:|---:|---:|
| Luna low, prior rows | 3/3 | 182 | 64 | 246 |
| Luna low, fragments alone | 0/3 | 158 | 128 | 286 |
| Luna low, selected with layout | 3/3 | 175 | 67 | 242 |
| Luna xhigh, selected with layout | 3/3 | 175 | 67 | 242 |
| Astra, selected with layout | 3/3 | 175 | 67 | 242 |

The shortest prompt led all three Luna sessions to copy examples into their answers. A layout instruction and a different selection restored correctness. Those changes were combined, so the trial cannot attribute the result to one line alone. Eight of nine submissions for the selected layout were byte-identical across settings. The old prompt already worked. The new median saves four tokens before asking for the lesson. Charging the new 17-token invocation takes it to 259. The old prompt was supplied directly. A cached lesson changes the accounting.

### Warehouse decision and a later requirement

The [original evaluator](luna.md) requires all 2,439 base observations, then all 2,825 after a previously undisclosed reserve rule. Each failed phase permits one complete replacement. Only correct base programs receive the change. Every new change includes just `teach --presence` in addition to the requirement. The selector tool in this chapter also compares failed sessions.

| Model | Selected instructions | Base first attempt | Complete after repairs | Recorded tokens, all three sessions | Per success with selector commands |
|---|---|---:|---:|---:|---:|
| Luna low | [Fragments](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/base.txt) | 0/3 | 0/3 | 5,392 | Undefined |
| Luna low | [One batch](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/batch.txt) | 0/3 | 0/3 | 6,132 | Undefined |
| Luna low | [Compact fields](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/typed.txt) | 0/3 | 0/3 | 6,291 | Undefined |
| Luna xhigh | Compact fields | 3/3 | 3/3 | 8,162 | 2,753 |
| Astra | Compact fields | 3/3 | 3/3 | 6,693 | 2,263 |
| Luna low | [Explicit conversion](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/explicit.txt) | 1/3 | 1/3 | 6,994 | 7,052 |
| Luna xhigh | Explicit conversion | 3/3 | 3/3 | 7,978 | 2,683 |
| Astra | Explicit conversion | 3/3 | 3/3 | 6,459 | 2,177 |

**Luna at xhigh and Astra at Ultra each completed six of six paired sessions. Luna at low effort completed one.** All six Luna xhigh base submissions passed immediately. One change used an object literal as a case pattern. The compiler rejected it and the author corrected the code with the one permitted retry. Astra needed no corrections. The requirements, compiled grammar, lesson bytes, evaluator and correction budget were fixed for the three settings in each paired condition.

| Across both paired lessons | Completed | Completed without any repair | Text including selectors, all sessions | Tokens per completed delivery |
|---|---:|---:|---:|---:|
| GPT-5.6 Luna low | 1/6 | 1/6 | 13,418 | 13,418 |
| GPT-5.6 Luna xhigh | 6/6 | 5/6 | 16,308 | 2,718 |
| GPT-6.3 Astra Ultra | 6/6 | 6/6 | 13,320 | 2,220 |

The observed difference is consistent with reasoning effort affecting delivery on this task. The settings were tried in succession and sample sizes are small. A higher effort setting may use more hidden reasoning. Do not equate these text totals to invoices or infer that the same model could build an entire backend.

The two earlier Luna-only selections were exploratory. Their saved prompts predate refinements to the live selector output. One overwritten exploratory batch draft was retranscribed by its original author and has no independent byte-for-byte proof. The paired sessions were unaffected.

The compact syntax exposed errors. At low effort Luna nested guard rows, used invalid array or null defaults and confused raw JSON with lists. Two low-effort Luna submissions using explicit conversion still failed on types after repair. In the [earlier study](luna.md) Luna finished 3/3 with a longer lesson and repairs. The new warehouse results do not support replacing that approach at low effort. For Astra, explicit conversions saved about 4% of recorded text against compact fields in these sessions. This difference is too small to generalize from three runs.

Counts include requirements, lessons, saved answers, failure feedback and changes. The final column adds typed selector commands. We did not meter model reasoning, cache behavior, repeated file reads, host code, tool overhead or provider prices. Comparing these rows with another model's Go or Python totals would confound model capability and language cost. There is no new runtime speed claim.

## What would the same answers cost without teach?

Remove the lesson text and its commands while keeping every answer, correction and outcome exactly as recorded. This isolates an input cost. It does not simulate training. An author familiar with Aiv might choose different algorithms or require a different number of corrections.

| Warehouse setting | Recorded tokens per completed change | Same outputs excluding lessons and commands |
|---|---:|---:|
| Luna low | 13,418 | 11,710 |
| Luna xhigh | 2,718 | 2,418 |
| Astra Ultra | 2,220 | 1,920 |

The [paired accounting](../../bench/topics/replay.py) removes 1,635 instruction tokens and 168 command tokens over six successful sessions for each higher-effort setting. Luna low received fewer change requests. Totals include failed submissions. The per-delivery numbers above are rounded to the nearest token. Removing teaching expense leaves the cost of the task, generated answers and repair feedback. A trained-model claim requires a separate evaluation with held-out tasks.

## Reading a real operation without a lesson

We gave fresh author contexts five functions in a private service, six inputs, and one change to an operation with nine output fields. Each submission predicted the six existing outputs and replaced only the requested operation. The runner compared 1,302 complete outputs, including 24 cases of the new rule. Both source forms used the same compiler. No language guide, feedback or retry was provided. The private code and responses are excluded from this public snapshot.

| Author and syntax | Submitted / started | Correct predictions | Edits passing dev.9 | Same edits passing dev.10 | Median edit tokens |
|---|---:|---:|---:|---:|---:|
| Luna xhigh, earlier | 3/3 | 17/18 | 0/3 | 3/3 | 376 |
| Luna xhigh, compact | 3/4 | 18/18 | 0/3 | 3/3 | 292 |
| Astra Ultra, earlier | 1/1 | 6/6 | 1/1 | 1/1 | 338 |
| Astra Ultra, compact | 1/1 | 6/6 | 1/1 | 1/1 | 269 |

One Luna session supplied no files in about ten minutes. An additional session received the identical brief. The compact excerpt fell from 573 to 512 tokens and the whole brief from 814 to 753. The pooled median of brief, predictions and answer fell from 1,304.5 to 1,158.5 tokens. The unanswered session has no measured cost. Source formatting also differed. Five drafts failed on lowercase Booleans. A sixth used several case subjects in an object, exposing a parser defect. We changed the compiler after seeing these drafts. The same eight files then passed, with 47/48 original predictions correct. This is a regression check on known inputs. It cannot establish trained-model performance, billing or general superiority.

## A separate test with sigils

Historical results through dev.11 use the long spellings. See [the current results](current.md) for the short forms and the active Kit.

Six new Luna xhigh contexts read a short public program and changed two rules without a lesson. Both versions already used `~trace`. All six edits passed. In each group the three programs were byte-identical. One of three explicit-call predictions double-escaped the newline. All three sigil predictions matched. The median visible total rose from 226 to 229 tokens with `~print` and `~error`. See the [protocol](../../bench/sigils/README.md) and [results](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/sigils/results.json).

In both o200k_base and cl100k_base the expression `~print(greeting("Aiv"))` tied its explicit form at eight tokens. `~print"Hello $name!"` cost seven versus eight for `console.println(f"Hello $name!")`. `~error"missing"` cost five versus four for `Error("missing")`. `~trace(work())` cost four versus ten for a hypothetical manual site call. Actual handwritten trace sites are prohibited. The benefit there is deriving the location and keeping payloads out of trace events. Descriptive names tied single letters in the tested fragments. The evidence supports keeping explicit calls available and evaluating sigils on their behavior.

## Decision and next experiment

For this task, run Luna at xhigh when assessing its capability. Keep low effort as a historical cost control. Keep composable lessons. Use the smallest selection that demonstrates how the requested pieces fit. Retain the short field forms as experimental. A model that can generate a whole decision function can still fail an unrelated change or a production rollout. For the next experiment, fix a new private task before choosing examples. Compare full submissions with compiler-selected edits on the same model. Require independent acceptance and count all attempts, context retrieval, commands and billing.

Run `just aiv-check` or inspect the [replay](../../bench/topics/replay.py), [results](../../bench/topics/results.json) and [protocol](../../bench/topics/README.md). Replays check existing outputs. They generate no new model evidence.

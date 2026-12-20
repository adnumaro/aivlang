# How much does an agent need to know?

For current commands and paired model results see [selecting lessons](topics.md). This chapter preserves the earlier [onboarding trial](../../bench/onboarding/README.md).

**Give the author a product requirement and the rules for the selected operation.** In this pilot the eight authors who received the full compiler guidance succeeded on their first attempt. Two of three ordinary Aiv authors succeeded with a signature alone. The comparison includes a checked Gleam control and a task where the new syntax does not apply.

## What the compiler teaches

Edition 3 adds `aivk teach --single` for small console programs, `aivk teach --worker` for a pure JSON worker and `aivk describe MODULE.FUNCTION` for type and call facts. The [current study](luna.md) compares whole submissions, repairs and a second requirement. The earlier trials below still describe their original compiler.

Run `aivk new my_app` to create a project with an [instruction file](../../tools/cli/src/teach.rs). It points agents to the installed compiler. Aiv emits a short `AGENTS.md` and two one-line imports in `CLAUDE.md` and `GEMINI.md`. These follow the conventions for [Codex project instructions](https://developers.openai.com/codex/guides/agents-md/), [Claude Code memory](https://code.claude.com/docs/en/memory) and [Gemini CLI context files](https://geminicli.com/docs/cli/gemini-md/). Client configuration can change loading. No automatic discovery rate across providers was measured. For an existing project, review `aivk teach --bootstrap` alongside the owner's current instructions. The command only prints text.

| Need | Smallest useful request | Result |
|---|---|---|
| First contact | `aivk teach` | One-line selector index |
| Implement one body | `aivk teach module.function` | A checked signature, effect row and relevant calls |
| Browse available operations | `aivk teach --reference module.function` | Full imported API and edition rules |
| Read earlier choices | `aivk focus module.function` | Existing definition and module permissions |
| Understand types | `aivk context module --types` | Public constructors and local signatures. Opaque representations remain hidden |
| Fix a rejection | `aivk teach --error R006` | Advice selected by diagnostic code |
| Share the work | `aivk ticket module.function` | Versioned Markdown and the identity of the complete checked base |
| Combine replies | `aivk compose --allow module.function` | Checked module text or one diagnostic. The caller retains the files |

`teach` also emits JSON. `teach`, `ticket`, `focus`, `fill` and `compose` accept `--gleam` on checked ordinary packages. The automatic prompts omit solution bodies, unrelated local definitions and project comments. A card cannot recover an omitted requirement. Use additional context if editing a function that depends on local helpers. For transitions the card derives from the manifest alone and can precede the first body.

## What changed when the author saw the grammar?

Each author received one task in a fresh conversation. Another agent had already prepared the expected outputs. An unsuccessful author could try once more after seeing the diagnostic or first failing vector and any missing card. The [plan, complete messages, replies and runner](../../bench/onboarding/README.md) include all 13 trials. Each accepted implementation ran on BEAM against 3,000 inputs per task. The [archived report](../../bench/onboarding/results.json) counts prompts, earlier failed answers, feedback and final code.

| Author input | First delivery | Final delivery | Code tokens | Visible tokens |
|---|---:|---:|---:|---:|
| Aiv signature | 2/3 | 3/3 | 849 | 1,779 |
| Aiv with guidance | 3/3 | 3/3 | 683 | 1,558 |
| Checked Gleam with guidance | 3/3 | 3/3 | 715 | 1,596 |
| Transfer grammar and schema | 2/2 | 2/2 | 200 | 916 |
| Transfer outline, grammar after error | 0/2 | 2/2 | 405 | 1,370 |

**Ordinary code.** The radio scoring draft used an unsupported `if`. Avoiding that repair explains the entire net saving. Guidance added 99 tokens across the two tasks that already passed. Send it selectively when the agent knows the expression language.

**New notation.** On the two directly comparable tasks, guided ordinary Aiv used 529 code tokens and 1,154 visible tokens. The transfer versions used 200 and 916, reductions of 62.2% and 20.6%. The transfer versions used 22.2% fewer visible tokens than the 1,177 used by guided Gleam. Both outline drafts failed with `R002`. Both repairs reproduced the corresponding fully guided answer exactly. The comparison with a correct guide is more informative than asking an agent to guess an unfamiliar grammar.

**Cost of discovery.** The authors received the task directly. The original bootstrapping instruction cost 107 tokens per read. The shipped file costs 51. Charging it only to the transfer arm once per task brings 916 to 1,018. These are counts of archived text in `o200k_base`. Setup, selecting an architecture, authoring schemas, repeated context, tool calls, internal reasoning and billing are outside this measurement.

**Change over time.** In a separate [inventory replay](../../bench/transfers/README.md), the median total across the request and a change fell from 1,185 visible tokens in ordinary Aiv to 1,045 with helpers and 892 with transitions. All 18 submissions passed their respective 9,000 or 9,900 observations. This known workload helped shape the notation. It provides weaker evidence of generality than the two new tasks.

## From an empty file to an executable

An additional author received a temporary project with generated instructions, an empty transition file, the [inventory schema](../../examples/transfer/aiv.toml), a compiler on the path and this requirement.

> Implement inventory.step in src/inventory.aivl. Action 1 reserves free units, 2 releases held units, 3 ships held units. Inputs and starting counts are integers. Fail with 10 on unknown action or nonpositive quantity, then 11 on a stale expected revision, then 12 on insufficient stock. On any failure leave all state untouched. On success move exactly qty units, store the old revision in previous, increase revision once and return zero. Change only this source file.

The author was directed to read project instructions, chose `teach`, checked the first submission with `fill` and delivered [this exact file](../../examples/transfer/src/inventory.aivl). The author reported no rejected attempt. The [BEAM driver](../../examples/transfer/src/main.aivl) tests all routes, error order and revision history. The [standalone replay](../../bench/native_validation/cli.py) checks 28,224 input rows. The controller prepared the schema and tests. This is a discovery and implementation exercise, with no control for spontaneous client discovery.

## Can independent authors change the same file?

The [station exercise](../../bench/team/README.md) assigned access control, unit conversion and a state transition to three new authors. Each received the corresponding product brief and compiler card. Two edits targeted different definitions in one module. The third used a contract with fixed transfer routes. All six reply orders produced the same checked files. The resulting program matched 6,480 combinations on the first attempt. The three prompts and bodies cost 827 visible tokens in total, excluding the runner and fixture.

The controller owns the base and the exact operation allowlist. It passes only the brief and Markdown to each author, then attaches the ticket metadata to each answer. [The composer](../../tools/cli/src/compose.rs) checks every edit against the same base and checks the combined program. An outdated ticket, extra operation, changed reachable effect, body escape or override of a fixed destination fails the entire batch. The caller receives module text in memory and keeps the original files unchanged.

Replacing access control with a constant success code still passed composition. It produced 5,724 wrong replies. The runner must test behavior before applying a change. The base identifier protects against stale inputs during exchange. It cannot authorize its holder, protect the checkout from direct modification or guarantee a later filesystem write is atomic. Keep review, publication, history and rollback in Git.

## Decision and next test

Keep ordinary checked Gleam as the baseline. Offer explicit transition schemas for pure transfers. Do not select one solely from a natural-language request. The [native trial](native.md) asks a separate question about running the resulting function.

One author per cell and instruction-only isolation leave model variance and independent acceptance unresolved. These cases are now public. The next comparison needs unpublished tasks, separate authority over tests and policy, a comparable library in the control arm, identical budgets and full usage records. Include cases where the right answer is to decline a transfer schema. Judge success by observed outcomes per budget, including failures and repairs.

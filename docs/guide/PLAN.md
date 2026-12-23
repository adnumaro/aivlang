# Plan for the new Aiv documentation

Working file for the branch `claude/docs-rewrite`, based on 0.3.0-dev.12. The last phase deletes it.

## Goal

Replace the language tour and the product book as the documentation of Aiv. The new documentation follows the structure and the way of writing of the [Elixir documentation](https://elixir.hexdocs.pm) and keeps the look of the current site: cream paper, dark green, Georgia headings and the same header.

Three rules decide everything else.

1. A page states only what we have checked.
2. What we assume lives in its own group of pages, never in the middle of a guide.
3. `docs/research` does not change. The research archive, the book, the tour and their links keep working.

## What counts as certain

A sentence can go into a guide or a module page if one of these holds.

| Kind of statement | What makes it certain |
|---|---|
| What the language does | A program on the page runs with the Kit, and its output or its refusal matches the page |
| What a function, a command or a diagnostic is | The text comes from the Kit itself, such as `aivk context --json` or `aivk teach --error` |
| What a service does | A test or a `just` recipe exercises it, and the page names that check in its footer |
| Why Aiv is made this way | It is a choice we made, and the page presents it as a choice |

Everything else is an assumption or stays out.

A known counterexample goes next to the statement it limits. For example, `aivk check` refuses `let _ = parse("7")` with T004 because it discards a `Result`. Three small programs in `bench/escapes` discard one and still pass. The page on results has to say both things.

Each assumption has four parts: what we assume, why we think so, what we have seen so far and what would settle it. It moves to a guide when the last part has happened.

## Menu

The sidebar has two tabs, as in Elixir. An entry opens to show the sections of its page.

### Pages

**No group**

- Changelog for Aiv 0.3, taken from `CHANGELOG.md`, with one entry per version

**Getting started** · 15 pages, read in order. The tour already has a checked program for every page.

| Page | Checked lessons to start from |
|---|---|
| Introduction | `hello`, `expressions` |
| Basic types | `truth`, `integers`, `division`, `floats`, `logic`, `precedence` |
| Lists and tuples | `typed-pair`, `tuple-fields`, `list-head` |
| Functions | `ordered-arguments`, `no-arguments`, `local-bindings`, `explicit-parameters` |
| Strings and templates | `print-text`, `string-templates`, `unicode-length`, `text-module` |
| Chains | `linear-chain`, `chain-arguments`, `nested-calls` |
| Decision rows and case | `decision-rows`, `boolean-choice` |
| Pattern matching | `case-guards`, `string-prefix` |
| Declaring types | `local-types`, `local-variants`, `domain-records`, `type-variables` |
| Recursion | `list-recursion`, `list-module` |
| Dictionaries | `dictionary`, `typed-dictionary` |
| Results and errors | `typed-result`, `results` |
| Effects | `effectful-helper`, `trace-values`, `scoped-resource` |
| Modules and permissions | `module-boundaries`, `required-call`, `contract-inputs`, `policy-module` |
| JSON and workers | `json-objects`, `json-paths`, `json-numbers`, `json-worker`, `pure-flow` |

**The Kit** · 7 pages

- Introduction to the Kit: `new`, `check`, `run`, `build`
- Learning the language on demand: `teach`, `discover`, `context`, `describe`
- Repairing a project: `repair`, `skeleton` and holes
- Editing one operation: `ticket`, `fill`, `compose`, `impact`
- Generating and comparing decisions: `decide`, `witness`, `check-rule`
- Reviewing a requirement: `advise`, `reading`
- Contracts: `form`, `contract`

**Services on PostgreSQL** · 10 pages

- Your first web service
- Transactions and votes
- Records under a project
- Access and roles
- Related lists and documents
- Server-rendered pages
- Calling an outside service
- Delivery and recovery
- Storage, keys and audit
- Deployment

**Experimental targets** · 4 pages

- Browser clients
- Linux ARM64
- Aiv UI
- Gleam and Elixir packages

**Assumptions** · 4 pages

- What counts as an assumption
- Cost and authorship
- Trust and verification
- Operation

**References** · 7 pages

- Syntax reference
- Operators
- Patterns and guards
- `aiv.toml`
- `aivk` commands, 43 in dev.12
- Diagnostics, 218 codes in dev.12
- What you trust and known limits

### Modules

Groups follow what a module is for.

| Group | Entries |
|---|---|
| No group | Kernel, Kernel forms |
| Data | `aiv/text`, `aiv/list`, `aiv/dict`, `aiv/json` |
| Effects | `aiv/console`, `aiv/observe`, `aiv/clock`, `aiv/store`, `aiv/store/NAME` |
| Streams and protocols | `aiv/flow`, `aiv/protocol`, `aiv/once/NAME` |
| Services | `aiv/tx`, `aiv/privacy`, `aiv/outbound` |
| Interface | `aiv/ui` |
| Experimental | `aiv/machine`, `aiv/external/decimal`, `aiv/external/gleam_string` |

**Kernel** holds what every module has without an import: the nine built-in types, their constructors and the operators. **Kernel forms** holds what is part of the syntax: equations, `let`, `case`, decision rows, guards, chains, templates and holes. Aiv has no module called `kernel`, and the first line of the page says so.

A module page has one sentence that says what the module is for, a short overview with an example, a summary table and then each function in alphabetical order. A function has its signature, its effects, one line that starts with a verb, the edge cases and an example that runs.

## The section on ideology

It opens the Introduction. It quotes the goal from `docs/research/product.md` and the five principles from `docs/research/principles.md`, word for word, with a short explanation under each one. The check fails if a quote differs from its source.

## First list of assumptions

All of them come from what the book already marks as open or unproven.

| Assumption | What we have seen so far |
|---|---|
| One person can direct a whole product without writing or reviewing code | It is the design hypothesis of the project. No trial has covered a whole product |
| An agent delivers an accepted change with less total work in Aiv than with a good library on an equivalent host | Unproven. Some source is shorter. The trials so far do not settle the total cost |
| A model trained on Aiv would write it at a much lower cost | Nobody has measured it. No model has been trained on Aiv |
| A single syntax makes the author cheaper or more accurate | The syntax exists. No fresh author has tried it |
| Generating information on demand reduces total work | Open. A shorter first answer can lead to more lookups |
| The context for one change stays bounded as the application grows | One brief stayed at 26 tokens with 3 and with 67 modules. What a new agent actually reads has not been measured |
| Code that no person reviews can be safe | Evidence against relying on the author's tests: reviewers found 16 defects in two rounds that those tests had missed |
| A product owner who is not an engineer can read a contract and see every right it grants | Open question |
| A small independent check can catch a defect in what the Kit generates | One family of defects is checked. The others are not |
| `repair`, `check-rule` and `reading` help an author | They work in tests. No fresh author has used them |
| The delivery queue works with a real provider | Only a local provider was tried |
| A service keeps its speed under load | Several timings have not been repeated with the current PostgreSQL client |

## How to write it

- Start a guide page with one or two sentences that say what the reader will learn. End it with a sentence that leads to the next page.
- Show the example first and name the idea after it. Then show a variation, then a program that fails with its real message.
- Use snippets of two to eight lines. Put the output under each one.
- Use "we" to walk through an example and "you" for what the reader does. In module pages use the third person.
- Call each type by its name in Aiv or by the usual word: string, integer, float, Boolean, list, tuple.
- Keep one idea per sentence and one to three sentences per paragraph.
- State a limit where it matters, with the exact error.
- Say "contract" only for the files in `contracts`. What is in `aiv.toml` is called `aiv.toml`.
- Explain a term of the project the first time a page uses it, or do not use it. Do not invent names.
- Describe the current version only. The changelog tells what changed.
- Leave token counts, trials, dates and version numbers to Research. The Introduction may quote one number when a belief needs it.

This is the tone, taken from a program that runs today.

> Once a type has alternatives, `case` picks one of them.
>
> ```aiv
> Seat = Free | Held(String)
> main!Print = "Ada" |> Held owner print
> owner seat = case seat
>   Free -> "available"
>   Held(name) -> name
> ```
>
> ```output
> Ada
> ```
>
> `Held(name)` matches a held seat and calls the text inside it `name`. A `case` has to cover every alternative. If we remove the row for `Free`, the program does not compile:
>
> ```output
> T001 · This case lacks rows. Add
>     Free -> ?
> ```

## Files and checks

```text
docs/guide/pages/PAGE.md      guides, assumptions and references
docs/guide/modules/MODULE.md  module pages
docs/guide/menu.json          titles and order of both tabs
docs/guide/build.mjs          runs the checks, then writes pages/build/aivlang/docs/
docs/guide/run.mjs            runs the programs of a page and asks the Kit what each module exports
docs/guide/guide.css, .js     look and menu
```

`just guide` checks and builds, and skips the examples that already passed with the same `aivk`. `just guide-check` runs them all and does not build. Both need `just build` and Erlang. The builder imports the Markdown renderer of the book, `docs/research/portal/current.mjs`, without changing it.

A page has these kinds of block.

| Block | Meaning |
|---|---|
| `aiv` | A whole program. It needs an `output` block after it |
| `output` | What the program prints. A code such as `T001 ·` at the start means that Aiv has to refuse the program, and `OK ·` that `aivk check` has to accept it |
| `input` | What a worker reads. It stands between the program and its output |
| `types` | A value and its type on each line. The Kit works out the type again |
| `values` | Expressions, one on each line. All of them have to be `True` |
| `toml` | The `aiv.toml` for the programs below it. Without one, a program runs with `aivk single` |
| `aiv NAME` | The module `NAME` of that project |
| `run` | Commands that run in order, in one folder for the whole page. The project is in `shop`, and `aiv main` writes its entry. `BASE`, `ID`, `REVISION`, `DIGEST` and `PUBLIC` take their value from the answer before |
| `live` | The same as `run`, while `aivk dev shop` serves the project on a disposable PostgreSQL. `$url`, `$owner` and the other names come from its answer. `KEY` is the last key in the answer before |
| `json FILE`, `text FILE`, `toml FILE` | A file that the commands use |
| `sh` | A command for the reader. Nothing runs it |

After a `run` block, `…` in the output stands for a part of a line and `...` for any number of lines. A long JSON object can take several lines, and all but the first start with a space.

`just guide-live` runs the `live` blocks. It needs Docker, and writes to `live.json` which pages passed with which version. After a change in one of those pages, or with a new version, `just guide` asks for it again.

The line `@kit javascript`, `@kit native` or `@kit packages` marks a page whose examples need another Kit or installed packages. They also run only with `just guide-live`, which needs Node.js and the results of `just javascript-kit`, `just native-kit` and `just beam-libs`.

The lines `@commands NAME NAME` and `@diagnostics T` fill the two references with the text of the Kit. `@checks` ends a page about services or targets with the tests of the repository that exercise it.

The page of a module explains each function and type under its name. The builder adds the signature, the effects and the summary from what the Kit says.

The check fails in these cases.

- A program on a page does not give the output shown under it.
- A module page lacks a function that the Kit exports or has one that does not exist, or a project never runs.
- The pages on commands and diagnostics leave one out, list one twice or name one that does not exist.
- A page about services or targets names no check, or names one that does not exist.
- A page with `live` blocks has not passed with this version.
- A page outside Assumptions uses words such as "unproven", "we expect" or "probably".
- A quote is not in the principles or the product definition, word for word.
- A link or an anchor leads nowhere.

The menu shows a page that nobody has written yet in gray. In phase 5 a missing page becomes an error.

The site build already searches everything it publishes for private terms. The new folder joins that search in phase 5. Until then `node pages/build.mjs` refuses the folder `docs` in its output.

## Phases

| Phase | Work | Finished when |
|---|---|---|
| 1. Sample, done | The builder, both tabs and four real pages: Introduction, Pattern matching, Kernel and What counts as an assumption | The owner of the project has read them in a browser and approved the tone and the look |
| 2. Language, done | The other 13 pages of Getting started, Kernel forms, the module pages for data, effects, streams and protocols, the changelog page and the references for syntax, operators and patterns | Every program and signature passes `just guide-check` |
| 3. Kit, done | The seven Kit pages, `aiv.toml`, commands and diagnostics | The three references match the Kit |
| 4a. Services, done | The ten pages on services and the modules `aiv/tx`, `aiv/privacy`, `aiv/outbound` and `aiv/ui` |
| 4b. Targets and limits, done | The four pages on targets, the three experimental modules, the known limits and the three remaining pages of assumptions | Each page names a check. The scripts of those checks have passed on this branch. Their Rust tests, the browser checks and the lookup at Hex have not run here again |
| 5. Change over | New header with Home, Docs and Research, a new home page, a shorter README and updated project instructions | The site builds, the old links work and this file is gone |

Phases 2 to 4 only add files under `docs/guide`, so they do not collide with the work on the next version. Move the branch onto each new version before a phase starts, because it can add commands and diagnostics.

## What the change over touches

- `Aiv.html` and `Aiv-tour.html` keep their addresses. The 132 research records link to 94 anchors in them. They leave the header and stay in the footer.
- `research.html` keeps its content. Only the header and the footer that all pages share change.
- `README.md` is also the chapter "Get started" of the book. Thirteen links from other chapters point to six of its sections. The shorter README keeps those six headings.
- `AGENTS.md` names the book as the source of truth. It has to name the new documentation for what Aiv does, and `docs/research` for evidence, ideas and the roadmap.

## Recommendation for the book

After the change over, stop updating the 36 chapters of the book that explain how to build and run something, and mark the version they describe. Keep the chapters on evidence, ideas, decisions and the roadmap alive. Two descriptions of the same feature will drift apart, and each release would pay for both. This branch does not do it, because it changes `docs/research`.

## Left out

- Search through the full text. The sidebar filters page and section titles.
- Older versions of the documentation, translations and a dark theme.
- The READMEs inside `packages`, `examples` and `bench`, and the old files `docs/architecture-by-goal.md`, `docs/status-0.1.0.md` and `docs/naming`.

# How to write the documentation

This folder is the documentation of Aiv. It says what the current version does. Evidence, trials, ideas and the roadmap stay in [docs/research](../research/README.md). The chapters there that describe how to build and run something are frozen.

```text
docs/guide/pages/PAGE.md      guides, assumptions and references
docs/guide/modules/MODULE.md  module pages
docs/guide/menu.json          titles and order of both tabs
docs/guide/build.mjs          runs the checks, then writes the pages
docs/guide/run.mjs            runs the programs of a page and asks the Kit what each module has
docs/guide/live.json          which examples with a service or another Kit have passed
docs/guide/guide.css, .js     look and menu
```

## What may go into a page

A guide or a module page says only what somebody has checked. [What counts as an assumption](pages/what-counts-as-an-assumption.md) has the rule. What we think and have not shown goes into the pages of the group Assumptions, each with four parts: what we assume, why we think so, what we have seen so far and what would settle it.

A known counterexample goes next to the statement that it limits.

## Commands

| Command | What it does |
|---|---|
| `just docs` | Writes the pages to `pages/build/docs` for publication after the operator's checks on sources and generated files |
| `just docs-check` | Runs `just guide-check` and verifies the research index, version and changelog |
| `just guide` | Runs the new and the changed examples and writes the pages to `pages/build/guide` |
| `just guide-check` | Runs every example that needs no service and no other Kit. It writes no pages |
| `just guide-live` | Runs the examples with a service, another Kit or installed packages, and records them in `live.json`. It needs Docker, Node.js, Chromium and the results of `just javascript-kit`, `just native-kit` and `just beam-libs` |

All of them need `just build`, Bash and Erlang. A new version, or a change in an example that `just guide-live` runs, needs that command again. `node pages/build.mjs` builds the whole site and includes these pages.

The guide runs up to six local examples or three service sessions at once. Set `AIV_TEST_JOBS=1` to run them in sequence on a busy machine. Values from 1 through 16 cap the worker count. Run `node --test docs/guide/run.test.mjs` to check the runner itself. It needs no Kit. The builder counts commands in a session separately, but runs the session in order. It runs identical examples once per build and reports repetitions, cached examples and examples left for `--live` separately. A cached local check never replaces a live run.

## Blocks

| Block | Meaning |
|---|---|
| `aiv` | A whole program. It needs an `output` block after it |
| `output` | What the program prints. A code such as `T001 ·` at the start means that Aiv has to refuse the program, and `OK ·` that `aivk check` has to accept it |
| `input` | What a worker reads. It stands between the program and its output |
| `built` | What `aivk build` leaves in the file of a program that the Kit corrects. It stands right after the output |
| `types` | A value and its type on each line. The Kit works out the type again |
| `values` | Expressions, one on each line. All of them have to be `True` |
| `toml` | The `aiv.toml` for the programs below it. Without it and without `forms`, a program runs with `aivk single` |
| `forms` | The `aivk form` commands that fill the forms of that project. Without a `toml` block before it, the project starts in `main` |
| `aiv NAME` | The module `NAME` of that project. `aiv contracts/modules/NAME` holds the types beside the form of a module |
| `css` | The stylesheet `static/site.css` of that project |
| `run` | Commands that run in order, in one folder for the whole page. The project is in `shop`, and `aiv main` writes its entry. `$AIV` is the repository. `BASE`, `ID`, `REVISION`, `DIGEST` and `PUBLIC` take their value from the answer before |
| `live` | The same as `run`, while `aivk dev shop` serves the project on a disposable PostgreSQL. `$url`, `$owner` and the other names come from its answer. `KEY` is the last key in the answer before. After a `run` block that changes a form the service starts again, with an empty database |
| `site` | The same as `run`, while `aivk dev shop` serves the pages of the project. It needs no Docker, so `just guide` runs it. `$url` is the address of the site |
| `json FILE`, `text FILE`, `toml FILE` | A file that the commands use |
| `sh` | A command for the reader. Nothing runs it |

After a `run`, a `live` or a `site` block, `…` in the output stands for a part of a line, and a line `...` for any number of lines. A long JSON object can take several lines, and all but the first start with a space.

The builder runs each command block in Bash with `-e` and `pipefail`. A failed command stops the block, including a failure in a pipeline. Put any commands that follow an expected refusal in a new block. The builder expects exit status 0 unless the output starts with a diagnostic such as `T001 ·` or `{"code":"T001"`, in which case it expects 1. Use `run exit=0` for a notice. Use `run exit=1` when the last command fails after a previous command printed something. The same applies to `live` and `site`.

Some lines give an order to the builder.

- `@kit javascript`, `@kit native`, `@kit packages` or `@kit chromium` marks a page whose examples need another Kit, installed packages or a browser.
- `@commands NAME NAME` and `@diagnostics T` fill the two references with the text of the Kit.
- `@checks` ends a page about services or targets with the tests of the repository that exercise it.
- `{{version}}` becomes the version in `Cargo.toml`.

The page of a module explains each function and type under its name. The builder adds the signature, the effects and the summary.

## What the build refuses

- An example that gives another output than the page, or a project that never runs.
- An example that `aivk build` would rewrite, unless a `built` block shows the result.
- A module page that lacks a function of the Kit or has one that does not exist.
- A command or a diagnostic that is missing, repeated or invented.
- A page about services or targets that names no check, or one that does not exist.
- An example with a service or another Kit that has not passed with this version.
- A page outside Assumptions with words such as "unproven", "we expect" or "probably".
- A quote that is not in the principles or the product definition, word for word.
- A link or an anchor that leads nowhere.

It cannot tell whether a sentence is true. Each one needs a program, a test or the text of the Kit behind it.

## How to write

- Start a guide with one or two sentences that say what the reader will learn. End it with a sentence that leads to the next page.
- Show the example first and name the idea after it. Then show a variation, then a program that fails with its real message.
- Use snippets of two to eight lines. Put the output under each one.
- Use "we" to walk through an example and "you" for what the reader does. In module pages use the third person.
- Call each type by its name in Aiv or by the usual word: string, integer, float, Boolean, list, tuple.
- Keep one idea per sentence and one to three sentences per paragraph.
- State a limit where it matters, with the exact error.
- Say "contract" only for the files in `contracts`. What is in `aiv.toml` is called `aiv.toml`.
- Explain a term of the project the first time a page uses it, or do not use it. Do not invent names.
- Describe the current version only. The changelog tells what changed.
- Leave token counts, trials, dates and version numbers to the research.

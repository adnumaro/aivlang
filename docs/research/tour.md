# Aiv language tour

**0.3.0-dev.3 · Edition 4.** Run `just docs` and open `docs/research/Aiv-tour.html`, or choose **Language tour** in `Aiv.html`. Both copies contain the same programs, output and comparisons. The browser does no compilation. Use `#tour-hello` for the first lesson, `#tour-op-print-dollar` for a comparison and `#tour-rejected` for diagnostics. Keep lesson and operation IDs stable when rearranging topics.

The continuous reading order and topic index take inspiration from the [Gleam language tour](https://tour.gleam.run/everything/#standard-library-option-module). All examples target Aiv. The [compiler attribution](../../compiler/README.md) applies to the upstream parser and its messages.

## Reading paths

Open these anchors in the [offline tour](Aiv-tour.html) or the full book. Each lesson starts with the file to read first. Open the other file names for the full project. Save each example in its own directory.

| Question | Start here | Next |
|---|---|---|
| When can I avoid parentheses? | [Pipelines](Aiv-tour.html#tour-linear-chain) | [Seven alternatives and the reasons they fail](Aiv-tour.html#tour-syntax-review) |
| Which types can I name? | [Built-in types and shapes](Aiv-tour.html#tour-reference) | [Imported constructors, signatures and effects](Aiv-tour.html#tour-api) |
| When is an annotation necessary? | [Typed inputs](Aiv-tour.html#tour-explicit-parameters) | [A tuple with unknown arity](Aiv-tour.html#tour-typed-pair) |
| How do I select a rule? | [Match a policy value](Aiv-tour.html#tour-select-policy) | [Replace a module](Aiv-tour.html#tour-policy-module) |
| How do I handle a stream? | [JSON lines](Aiv-tour.html#tour-json-worker) | [Replay and conflict](Aiv-tour.html#tour-pure-flow) |
| How do I restrict operations? | [Module calls](Aiv-tour.html#tour-module-boundaries) | [Scoped effects](Aiv-tour.html#tour-scoped-resource) and [late replies](Aiv-tour.html#tour-view-generation) |
| Which other package boundaries exist? | [Opaque email replies](Aiv-tour.html#tour-privacy) | [Gleam and Elixir adapters](Aiv-tour.html#tour-adapters) |
| Where do I configure a service? | [aiv.toml](Aiv-tour.html#tour-server-setup) | [Publication](Aiv-tour.html#tour-publication) and [HTTPS activation](Aiv-tour.html#tour-deployment) |
| How does PostgreSQL fit in? | [Adapter and SQL](Aiv-tour.html#tour-postgres-ledger) | [Field visibility](Aiv-tour.html#tour-postgres-reads) and [private creation](Aiv-tour.html#tour-postgres-private) |
| How do I build a frontend? | [Project a screen](Aiv-tour.html#tour-ui-projection) | [Shared editing](Aiv-tour.html#tour-ui-sharing) and [autosave](Aiv-tour.html#tour-ui-autosave) |
| What does native mean here? | [Generated SQL](Aiv-tour.html#tour-entity-schema) and [read plans](Aiv-tour.html#tour-native-reads) | [Compile an integer transition](Aiv-tour.html#tour-native) |
| Can I inspect or replace one function? | [Describe, discover and fill](Aiv-tour.html#tour-tooling) | [Check a finite decision](Aiv-tour.html#tour-decisions) |

## Inventory

The [one-spelling principle](principles.md) asks how many ways an author can write the same operation under the same guarantees. The sample covers **172 operations in 76 lessons**. Each row selects a fragment in one fixed program. The canonical column gives the recommended form. Some recommendations are teaching choices among accepted alternatives. Count the canonical fragment once per row, even when several rows share one base program.

| File family | Operations | Multiple forms | Counted spellings |
|---|---:|---:|---:|
| Aiv program modules | 147 | 33 | 195 |
| Project manifest | 21 | 4 | 25 |
| Infrastructure files | 4 | 0 | 4 |

| Category | Examples | Counted per row |
|---|---:|---|
| Canonical | 172 | Once |
| Equivalent in the stated context | 36 | Yes |
| Sugar or explicit expansion | 16 | Yes |
| Spacing or layout only | 73 | No |
| Redundant grouping | 12 | No |
| Accepted with a different meaning | 64 | No |
| Rejected here, accepted in edition 3 | 27 | No |
| Other rejections | 325 | No |

**135 rows have one counted spelling and 37 have several.** Of those 37, 25 have an equivalent beyond syntactic sugar. Twelve have only a shorthand or its expansion. There are 224 counted fragments, including alternative number literals. The denominator is selected operation contexts, never all possible programs. Formatting and literal spellings can vary further. A spelling in a pattern need not work as a constructor. A matching output alone cannot establish equivalence. Interpret the notes under the exact types, bindings, effects and evaluation order shown. Review the [language reference](reference.md) before generalizing.

Open [multiple forms](Aiv-tour.html#tour-multiple) for all 37 rows. The count filter gives 29 operations with two forms, four with three forms, three with four and one with seven. The last is a literal for 1000. Its count includes alternative number formats.

- `~p"Ticket $$5"` and `~p("Ticket $5")` both print a literal dollar. `~p"Ticket $5"` fails with P004. With a bound String, `~p(s)` and `~p"$s"` print its value while `~p("$s")` prints two literal characters.
- `Error(code)` and `~e(code)` match a failure. Only the sigil constructs the failure in the tested edition 4 expression. The Result lesson executes success and failure. The pattern lesson exercises both alternatives, a guard and the fallback.
- `"seat:" as prefix <> id` binds one more name than `"seat:" <> id`. The example changes from `Row B7` to `seat:B7` when the alias hides a parameter. A record update and construction agree in the form example only because the projection has one field.

## Evidence and limits

There are **629 edition 4 inputs**. Check each of 76 bases once and each of 553 individual replacements in isolation. The Kit runs 215 accepted programs and workers on BEAM and compares their full standard output, including the final newline. Another 58 inputs pass static service checks and route inspection. The verifier checks eight SQL fragments against deployment dry runs. Four infrastructure inputs generate SQL or route plans. The remaining 352 return the expected first diagnostic. The service lessons never start a listener, render a page or contact PostgreSQL.

Nine field guides sit outside that denominator. The [example context](tour/reference.json) lists 15 imported types and 51 available calls under a specific module policy. This is a snapshot of `context main --types --json`. The [effect checker](../../tools/cli/src/effects.rs) restricts indirect calls. A named pure callback in `flow.run` has a designated position. Passing a function to an arbitrary helper can produce E203. An effectful flow callback produces E207. A field-compatible record from another type can still produce T001. Changing a rule behind an identical nominal signature can change the answer.

The [adapter replay](tour/adapters.mjs) checks the [privacy entry](../../examples/privacy/src/main.aivl) in an edition 4 copy and runs the [external program](../../examples/external/src/main.aivl) with already prepared decimal and Gleam packages. Only the disposable replay copy uses `policy = "skip"` to avoid advisory network traffic. The published project retains strict checks. The output supplies no release advisory evidence.

The [native transition](tour/native.json) uses the separate [transition compiler](../../compiler/transition/src/main.rs) with edition 2. The [native replay](tour/native.mjs) checks four rows, an overflow and the edition 4 rejection. An initial project without an entry failed with A000. Using the transition module as entry failed with R010. The runnable project gives the entry its own module. A draft combining entity projections and read plans hit I007 and I004. The lessons now use separate projects. See [workspace boundaries](workspace.md) for target availability.

For a failed example, use the canonical column as the repair. The first Kit error can come from the lexer, parser, type checker or policy checks. Some inherited messages mention Gleam and suggest forms unavailable in Aiv. Preserve the message as evidence. Historical labels require the same rejected source to fail as an edition 4 project and pass as an edition 3 project with only the edition changed. For `single`, the project comparison uses its [console manifest](../../tools/cli/src/single.rs). A historical pass only establishes acceptance, without proving identical behavior.

The [token rules](../../compiler/core/src/parse/token.rs), [lexer](../../compiler/core/src/parse/lexer.rs), [parser](../../compiler/core/src/parse.rs), [equations](../../tools/cli/src/equations.rs), [canonical checks](../../tools/cli/src/equations/canonical.rs) and [chains](../../tools/cli/src/equations/chain.rs) define the main boundaries. Check the [sigil](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/compiler/frontend/src/sigils.rs), [string](../../compiler/frontend/src/string_syntax.rs), [object](../../compiler/frontend/src/object_syntax.rs) and [field](../../compiler/frontend/src/field_syntax.rs) expansions before calling two forms equivalent. Compare the [paired edition tests](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/canonical.rs) and [UI contract](../../tools/cli/src/web/ui.rs).

This is a compiler replay. It measures neither language-wide uniqueness, source-token savings, repair effort nor total delivery cost. It makes no claim about a new author trial, live database behavior or production readiness.

An earlier draft ran the extra branch inputs with leading bindings. Four historical comparisons then failed with P003 in edition 3 before reaching the intended syntax. The current programs combine the branch results as strings so both versions reach the fragment under test. An initial helper named `test` also failed with P003. The working example calls it `render`.

## Reproduce the sample

Use the local Kit and OTP. `just tour-check` runs without network access, database credentials or third-party packages. `just docs` and `just docs-check` use Node and Git with the saved evidence. The book's source inventory contains the sample and verifier.

1. Choose the [lesson group](tour/model.mjs), such as [types](tour/types.json), [modules](tour/authority.json), [policies](tour/strategies.json), [services](tour/setup.json), [PostgreSQL](tour/postgres.json), [frontend](tour/frontend.json) or [infrastructure](tour/infrastructure.json). Set the source, manifest, expected output or route, exact fragment and one replacement per probe. Keep product decisions in Aiv.
2. Run `just tour-check`. Review failures, including changed diagnostic locations and unexpected successes. The first capture expected P003 for `not (2 != 2)`. The Kit instead reported T001 because it looked up a function named `not`. The corrected probe keeps that rejection.
3. After reviewing the inputs and expected results, run `node docs/research/tour/verify.mjs --record`. Inspect the [captured output](tour/evidence.json) and rerun `just tour-check`. The [model](tour/model.mjs) fingerprints selected grammar, package and fixture sources. A change elsewhere in the compiler still needs a fresh replay with a matching Kit.
4. Run `just tour-native-check` with the separate local `aivc` and C++ toolchain. Review changes before using `node docs/research/tour/native.mjs --record` to refresh [native evidence](tour/native-evidence.json).
5. With [prepared console adapters](external.md#run-the-example), run `just tour-adapters-check`. Review changes before using `node docs/research/tour/adapters.mjs --record` to refresh [adapter evidence](tour/adapter-evidence.json).
6. Update counts, run `just docs docs-check` and check both SHA-256 files from `docs/research`. Test lesson links, operation links, filters, copying, history and the mobile index on both pages.

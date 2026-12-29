# Aiv for an unfamiliar model

**Record of Aiv 0.2.0-dev.12.** That release kept edition 3 as the default. The programs on this page use its syntax, which the Kit of today refuses. Read the [current reference](reference.md) to write Aiv. See [selected lessons](topics.md) for executable examples and the model settings tested with each recipe. The language owns function declarations, decision rows, private data variants, imports, visibility and effects. The existing core still resolves types, many expressions, patterns and BEAM code generation. Previously recorded results describe particular grammars. They cannot decide what a future Aiv will cost.

## Inputs and implicit returns

```aiv
allowed chapter policy = distinct_count(chapter.approvers) >= policy.minimum
```

The [approval project](../../examples/approval/aiv.toml) binds this particular equation to two [domain types](../../examples/approval/src/domain.aivl). The contract belongs to the project owner. An author editing one body never needs to repeat it.

```toml
[inputs]
"main.allowed" = ["chapter:domain.Chapter", "policy:domain.Policy"]
```

```sh
./bin/aivk describe main.allowed examples/approval --signature
```

```text
main.allowed(chapter:domain.Chapter,policy:domain.Policy)->Bool
```

The [compiler](../../tools/cli/src/inputs.rs) checks the ordered parameter names and supplies missing annotations before type inference. After inference it verifies the exact module, type name and empty type argument list. A field name, variable spelling, prose goal or first call cannot select a domain type. An unused parameter remains constrained. A `Chapter` still requires a list of `ApproverId` values. A `Policy` still requires an integer minimum. The [approval tests](../../tools/cli/tests/approval.rs) reject swapped values, lookalike records, incorrect IDs, missing, duplicate and extra fields and mistyped values. The tally counts distinct IDs. An integer can still be negative and a vote can refer to an earlier revision.

- The preview supports an entire parameter list of concrete nominal types from other approved application modules. Use full paths in the manifest, for example `chapter:model/domain.Chapter`. Short qualifiers must be unambiguous. Transparent aliases, primitive contracts and parameterized types are outside this form. Other functions retain ordinary inference and explicit annotations.
- Reordering or renaming contracted parameters, changing the arity, dropping the equation or contradicting its type fails D002. Unauthorized imports fail A002. Wrong values at a call fail T001. [Tests](../../tools/cli/tests/input_contracts.rs) cover identical shapes, nested imports and unused parameters. Editing the trusted manifest can change the contract. Protect it separately.
- Without this contract, write `allowed chapter:domain.Chapter policy:domain.Policy = distinct_count(chapter.approvers) >= policy.minimum`. Omitting both receiver types here fails T001. The explicit source costs 22 tokens and the contracted equation costs 15 in o200k_base without a trailing newline. The manifest has a cost too. Prefer the inline form for a single standalone declaration when nothing else needs the contract.

The last expression determines the return type. Calling a function returning `Nil` as the last expression propagates `Nil`. An earlier print followed by `42` returns an Int. All branches must agree. `Nil` cannot stand in for a Boolean or integer. Effects propagate even when the caller ignores the value. See [return checks](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/sigils.rs). Existing functions can be polymorphic. A domain-specific restriction must appear in the types or checked operations when the body alone cannot infer it.

## Print, trace and recoverable errors

```aiv
main!Print,Trace = ~p(render(~t(validate(0))))

validate count =
  count < 1 -> ~e"empty"
  _ -> Ok(count)

render result = case result {
  Ok(_) -> "accepted"
  Error(_) -> "rejected"
}
```

Run `AIV_TRACE=1 ./bin/aivk run examples/sigils`. The [example](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/examples/sigils/src/main.aivl) prints `rejected` and emits `{"event":"aiv_trace","site":"main.main@29","shape":"error"}` on stderr. Without the setting stderr is empty. The [policy](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/examples/sigils/aiv.toml) still needs both grants and imports.

| Form | Result and checks |
|---|---|
| `~p(s)` or `~p"Hello $name!"` | Requires String, `aiv/console` and Print. Returns Nil. Interpolation follows the same rules as f-strings. |
| `~e"missing_id"` or `~e(reason)` | Pure construction of `Error(reason)`. The literal code begins with a lowercase ASCII letter, then lowercase letters, digits or underscores. The expression accepts a typed payload. A local constructor named Error conflicts with this sigil. No logging or abort is implied. |
| `~t(value)` | Requires `aiv/observe` and Trace. Evaluates once and returns the same typed value. With tracing enabled it emits only the site and result shape alongside the event name. |

The [lexer](../../compiler/core/src/parse/lexer.rs) recognizes `~` only for equations and candidate edits. [Expansion](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/compiler/frontend/src/sigils.rs) preserves spans. Malformed prefixes or invalid error codes produce P005. Unauthorized imports fail A002 and effect checks still apply. The trace site is the enclosing qualified operation followed by a zero-based UTF-8 byte offset. It can change between revisions. Handwritten sites are rejected. The [runtime](../../runtime/beam/aiv_rt.erl) distinguishes two-element BEAM tuples tagged ok or error from other values. A matching tuple shape cannot prove a domain outcome. An aborted expression has no result to observe. Stderr is best effort, and event presence can reveal which branch ran. Keep identifiers free of secrets. Pure workers and transaction decisions cannot acquire Trace. The `single` profile permits only Print.

## Which blocks can disappear?

Use aligned arms when matching data. Keep the subject explicit. A list operation can have several parameters and a missing subject would make the pattern depend on an implicit choice.

```aiv
sum rows total = case rows
  [] -> total
  [row, ..rest] -> case row
    Ok(n) -> sum(rest, total + n)
    Error(_) -> sum(rest, total)
```

Write the header on one line. Start the first arm deeper than the header line. Align siblings with spaces. Put the complete pattern, any `if` guard and `->` on one line. Continue the result deeper. A dedent to the header closes this match. The [layout pass](../../tools/cli/src/case_layout.rs) inserts zero-width delimiters and groups each result. A nested arm cannot borrow tokens from the next row. The [regression cases](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/case_layout.rs) include multiple subjects, alternatives, recursion, blank lines, CRLF, explicit blocks, malformed dedents, hidden arms and source locations. Misaligned arms can produce P006. Missing coverage and incompatible branch types still fail T001. Moving a complete row to another valid match can change the function. Test outcomes independently.

Keep braces for a match on one line, a split pattern or a statement block inside an arm. The operator `|` already joins alternate patterns. A proposed colon with pipe-separated arms tied the existing compact braced spelling at 36 tokens in one recursive lookup and cost 22 extra tokens across 53 simple snippets. Those counts include unsupported text. No second inline grammar was added.

For one Boolean decision, omit both the match and any single-use flag. Keep the ordered test and a fallback.

```aiv
select record key =
  key != "" && json.has(record, key) -> json.get(record, key)
  _ -> json.null()
```

An explicit header `select record:json.Value key:String =` produces the same interface. `record@items` reads a JSON field. It supplies no evidence that the object contains an array. A declaration using `@` inside the implementation would overload that notation and put a protected input inside the replaceable body. Ask `describe --signature` for types instead. Use a nominal record after validation when a field is mandatory.

## Boolean spellings and nested cases

```aiv
flag a b = #{ok:case a,b { true,true -> true _,_ -> false }, checked:true}
```

The compiler distinguishes commas in a case subject list from object separators. Edition 3 equations accept `true` and `false` alongside `True` and `False`. Both spellings undergo the same type checks. A parameter, local function, pattern alias or bound string suffix can already own a lowercase name. Use uppercase constructors in such scopes. A literal-only field fallback such as `r@active(false)` always denotes a literal. String contents and keys retain their original spelling. Ordinary modules keep their previous grammar. The [compatibility tests](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/boolean_literals.rs) also check pipelines, field names, type variables, effect errors and duplicate conditions.

## One complete console program

```aiv
main!Print = console.println(greeting("Aiv"))
greeting name = "Hello, " <> name <> "!"
```

```sh
just build
./bin/aivk teach --single
./bin/aivk single --check --json < examples/equations/src/main.aivl
./bin/aivk single < examples/equations/src/main.aivl
```

The last command prints `Hello, Aiv!`. The [single profile](../../tools/cli/src/single.rs) reads at most 65,536 bytes of UTF-8 from stdin. It supplies one module, exports only main and permits only console printing. No files in the current project choose permissions. The author still has to write `!Print`. Omitting it fails with E201. Explicitly granting other effects fails with E301. This profile runs a local program without a time limit or OS sandbox.

[The original example](../../examples/hello/src/main.aivl) was 47 source tokens with o200k_base. A [prefix-call sketch](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/sketch.txt) was 33 and has no compiler implementation. The executable above takes 25, including the final newline. This saves 22 tokens or 46.8%. An explicit `name:String` costs one additional token. Rewriting the two calls as `console.println greeting "Aiv"` saves only one token in this example. Parentheses distinguish nested calls from multiple arguments. We removed repeat declarations first.

A project still pays for its policy. The minimal hello manifest costs another 33 tokens. The [example with optional intent](../../examples/equations/aiv.toml) deliberately includes more. In three project-mode tasks, source fell from 207 to 165 tokens versus compact edition 2 Aiv. With manifests the total fell from 288 to 246. See the [complete accounting](lab/equation-cost.md) and [raw evidence](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/results.json). Both editions passed 1,583 observations each. These are counts of text, without a model session.

## Compact strings and data

```aiv
main!Print = console.println(greeting("Aiv"))
greeting name = f"Hello, $name!"
```

This [version](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/hello-compact.aivl) runs in `single` and uses 23 tokens in both measured encodings. Each placeholder must name a String variable. Write `$$` for one literal dollar. Embedded calls, placeholders containing arbitrary code and implicit numeric formatting are unavailable. A missing name fails resolution. Invalid interpolation produces P004.

A JSON worker requires an approved `aiv/json` import. The following worker copies the id and reads a strict integer with fallback.

```aiv
main r = #{id:r@id,n:r@n(0)}
```

With input `{"id":"a","n":"7"}` the reply is `{"id":"a","n":0}`. An actual integer 7 stays 7. The [explicit worker](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/fields-explicit.aivl) uses 33 o200k_base tokens. This [equivalent](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/topics/fields-compact.aivl) uses 14. Both passed 25 inputs, including null, arrays, Booleans and decimals. A shorter source can still cost more after repairs.

- `r@name` returns an opaque `json.Value`. An absent key reads as null. `json.has(r,"name")` distinguishes absence. Chain up to 16 adjacent names on a local variable, as in `r@user@id`. For dynamic keys use `json.get(r,k)`.
- Only a final literal default can unwrap a path. `r@n(-1)` lowers to the strict `json.integer` reader. `r@name("")` and `r@active(False)` read a String or Bool. A wrong type selects the default. The separate `json.int` still accepts decimal strings. A fallback can hide a validation error. Choose a sentinel outside the accepted range, or test presence and kind.
- For an array, check `json.kind(r@items)` and `json.size(r@items)` on raw JSON, then use `json.items(r@items)` to obtain a List. `r@items([])` and `r@item(null)` fail with P004. Match the list with `case`. Object literals construct values and cannot serve as case patterns.
- `#{ok:True,n:2}` has unique static keys and fields of type Int, String, Bool or JSON. Quote keys containing punctuation. Wrap lists of JSON values with `json.array`. Untyped `f x = #{x:x}` fails T003. Use `f x:Int = #{x:x}` for an integer. The checker applies the same restriction to explicit `json.value` calls. Object nesting is limited to 16 levels.
- The [string](../../tools/cli/tests/string_syntax.rs), [field](../../tools/cli/tests/field_syntax.rs) and [object](../../tools/cli/tests/object_syntax.rs) tests include error positions, missing permissions, rejected forms and execution on BEAM. A syntactic shortcut supplies no new grant.

## A decision is a list of rules

```aiv
main!Print = console.println(band("m",3,5))
band prefix used limit =
  let remaining = limit - used
  used < 0 || limit < 0 -> "invalid"
  remaining < 0 -> prefix <> ":over"
  remaining == 0 -> prefix <> ":full"
  _ -> prefix <> ":open"
```

The first true row wins. Conditions must be Boolean. Each result must have the same type. Each row occupies one physical line. The final fallback is mandatory. The compiler rejects missing or early fallbacks, duplicate conditions with identical tokens and literal Boolean conditions. Overlapping ranges and differently written equivalents can still pass. The [tests](../../tools/cli/tests/decision_rows.rs) check evaluation order and skipped effects. A possible effect still needs permission even on a branch the test never visits.

Up to eight leading `let name = expression` bindings can precede the rows or a final expression. A binding occupies one physical line except when the value is an indented `case` with its own aligned arms. They run once in order. A decision supports up to 16 conditions plus its fallback. Split larger functions into helpers. These are experimental limits on this surface syntax. A brace block can contain several statements. A list pattern belongs in a `case`, outside the Boolean rows.

```aiv
Signal = Idle | Sample(Int)
value signal = case signal { Idle -> 0 Sample(n) -> n }
main = value(Sample(4))
```

[Private variants](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/src/variants.rs) define a closed set of alternatives. The checker requires complete handling and rejects malformed fields. Keep variant types internal. A public operation cannot expose a private result type.

## What the agent has to write

- Begin a declaration in column one. Indent its continuation. Give each function a name, space-separated parameters and an expression. Omit result types when inferred. Use `arg:Type` where inference is too broad. A JSON identity worker needs `main req:json.Value = req`.
- Use `f(a,b)` for calls. Qualified names select allowed imports by their last segment. The manifest selects exports. Two approved imports with the same qualifier produce P003 on ambiguous use.
- Functions are pure by default. Write exact authority after the parameters, such as `!Print` or `!Read<items>`. Declaration, module grant and allowed calls are separate checks. No comment or attribute is accepted inside an equation module.
- A project can contain separate older modules and equation modules. Inline mixing is rejected. An omitted edition still means 1. `aivk new --edition 1 NAME` and `--edition 2` keep older templates available. The independent transition compiler still expects edition 2 for its dedicated schema.

## The compiler writes the factual part

```sh
./bin/aivk describe main.greeting examples/equations --json
./bin/aivk describe main.main examples/equations
./bin/aivk teach main.main examples/equations
./bin/aivk teach --error P003
```

[Describe](../../tools/cli/src/describe.rs) derives parameter names and types, result, visibility, possible effects, direct calls and direct callers. In the first command it reports a private function accepting name of type String, returning String, called by main.main, with no effects. The compiler cannot infer the business reason for the greeting. Optional requirements live in the manifest, outside the body.

```toml
[intent."main.greeting"]
goal = "Welcome a reader."
params.name = "Display name"

[intent."main.main"]
via = "aiv/console.println"
```

A missing operation, stale parameter, absent required call, empty record or invalid description fails with D001. Goal and parameter descriptions have a 240-character single-line limit. The `declared` section holds user claims. The `inferred` section holds checked facts. No user prose enters the automatic operation card. A direct call can sit behind a condition. Its presence does not prove execution. A function can return the wrong String and type-check.

[Scoped edits](../../tools/cli/src/operation.rs) bind the inferred types of public operations and private helpers before accepting a new body. `fill` and `compose` check replacements without rewriting the project. Changing an inferred signature fails with C008. Raw source changes outside those commands can still change inferred types.

## Reading a working application

The dev.11 pass over the same six private modules first removed 87 pairs of braces on multiline matches. Reversing this transformation reproduced the starting sources byte for byte. This reduced Aiv source from 8,228 to 8,025 tokens. Replacing one resulting Boolean match and its single-use binding with two ordered decision rows reduced that to **8,013**. Compared with dev.10, the change saved 2.6% of the rules and 0.55% of the whole application (38,775 to 38,560). Host, contracts and policies stayed fixed.

On that last operation the original cost 79 tokens. The decision cost 65 with inferred inputs or 70 with inline types. Moving types into an extra parameter line inside the original block would have cost 92, counted as text only. Both native headers on both bodies produced identical responses on 1,148 synthetic cases. The checker rejected an unknown variable and an incorrect receiver type. The service replay matched 779 captured responses and passed 43 tests. Eight readers issued 256 requests during 24 publications. Replay after interruption on both sides of commit, 47 retries and 11 stale writers behaved as expected. The private evidence cannot be reproduced from the public tree. The [public trials](topics.md) use separate synthetic inputs. These measurements establish no speed advantage.

A follow-up private migration applied compact forms across all six rule modules of the service below. Source fell from 9,295 to 8,228 o200k_base tokens (11.5%). The complete application fell from 39,842 to 38,775 (2.7%). The same compiler reported unchanged parameter types, results, effects, visibility and intent for 91 operations, including three constants previously converted to helpers. Application call edges changed when static fields replaced helper calls. All 779 HTTP responses matched the reference, 43 tests passed and the host recovered before and after commit. This does not resolve earlier deviations in strict write validation.

We considered implicit object keys for fields whose local name matches the key. A textual simulation saved another 52 tokens across the six modules. The result would couple a wire key to a variable rename. Removing blank lines saved three tokens. Keep explicit keys and function separators. These two counts are exploratory, and the implicit-key form is not implemented.

## Migration beyond a greeting

A private service migrated all six rule modules across four projects. One helper widened from strings to arbitrary comparable values when annotations were removed. A single String constraint restored the previous signatures and effects of all 88 functions. Three private constants became parameterless helpers. The source and data stay private.

| Boundary | Before | Edition 3 |
|---|---:|---:|
| Aiv rules | 10,652 | 9,295 |
| Module policy and optional intent | 166 | 651 |
| Python | 24,721 | 24,721 |
| Infrastructure declarations | 5,175 | 5,175 |
| Application total | 40,714 | 39,842 |

That is a 12.7% reduction for rules and 2.1% for the whole application. The earlier [generator trial](infra.md) started at 45,172 application tokens and 32,217 Python tokens. Removing standalone authored SQL did not remove the Python host or its inline queries. The combined application fell by 11.8%. Including setup and the selected shared infrastructure files gives 74,930 tokens in the migrated run versus 54,870 before generation. The shared implementation has yet to pay for itself on one application.

The migrated service passed 779 captured HTTP requests, 43 regression tests, 27 lifecycle checkpoints and local crash and retry checks. The strict input boundary still differed on 22 of 261 editing decisions. The compatibility translation matched all 261. One mutation survived 48 same-key requests with 47 replays. Eleven stale competitors were refused. Eight readers issued 256 requests during 24 publications. This is a private integration exercise with an isolated reference. It does not cover multi-node durability or production deployments.

Two sets of 990 HTTP checks alternated the editions on one frozen database and identical generated adapters. Median per-operation changes in p50 were −1.69% and −0.19%. Changes in p95 were −3.29% and +0.17%. No consistent speed advantage was demonstrated. The [low-effort author study](luna.md) measures who can produce and maintain the rules.

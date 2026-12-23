# Aiv language reference

**Edition 4 · 0.3.0-dev.3.** Run commands from the repository root after [building the Kit](../../README.md) with `just build`. For one operation, start with its checked signature. Request only the missing syntax or callable types.

Start with the [language tour](tour.md) for executable examples, or compare the [spellings and diagnostics](tour.md#inventory) for one operation. Run `just tour-check` to reproduce them with the current Kit.

Browse the [built-in types](Aiv-tour.html#tour-reference) and [imported signatures](Aiv-tour.html#tour-api). In `board town:String gate:String = town <> " at " <> gate` the body constrains both arguments to String. Either annotation can be omitted. In `row seat:#(String,Int) = seat.0` the compiler needs the tuple shape. Compare the [four headers](Aiv-tour.html#tour-op-both-strings), [tuple access](Aiv-tour.html#tour-typed-pair) and [module policy](Aiv-tour.html#tour-policy-module).

See [record operations](records.md) for host context and sealed replies. Select `aivk teach --records=start,types,context,capacity,clock,request,batch,evolve` with only the required topics.

## Run one program

```sh
printf '%s\n' 'main!Print = ~p(greeting("Aiv"))' 'greeting name = f"Hello, $name!"' | bin/aivk single
```

This prints `Hello, Aiv!`. Add `--check --json` to check without executing. [Single input](../../tools/cli/tests/single.rs) accepts one UTF-8 equation module up to 65,536 bytes, with a zero-argument `main` and only the console import and `Print` grant. It cannot inherit a nearby project's authority.

## Functions and decisions

```aiv
main!Print = [1,2],0 |> sum label ~p

sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(rest,total+x)

label n =
  n < 0 -> "negative"
  n == 0 -> "zero"
  _ -> "positive"
```

- Start a declaration in column one. Write `name arg1 arg2 = expression`. Use spaces between parameters and positional calls such as `add(x,y)`. Call a nullary function as `ready()`. Keep a single expression on the header line. Its value and type are the result.
- For local bindings, put the first `let name = expression` on the next line, indented by two spaces. Keep each binding and final expression on its own line. A binding can open a `case` with arms another two spaces deeper. Use `let _ = ~p"one"` to sequence a print. Discarding a `Result` still fails with T004.
- [Decision rows](../../tools/cli/tests/decision_rows.rs) evaluate Boolean conditions in order. The first true row wins. End with `_ -> result`. Use `&&`, `||` and `!`. Repeated conditions and literal Booleans are rejected as decision rows.
- [Pattern matching](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/case_layout.rs) uses an exhaustive `case` with aligned arms. Write the subject beside `=` and indent arms by two spaces. The guard `x if x > 0 -> x` refines a pattern. Use recursion for iteration.
- [Equation limits](../../tools/cli/src/equations.rs) include eight leading bindings and sixteen decision conditions plus the fallback. Factor larger bodies into typed helpers. Keep comments and explicit imports out of [equation modules](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/equations.rs).

### Pass a result forward

A [chain](../../tools/cli/src/equations/chain.rs) occupies the whole right side of a one-line equation. Write `|>` once, then at least two named functions separated by spaces. The first takes all comma-separated inputs. Each later function takes the previous result as its first argument. Put extra variables or literal numbers, strings and Booleans in parentheses directly after that stage. An optional final `~p` prints a String and returns Nil. Above, `sum` receives the list and zero. Its list patterns choose the branch. `label` receives the sum and returns the string that `~p` prints.

`adjust price fee = price,fee |> add scale(2) cap(100)` calls `add` with two inputs, doubles its result using `scale`, then sends that value and 100 to `cap`. The names refer to application functions. The compiler checks their real signatures. Omit empty parentheses on a stage. Supply all initial arguments before the marker. Extra computed arguments belong in a binding or a helper.

Use a direct call for just one stage. When a complete result fits the chain grammar, the compiler rejects nested calls for the same linear sequence. Inside branches, arithmetic and arguments, use direct calls. A nullary producer keeps its parentheses. Parenthesize operators in a chain input. Check `bin/aivk teach --pipe` or run the [chain examples](../../tools/cli/tests/chains.rs).

### Edition boundaries

Position matters. Both `Error(code)` and `~e(code)` match the same result in the [tour](tour.md#inventory). Use `Error(code)` in a pattern and `~e"missing"` to construct a simple failure. A dollar sign also changes the literal rule. Both `~p"Ticket $$5"` and `~p("Ticket $5")` print `Ticket $5`. With a string variable `s`, `~p(s)` and `~p"$s"` print its value. The ordinary string in `~p("$s")` prints the characters `$s`.

`new`, `single` and new generated projects default to edition 4. A checked change preserves the target project’s edition. One manifest governs all its modules. A [data module](../../examples/approval/src/domain.aivl) holds public types and plain imports. Function declarations use equations. Braces delimit record declarations and JSON objects only. The compiler rejects explicit instruction blocks, repeated pipe markers, lowercase Boolean literals, named call arguments, redundant contract types and direct calls to the print primitive. Use `aivk teach --error P007` for repair guidance.

The [paired checks](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/canonical.rs) compare with edition 3. They cover syntax and a bounded set of equivalent calls. The checker cannot decide whether arbitrary algorithms are equivalent. Spaces around operators and empty lines can still differ. The Kit owns the whitespace after `=` during a scoped edit. Preserve the project edition when replaying earlier work.

### Edition 5 candidate

The following changes require the experimental Kit from this checkout. Try a temporary program, or start a separate project with `bin/aivk new demo --edition 5`. The latter also accepts `--web`, `--records` or `--ui`. A project selects the grammar for all its application modules with the top-level setting `edition = 5`. Run `bin/aivk teach --edition5 --parameter --effect` for a short lesson.

```sh
printf '%s\n' 'main!Print = print(ready)' 'ready = "All aboard"' | bin/aivk single --edition 5
```

A declaration without parameters and without effects is a value. Its bare name is the only spelling, also for `port.ready`. A declaration with effects acts at each use, so it keeps `()`, as in `publish.run()`. Parameters and local bindings shadow declarations. A pattern cannot repeat a name that has a value, see [below](#comparing-in-a-pattern). Constructors such as `Free` retain their value semantics. A function with parameters still takes arguments in parentheses or through a pipe. Named callbacks retain the existing checks on signature and effects.

##### Types

One form declares every type. A record is its name with its fields. Alternatives follow `=`. A name followed by its type means "has this type", in a declaration, in a header and in an `entity`. A colon gives a value to a field.

```aiv
Order(id String, stage Stage)
Stage = Paid | Held(String) | Span(low Int, high Int)
main!Print = Order(id: "a7", stage: Span(low: 1, high: 3)) |> label print
label o Order = o.id <> size(o.stage)
size s = case s
  Span(low, high) -> high - low |> f" $0:d"
  _ -> ""
```

Name every field if a value has two or more. A type stands on one row or more. There is no `pub`. The types of a module that holds nothing else are public to the modules that may import it. Types beside equations [belong to their module](#a-type-that-only-its-module-builds). List type variables after the name, as in `Tree(a) = Leaf | Node(left Tree(a), value a)`. A record with type variables writes its name twice, as in `Box(a) = Box(value a)`. A type has no second name, so wrap a String as `Ticket(String)` instead of writing `Ticket = String`.

A name has one declaration in scope. If two imports declare it, write the module at each use. If this module declares a name that one of its imports shares, P008 refuses the declaration, because nothing could qualify it. A type that belongs to an imported module can keep the name of a type here.

Write the type of a parameter only where its equation needs it. Reading a field does, as in `label` above. The checker removes one annotation at a time and compares the inferred signature. If nothing changes and the project still passes every rule without it, P010 refuses the annotation and prints the shorter line. A service keeps the record that names the view of a query, even if the equation does without. In a scoped edit the author writes the body and the Kit keeps the header right, in both directions. If the new body says less about a parameter, the Kit writes its type. No header states the type of a result, so C008 refuses a body that leaves a part of it open and says which row to keep. If `[inputs]` supplies the type, write just the name in the equation.

##### Comparing in a pattern

A name in a pattern is new and takes any value. It never compares. So P012 refuses a pattern that repeats a name in scope: a value of the module, a parameter, a `let` or a name of an outer pattern. It prints the row that compares and the row that binds. If the two types can never be equal, as in `Ok(r) -> r` for a parameter `r`, it prints only the row that binds. Compare in a guard. It can name a value of this module or of an import.

```aiv
User(id String, by String)
main!Print = User(id: "root", by: "ana") |> access print
admin = "root"
access u = case u
  User(id, ..) if id == admin -> "all"
  User(by, ..) -> by
```

A guard cannot call an equation with parameters or effects, nor name a value that calls its own equation. Bind such a result with `let` above the `case`.

##### Chains

```aiv
Seat = Free | Held(String)
main!Print = "Ada" |> Held owner print
owner seat = case seat
  Free -> "available"
  Held(name) -> name
```

A whole result, including a branch or the right side of a binding, can form a chain. Constructors, `print` and `trace` count as stages. Use at least two stages, of which one is a function. One stage is an ordinary call and constructors alone nest, as in `Error(Missing("id"))`. Operators can come before the pipe, as in `n + 1 |> twice label`. Preserve direct calls within arithmetic and for independent computed arguments.

Edition 5 has no sigils. `print(text)` prints a String. With `AIV_TRACE=1`, `trace(value)` records its place and whether the value was `Ok` or `Error`, never the value itself. Both give their argument back, so each means the same alone, in the middle of a chain and at its end.

```aiv
main!Print = "Aiv" |> loud print loud print
loud s = s <> "!"
```

This prints `Aiv!` and then `Aiv!!`. Build a failure with `Error("missing")` for a code or `Error(Missing)` for a typed payload. Only `f"..."` interpolates names. `$name` takes a String and `$name:d` an Int, as in `print(f"$name owes $total:d.")`. Any other text after the colon is text, as in `$host:port`. Escape a dollar with `$$`. An ordinary String keeps them. If one of them names a value in scope, P007 shows the row for the value and the row for the characters.

`print` and `trace` mean the same in every module, so no equation, parameter or binding can take their name. Both need their approved import, a grant and a declared effect, as before. They cannot be passed as values.

```aiv
main!Print =
  let s = "A" <> "iv" |> print
  print(s <> "!")
```

A named binding can end in `|> print` with no other stage. It binds the String and prints it, so this shows `Aiv` and then `Aiv!`. As the last row of an equation the String is also the result. A simple `let` needs a following result.

##### Holes and skeletons

A `?` stands for an expression that is still missing. It checks as the type that its place needs, and `aivk check` lists every hole with that type and the names in scope. A program with a hole fails `check` with P011, after every other rule. Nothing can build, run, bundle or deliver it. Only the commands that help to fill one accept it: `teach`, `discover`, `describe`, `context`, `focus`, `ticket`, `fill`, `compose` and `skeleton`.

```aiv
Order(id String, stage Stage)
Stage = Paid | Held(String)
main!Print = Order(id: "a", stage: Paid) |> label print
label o Order = case o.stage
  Paid -> ?
  Held(why) -> o.id <> ?
```

`aivk skeleton MODULE.FUNCTION` writes an equation up to its decisions. The parameters come from its header, from `[inputs]` or from the first call. The rows come from the alternatives of a type, a list or a Bool. Choose the parameter with `--case NAME`. `aivk skeleton MODULE` drafts every equation that the module calls and lacks. It prints source and never writes a file.

##### A type that only its module builds

A type beside equations belongs to its module. Any module that imports it can name the type, hold a value, compare it and pass it on. Only its own module builds one, reads a field or matches a constructor. No word asks for this. The place of the type does.

```text
narrative/chapter
  Reviewed(key String, title String)
  sample = Reviewed(key: "c1", title: "The Threshold")
  title item Reviewed = item.title
```

So no other module can say that a chapter was reviewed. The two attempts from outside have their own refusals, and each one names the exported equations to call.

```text
let item = Reviewed(key: "x", title: "Forged")
T008 · Only narrative/chapter builds Reviewed. Call chapter.sample.

item.title
T009 · Only narrative/chapter looks inside Reviewed. Call chapter.title(item).
```

The host follows the same rule. A stored record, a request and a [rule case](records.md#check-the-rule-with-independent-cases) hold values that the Kit builds, so D004 refuses a type that belongs to a module with equations. Declare those types in a module that holds only types.

##### Bindings below an arrow

A row can bind names before its value. End it with its arrow, give each `let` a row of its own, two spaces deeper, and put the value in the last one. The value can be a `case`. The names end with the row.

```aiv
main!Print = [3, 4] |> sum show print
show n = f"$n:d"
sum xs = case xs
  [] -> 0
  [x, ..rest] ->
    let below = sum(rest)
    x + below
```

##### A recursion that cannot end

T006 refuses a call to itself that keeps every value that led to it. An equation without effects would take the same row again, for ever.

```text
sum xs = case xs
  [] -> 0
  [x, ..rest] -> x + sum(xs)

T006 · sum(xs) never ends. It gets the same xs and takes this row again. Pass rest.
```

It follows a value through `let`, patterns, guards and conditions, so `sum([x, ..rest])` is refused too, and so is `f(n)` below `n == 0`. It never refuses a program that could end. It does not prove that a program ends either: it leaves equations with effects, a recursion through a second equation, and a list of the same length with other values, as in `f([x + 1, ..rest])`.

##### Refusals

One round of `check` names every equation at fault. The Kit puts a hole in place of each one and goes on, so the others are judged as they stand. Equal faults share a line, as in `Then P003 at 5, 12: ...`. A refusal prints the finished line if only one is possible, with every rule applied to it. The other rows to replace follow, in every module of the project. `aivk repair` writes the same rows, one module at a time. This covers the forms of Edition 4, common forms of other languages such as `if`, `fn f(x: Int) -> Int { … }`, `let y: Int`, `Order { id: "a" }`, `Stage::Paid`, `println`, `or`, a `match` with `=>` and commas, and pipes on several rows, a field that lacks its type, and an Int or a field inside a string. The Kit parses the rows before it prints them.

A finished line promises the meaning of its author. Where two readings fit, the message prints both and chooses none, as for `Round Paid`, which can be a value inside `Round` or two alternatives. If a header states the type of its result and the finished rows give another, the refusal says so. A test spoils every annotation of the starters and examples, writes only the printed rows and expects each source back.

##### What to expect

- Spellings can still change before this edition becomes the default. A published version never changes what an existing `edition = 4` project means.
- A project of edition 4 does not switch by itself. Set `edition = 5` and run `aivk repair` until it stops. It converted 5 of the 13 examples alone. The others stop at values with two or more fields, because their fields need names.
- One refusal names every equation at fault, each with its row. An equation with two faults shows the first one. A type declaration that does not parse ends the round, because everything can depend on it.
- There is no function value and no form for a list, only recursion. [Five forms](ideas.md#five-forms-for-a-list) are measured and wait for the trial.
- C008 stops a scoped edit whose body leaves a part of the result type open.
- `aivk decide` with a policy file and `aivk derive` write this edition. The followers of `[dispatch]` still write edition 4.
- `[transitions]` works. A wrong clause ends the round, as a type declaration does. An editor of clauses uses `teach` and `fill`, never `repair`.
- The other chapters of this book and most examples show edition 4. `aivk teach` and every message follow the edition of the project.

`echo`, `test`, `else` and five other words that mean nothing in an equation are ordinary names. A word that stays reserved is named in the refusal, with a name that works. There is no limit on bindings or conditions. A row of a decision can hold a `case`.

##### Names and fields

Write a type or constructor without its module when one authorised module declares it, as in `label o Order`. When two declare it, write the module at each use. Names of the language and private names of the module itself are always bare. Functions keep their module. Type modules need no import lines.

Build and match a value with two or more fields by field name, in any order, as in `Order(id, amount: total)`. A variable with the field's name stands alone. End a pattern with `..` to skip fields. One field stays positional, as in `Ok(x)`. Arguments with effects follow the declared order. `aivk teach --error P008` and `P009` explain the refusals, and `aivk repair` rewrites every use of a name in a module at once.

### Pipe templates

A template is the first stage of a pipe. `f"..."` builds a String and any stage can follow it, separated by a space.

```aiv
main!Print =
  let other = "otra"
  let line = "expresión" |> f"$other forma de $0" print
  print(line <> ".")
```

The two lines are `otra forma de expresión` and `otra forma de expresión.`. The binding holds the text that the chain returns. Name the input first when a later row needs it too.

```aiv
main!Print = "text",#("tupla",8),3 |> f"$1.1:d | $2:d | $0" print
```

This prints `8 | 3 | text`. Every input runs once in source order. The template must reference each input and can repeat or reorder references. An input may itself require effects. In particular, building a String never hides producer effects.

| Spelling | Meaning |
|---|---|
| `$0`, `$1.0` | First input or first element of the second input, both String |
| `$2:d`, `$1.1:d` | Third input or second element of the second input, both Int in decimal |
| `$name`, `$$` | Existing String variable interpolation and literal dollar |

Use unsigned decimal indices from zero, without padding. A position supports up to 16 tuple projections. The checker rejects an invalid index or unknown format with P004, an unused input with P007 and a wrong type or tuple projection with T001. Only a colon before an ASCII letter immediately after a position starts a format. `$0: text`, `$0:3` and `$0.` preserve the punctuation. Write `\u{3a}` for a literal colon before a letter or `\u{2e}` for a literal period before a digit. Text supplied as input is never parsed as source. Ordinary interpolation, `<>` and the integer remainder operator `%` keep their previous meanings.

**Migration** · Keep an edition 4 baseline. Change the manifest in a copy, then let `aivk repair` rewrite declarations, annotations, calls and prints. Name the fields of values with two or more yourself, because only the author knows which value is which. Replace the sigils with `print`, `trace` and `Error`. `~p"$name"` interpolates and becomes `print(f"$name")`, while `~p("$5")` keeps its dollar and becomes `print("$5")`. A `case` that matches the `Nil` of a print now receives the text. Write `via = "print"` in an intent. An immediate `print(s)` after a binding can become the suffix `|> print` on that binding. Preserve the order of any intervening effects. Recheck all modules and run the same behavior tests under both editions. The [paired controls](../../tools/cli/tests/edition5_acceptance.rs) cover small programs. The [token counts](../../bench/edition5/printpipe.md) belong to an earlier candidate that still had sigils. Neither measures total authoring cost.

Keep existing named placeholders unchanged. Numbered positions are optional and only available in pipe templates. When replacing explicit integer rendering, add `:d` to each integer position. Check both the output and producer order. The [offline template suite](../../tools/cli/tests/edition5_templates_acceptance.rs) exercises these checks with a local worker.

## Types and authority

A project has `aiv.toml` and `src/*.aivl` modules. The manifest selects `edition = 4`, the entry, exports, allowed imports, effects and any call restrictions. Equations use the final component of each authorized module path. Ambiguous names fail. Keep the approved policy separate from body edits.

```aiv
allowed chapter policy = distinct_count(chapter.approvers) >= policy.minimum
```

The [approval manifest](../../examples/approval/aiv.toml) supplies `["chapter:domain.Chapter", "policy:domain.Policy"]` under `[inputs]` for `"main.allowed"`. The [operation](../../examples/approval/src/main.aivl) returns `Bool`. Names, order and [nominal identities](../../tools/cli/tests/input_contracts.rs) must agree. Outside that contract use annotations such as `chapter:domain.Chapter` when inference needs help.

| Need | Accepted form |
|---|---|
| Shared data | [Domain declaration](../../examples/approval/src/domain.aivl) such as `pub type Policy { Policy(minimum: Int) }`. Construct with `domain.Policy(2)` and read `policy.minimum`. |
| Local alternatives | [Private variants](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/variants.rs) such as `Signal = Idle | Sample(Int)`. Match `Idle` and `Sample(n)`. |
| Strings | Write `"Aiv"` for a literal, `f"Hello $name"` for [interpolation](../../tools/cli/tests/string_syntax.rs) and `<>` to join expressions. An interpolated binding must be a String. |
| Structured values | `#(x,y)` is a tuple. `#{ok:True,count:n}` builds a [JSON object](../../tools/cli/tests/object_syntax.rs) with the authorized `aiv/json` import. |
| JSON input | `r@user@id` reads a raw value. A [path](../../tools/cli/tests/field_syntax.rs) has at most 16 keys and one optional final literal default, such as `r@qty(0)`. Missing or wrong types use the default without coercion. Use bare keys when possible and `json.get` for dynamic keys. Use `json.has(r,"qty")` to distinguish absence from null. |

## Render a guarded record

Import `aiv/ui` to construct the [official node types](../../packages/ui/src/ui.aivl). A checked [web UI](ssr.md) needs a pure view from a member projection to `ui.Node` and an update from that same projection and a string form back to the projection. The HTML presenter accepts a bounded subset of the shared nodes. The transaction vote checks the complete proposed value for every client.

## Measure text

Import `aiv/text` in the calling module. Use a single pure call for the unit required by the contract.

| Expression | Result |
|---|---|
| `text.bytes(s)` | Number of bytes in the decoded string's current UTF-8 representation |
| `text.length(s)` | Number of Unicode code points |

```aiv
fits s:String = text.bytes(s) <= 4096
```

A precomposed é takes two bytes. An e followed by a combining acute accent takes three. Both functions preserve the original representation. Neither counts user-perceived characters or JSON escape syntax. The BEAM implementation uses the size of the existing binary. No external call capability is granted to the application. Only use a byte limit where the product or the destination requires it.

[Literal strings and guards](evidence.md#literal-emission-and-string-guards) preserve U+FFFE and U+FFFF, including their escaped forms. A doubled backslash before an escape keeps the text literal. A prefix alias used in a guard has the same UTF-8 bytes as the matched prefix.

Run `aivk teach --text=bytes` for one signature. Use `--text=length` for code points. [Tests](../../tools/cli/tests/text_bytes.rs) check both units, discovery, teaching and the type error for an integer.

## Effects and failures

An equation without an effect row is pure. An effectful caller declares required effects in alphabetical order, as in `main!Print,Trace`. Its module needs the corresponding imports and grants. [Checked example](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/canonical.rs). An intent can require `via = "~p"`. The same spelling appears in discovery, context, descriptions and effect errors.

| Expression | Result and permission |
|---|---|
| `~p"Hello $name!"` or `~p(s)` | Prints a string and returns `Nil`. Requires `aiv/console` and `Print`. |
| `~t(expr)` | Evaluates once and preserves the value and type. Requires `aiv/observe` and `Trace`. Enable site and shape events with `AIV_TRACE=1`. |
| `~e"missing"` or `~e(domain.Error("Username","reserved"))` | Constructs a typed `Error` value. It neither throws nor logs. Pair with `Ok(value)` and match both cases. |

[Typed errors](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/canonical.rs) accept positional payloads in constructor order. Two swapped strings can still type-check. Use distinct nominal types when the distinction matters. [T004](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/sigils.rs) rejects discarded direct results. It cannot verify the product meaning of a handler.

## Module names on BEAM

Edition 4 console programs can [import two reviewed adapters](external.md). `aiv/external/decimal` exposes `add`. `aiv/external/gleam_string` exposes `uppercase` and `reverse`. Each returns `Result(String, Nil)` and requires `External`. `[external] policy` selects `strict`, `warn` or `skip` for Hex release metadata. The default is `strict`. Aiv compilation stays strict in every mode.

Aiv, Elixir, Erlang and Gleam targeting Erlang can run on one BEAM instance. The [compatibility check](../../bench/beam/README.md) passes integers and tagged results between three compiled modules. The caller deliberately matches the representation of each value. It uses internal module names that a future compiler may change.

An application cannot load arbitrary packages into the Aiv type and effect system. The [PostgreSQL adapter](../../packages/server/postgres.hrl) uses the [embedded client](../../packages/postgres/README.md) for all BEAM database services. Application code receives only the checked operations that its contract allows. A dependency must have a checked signature, a declared capability, a pinned implementation and a defined failure mapping before it can become a general Aiv operation. An Elixir macro also needs an expansion step. Installing its bytecode alone does not teach the Aiv compiler that syntax.

Use normal module names such as `queue`, `maps`, `json` or `erlang` in source, imports, diagnostics and tickets. The [code generator](../../compiler/core/src/erlang.rs) distinguishes references to application code from external OTP calls. A call to `list.length` in an application module named `erlang` still uses the real OTP primitive.

Direct BEAM consumers must update internal names. The [backend](../../tools/cli/src/backend.rs) maps `queue` to `aivapp@@queue` and `shop/queue` to `aivapp@@shop@queue`. Compiler libraries retain their own names. Very long paths use a digest after `aivapp@@@`. `aivk build` prints the executable path. The [package tests](../../tools/cli/tests/package.rs) cover both a cross-module program and a long nested entry. The compiler still reserves `aiv`, `aiv/*`, `aiv_rt`, `aiv_json`, `aiv_entry` and `gleam` for Aiv projects.

## Find permitted calls

```sh
bin/aivk check examples/approval --json
bin/aivk describe main.allowed examples/approval --signature
bin/aivk discover main.allowed examples/approval --args chapter.approvers --to Int
bin/aivk discover reserve.main examples/booking --from next.items --to Bool
bin/aivk discover main.username examples/errors --name domain.Error
```

The three searches return `distinct_count(List(a))->Int`, `valid(List(domain.Item))->Bool` and the ordered fields of `domain.Error`. Choose `--args` for the entire argument list in order, or `--from` for any position. Add `--to` for the result. Quote type selectors containing parentheses. Use `--all` alone for the full inventory.

[Discovery](../../tools/cli/tests/discovery_types.rs) needs a checked project. Limit output by field, type or name. There is no `--limit` flag. `none` means no permitted match in this scope. Do not invent a helper or widen the policy. A matching signature cannot establish business meaning.

## Which Kit issued a ticket?

Two local compilers can share a package version. [The build](../../tools/cli/build.rs) computes a source fingerprint once. [Ticket creation and composition](../../tools/cli/src/compose.rs) include it in `base`. [Document generation](../../tools/cli/src/derive.rs) includes it in `revision`. The author still receives the same card shape. The controller must keep the original ticket or reviewed revision. On C006 or S004, inspect the change before issuing another approval.

The fingerprint covers the selected server feature, sources under `tools/cli/src`, `compiler`, `backends`, `packages` and `runtime`, installer inputs, manifests, lockfiles, generation examples and the build script. It uses sorted relative paths and file contents. A source comment or formatting change in these inputs can invalidate a ticket. The product book, external test fixtures, cache directories, timestamps and absolute checkout path stay outside this identity. See the [classifier checks](../../tools/cli/tests/kit_sources.rs).

The [historical fixture](../../tools/cli/tests/kit_revision.rs) loses both previous identifiers while the generated application artifact stays the same. The source fingerprint does not identify a specific binary, all compiler flags, the installed VM or an approving person. Record the exact executable separately for release. Running services are not stopped by this change.

## Repair a failing project

```sh
bin/aivk repair PROJECT
bin/aivk repair PROJECT --base BASE --apply ID
```

The [first command](../../tools/cli/src/repair.rs) never writes. It prints the project fingerprint as `base` and one entry per diagnostic. Each entry has the failing file, line and column, the contract expected there and one action. `expected` holds the names that type-check, the required and given types, the missing manifest entry or the rule for that code. A manifest failure points into `aiv.toml`. The location is null when no file or entry is known, for example without a `src` directory. Only the first failing module is listed, and `scope` says so. Fixing it can reveal failures in a later one.

`ok` and the exit status describe the project, as in `aivk check`. A preview of a failing project prints its report on stdout with `"ok":false` and exits with 1. So does an applied repair that leaves another failure. There, `applied` confirms the write. A refusal prints one diagnostic with a `code` on stderr instead.

| Action | Meaning |
|---|---|
| `repair` | The Kit applied `edits` in memory and checked the project again. This diagnostic is gone and the edited module shows no new one. `remaining` lists what would still fail. An empty list means the project checks. `new` marks the part of `remaining` that this preview had not shown. The edit revealed or caused it. |
| `decide` | No mechanical repair exists. `reason` says why. Edit the sources against `expected` and preview again. |

| Class | Edit | Condition |
|---|---|---|
| `name` | One unknown name | The project uses that name nowhere else. Exactly one known name type-checks there, and it is one slip away. |
| `grouping` | `(a + b)` to `{a + b}` | The same edits as `aivk suggest`, limited to one module. |

A repair writes one file under `src/` and never `aiv.toml`. Otherwise, a call could obtain its own approval. A missing import, export, call, grant or module gets `decide` with the entry an operator would have to approve, such as `{"manifest":"modules.rules.exports","value":"secret"}`. The Kit tries that entry in memory and reports the next failure if one entry is not enough. A list in `value` holds alternatives, when several modules share the qualifier.

A slip changes one word of the name. One letter is missing or extra inside the word, or two neighbours are swapped. `aproved`, `Tsk` and `titel` qualify. A replaced letter, a different first letter, a letter added or dropped at the end, a digit or a word under three letters does not. These are the usual differences between two real names, such as `min_votes` and `max_votes`, `valid` and `invalid`, `user` and `users` or `step_1` and `step_2`. The action is then `decide` with the candidate in `expected`.

A name that exists is never a slip, however close its neighbour is. The Kit looks for the exact name first. A module that is not imported gets the import to request. An export of another module gets the qualified name to write, such as `{"names":["rules.contract"]}`, plus any entry the operator would have to add for it. A name used in any other place, such as a parameter or a field, gets `decide` with that place. `IsSent` and `is_sent` count as one name here. Defining it again would only add a duplicate.

The rule reads letters, not meaning. With `united` as the only name that fits, an undefined `untied` still gets a repair. So does `is_set` next to `is_sent`. Read the edit before applying it, and check the behavior with [independent cases](independent.md).

An annotation states a type, so no check rejects a wrong one. There the spelling alone chooses, and `known_types` lists the types in scope. With several failures in one module, one can hide the type another needs. The list then has `"provisional":true`. Repair the other failure first and preview again. Two `Int` parameters leave the choice to the author. So do more than 128 names in scope, because the Kit tries only the closest ones. No repair edits a comparison, connective, negation or literal. An inverted comparison type-checks and produces no diagnostic.

The second command writes the file and prints the next preview. `base` is the [ticket fingerprint](#which-kit-issued-a-ticket). It covers the Kit, manifest, sources, `product.toml`, `decision.json` and infrastructure contracts. If any of them changed, the Kit returns F001. An identifier missing from that preview returns F002. If another process holds the project lock for five seconds, it returns F003. No refusal writes. A repair changes the base, so an identifier works once.

Repairs of one project take turns through a lock on its directory. The Kit completes the new file as `build/aivk-repair.tmp`, checks the fingerprint again and then renames it over the original. Projects ignore `build/`, and the next repair removes a file left by a killed one. A reader sees the old or the new file, never a part. Editors ignore this lock. A save to the same file between that last check and the rename is lost, and an editor with an older buffer can overwrite the repair later. The [fixtures](../../tools/cli/tests/repair.rs) check each class, seven missing approvals, five kinds of drift, concurrent repairs, names that exist elsewhere and unchanged bytes after every refusal. This command reads Aiv projects only, not checked Gleam.

## Generate a finite decision

The [decision generator](../../tools/cli/src/decision.rs) accepts two sources of authority. Start a new operation with a total policy. Change an existing operation with a reviewed baseline and the exact rows that should flip. The Kit needs no author-written function body for either path. It never grants access from a prose description.

The [visibility policy](../../examples/decisions/visibility.toml) has twelve inputs in its table. A role is one of three values. Ownership and suspension are Boolean.

```toml
operation = "visible"
inputs = ["role:Role", "owner:Bool", "paused:Bool"]
allow = [{owner=true, paused=false}, {role=["Member","Editor"], paused=false}]
default = false

[types]
Role = ["Guest", "Member", "Editor"]
```

The [resolver](../../tools/cli/src/decision/contract.rs) treats omitted parameters as wildcards and lists as alternatives. Each selector matches the conjunction of its fields. `{}` matches every row. Rules have no priority. A row selected by both `allow` and `deny` is a conflict (G906), even with a default. A missing decision needs a product choice (G907). Only an explicit `default` may fill gaps. Scope is zero to eight inputs with at most 256 combinations. Names must be distinct, unreserved ASCII identifiers. A policy or invariant file must be regular UTF-8 up to 64 KiB.

Keep the [reviewer's obligations](../../examples/decisions/invariants.toml) separate. They check the resolved answers, including inherited ones. They cannot fill a missing decision.

```toml
must_deny = [{paused=true}, {role="Guest", owner=false}]
must_allow = [{role="Editor", paused=false}]
```

```sh
bin/aivk decide examples/decisions/visibility.toml --invariants examples/decisions/invariants.toml
```

Add `--brief` for an agent that only needs the outcome counts. It performs the same compilation and verification and preserves full failure diagnostics. The complete preview is required to obtain the controller's revision.

The preview creates a temporary edition 4 project, compiles it, loads its packaged function in an isolated VM and checks the answers on every input. It never runs `main`. Five rows return true. Three obligations cover nine distinct rows. `first_unprotected` is the first row outside those obligations. The reviewer can decide whether a guest who owns a document should see it during normal operation. G908 identifies an invalid obligation or reports the first offending input and expected result.

Have the controller retain the reviewed `revision` outside the editable project. Replace `PIN` below with that revision. Use a fresh directory under an existing, trusted parent. For an edit, keep it outside the baseline tree.

```sh
bin/aivk decide examples/decisions/visibility.toml --invariants examples/decisions/invariants.toml --revision PIN --output candidate
bin/aivk decide examples/decisions/visibility.toml --invariants examples/decisions/invariants.toml --revision PIN --verify candidate
bin/aivk build candidate
```

The [emitter](../../tools/cli/src/decision/emit.rs) tries every remaining input as the next split, groups identical answers and reuses solved subtables. It chooses the shortest generated candidate in bytes with a lexical tie break. This bounded search makes no global minimality claim. It emits exhaustive patterns for every enum, even when today's result is constant. A new role therefore stops compilation until the patterns are reviewed. A fresh generation from an edited policy requires review of any applicable default.

G909 rejects invalid inputs or an unsafe destination. G910 rejects a stale pin, including a removed invariant file. G911 detects changes to generated compiler inputs. G912 stops delivery if the compiled answers disagree with the table. Verification compares the manifest, all application sources, infrastructure, product and decision files byte for byte, and compiles the corresponding private snapshot. `artifact_base` is the ticket base for these inputs and the Kit. Existing build outputs, other files, authorship, external callers and deployment are outside this check. Keep the approved pin, inputs, compiler and release gate independently controlled.

## Compare a Boolean decision

`aivk witness MODULE.FUNCTION PROJECT --against BASE` checks two source trees and runs their compiled functions in separate BEAM processes. No application entry point is started. The exported pure function must return `Bool`. It accepts zero to eight inputs and at most 256 tuples. Inputs may be `Bool` or nominal public application enums without type parameters, payloads, opacity or colliding BEAM tags. A zero-argument decision has one case. Both projects keep the same manifest, product, decision file, infrastructure, parameter names, labels, order, nominal identities and constructor order. Use JSON booleans and exact case-sensitive constructor strings such as `["Editor",false,true]`. The rightmost input varies fastest, with `false` before `true` and enums in declaration order.

For example, take two versions of an exported decision in `main`. Keep `main` and its manifest identical. Replace only the body below in the candidate.

```aiv
allow owner:Bool member:Bool = owner
```

```aiv
allow owner:Bool member:Bool = member
```

```sh
bin/aivk witness main.allow candidate --against baseline
```

The [compiled comparison](../../tools/cli/tests/witness.rs) finds two changes among four cases. A member who is not the owner gains access. An owner who is not a member loses it. `first_newly_allowed` has inputs `[false,true]` and `first_newly_denied` has `[true,false]`. It also detects changes inside a helper. The report includes both ticket bases. Success means every row completed, including when decisions changed. Only the selected function over these finite inputs was observed. It says nothing about which version the owner intended, which callers reach those inputs or what is running in production.

W001 rejects an unsupported operation. W002 refuses contract drift. W003 withholds the comparison when packaging or execution fails. The [worker](../../runtime/beam/witness.escript) gets a heap limit of one million BEAM words and two seconds for a whole table. The Kit limits each observer VM to eight seconds after packaging. These limits exclude compilation and do not bound total VM memory.

## Authorize one exact change

The reviewer chooses the baseline and keeps a separate file describing the expected change. To add members while preserving owner access, replace `owner` with `owner || member` in the previous example. Use the baseline ticket's actual `base` in place of `BASE`.

```json
{"baseline_base":"BASE","operation":"main.allow","parameters":["owner","member"],"allow":[[false,true]],"deny":[]}
```

```sh
bin/aivk ticket main.allow baseline
bin/aivk witness main.allow candidate --against baseline --expect review.json
```

Only the non-owner member row can change. Every unlisted input must keep its earlier answer. An empty pair of lists requests unchanged behavior. Each row is a complete tuple in parameter order. The [checker](../../tools/cli/src/witness.rs) accepts a regular JSON object up to 64 KiB with exactly the five named fields. W004 rejects malformed, repeated or conflicting rows. W005 rejects stale pins, a different operation or parameter drift. W006 rejects a direction that would keep an old result. W007 reports how many changes are missing and how many were unexpected, with the first concrete example in each category. A mismatch fails even when the totals agree.

Both a successful `--expect` check and a W007 mismatch include the SHA-256 of the review file and both project bases. Keep the approved file and baseline under separate control. A reviewer can require an exact change while preserving an unsafe baseline. Compare the candidate separately with a reference operation for rules that must always hold. See [the eight inherited errors](evidence.md#what-an-approved-change-can-miss). The Kit enforces an expectation once supplied. It cannot establish who approved it.

## Generate an exact change

The same five-field review can drive generation. The [Kit](../../tools/cli/src/decision.rs) observes the baseline, changes exactly the listed decisions, then tests all required decisions against `--invariants FILE` if supplied. It [replaces just the checked body](../../tools/cli/src/operation.rs), preserves signatures and effect restrictions and rechecks the generated function against the full table. Any untouched error outside the obligations will survive. An empty change keeps the original bytes. Only newly emitted bodies acquire exhaustive enum patterns.

```sh
bin/aivk decide main.allow --from baseline --expect review.json
bin/aivk decide main.allow --from baseline --expect review.json --revision PIN --output candidate
bin/aivk decide main.allow --from baseline --expect review.json --revision PIN --verify candidate
bin/aivk witness main.allow candidate --against baseline --expect review.json
```

Use the same invariant file at every step of `decide` when it formed part of the approval. Choose a named, editable operation with distinct named inputs. The generation directory contains compiler inputs only. The original source tree and unrelated working files remain in place.

## Collect operator evidence

`aivk evidence PROJECT` emits a redacted point check. `--profile soc2` adds operator review areas. `--require-base` pins the project and Kit, `--postgres` requests live history and `--inbox` adds local delivery reconciliation. [Collection and verification](evidence.md#collect-a-record) cover failure records, custody and limits.

## Ask for one lesson or edit

```sh
bin/aivk teach --postgres
bin/aivk teach --function --conditions=guard,case --loops=list
bin/aivk teach --field=int,string
bin/aivk teach --witness --expect
bin/aivk teach --decide --policy --invariants
bin/aivk teach --transfer
bin/aivk teach --related
bin/aivk teach --collaborate
bin/aivk teach --documents
bin/aivk teach --shards
bin/aivk teach --rebalance
bin/aivk teach --repartition
bin/aivk teach --repair
bin/aivk teach --error E201
bin/aivk teach main.allowed examples/approval
bin/aivk ticket main.allowed examples/approval
printf '%s\n' 'distinct_count(chapter.approvers) >= policy.minimum' | bin/aivk fill main.allowed examples/approval
```

Combine [topics](../../tools/cli/tests/teaching.rs) in one request. The loop selectors are `tail` and `list`. Keep a diagnostic or operation query separate. A scoped card lists checked dependencies, including a named inspection callback. Request `--reference` only when a wider interface is needed.

`bin/aivk teach --error L003` explains how to replace a stale handle. `bin/aivk teach --error ID02` gives the affected decision and recommended action. `bin/aivk advise --explain ID02` adds the risk and a witness. None needs a working project. Unknown codes return C001. The [catalog test](../../tools/cli/tests/repair_catalog.rs) checks the source inventory against the executable, including the field and action of each product rule. The 190 lessons took at most 88 o200k_base tokens each. This measures the response alone. Use `bin/aivk teach --grants` for [operator activation](access.md#activate-a-directory) and `--error P421` for an unconfirmed change.

`fill` checks a body from stdin without writing files. Omit the declaration and leading equals sign. For coordinated edits, [compose](../../tools/cli/tests/compose.rs) checks one array of objects with `operation`, `base` from the ticket and `body`. Repeat `--allow` once per authorized operation. Use [impact](impact.md) to prioritize review across two snapshots. Recheck behavior independently after applying the result.

## Choose a service boundary

[Independent documents](documents.md) have a separate revision per root item. For a stopped aggregate, [split and verify the copy](repartition.md) before activation. A [distributed service](shards.md) assigns a whole project to one primary at a time. Use `aivk placement PROJECT --postgres NAME --key ID` to compute its initial assignment offline. The optional [movable profile](rebalance.md) adds `aivk rebalance PROJECT --postgres NAME`. Use `aivk audit PROJECT --postgres NAME --deep --active --json` with all restricted URLs and no `AIV_SHARD` to check every primary. The selected-primary form requires `AIV_SHARD` and the matching `AIV_DATABASE_URL`.

In edition 4 use `main key next:domain.Item prior =` for a [typed vote](operations.md#derive-the-vote-signature). The entry supplies `String` and `Result(domain.Item,Nil)` for the first and last arguments. The author still chooses the record, valid changes and refusal reasons. See `aivk teach --transaction`.

For a [two-module service](web.md#start-with-two-modules), read `aivk teach --service --encryption`. In edition 4, `queries.estimate = ["effort", "status"]` under `[web]` [generates the domain record](web.md#generate-the-query-record) named by the first parameter. H005 requires a fresh nominal name and distinct fields. H003 rejects conflicting declarations. H004 rejects an unsupported `access.write` field. With explicit modules, use [web.post](web.md#from-a-function-to-a-route) for custom route names. `aivk inspect examples/tasks --web` emits OpenAPI without keys or a database. H001 rejects an invalid route or missing policy. H002 requires a view of member fields with their original types. D004 rejects a type without a closed wire representation.

Use [edition 4 role lists](access.md#group-approved-reads-by-role) in `[access]` for explicit read approvals. P427 rejects overlapping declarations. Omitted fields stay owner-only. A separate `sql_plaintext` list names approved SQL copies. Use `aivk teach --access` for a publication example.

Use `aivk audit PROJECT --postgres NAME --active --json` to check the private directory of a guarded service. [P422 and the matching rule](access.md#verify-the-local-directory) cover ordinary and deep audits.

- [Booking](../../examples/booking/src/reserve.aivl) receives a key, a typed proposal and prior state. `Error(Nil)` denotes absence. The host owns the write. The operation returns `tx.Commit` or `tx.Reject(reason)`.
- [Protocols](protocol.md) add local single-use votes and view requests. An opted-in transaction binds `let t = protocol.begin(next)` and ends every returning path with `protocol.commit(t)` or `protocol.cancel(t,"reason")`.
- [Review](../../examples/review/aiv.toml) separates read roles from SQL exposure. `Exp` allows plaintext projection. Omitted read roles default to owner. [Product advice](../../tools/cli/tests/advice.rs) examines declared rules before generation. [Delivery](dispatch.md) covers a local inbox.

# Writing a typed operation

Use this page for signatures, calls, failure paths and result handling. See the [complete language reference](reference.md) for the other forms and [guarded operations](access.md) for authority checks.

Choose [record handlers](records.md) when the operation constructs a child value from typed input. The rule sees only the declared context. The following vote form accepts or rejects an already constructed proposal.

## Derive the vote signature

Name the record in the second parameter of the public, pure transaction entry. The [task starter](../../examples/tasks/src/task.aivl) uses this form.

```aiv
main key next Task prior =
  let allowed = case prior
    Error(Nil) -> next.status == Open
    Ok(old) -> old.status == Open && next == Task(..old, status: Done)
  next.title == "" || next.effort <= 0 -> Reject("invalid_task")
  !allowed -> Reject("bad_transition")
  _ -> Commit
```

[The compiler](../../tools/cli/src/inputs.rs) supplies `String` for the key and `Result(Task, Nil)` for the prior. It uses parameter positions in the transaction contract. Parameter names, field names and examples do not select a record. `Error(Nil)` represents absence. `Ok(old)` contains the previous value. The proposed record must be a concrete type of a module that holds only types. Helpers keep their ordinary typing rules. P010 refuses a type on `key`, because the entry already gives it.

The equality checks every field against a copy of the prior record with one change. The rule still specifies the source and destination statuses. Building the copy from `next` would let a proposal alter unrelated fields. [The regression test](../../tools/cli/tests/task_update.rs) shows why the choice of baseline matters. The host can persist only the submitted proposal.

## What the agent writes

The last expression determines the return type. A function ending in a print returns the text. Named arguments can be inferred from approved `[inputs]` or annotated in a header. The [booking example](../../examples/booking/src/reserve.aivl) decides over a list and three stages.

```aiv
main key next Reservation prior =
  let allowed = case prior
    Error(Nil) -> next.stage == Held
    Ok(old) -> old.stage == Held && old.items == next.items && next.stage != Held
  key == "" || next.items == [] || !valid(next.items) -> Reject("bad_items")
  !allowed -> Reject("bad_transition")
  _ -> Commit
```

[Domain definitions](../../examples/booking/src/domain.aivl) supply the record and enum names. The [schema pass](../../tools/cli/src/typed_vote.rs) accepts public closed records, fieldless enums, lists, String, Int, Bool and nullable fields represented by Result(T, Nil). It rejects recursive, overly large, open or ambiguous layouts and types that belong to a module with equations. Missing keys, extra keys, unknown tags and wrong numeric kinds fail before the business function runs. A nullable key must still be present. Unknown or invalid records yield `invalid_record`. A mismatched nominal prior produces D004 at compilation even if both types have identical fields. [Executable checks](../../tools/cli/tests/typed_records.rs) cover the boundary.

No application SQL, JSON field traversal or exception handling is required for this entry. The runtime can persist only the original proposal. This narrows the risk of modifying state accidentally. A malicious or mistaken voter can still accept an invalid business proposal. A record definition cannot infer who may propose it.

## Discover calls by type

```sh
bin/aivk discover reserve.main examples/booking --from next.items --to Bool
bin/aivk discover main.allowed examples/approval --to Int
bin/aivk discover main.allowed examples/approval --args Int --to Int
bin/aivk teach --discover
```

The first query returns `valid(List(Item))->Bool`. The next returns three authorized calls. The last prints `none`. A miss means there is no compatible direct call in this checked scope. It says nothing about dependencies that have not been approved. A typo in the selector returns D003. Use `--args` for all inputs in order, `--from` for any position, `--name` for one spelling, `--all` for the full authorized inventory and `--json` for a machine response.

[Discovery](../../tools/cli/src/discover.rs) matches nominal identities, shared type variables, qualified imports, the caller's effect ceiling, call allowlists and possible import cycles. Its [type matcher](../../tools/cli/src/discover/typed.rs) cannot specialize a caller's unconstrained generic. Private functions in another module, generated trace sites and functions requiring callbacks stay hidden. The operation must already check. The tool does not invent an implementation, repair a broken project or prove that a dimension is a girth. In the [sorter trial](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/discovery/results.json), replacing girth with span passed the type checker and failed 388 behavioral cases.

## Print, trace and fail

```aiv
main!Print,Trace = 0 |> validate trace render print

validate count =
  count < 1 -> Error("empty")
  _ -> Ok(count)

render result = case result
  Ok(_) -> "accepted"
  Error(_) -> "rejected"
```

`print(expr)` takes a String and `print(f"Hello $name!")` prints an interpolated one. Both need Print. `trace(expr)` needs Trace, evaluates once and preserves the exact type and value. `print` and `trace` give their argument back, so each can be a stage in any position. `Error("empty")` builds a failure with a code. `Error(reason)` preserves the type of its payload. It never writes a log or aborts the process. String contents remain untouched. A trace names its place by byte offset, so regenerate any site map tied to an old revision. The [trace walkthrough](observability.md#trace-one-expression) shows the manifest and the events.

**Dev.12 result.** Aiv then wrote these three as sigils: `~p`, `~t` and `~e`. A [module](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/sigils.rs) fell from 199 to 187 UTF-8 bytes against longer sigil names. Both forms use 57 o200k_base tokens. The two-letter print candidate also used 57. Three fresh GPT-5.6 Luna xhigh sessions read [only the new task](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/sigils/short.brief.txt) and predicted the current output correctly. All three kept the entry, passed ten inputs and preserved the trace. All returned identical programs. Each delivery used 156 prompt tokens, 68 source tokens and five prediction tokens. This supports readability in this context. It provides no evidence of a token saving. Aiv has no sigils today. P005 refuses one and prints the call that replaces it.

## Domain errors and named fields

[The checked example](../../examples/errors/src/main.aivl) returns `Result(String, SignupError)`. The [domain](../../examples/errors/src/domain.aivl) defines a closed union. A handler must cover both error variants and success. This lets a caller translate the domain value into a user-facing message. Library code can use a record or another concrete payload in exactly the same way.

```aiv
username name =
  name == "" -> Error(Missing)
  name == "admin" -> Error(domain.Error(field: "Username", reason: "reserved"))
  _ -> Ok(name)
```

Name each field of a payload with two or more. The order is free. One field stays positional. This domain calls a constructor `Error`, which is also a name of the language, so its use keeps the module. `Missing` needs none. Run `aivk discover main.username examples/errors --name domain.Error` to get exactly `domain.Error(field String,reason String)->SignupError`. The query also checks visible aliases, generic arguments and types that belong to another module. `aivk teach --payload` gives a short local variant example. `aivk teach --constructor` shows a call with a module.

**Dev.12 comparison.** These are the candidates of that release, most of them with sigils. Aiv then accepted positions. Today P009 asks for the name of each field.

| Candidate | o200k_base | cl100k_base | Decision in dev.12 |
|---|---|---|---|
| `~e(domain.Error(field: "Username", reason: "reserved"))` | 14 | 14 | Legal when labels improve clarity |
| `~e(domain.Error("Username", "reserved"))` | 10 | 10 | Legal |
| `~e(domain.Error("Username","reserved"))` | 9 | 9 | Preferred sigil spelling for this example |
| `~e(domain.Error "Username" "reserved")` | 10 | 10 | Rejected, P003 |
| `Error(domain.Error("Username","reserved"))` | 8 | 8 | Ordinary Result constructor |
| `~e(domain.Reserved)` | 6 | 6 | Requires a corresponding dedicated variant |

The [counter](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/error_forms.rs) also measures the proposed annotations and throw forms. `~e::CustomError"missing"` uses eight tokens and `~e(CustomError("missing"))` uses seven with o200k_base. `throw CustomError "missing"` would use six. Unwinding would change control flow, introduce a failure path across callers and require new effect, handler and recovery rules. The value form preserves ordinary composition. A branch can end in an error or pass it to another function. Abort remains a separate capability. A lookup itself cost ten tokens for the command and thirteen for the answer. At five tokens saved per construction, a fresh lookup recovered its visible cost after five uses.

The [T004 check](../../tools/cli/src/effects.rs) rejects intermediate discarded Result expressions, underscore discards and unused direct Result bindings, including shadowed bindings and unused `as` aliases. Using either name of one binding satisfies the check. A final Result, a match and an explicit handler are valid. Authorization diagnostics retain priority. The check cannot prove the handler made the right decision, prevent wrapping a Result in an ignored container, or force an external caller to inspect the returned value.

Fields and argument types are checked. A field name makes a swap of two Strings visible in the source, but the compiler cannot tell that a value is under the wrong name. For consequential fields, use different nominal types or a closed variant per reason. For stable product labels, prefer a variant over a free-form reason string. If the definition is already in scope, no extra query is needed.

# Architecture and syntax

This is the historical long-form reference through dev.11. Start with the [current language reference](reference.md), [typed operations](operations.md) and [agent handoff](handoff.md) for executable instructions. The programs and `edition` settings on this page belong to those releases, and the Kit of today refuses them.

Aiv checks two questions separately. What effects can a function cause, including through its callees? Which resources can its module access directly?

## Edition 3

Read [equations and properties](equations.md) for the grammar and [lesson selection](topics.md) for task-specific examples. A new project of that release used edition 3. Aiv has no editions today, and the Kit refuses a manifest with an `edition` line (A000). Aiv determines visibility from the policy. A qualified reference can select one approved import. The existing expression checker still supplies much of the type and pattern system. The function forms in earlier chapters describe ordinary modules. Use one declaration style per module.

```sh
./bin/aivk teach --function --loops --conditions
./bin/aivk teach --conditions=guard,case --loops=tail
./bin/aivk teach --matching
./bin/aivk describe main.allowed examples/approval --signature
./bin/aivk teach --returns --boolean
./bin/aivk teach --print --failure --trace
./bin/aivk teach --single
./bin/aivk teach --worker
./bin/aivk single < examples/equations/src/main.aivl
./bin/aivk describe main.main examples/equations --json
```

For a short type query, `describe --signature` prints only the inferred signature including effects. It can inspect private helpers without authorizing edits. Use `--json` separately for the full graph and intent. Optional `[inputs]` in `aiv.toml` ties a specific equation to ordered nominal parameters. The [input checks](../../tools/cli/src/inputs.rs) run before and after type inference. Use `aivk teach --error D002` for a mismatch. A layout match uses a single header line and aligned arm rows with spaces. See `aivk teach --error P006` for indentation errors.

A function returns its last expression. Named fields require a known record type. The [approval rule](../../examples/approval/src/main.aivl) accepts distinct nominal input types even when another record has identical fields. [The sigil example](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/examples/sigils/src/main.aivl) returns a recoverable `Result`, handles it with `case` and optionally records its shape. See [equations](equations.md) for permissions and failure modes.

Use `json.has(v,k)` to check key presence on a JSON value, including explicit null. It returns false for a missing key or non-object. `json.get(v,k)` returns null for either a missing or explicitly null field.

## Retrying a publication in an ordinary module

In the [intent example](../../examples/intent/), the [entry point](../../examples/intent/src/main.aivl) stages chapter `42` at revision `7`, issues request `publish-1` and submits it twice. Both calls return equal receipts. Confirming the retry returns `The Threshold`. The [service](../../examples/intent/src/narrative/publish.aivl) has one available operation and no direct grants.

```gleam
import aiv/once/chapters

pub command run(request: chapters.Request) -> Result(chapters.Receipt, chapters.Failure) ! {Read<chapters>, Write<chapters>} {
  chapters.commit(request)
}
```

The [manifest](../../examples/intent/aiv.toml) separates issuing a request from committing it. The [compiler](../../tools/cli/src/once.rs) supplies the `aiv/once/chapters` library and its effect contracts. Each resource has distinct opaque `Request` and `Receipt` types.

```toml
entry = "main"

[modules.main]
imports = ["aiv/console", "aiv/once/chapters", "narrative/publish"]
calls = ["aiv/once/chapters.stage", "aiv/once/chapters.request", "aiv/once/chapters.confirm", "narrative/publish.run"]
exports = ["main"]
grants = ["Print"]

[modules."narrative/publish"]
imports = ["aiv/once/chapters"]
calls = ["aiv/once/chapters.commit"]
exports = ["run"]
```

Every module importing `aiv/once/chapters` must specify `calls`, even for the pure `request` function. Use `calls = []` for types only. Omitting the list or calling an excluded operation fails with `A010`. Adding `aiv/store/chapters` to any manifest import list or granting direct `Read<chapters>` or `Write<chapters>` in this project fails with `A008`. Function signatures still declare the indirect effects.

## Request ledger and failures

| [Library operation](../../packages/core/once.gleam) | Result | Effects |
|---|---|---|
| `stage(key, revision, value)` | `Result(Nil, Failure)` | `Read<chapters>`, `Write<chapters>` |
| `request(key: "42", revision: 7, id: "publish-1")` | `Request` | None |
| `commit(request)` | `Result(Receipt, Failure)` | `Read<chapters>`, `Write<chapters>` |
| `confirm(request, receipt)` | `Result(String, Failure)` | `Read<chapters>` |

`stage` keeps the latest revision per key. Repeating the same draft leaves it unchanged. A new request must target the current revision. A successful `commit` records the publication and receipt in one update and reserves the request ID within the resource. The [runtime](../../runtime/beam/aiv_rt.erl) looks up successful IDs first. Retrying the same key, revision and ID retrieves the original result even after a later edit.

| Failure | When it occurs |
|---|---|
| `Invalid` | `stage` or `commit` sees an empty key or nonpositive revision, or `commit` sees an empty ID |
| `Missing` | A new request targets a key with no draft |
| `Stale` | A staged revision is older than the draft, or a new request names a different revision from the current draft |
| `Duplicate` | A new ID targets the already published current revision |
| `Conflict` | The current revision is staged with different content, or a successful ID is reused for another key or revision |
| `Mismatch` | `confirm` cannot match the request and receipt to each other and to the recorded value |

**Concurrent callers.** In 0.2.0-dev.2 each calling process kept its own ledger. Since 0.2.0-dev.3 one Erlang `gen_server` serializes all `aiv/once` operations that touch state on a BEAM node. Each resource has a separate ledger. The [runtime tests](../../tools/cli/tests/intent.rs) trace actual dictionary writes. When 16 callers race with distinct IDs for one current revision, one publishes and 15 receive `Duplicate`. When one ID races for two targets, the winning target can replay its receipt and the other gets `Conflict`.

**Lifetime.** The owner starts on demand and can outlive its initiating caller. Selecting one owner requires Erlang/OTP 28.4 or newer for `persistent_term:put_new/2`. Successful requests accumulate in memory. If the owner dies, later ledger calls exit with `aiv_once_unavailable` for the rest of that VM’s lifetime. This prevents a second owner from accepting the same write against an empty ledger. Each VM starts empty and has an independent ledger.

**Trust.** Call `confirm` with the original request and the returned receipt. The caller decides whether to verify before reporting success. Aiv trusts the issuer, manifest, library and runtime. It cannot establish editorial approval or the accuracy of the initial request.

**Observe the example.** Run `AIV_TRACE=1 ./bin/aivk run examples/intent`. The owner reads the setting at startup. Standard output stays unchanged. Standard error receives one JSON line per ledger operation, including rejections. The pure `request` constructor produces no event. These are the two commit events.

```jsonl
{"event":"aiv_once","resource":"chapters","operation":"commit","outcome":"applied","wrote":true}
{"event":"aiv_once","resource":"chapters","operation":"commit","outcome":"replayed","wrote":false}
```

The draft also writes once. Confirmation reads the receipt. Events omit keys, revisions, request IDs and values. They show outcomes and write counts but cannot identify which request caused a particular write. Diagnostics are best effort and may be lost.

## Named stores and receipts since 0.2.0-dev.1

The [publishing example](../../examples/publishing/) uses `aiv/store/chapters` for direct key-value access. Its [service](../../examples/publishing/src/narrative/publish.aivl) returns a receipt for the first write and `Error(AlreadyPublished)` for a second attempt. The service implements this duplicate check itself.

Aiv [generates a module](../../tools/cli/src/resources.rs) for each raw store named in the manifest. Use one lowercase identifier such as `chapters`. Each module has its own opaque `Key` and `Receipt` types and the same [five operations](../../packages/core/scoped_store.gleam).

| Operation on `aiv/store/chapters` | Result | Direct grant required |
|---|---|---|
| `key(String)` | `Key` | None |
| `get(Key)` | `Result(String, Nil)` | `Read<chapters>` |
| `put(Key, String)` | `Receipt` | `Write<chapters>` |
| `key_of(Receipt)` | `Key` | None |
| `value(Receipt)` | `String` | None |

`put` writes the value before issuing a receipt for that key and value. The [type checks](../../tools/cli/tests/resources.rs) reject a raw string or a `memberships.Key` passed to `chapters.put`, a `memberships.Receipt` returned as a `chapters.Receipt`, and direct construction of a receipt (`T001`).

**A receipt identifies a past write.** Code can reuse an earlier receipt or choose the wrong chapter ID. Overwriting that ID leaves the old receipt unchanged. The [runtime](../../runtime/beam/aiv_rt.erl) keeps raw `aiv/store` data private to the calling process, including named stores. Its data disappears when that process exits. Only `aiv/once` shares a ledger across callers.

This example’s [manifest](../../examples/publishing/aiv.toml) grants the service direct access to `chapters`. Either named grant also permits the corresponding source import. Listing the module in `imports` alone gives access to the types and pure functions.

The [entry point](../../examples/publishing/src/main.aivl) declares `Read<chapters>`, `Write<chapters>` and `Print`. Its only direct grant is `Print`. It can call `publish.run` and display `chapters.value(receipt)`. Calling `chapters.put` directly fails with `E301`, even through an import alias.

## Function contracts

| Form | Contract |
|---|---|
| `pure` | No modeled effects, even through helpers |
| `query` | Only reads. The default is `Read`. Specify named reads explicitly, as in `! {Read<chapters>}` |
| `command` | An explicit effect list is required |
| `fn` | Private functions can infer effects. Public functions require a contract such as `! {}` |

Only `Read` and `Write` take a resource name. Plain `Read` and `Write` refer exclusively to the [original store](../../examples/chapters/), where `get(String)` returns `Result(String, Nil)` and `put(String, String)` returns `Nil`. The other effects are `Print` for `aiv/console.println`, `~p` and `echo`, `Trace` for `~t` with an authorized `aiv/observe` import, `Clock` for `aiv/clock.now` (Unix seconds), and `Abort` for `panic`, `todo`, `assert` and `let assert`.

A contract is an upper bound. Callers account for the entire public contract even if the body uses fewer effects. Aiv propagates effects through recursive calls. Removing `Write<chapters>` from the caller or replacing it with `Write` fails with `E201`. Declaring a write on a query fails with `E205`.

## Module permissions

`calls` restricts calls to other application modules. For modules without an `aiv/once` import, omitting it allows all exported functions of permitted imports. Set `calls = []` to forbid those calls. `imports`, `exports` and `grants` default to empty lists. Exports must match public functions. Types and constants follow Gleam visibility rules. The entry module needs a public `main()` with no arguments.

An invalid resource in a grant or import fails with `A008`. A contract can refer to any store declared in the project, including one accessed through a service. An unknown store name fails with `E206`.

Aiv reports `A002` for forbidden imports, `A010` for calls outside the permitted list and `E202` for missing public contracts.

Aiv trusts the manifest. An agent allowed to change it can expand its own permissions. The [experimental comparison](lab/policy.py) needs a separately protected reference.

## Aiv Kit commands

Follow the [build instructions](../../README.md) and run these from the repository root.

```sh
./bin/aivk context narrative/publish examples/intent --json
./bin/aivk context narrative/publish examples/intent --types --json
./bin/aivk inspect examples/intent --json
./bin/aivk check examples/intent --json
./bin/aivk suggest examples/intent
./bin/aivk run examples/intent
./bin/aivk build examples/intent
escript examples/intent/build/main.escript
```

`context` shows local signatures, effects, grants and available operations. It uses the full module path for a store that the source has yet to import, so an alias cannot hide the distinction between keys. For this service it lists only `aiv/once/chapters.commit` under `available`. `inspect` reports project-wide policies and effects. Both need a valid project. Here `check` counts three modules, including the generated library. With `--json`, success goes to standard output and the first diagnostic goes to standard error. `run` uses a temporary directory. `build` keeps the executable.

### Generated infrastructure

The [infrastructure reference](infra.md) covers the optional `infra/` directory, six declaration files, generated modules and diagnostic families I000 through I006. These contracts are checked separately from Aiv source types. They do not add effects to the pure worker. Existing projects need no declarations.

```sh
./bin/aivk check examples/notebook --json
./bin/aivk inspect examples/notebook --json
./bin/aivk generate examples/notebook
./bin/aivk serve examples/notebook --state "$(mktemp -d)" --workers 2 --port 0
```

`check` and `inspect` validate without publishing. `inspect --json` includes the table types and output names. `generate` publishes just the bundle and reports JSON. `generate --gleam` checks the same contracts for a policy-equipped Gleam project. Compile that worker separately. `build` also emits the Aiv executable. `serve` builds and runs a public read host on IPv4 loopback with 1 to 64 workers. The port defaults to an OS-assigned port. Use `run` for direct worker input and output without HTTP or a database.

### Public type context

`aivk context MODULE PATH --types` adds [public type definitions](../../tools/cli/src/context.rs) for the module and its direct manifest imports, including imports with `calls = []`. It works even when a module exports no functions. Without the flag, the existing output is unchanged.

With `--json`, the additional `types` map uses full module paths. Nonempty `parameters` preserve the declared order. Each entry has one of `constructors`, `alias` or `opaque`. Constructor signatures retain labels and type annotations as named in the defining module. The [CLI tests](../../tools/cli/tests/context_types.rs) cover aliases, generic parameters and hidden fields. The intent service sees this map.

```json
{
  "aiv/once/chapters.Failure": {"constructors": ["Invalid", "Missing", "Stale", "Duplicate", "Conflict", "Mismatch"]},
  "aiv/once/chapters.Receipt": {"opaque": true},
  "aiv/once/chapters.Request": {"opaque": true}
}
```

The map omits private type declarations and opaque constructors. Function bodies stay out of context. To see the definition of a type from a transitive dependency, query that module directly.

### Immutable dictionaries

Allow `"aiv/dict"` in the module's `imports` and import it in the source. It needs no grants. The [library](../../packages/collections/dict.gleam) exposes a typed, immutable Erlang map with no public constructor. Callers use `new`, `insert`, `delete`, `size` and `get`. Key lookup returns `Error(Nil)` for a missing key. A stored error is distinguishable as `Ok(Error(Nil))`.

```gleam
import aiv/dict

pub pure main() {
  let index = dict.insert(dict.new(), #(1, 42), "draft")
  let next = dict.delete(index, #(1, 42))
  #(dict.get(index, #(1, 42)), dict.size(next))
}
```

This returns `#(Ok("draft"), 0)`. Replacing the tuple key in the lookup with a string fails with `T001`. An unapproved import fails with `A002`. The [tests](../../tools/cli/tests/dict.rs) check immutability, hidden operations, nested results and the API exposed to agents. No history is persisted by this library.

### Editions and grouping

Omitting `edition` or setting `edition = 1` in the top level of `aiv.toml` selected the stable grammar of that preview. New projects specified 1. The Kit of today refuses any `edition` line with `A000`. Experimental edition 2 accepted a single parenthesized expression in a body or clause guard, including nested groups. For example, `(5 - 2) * 4` evaluates to 12. Tuples retain `#(x, y)`. Empty groups, comma groups and statement sequences in parentheses produce `P001`. Grouping cannot conceal a forbidden effect or change type checking.

In edition 2, put the opening parenthesis of a call on the same line as the callee. A group on the next line starts a new expression, so a binding such as `let x = 1` can precede `(x + 2) * 3`. Recheck multi-line calls before opting in. The [standard Gleam parser](../../compiler/core/src/parse.rs) remains available unchanged through its original entry point. The [archived first-draft replay](../../bench/edition/README.md) measures the limited benefit.

### Checked grouping suggestions in edition 1

`aivk suggest PATH` always returns JSON. It reads the project and checks proposed edits in memory. It never writes files, builds an executable or runs the application. For example, given the single line `pub pure main() { (5 - 2) * 4 }` in `src/main.aivl` with a valid manifest, it proposes `{5 - 2} * 4`.

```json
{"edits":[{"file":"src/main.aivl","from":"(","start":18,"to":"{"},{"file":"src/main.aivl","from":")","start":24,"to":"}"}],"offsets":"utf8_bytes","ok":true}
```

Each `start` is a zero-based UTF-8 byte offset in the original file. Verify `from` before applying an edit. A valid project yields an empty `edits` list.

The [implementation](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/src/suggestions.rs) handles up to 16 groups per invocation. Each must fit on one line with an arithmetic, comparison, equality or Boolean operator. The parser must identify each opening delimiter as a grouping error. Real call and tuple parentheses remain intact, including inside a condition. If any error remains after the supported edits, the command returns a diagnostic on standard error and withholds all edits. The [tests](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/tools/cli/tests/suggestions.rs) include a later type error and a forbidden effect. Passing the checks does not prove that the calculation matches the requirement.

### Edit one operation

```sh
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
echo 'Error(chapters.Invalid)' | ./bin/aivk fill narrative/publish.run examples/intent
```

[The editor](../../tools/cli/src/operation.rs) reads the valid base project. `focus` returns the selected declaration and body, module imports, permitted calls, grants and public effects. `fill` reads a body from standard input. It keeps the surrounding source and policy fixed in memory, inserts a newline on either side, rechecks the full program and compares the parsed body span to the edited bytes. It returns a short JSON acknowledgement. With `--emit`, it returns the checked module to a trusted caller. Neither command modifies files.

| Diagnostic | Cause |
|---|---|
| C002 | Target is missing, private or outside application functions |
| C003 | A parameter or return type is inferred or contains a hole |
| C004 | Empty or comment-only body, or a replacement escapes the selected declaration |
| C005 | The effects reachable from a public operation changed. The last example removes the only call to commit |

`C008` rejects a public signature change, including one caused indirectly through mutual recursion. For example, a new recursive group can narrow an untouched polymorphic identity function from `fn(a) -> a` to `fn(Int) -> Int`. [The regression test](../../tools/cli/tests/compose.rs) covers both profiles. The checker compares nominal types and variable relationships after inference.

Ordinary syntax, type and permission checks also apply. The second command passes. Keeping a commit in a branch that never executes can still satisfy the graph check. Run the independent behavioral tests before accepting the change. The caller must pin the revision between commands and protect the reference and policy. A read-only CLI alone cannot constrain a process with repository write access.

### In-memory workflows

Run `./bin/aivk run examples/stream` for [ten checked observations](../../examples/stream/src/main.aivl). Import `aiv/flow` with manifest permission. The [implementation](../../packages/core/flow.gleam) is ordinary Gleam shared by both profiles.

```gleam
flow.run(events, initial, key, gate, change, render, flow.Codes(0, 11, 12))
```

1. `key(event)` selects independent state starting at revision zero. `gate(state, event)` checks access on every attempt. It returns `flow.Read`, `flow.Deny(code)` or `flow.Change(identity, expected)`.
2. Only a change enters replay handling. An exact whole-event retry within the partition returns the saved row. Reusing the identity differently gives the conflict code. A mismatched revision gives the stale code.
3. `change(state, event, next_version)` returns `Ok(new_state)` or `Error(code)`. Only success advances the revision and stores a receipt. `render(state, version, code)` produces the row. Results preserve input order.

Pass direct named application functions in the four fixed positions. The checker resolves each call, validates its permissions and rejects an effectful step with `E207` even if the caller has that effect. Anonymous callbacks and unsupported function values remain restricted by `E203`. The library retains successful history during a call. It does not choose the right key, prove authorization or automatically redact data from a denial. The renderer still receives state. No storage survives the call.

### Check unmodified Gleam

For a package containing `src/main.gleam` with `pub fn main() { Nil }`, put the following policy in `aiv.toml` alongside `gleam.toml`.

```toml
entry = "main"
[modules.main]
exports = ["main"]
[modules.main.effects]
main = []
```

Run `aivk check-gleam .` and then `gleam build --target erlang` in the package. The [checker](../../tools/cli/src/gleam.rs) emits JSON and reads the original source. Supply an effect row for each exported function. An empty list requires purity. Keep the manifest outside proposed patches. The profile admits only the checked subset, with no edition selector, foreign attributes, application FFI, arbitrary dependencies or Aiv resource libraries. For dictionaries copy [dict.gleam](../../packages/collections/dict.gleam) to `src/aiv/dict.gleam`. For workflows also copy [flow.gleam](../../packages/core/flow.gleam) to `src/aiv/flow.gleam`. The verifier compares both files against its built-in bytes. Drift fails with `A004`. Use a trusted build directory and fixed inputs since this source check does not attest package settings, dependencies or build outputs.

### Teach and exchange an edit

`aivk teach` prints a working introduction. For one explicitly annotated operation use `aivk teach narrative/publish.run examples/intent --json`. A command can declare more effects than the current implementation reaches. The guide shows that difference because scoped replacement must preserve the reachable set. `aivk teach --error E201` explains a rejection outside any project. See [the agent trials](teaching.md) for costs and discovery.

`ticket` requires a checked base. It returns `operation`, `base`, `version` and `markdown`. A trusted runner selects the operation and sends the Markdown with a product requirement. It retains the base and attaches it to the returned body. For example, from the repository root run

```sh
./bin/aivk ticket narrative/publish.run examples/intent |
  python3 -c 'import json,sys; t=json.load(sys.stdin); print(json.dumps([dict(operation=t["operation"], base=t["base"], body="chapters.commit(request)")]))' |
  ./bin/aivk compose examples/intent --allow narrative/publish.run
```

[The revision](../../tools/cli/src/compose.rs) covers the compiler version, profile extension, manifest and every loaded source in sorted module order. Each field is length-prefixed. The controller must also pin the compiler build, dependencies and independent test suite. `compose` requires an exact set of operations selected by repeated `--allow` options. It accepts a JSON array, checks each change on its own and then checks the combined project. Standard output contains `ok`, `base` and a map of full changed modules. Any failure withholds the entire result. `C006` means the input revision changed. `C007` covers an invalid batch, including missing or duplicated operations. The [station example](../../bench/team/check.py) illustrates a behavior check after composition. For checked Gleam, pass `--gleam` to both commands.

### Experimental closed integer transitions

Use this form when one successful command moves a single quantity between two distinct balances and a rejection preserves the entire input state. Opt in with `edition = 2` and a separate module. The manifest owns the function signature. [The full example](../../examples/transfer/aiv.toml) includes an application entry point.

```toml
[modules.inventory]
exports = ["step"]

[transitions."inventory.step"]
balances = ["free", "held", "sent"]
metadata = ["revision", "previous"]
inputs = ["action", "qty", "expected"]
```

The [entire file](../../examples/transfer/src/inventory.aivl) consists of the following clauses.

```aiv
stop 10 if action < 1 || action > 3 || qty <= 0
stop 11 if expected != revision
move qty by action invalid 10 short 12
1: free -> held
2: held -> free
3: held -> sent
set previous = revision
set revision = revision + 1
```

1. Bind the state tuple in balance order, then metadata order. Bind each input as a separate `Int` argument. The function is public and pure. The return tuple contains the same state fields followed by the status.
2. Check the optional `stop` clauses in source order. The first true condition rejects with its positive status. Use `&&`, `||`, `==`, `!=`, integer comparisons and parentheses. Arithmetic supports unary minus, addition, subtraction, multiplication and remainder with a positive decimal literal divisor. Signed remainder follows the dividend. Limit expression nesting and tree height to 32. Write one clause per line. `//` introduces a comment.
3. Exactly one `move` selects a route by an integer. A missing label uses `invalid`. A negative amount or insufficient source balance uses `short`. Zero moves are legal unless a rule rejects them. Positive status codes are required for errors.
4. Subtract and add the same amount. Apply each optional metadata assignment once against the original bindings, regardless of textual order. Other fields carry through. Return status zero. Nonnegative initial balances are a caller precondition. Conservation cannot detect a wrong destination, missing check or invalid initial state.

To take routing out of the editable body, add the following policy to the example.

```toml
[transitions."inventory.step".transfer]
amount = "qty"
by = "action"
routes = {1 = ["free", "held"], 2 = ["held", "free"], 3 = ["held", "sent"]}
```

Replace the move and route lines with `move invalid 10 short 12`. The two fields must be distinct inputs. Routes use canonical unsigned decimal keys. [Both forms](../../tools/cli/tests/transitions.rs) pass the same executable checks. The fixed form rejects a quantity expression, changing the selector and an inline route. The caller still owns input values and the trusted manifest must describe the intended destinations correctly.

| Code | Why compilation stops |
|---|---|
| R002, R009 | Unknown token, wrong clause order, missing movement or missing route |
| R003, R004 | Unknown field, unsupported operation, wrong type or excessive depth |
| R005 | Invalid literal, nonpositive error code or invalid divisor |
| R006, R007 | Unknown or identical balances, or a duplicate numeric label |
| R008 | Assignment to an input or balance, or a duplicate metadata update |
| R010 | Wrong edition, reserved name, invalid schema, extra exports, grants, imports, calls or use as the entry point |
| R011 | Attempt to override a fixed movement |

There must be at least two balances and 1 to 254 inputs. Names are unique lowercase ASCII identifiers beginning with a letter. Digits and underscores can follow. The compiler reserves syntax words, limits field and function names to 255 bytes and module paths to 250 bytes, and protects reserved BEAM names. The transition has its own file. `teach` can describe it before the source exists. `fill` checks the whole candidate with that file replaced or supplied for the first time, without writing it. Both work against a valid schema. `focus` and `ticket` still require a valid baseline.

### Compile a single transition independently

See the [native experiment](native.md) for reproduction. `aivc check`, `aivc cpp` and `aivc build` accept a qualified operation and an optional project directory. The first verifies one checked-i64 kernel, the second writes a header, and the third requires `-o` for a new executable. `aivc teach` documents the input order. `aivc witness` reads an alternative body on standard input and searches for differing outputs. `--limit` accepts 1 through 65,536, default 4,096. A search that finds nothing is inconclusive.

`N001` rejects a literal above the signed 64-bit maximum, including the operand of unary minus. `N002` reports a native compiler failure. `N003` and `N004` are row protocol and overflow errors in the executable. Stop on the first invalid row. Earlier successful rows may already have been printed.


### Pure service entry points

`pub pure main(input: j.Value) -> j.Value` selects a worker. Import `aiv/json as j`. Each request on its private pipe is one UTF-8 JSON line. A blank response means decoding, execution or framing failed. A JSON null remains data. See the [worker example](../../examples/worker/src/main.aivl).

`pub pure main(intent: j.Value, state: j.Value) -> tx.Decision` selects a transaction. Import `aiv/tx` as well. The only constructor choices are `tx.Commit` and `tx.Reject(String)`. The first takes no replacement data. The [reservation example](../../examples/reservation/src/main.aivl) validates exact JSON kinds and bounds before approving. The [service host](service.md) checks the expected version separately.

Kit selects the entry mode for `run`. A standalone transaction archive requires `--transaction`. Sending that argument to an ordinary worker or console exits with status 64. Calling a clock through a pure helper fails with E201. Even a declared Clock effect with a matching direct grant is inadmissible on a worker entry and fails with A009.

The [source-only Gleam profile](../../tools/cli/src/gleam.rs) also checks these two signatures. Use stock `pub fn` and declare `effects.main = []` in the module policy. Omit the edition selector. Each imported service library requires an exact file under `src/aiv/` from [json.gleam](../../packages/json/json.gleam) or [tx.gleam](../../packages/core/tx.gleam). Altering even an unused copy fails with A004. Run `check-gleam` before the trusted builder stages any Erlang adapter. The [paired build](../../bench/service/paired/run.py) demonstrates that order. The checker cannot attest changes made to the package after verification.

### Compiler sources

The [front end](../../tools/cli/src/syntax.rs) preserves source positions, [project validation](../../tools/cli/src/project.rs) orders dependencies and the [backend](../../tools/cli/src/backend.rs) uses the `aiv-core` crate in `core/compiler/` and its five support crates. Aiv builds its parser, type checker and Erlang generator from those local sources. The [core guide](../../compiler/README.md) identifies the Gleam 1.19.2 revision, manifest changes, [Apache 2.0 license](../../compiler/LICENCE) and test commands. [Effect analysis](../../tools/cli/src/effects.rs) and [packaging](../../tools/cli/src/runtime.rs) remain in Aiv.

## Proposed operation syntax

The remaining sketches are proposals beyond 0.2.0-dev.11. A local host now recovers committed requests. Project identity, remote authorization and external delivery still require separate contracts.

```text
operation Publish(chapter: ChapterId, expected: Revision, key: RequestId)
  requires PublishChapter(chapter)
  decide publication.allowed
  commit Chapter(chapter) at expected
    Reviewed -> Published
    stage ChapterPublished
  returns Published | Denied | Conflict | Pending
```

In this sketch, `stage` would record a notification obligation in the same commit. The current `chapters.stage` only saves a draft. Delivery to the recipient is a separate operation. The [proposed outcome contract](proposal.md) covers adapter requirements, the validity of authorization and the evidence required on each branch. Before introducing this syntax, we need to test whether a library and a tool could derive the same structure.

## Proposed workflow for a product decision

The product engineer asks, “Starting tomorrow, new chapters need three approvals.” If no existing rule resolves the ambiguity, the agent must clarify what counts as “new” and when “tomorrow” begins. Once the cutoff is clear, the agent updates the policy version and generates tests for both sides of the boundary. The publication history retains the policy used for each commit.

For an editorial profile, we would try `domain/` for data representations, `rules/` for pure decisions and `ops/` for authorized operations. A private constructor that certifies validation must stay protected. A file's location never grants permission by itself. The [directory layout study](../architecture-by-goal.md) explains what the prototype lost when we made that constructor public.

## Proposed error handling

Each adapter would declare its possible outcomes and the responsibilities that remain for each one. The compiler would require the agent to show how it discharges those responsibilities. Consider this hypothetical contract for a publishing adapter.

```text
ConfirmResult =
    Committed(Receipt)
  | Stale(CurrentRevision)
  | NoPermission
  | Unknown(RequestId)
```

For an approved operation, converting `Committed` to `Published` requires the receipt for that request. `Stale` allows a conflict explanation if the caller may see the current revision. `NoPermission` prevents a new change. `Unknown` requires the caller to retain a reference it can resolve later. A profile can generate the recovery steps if a common policy exists and the provider supports lookup by request.

Suppose the agent tries to convert `Unknown` to `Denied`. The proposed diagnostic should point to the exact path that needs correction.

```text
PUB-02 · publish@1 · Unknown branch
  Confirmation for r17 was lost.
  Denied requires evidence of a denial.
  Recover the outcome of r17 or transfer that responsibility.
  Related test · response lost after commit
```

The product engineer would see “The application could say publication failed even though the chapter was already available.” The agent would get the symbol path, the missing variant and the test case to rerun. If the notification service adds a new outcome such as “recipient unsubscribed,” the agent must consult the relevant policy. Discarding the error in a catch-all branch leaves the notification obligation unresolved.

Adapter contracts and reusable policies reduce repeated decisions. The [error classification](errors.md) identifies which decisions need product input. [Observability](observability.md) helps establish what actually happened.

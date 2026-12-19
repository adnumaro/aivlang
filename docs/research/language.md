# Architecture and syntax

Aiv checks two questions separately. What effects can a function cause, including through its callees? Which resources can its module access directly?

## Retrying a publication in 0.2.0-dev.4

In the [intent example](../../examples/intent/), the [entry point](../../examples/intent/src/main.aivl) stages chapter `42` at revision `7`, issues request `publish-1` and submits it twice. Both calls return equal receipts. Confirming the retry returns `The Threshold`. The [service](../../examples/intent/src/narrative/publish.aivl) has one available operation and no direct grants.

```gleam
import aiv/once/chapters

pub command run(request: chapters.Request) -> Result(chapters.Receipt, chapters.Failure) ! {Read<chapters>, Write<chapters>} {
  chapters.commit(request)
}
```

The [manifest](../../examples/intent/aiv.toml) separates issuing a request from committing it. The [compiler](../../src/once.rs) supplies the `aiv/once/chapters` library and its effect contracts. Each resource has distinct opaque `Request` and `Receipt` types.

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

| [Library operation](../../runtime/once.gleam) | Result | Effects |
|---|---|---|
| `stage(key, revision, value)` | `Result(Nil, Failure)` | `Read<chapters>`, `Write<chapters>` |
| `request(key: "42", revision: 7, id: "publish-1")` | `Request` | None |
| `commit(request)` | `Result(Receipt, Failure)` | `Read<chapters>`, `Write<chapters>` |
| `confirm(request, receipt)` | `Result(String, Failure)` | `Read<chapters>` |

`stage` keeps the latest revision per key. Repeating the same draft leaves it unchanged. A new request must target the current revision. A successful `commit` records the publication and receipt in one update and reserves the request ID within the resource. The [runtime](../../runtime/aiv_rt.erl) looks up successful IDs first. Retrying the same key, revision and ID retrieves the original result even after a later edit.

| Failure | When it occurs |
|---|---|
| `Invalid` | `stage` or `commit` sees an empty key or nonpositive revision, or `commit` sees an empty ID |
| `Missing` | A new request targets a key with no draft |
| `Stale` | A staged revision is older than the draft, or a new request names a different revision from the current draft |
| `Duplicate` | A new ID targets the already published current revision |
| `Conflict` | The current revision is staged with different content, or a successful ID is reused for another key or revision |
| `Mismatch` | `confirm` cannot match the request and receipt to each other and to the recorded value |

**Concurrent callers.** In 0.2.0-dev.2 each calling process kept its own ledger. Since 0.2.0-dev.3 one Erlang `gen_server` serializes all `aiv/once` operations that touch state on a BEAM node. Each resource has a separate ledger. The [runtime tests](../../tests/intent.rs) trace actual dictionary writes. When 16 callers race with distinct IDs for one current revision, one publishes and 15 receive `Duplicate`. When one ID races for two targets, the winning target can replay its receipt and the other gets `Conflict`.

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

Aiv [generates a module](../../src/resources.rs) for each raw store named in the manifest. Use one lowercase identifier such as `chapters`. Each module has its own opaque `Key` and `Receipt` types and the same [five operations](../../runtime/scoped_store.gleam).

| Operation on `aiv/store/chapters` | Result | Direct grant required |
|---|---|---|
| `key(String)` | `Key` | None |
| `get(Key)` | `Result(String, Nil)` | `Read<chapters>` |
| `put(Key, String)` | `Receipt` | `Write<chapters>` |
| `key_of(Receipt)` | `Key` | None |
| `value(Receipt)` | `String` | None |

`put` writes the value before issuing a receipt for that key and value. The [type checks](../../tests/resources.rs) reject a raw string or a `memberships.Key` passed to `chapters.put`, a `memberships.Receipt` returned as a `chapters.Receipt`, and direct construction of a receipt (`T001`).

**A receipt identifies a past write.** Code can reuse an earlier receipt or choose the wrong chapter ID. Overwriting that ID leaves the old receipt unchanged. The [runtime](../../runtime/aiv_rt.erl) keeps raw `aiv/store` data private to the calling process, including named stores. Its data disappears when that process exits. Only `aiv/once` shares a ledger across callers.

This example’s [manifest](../../examples/publishing/aiv.toml) grants the service direct access to `chapters`. Either named grant also permits the corresponding source import. Listing the module in `imports` alone gives access to the types and pure functions.

The [entry point](../../examples/publishing/src/main.aivl) declares `Read<chapters>`, `Write<chapters>` and `Print`. Its only direct grant is `Print`. It can call `publish.run` and display `chapters.value(receipt)`. Calling `chapters.put` directly fails with `E301`, even through an import alias.

## Function contracts

| Form | Contract |
|---|---|
| `pure` | No modeled effects, even through helpers |
| `query` | Only reads. The default is `Read`. Specify named reads explicitly, as in `! {Read<chapters>}` |
| `command` | An explicit effect list is required |
| `fn` | Private functions can infer effects. Public functions require a contract such as `! {}` |

Only `Read` and `Write` take a resource name. Plain `Read` and `Write` refer exclusively to the [original store](../../examples/chapters/), where `get(String)` returns `Result(String, Nil)` and `put(String, String)` returns `Nil`. The other effects are `Print` for `aiv/console.println` and `echo`, `Clock` for `aiv/clock.now` (Unix seconds), and `Abort` for `panic`, `todo`, `assert` and `let assert`.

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

### Public type context

`aivk context MODULE PATH --types` adds [public type definitions](../../src/context.rs) for the module and its direct manifest imports, including imports with `calls = []`. It works even when a module exports no functions. Without the flag, the existing output is unchanged.

With `--json`, the additional `types` map uses full module paths. Nonempty `parameters` preserve the declared order. Each entry has one of `constructors`, `alias` or `opaque`. Constructor signatures retain labels and type annotations as named in the defining module. The [CLI tests](../../tests/context_types.rs) cover aliases, generic parameters and hidden fields. The intent service sees this map.

```json
{
  "aiv/once/chapters.Failure": {"constructors": ["Invalid", "Missing", "Stale", "Duplicate", "Conflict", "Mismatch"]},
  "aiv/once/chapters.Receipt": {"opaque": true},
  "aiv/once/chapters.Request": {"opaque": true}
}
```

The map omits private type declarations and opaque constructors. Function bodies stay out of context. To see the definition of a type from a transitive dependency, query that module directly.

### Immutable dictionaries

Allow `"aiv/dict"` in the module's `imports` and import it in the source. It needs no grants. The [library](../../runtime/dict.gleam) exposes a typed, immutable Erlang map with no public constructor. Callers use `new`, `insert`, `delete`, `size` and `get`. Key lookup returns `Error(Nil)` for a missing key. A stored error is distinguishable as `Ok(Error(Nil))`.

```gleam
import aiv/dict

pub pure main() {
  let index = dict.insert(dict.new(), #(1, 42), "draft")
  let next = dict.delete(index, #(1, 42))
  #(dict.get(index, #(1, 42)), dict.size(next))
}
```

This returns `#(Ok("draft"), 0)`. Replacing the tuple key in the lookup with a string fails with `T001`. An unapproved import fails with `A002`. The [tests](../../tests/dict.rs) check immutability, hidden operations, nested results and the API exposed to agents. No history is persisted by this library.

### Editions and grouping

Omitting `edition` or setting `edition = 1` in the top level of `aiv.toml` selects the stable grammar of this preview. New projects specify 1. Any unsupported value fails with `A000`. Experimental edition 2 accepts a single parenthesized expression in a body or clause guard, including nested groups. For example, `(5 - 2) * 4` evaluates to 12. Tuples retain `#(x, y)`. Empty groups, comma groups and statement sequences in parentheses produce `P001`. Grouping cannot conceal a forbidden effect or change type checking.

In edition 2, put the opening parenthesis of a call on the same line as the callee. A group on the next line starts a new expression, so a binding such as `let x = 1` can precede `(x + 2) * 3`. Recheck multi-line calls before opting in. The [standard Gleam parser](../../core/compiler/src/parse.rs) remains available unchanged through its original entry point. The [archived first-draft replay](../../bench/edition/README.md) measures the limited benefit.

### Checked grouping suggestions in edition 1

`aivk suggest PATH` always returns JSON. It reads the project and checks proposed edits in memory. It never writes files, builds an executable or runs the application. For example, given the single line `pub pure main() { (5 - 2) * 4 }` in `src/main.aivl` with a valid manifest, it proposes `{5 - 2} * 4`.

```json
{"edits":[{"file":"src/main.aivl","from":"(","start":18,"to":"{"},{"file":"src/main.aivl","from":")","start":24,"to":"}"}],"offsets":"utf8_bytes","ok":true}
```

Each `start` is a zero-based UTF-8 byte offset in the original file. Verify `from` before applying an edit. A valid project yields an empty `edits` list.

The [implementation](../../src/suggestions.rs) handles up to 16 groups per invocation. Each must fit on one line with an arithmetic, comparison, equality or Boolean operator. The parser must identify each opening delimiter as a grouping error. Real call and tuple parentheses remain intact, including inside a condition. If any error remains after the supported edits, the command returns a diagnostic on standard error and withholds all edits. The [tests](../../tests/suggestions.rs) include a later type error and a forbidden effect. Passing the checks does not prove that the calculation matches the requirement.

### Edit one operation

```sh
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
echo 'Error(chapters.Invalid)' | ./bin/aivk fill narrative/publish.run examples/intent
```

[The editor](../../src/operation.rs) reads the valid base project. `focus` returns the selected declaration and body, module imports, permitted calls, grants and public effects. `fill` reads a body from standard input. It keeps the surrounding source and policy fixed in memory, inserts a newline on either side, rechecks the full program and compares the parsed body span to the edited bytes. It returns a short JSON acknowledgement. With `--emit`, it returns the checked module to a trusted caller. Neither command modifies files.

| Diagnostic | Cause |
|---|---|
| C002 | Target is missing, private or outside application functions |
| C003 | A parameter or return type is inferred or contains a hole |
| C004 | Empty body or a rechecked replacement escapes the selected declaration |
| C005 | The effects reachable from a public operation changed. The last example removes the only call to commit |

Ordinary syntax, type and permission checks also apply. The second command passes. Keeping a commit in a branch that never executes can still satisfy the graph check. Run the independent behavioral tests before accepting the change. The caller must pin the revision between commands and protect the reference and policy. A read-only CLI alone cannot constrain a process with repository write access.

### In-memory workflows

Run `./bin/aivk run examples/stream` for [ten checked observations](../../examples/stream/src/main.aivl). Import `aiv/flow` with manifest permission. The [implementation](../../runtime/flow.gleam) is ordinary Gleam shared by both profiles.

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

Run `aivk check-gleam .` and then `gleam build --target erlang` in the package. The [checker](../../src/gleam.rs) emits JSON and reads the original source. Supply an effect row for each exported function. An empty list requires purity. Keep the manifest outside proposed patches. The profile admits only the checked subset, with no edition selector, foreign attributes, application FFI, arbitrary dependencies or Aiv resource libraries. For dictionaries copy [dict.gleam](../../runtime/dict.gleam) to `src/aiv/dict.gleam`. For workflows also copy [flow.gleam](../../runtime/flow.gleam) to `src/aiv/flow.gleam`. The verifier compares both files against its built-in bytes. Drift fails with `A004`. Use a trusted build directory and fixed inputs since this source check does not attest package settings, dependencies or build outputs.

### Compiler sources

The [front end](../../src/syntax.rs) preserves source positions, [project validation](../../src/project.rs) orders dependencies and the [backend](../../src/backend.rs) uses the `aiv-core` crate in `core/compiler/` and its five support crates. Aiv builds its parser, type checker and Erlang generator from those local sources. The [core guide](../../core/README.md) identifies the Gleam 1.19.2 revision, manifest changes, [Apache 2.0 license](../../core/LICENCE) and test commands. [Effect analysis](../../src/effects.rs) and [packaging](../../src/runtime.rs) remain in Aiv.

## Proposed operation syntax

The remaining sketches are proposals beyond 0.2.0-dev.4. A durable adapter would need to bind the request to a project, preserve evidence across crashes and recover from a lost confirmation.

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

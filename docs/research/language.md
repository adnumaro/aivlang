# Architecture and syntax

Aiv checks two questions separately. What effects can a function cause, including through its callees? Which resources can its module access directly?

## Retrying a publication in 0.2.0-dev.2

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

`stage` compares the supplied revision with the current draft and keeps the latest revision per key. Repeating the same draft leaves it unchanged. For a new request ID, `commit` requires the current revision and publishes the staged value. Only a successful commit reserves the ID. The [runtime](../../runtime/aiv_rt.erl) records the publication and receipt in one process dictionary update. It checks successful IDs before checking the draft, so a retry with the original key, revision and ID returns the original receipt even after a later edit. The [runtime test](../../tests/intent.rs) traces dictionary writes to check that retries and rejections make none.

| Failure | When it occurs |
|---|---|
| `Invalid` | `stage` or `commit` sees an empty key or nonpositive revision, or `commit` sees an empty ID |
| `Missing` | A new request targets a key with no draft |
| `Stale` | A staged revision is older than the draft, or a new request names a different revision from the current draft |
| `Duplicate` | A new ID targets the already published current revision |
| `Conflict` | The current revision is staged with different content, or a successful ID is reused for another key or revision |
| `Mismatch` | `confirm` cannot match the request and receipt to each other and to the recorded value |

**Scope and trust.** The ledger retains successful IDs and values for one resource in one BEAM process. It grows until exit, with no recovery after a restart or coordination across processes. The caller trusts the modules choosing the draft and request. To verify a result, call `confirm` with the original request and the returned receipt. Aiv leaves this check to the caller. The compiler cannot enforce either editorial approval or an honest response. It trusts the library, runtime and manifest.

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

**A receipt identifies a past write.** Code can reuse an earlier receipt or choose the wrong chapter ID. Overwriting that ID leaves the old receipt unchanged. The [runtime](../../runtime/aiv_rt.erl) separates stores even for identical IDs, and all data disappears when the BEAM process exits.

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
./bin/aivk inspect examples/intent --json
./bin/aivk check examples/intent --json
./bin/aivk run examples/intent
./bin/aivk build examples/intent
escript examples/intent/build/main.escript
```

`context` shows local signatures, effects, grants and available operations. It uses the full module path for a store that the source has yet to import, so an alias cannot hide the distinction between keys. For this service it lists only `aiv/once/chapters.commit` under `available`. `inspect` reports project-wide policies and effects. Both need a valid project. Here `check` counts three modules, including the generated library. With `--json`, success goes to standard output and the first diagnostic goes to standard error. `run` uses a temporary directory. `build` keeps the executable.

The [front end](../../src/syntax.rs) preserves source positions, [project validation](../../src/project.rs) orders dependencies and the [backend](../../src/backend.rs) uses [Gleam 1.19.2](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e) under its [Apache 2.0 license](https://github.com/gleam-lang/gleam/blob/ed41eace2dd89054eb2d744c33925261d1eff32e/LICENCE). [Effects](../../src/effects.rs), [context](../../src/context.rs) and [packaging](../../src/runtime.rs) operate on typed modules.

## Proposed operation syntax

The remaining sketches are proposals beyond 0.2.0-dev.2. A durable adapter would need to bind the request to a project, preserve evidence across crashes and recover from a lost confirmation.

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

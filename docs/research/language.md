# Architecture and syntax

Aiv checks two questions separately. What effects can a function cause, including through its callees? Which resources can its module access directly?

## Publishing a chapter in 0.2.0-dev.1

The [publishing example](../../examples/publishing/) tries to publish the same reviewed revision twice. The [domain module](../../examples/publishing/src/narrative/chapter.aivl) supplies a sample with key `42:7`. The [service](../../examples/publishing/src/narrative/publish.aivl) returns a write receipt on the first call and `Error(AlreadyPublished)` on the second.

```gleam
import aiv/store/chapters
import narrative/chapter

pub type PublishError {
  AlreadyPublished
}

pub command run() -> Result(chapters.Receipt, PublishError) ! {Read<chapters>, Write<chapters>} {
  let item = chapter.sample()
  let key = chapter.key(item)
  case chapters.get(key) {
    Ok(_) -> Error(AlreadyPublished)
    Error(Nil) -> Ok(chapters.put(key, chapter.title(item)))
  }
}
```

## Named stores and receipts

Aiv [generates a module](../../src/resources.rs) for each store named in the manifest. Use one lowercase identifier such as `chapters`. Each module has its own opaque `Key` and `Receipt` types and the same [five operations](../../runtime/scoped_store.gleam).

| Operation on `aiv/store/chapters` | Result | Direct grant required |
|---|---|---|
| `key(String)` | `Key` | None |
| `get(Key)` | `Result(String, Nil)` | `Read<chapters>` |
| `put(Key, String)` | `Receipt` | `Write<chapters>` |
| `key_of(Receipt)` | `Key` | None |
| `value(Receipt)` | `String` | None |

`put` writes the value before issuing a receipt for that key and value. The [type checks](../../tests/resources.rs) reject a raw string or a `memberships.Key` passed to `chapters.put`, a `memberships.Receipt` returned as a `chapters.Receipt`, and direct construction of a receipt (`T001`).

**A receipt identifies a past write.** Code can reuse an earlier receipt or choose the wrong chapter ID. Overwriting that ID leaves the old receipt unchanged. The [runtime](../../runtime/aiv_rt.erl) separates stores even for identical IDs, and all data disappears when the BEAM process exits.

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

The [manifest](../../examples/publishing/aiv.toml) grants the service direct access to `chapters`. Either named grant also permits the corresponding source import. Listing the module in `imports` alone gives access to the types and pure functions.

```toml
entry = "main"

[modules.main]
imports = ["aiv/console", "aiv/store/chapters", "narrative/publish"]
calls = ["narrative/publish.run"]
exports = ["main"]
grants = ["Print"]

[modules."narrative/publish"]
imports = ["narrative/chapter"]
exports = ["run"]
grants = ["Read<chapters>", "Write<chapters>"]

[modules."narrative/chapter"]
imports = ["aiv/store/chapters"]
exports = ["sample", "key", "title"]
```

The [entry point](../../examples/publishing/src/main.aivl) declares `Read<chapters>`, `Write<chapters>` and `Print`. Its only direct grant is `Print`. It can call `publish.run` and display `chapters.value(receipt)`. Calling `chapters.put` directly fails with `E301`, even through an import alias.

`calls` restricts calls to other application modules. Omit it to allow all exported functions of permitted imports, or set `calls = []` to forbid those calls. `imports`, `exports` and `grants` default to empty lists. Exports must match public functions. Types and constants follow Gleam visibility rules. The entry module needs a public `main()` with no arguments.

An invalid resource in a grant or import fails with `A008`. A contract can refer to any store declared in the project, including one accessed through a service. An unknown store name fails with `E206`.

Aiv reports `A002` for forbidden imports, `A010` for calls outside the permitted list and `E202` for missing public contracts.

Aiv trusts the manifest. An agent allowed to change it can expand its own permissions. The [experimental comparison](lab/policy.py) needs a separately protected reference.

## Aiv Kit commands

Follow the [build instructions](../../README.md) and run these from the repository root.

```sh
./bin/aivk context main examples/publishing --json
./bin/aivk inspect examples/publishing --json
./bin/aivk check examples/publishing --json
./bin/aivk run examples/publishing
./bin/aivk build examples/publishing
escript examples/publishing/build/main.escript
```

`context` shows local signatures, effects, grants and available operations. It uses the full module path for a store that the source has yet to import, so an alias cannot hide the distinction between keys. For `main`, it lists `chapters.value` and omits `chapters.put`. `inspect` reports project-wide policies and effects. Both need a valid project. With `--json`, success goes to standard output and the first diagnostic goes to standard error. `run` uses a temporary directory. `build` keeps the executable.

The [front end](../../src/syntax.rs) preserves source positions, [project validation](../../src/project.rs) orders dependencies and the [backend](../../src/backend.rs) uses [Gleam 1.19.2](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e) under its [Apache 2.0 license](https://github.com/gleam-lang/gleam/blob/ed41eace2dd89054eb2d744c33925261d1eff32e/LICENCE). [Effects](../../src/effects.rs), [context](../../src/context.rs) and [packaging](../../src/runtime.rs) operate on typed modules.

## Proposed operation syntax

The remaining sketches are outside 0.2.0-dev.1. A durable publishing adapter would need to bind the receipt to the exact chapter, project, revision and request. It would also need to handle a lost confirmation after a successful commit.

```text
operation Publish(chapter: ChapterId, expected: Revision, key: RequestId)
  requires PublishChapter(chapter)
  decide publication.allowed
  commit Chapter(chapter) at expected
    Reviewed -> Published
    stage ChapterPublished
  returns Published | Denied | Conflict | Pending
```

`stage` records a notification obligation in the same commit. Delivery to the recipient is a separate operation. The [proposed outcome contract](proposal.md) covers adapter requirements, the validity of authorization and the evidence required on each branch. Before introducing this syntax, we need to test whether a library and a tool could derive the same structure.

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

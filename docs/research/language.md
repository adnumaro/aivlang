# Architecture and syntax

Aiv code should be easy for an AI agent to generate, verify and correct. The person responsible for the product can describe the desired outcome in their own language. The following example shows what the language supports today and which changes we would test first.

## A runnable application in 0.1.0

The [chapters project](../../examples/chapters/) contains three modules and a manifest. The domain module supplies a sample value of an opaque type. The service publishes the chapter and the entry point displays the result.

```text
examples/chapters/
  aiv.toml
  src/
    main.aivl
    narrative/
      chapter.aivl
      publish.aivl
```

This code comes from [publish.aivl](../../examples/chapters/src/narrative/publish.aivl). The store disappears when the process exits. The sample revision has already been reviewed. The program does not check for two votes, verify editor permissions or track notification delivery.

```gleam
import narrative/chapter
import aiv/store

pub type PublishError {
  AlreadyPublished
}

pub command run() -> Result(String, PublishError) ! {Read, Write} {
  publish(chapter.sample())
}

// Each process has its own in-memory store.
fn publish(item: chapter.Reviewed) -> Result(String, PublishError) {
  let title = chapter.title(item)
  case is_published(item) {
    True -> Error(AlreadyPublished)
    False -> {
      store.put(chapter.key(item), title)
      Ok(title)
    }
  }
}

query is_published(item: chapter.Reviewed) -> Bool {
  case store.get(chapter.key(item)) {
    Ok(_) -> True
    Error(Nil) -> False
  }
}
```

## The four current declarations

| Form | What it allows | What Aiv can verify |
|---|---|---|
| `pure` | Computation without modeled effects | If a helper reads the clock, Aiv also rejects its pure caller |
| `query` | At most `Read` | A query cannot write, print, check the time or abort through modeled primitives |
| `command` | An explicit list of effects | The body must stay within the declared contract |
| `fn` | Inference for private functions and explicit contracts for public ones | The public contract propagates to the caller |

The five current effects are `Read`, `Write`, `Print`, `Clock` and `Abort`. A contract limits what can happen. A direct grant authorizes the use of a primitive. Contracts are upper bounds. The caller assumes the entire public contract even if the body uses fewer effects. Aiv propagates these effects through the call graph until they stabilize, including for recursive functions.

| Effect | Source |
|---|---|
| `Read` | `aiv/store.get(String) -> Result(String, Nil)` |
| `Write` | `aiv/store.put(String, String) -> Nil` |
| `Print` | `aiv/console.println(String) -> Nil` and `echo` |
| `Clock` | `aiv/clock.now() -> Int` in seconds since the Unix epoch |
| `Abort` | `panic`, `todo`, `assert` and `let assert` |

## The current closed architecture

This is the example's [full manifest](../../examples/chapters/aiv.toml). An import allows a module reference. The `calls` list restricts operations the module can invoke in other application modules. Direct grants for primitives appear in `grants`. Omitting `calls` allows all public functions from application modules that the caller may import.

```toml
entry = "main"

[modules.main]
imports = ["aiv/console", "narrative/publish"]
calls = ["narrative/publish.run"]
exports = ["main"]
grants = ["Print"]

[modules."narrative/publish"]
imports = ["narrative/chapter", "aiv/store"]
exports = ["run"]
grants = ["Read", "Write"]

[modules."narrative/chapter"]
imports = []
exports = ["sample", "key", "title"]
grants = []
```

The entry point can call `publish.run` and must account for its effects. Even with `Write` in its signature, it lacks permission to access the store directly. The policy still lives in the same project that the agent can modify. The [experimental comparison](lab/policy.py) can compare it against another snapshot. The caller must protect that reference.

`calls = []` forbids calls to other application modules. The `imports`, `exports` and `grants` fields default to empty lists. Exports must match public functions. Types and constants follow Gleam's visibility rules. The entry module needs a public `main()` with no arguments.

## Aiv Kit commands

Start with the [build instructions](../../README.md). Each project command defaults to the current directory. These examples use an explicit path.

```sh
./bin/aivk context main examples/chapters --json
./bin/aivk inspect examples/chapters --json
./bin/aivk check examples/chapters --json
./bin/aivk build examples/chapters
escript examples/chapters/build/main.escript
```

`context` lists signatures, permissions and effects available to one module. `inspect` shows project-wide policies and effects. Both need a valid project. With `--json`, success goes to standard output and the first diagnostic goes to standard error. `run` uses a temporary directory. `build` keeps the executable.

Diagnostics include `A002` for forbidden imports, `A010` for excluded operations, `E201` for exceeding a contract, `E202` for missing public contracts and `E301` for unauthorized primitives.

The [front end](../../src/syntax.rs) preserves source positions, [project validation](../../src/project.rs) orders dependencies and the [backend](../../src/backend.rs) uses [Gleam 1.19.2](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e) under its [Apache 2.0 license](https://github.com/gleam-lang/gleam/blob/ed41eace2dd89054eb2d744c33925261d1eff32e/LICENCE). [Effects](../../src/effects.rs), [context](../../src/context.rs) and [packaging](../../src/runtime.rs) operate on typed modules.

## Proposed syntax for the next iteration

The remaining snippets are **design sketches that 0.1.0 does not accept**. We would first test a nominal key type, a separate storage namespace and a private receipt issued at commit time.

```text
pub command publish(item: Reviewed, request: RequestId)
  -> Result(Receipt, PublishError)
  ! {Read<Chapter>, Write<Chapter>}
```

Distinguishing chapters from memberships prevents confusion between resource types. Two chapters still have the same type. To verify the exact chapter, project scope, request and revision, the system must preserve their identities through commit. A failure at this stage can leave the outcome uncertain. The response must represent that uncertainty.

Later we could test a more compact form that describes the whole operation.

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

## How an agent handles a product decision

The product engineer asks, “Starting tomorrow, new chapters need three approvals.” If no existing rule resolves the ambiguity, the agent must clarify what counts as “new” and when “tomorrow” begins. Once the cutoff is clear, the agent updates the policy version and generates tests for both sides of the boundary. The publication history retains the policy used for each commit.

For an editorial profile, we would try `domain/` for data representations, `rules/` for pure decisions and `ops/` for authorized operations. A private constructor that certifies validation must stay protected. A file's location never grants permission by itself. The [directory layout study](../architecture-by-goal.md) explains what the prototype lost when we made that constructor public.

## When to require explicit error handling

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

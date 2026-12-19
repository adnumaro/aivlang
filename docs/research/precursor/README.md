# Publishing a chapter in a closed architecture

This standalone example uses Gleam 1.19.2 and a Rust checker built with the `gleam-core` parser from the same version. The application runs on BEAM with in-memory data. It leaves Storyarn untouched and requires no database.

## What the agent can change

Suppose an agent must implement the web entry point for publishing a chapter. It can edit [web.gleam](src/web.gleam) and look up the identifiers and the signature of [publish.run](src/narrative/publish.gleam). Delegating the request is enough to complete the task. The agent can work without reading the storage schema or membership policy.

The graph shows the main dependencies. All business modules may also import the identifiers. [architecture.toml](architecture.toml) contains the exact list.

```text
web ──→ narrative/publish ──→ narrative/store ──┬──→ narrative/chapter
                                               └──→ projects/access
```

| File | Responsibility |
|---|---|
| [storyarn.gleam](src/storyarn.gleam) | Sets up test data, simulates requests and checks ten outcomes. This is the example's only entry point. |
| [web.gleam](src/web.gleam) | Receives a session, chapter ID and revision. It does not implement an HTTP server. |
| [ids.gleam](src/ids.gleam) | Distinguishes project IDs, chapter IDs and revisions. |
| [narrative/publish.gleam](src/narrative/publish.gleam) | Requests authorization and passes the authorized operation to the store. |
| [narrative/store.gleam](src/narrative/store.gleam) | Issues an opaque permit bound to the session and reviewed chapter. Checks the state before returning a new snapshot. |
| [narrative/chapter.gleam](src/narrative/chapter.gleam) | Distinguishes drafts, reviewed chapters and published chapters. |
| [projects/access.gleam](src/projects/access.gleam) | Simulates two sessions and permission to publish in one project. |

## A valid Gleam change rejected by the architecture

Add these lines at the start of `web.gleam`. Gleam accepts the reference to the store's public function. The checker identifies the original module even when the import uses an alias.

```gleam
import narrative/store as db
pub fn direct() { db.prepare }
```

```text
A002 src/web.gleam:1 · web → narrative/store is forbidden. Allowed imports: ids, narrative/publish
```

Fix the violation by calling `publish.run(state, actor, id, revision)`. The web adapter can invoke this operation and has no direct access to the store.

## How verification works

The [checker](checker/src/main.rs) walks `src/` on every run and analyzes declarations with the [Gleam parser](https://github.com/gleam-lang/gleam/blob/v1.19.2/compiler-core/src/parse.rs#L164-L195). It checks every file, including those the compiler could load from its cache. Permissions apply to entire modules and cover all their public declarations.

| Code | Reason |
|---|---|
| A001 | A new module lacks a manifest entry. |
| A002 | A direct import falls outside the allowed list. |
| A003 | A function uses `@external`. This example allows no external functions. |
| A004 | A file other than a `.gleam` source or a symbolic link appears in `src/`. |
| A005 | A module declared or referenced in the manifest lacks a corresponding source file. |

Gleam then checks types, constructor visibility and pattern exhaustiveness. For example, `chapter.publish` requires a `Reviewed` value. Only the store can use the constructor of the [opaque type](https://tour.gleam.run/advanced-features/opaque-types/) `Permit`.

At runtime the program attempts to publish revision 7 of chapter 42 in project 10. Tests cover a visitor without permission, a missing chapter, a stale revision, a new edit, a change of project, a revocation and reuse of a permit against the updated state.

## Reproduction

Tested with Gleam 1.19.2, Erlang/OTP 29, Rust and Cargo 1.100.1, Python 3.9 and just 1.25.2. The first build downloads the Rust dependencies. The Gleam example requires no Hex packages.

Run these commands from the Aiv repository root to use the prototype's own [justfile](justfile).

```sh
cd docs/research/precursor
just run
just test
```

- `just run` checks the architecture before building and running the program. Running `gleam build` directly bypasses the extra check.
- `just test` runs [check.py](check.py). It introduces ten deliberate changes in temporary copies and verifies which phase detects each one. The changes depend on matching the original text of the example.
- The [test results](results.txt) record the output. The last case changes the rule to accept revision 6 incorrectly. Both static checks pass and a BEAM assertion fails as expected.

## What the language would still need

1. **Protected policy.** Integration checks must validate the manifest, checker, dependencies, trusted code and editing scope independently of the agent's patch. Everything in this directory is editable for experimentation.
2. **Per-operation permissions.** An authorized module can pass a function to another module. The language would need to control capabilities crossing each interface and propagate the effects of functions, libraries and callbacks. The current checker only controls imports and the explicit paths around the policy listed above.
3. **Current data.** Sessions and storage are simulated. A real implementation must authenticate the actor, check authorization and revision safely under concurrency, and commit the state change and event in one transaction. Two processes can reuse the same in-memory snapshot. This example demonstrates neither mutual exclusion nor durability.
4. **Product rules.** Test data assumes editorial review has already happened. The transition from draft to reviewed needs its own permission and a check that the review covers the exact content being published.

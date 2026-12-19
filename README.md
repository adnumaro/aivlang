# Aiv 0.1.0

**Aiv** is an experimental, statically typed language that checks architectural rules at compile time. **Aivlang** is the project name. Run **Aiv Kit** with `aivk`. Source files use the `.aivl` extension. Each application declares its rules in `aiv.toml`. See the [naming criteria and checks](docs/naming/README.md).

We use English for code, comments, diagnostics, examples, tests and documentation. Product requirements can be expressed in any language.

The [Aiv guide](docs/research/Aiv.html) covers the language, its history and the evidence behind the design. To pick up the work, start with the [current status and handoff](docs/research/Aiv.html#handoff). Make targets regenerate the guide using [uv](https://docs.astral.sh/uv/). You can also use Cargo directly to check the compiler. See the [changelog](docs/research/Aiv.html#changelog) for instructions on updating the documentation and recording changes.

## First run

The local `bin/aivk` binary targets macOS on Apple Silicon. You only need the binary to check a project. Building or running a program also requires Erlang/OTP with `erlc` and `escript` on your PATH. The Gleam CLI is optional.

Run these commands from the project root.

```sh
./bin/aivk check examples/chapters
./bin/aivk context main examples/chapters
./bin/aivk run examples/chapters
```

The program makes two attempts to publish a chapter in the same BEAM process.

```text
Chapter published: The Threshold
This revision has already been published.
```

[The chapter module](examples/chapters/src/narrative/chapter.aivl) represents a reviewed chapter with the opaque type `Reviewed`. [The use case](examples/chapters/src/narrative/publish.aivl) checks the store and returns `Result(String, PublishError)`. [The entry point](examples/chapters/src/main.aivl) handles both outcomes with `case`. The store lives in memory and resets between runs.

Add `bin` to your PATH for the current session to run `aivk` directly. This example creates an application in a new directory and returns to the original directory when it finishes.

```sh
export PATH="$PWD/bin:$PATH"
aivk new my_app && (
  cd my_app &&
  aivk check &&
  aivk run
)
```

## Two independent checks

The [full manifest](examples/chapters/aiv.toml) lists the allowed modules. Each name maps to a path under `src/`. The entry module must define a public `main()` function with no arguments. This excerpt describes the entry module in the publishing example.

```toml
entry = "main"

[modules.main]
imports = ["aiv/console", "narrative/publish"]
calls = ["narrative/publish.run"]
exports = ["main"]
grants = ["Print"]
```

- `imports` lists allowed module dependencies. The compiler rejects import cycles.
- `calls` restricts calls to functions in other application modules. Omit it to allow public functions from every module the caller may import. Set `calls = []` to forbid all such calls. The separate `grants` field controls primitives.
- `exports` must match the module's public functions. Types and constants follow Gleam's visibility rules.
- `grants` authorizes **direct** use of primitives. The `imports`, `exports` and `grants` fields default to empty lists.

A function's contract bounds the effects of invoking it, including indirect calls through other functions.

```gleam
pub fn main() -> Nil ! {Read, Write, Print} {
  console.println(describe(publish.run()))
  console.println(describe(publish.run()))
}
```

Here `main` has direct permission to print. It can ask `publish.run` to publish a chapter and must declare the resulting `Read` and `Write` effects. Adding `Write` to the signature does not authorize `main` to call `store.put`.

| Declaration | Contract |
| --- | --- |
| `pure` | No effects, equivalent to `fn` with `! {}` |
| `query` | At most `Read` |
| `command` | Requires an explicit list such as `! {Read, Write}` |
| `fn` | Public functions require a contract. The compiler can infer one for private functions. |

Contracts are upper bounds. The caller assumes the entire public contract even if the current implementation uses fewer effects. The compiler propagates effects through the call graph until they stabilize, including for recursive functions.

| Effect | Source |
| --- | --- |
| `Read` | `aiv/store.get(String) -> Result(String, Nil)` |
| `Write` | `aiv/store.put(String, String) -> Nil` |
| `Print` | `aiv/console.println(String) -> Nil` and `echo` |
| `Clock` | `aiv/clock.now() -> Int` in seconds since the Unix epoch |
| `Abort` | `panic`, `todo`, `assert` and `let assert` |

## Check an intentional failure

```sh
./bin/aivk check examples/rejected --json
```

[The query](examples/rejected/src/main.aivl) calls `remember()`, which writes to the store. The module has permission to write, but the query's contract forbids it. The command exits with status 1 and writes this diagnostic to standard error.

```json
{"ok":false,"code":"E201","file":"src/main.aivl","line":5,"column":3,"message":"Write exceeds the contract of main.main (main.main → main.remember → aiv/store.put)."}
```

To keep the function as a query, move the write into a separate command. If the function should save data, use the signature `pub command main() -> Nil ! {Write}`.

Other diagnostics include `A002` for a forbidden import, `A010` for calling an excluded operation, `E202` for a missing public function contract and `E301` for using a primitive without permission.

## Agent workflow

```sh
./bin/aivk context main examples/chapters --json
./bin/aivk inspect examples/chapters --json
./bin/aivk check examples/chapters --json
```

`context` shows local signatures and the operations allowed by the module's policy. It includes effects and omits function bodies. `inspect` returns policies and effects for the whole project. Both require a valid project. Save the context before editing and run `check` after each change. With `--json`, successful results go to standard output and the first error goes to standard error.

The project path defaults to the current directory. `run` compiles in a temporary directory. To keep an executable containing the program and its supporting modules, use `build`.

```sh
./bin/aivk build examples/chapters
escript examples/chapters/build/main.escript
```

## Build the compiler

Aiv has been tested with Rust and Cargo 1.100.1 and Erlang/OTP 29. The first build needs access to Cargo dependencies and GitHub. The project uses Rust edition 2024.

```sh
make build
make test
```

If your system selects an older Cargo version, you can use an isolated Rust environment. This example for macOS and Linux requires `rustup` and downloads the specified version into a temporary directory while preserving the system default.

```sh
(
  set -e
  tools=$(mktemp -d)
  export RUSTUP_HOME="$tools/rustup" CARGO_HOME="$tools/cargo"
  rustup toolchain install 1.100.1 --profile minimal --no-self-update
  make CARGO="rustup run 1.100.1 cargo" build test
)
```

`make build` installs the binary in this project's `bin/` directory. `make test` includes tests that run programs on BEAM. Aiv links against [Gleam 1.19.2](https://github.com/gleam-lang/gleam/tree/ed41eace2dd89054eb2d744c33925261d1eff32e) under the [Apache-2.0 license](https://github.com/gleam-lang/gleam/blob/ed41eace2dd89054eb2d744c33925261d1eff32e/LICENCE). [Cargo.toml](Cargo.toml) pins the revision and [Cargo.lock](Cargo.lock) locks the dependencies.

1. [syntax.rs](src/syntax.rs) recognizes Aiv extensions and preserves source locations.
2. [project.rs](src/project.rs) checks the manifest and orders dependencies. [backend.rs](src/backend.rs) delegates type checking and Erlang generation to Gleam.
3. [effects.rs](src/effects.rs) checks operations and effects on the typed syntax tree. [context.rs](src/context.rs) prepares the signatures available to an agent.
4. [runtime.rs](src/runtime.rs) compiles and packages the program with the [Erlang primitives](runtime/aiv_rt.erl).

## Scope of the prototype

The policy relies on a trusted `aiv.toml`. An agent with unrestricted access to the manifest can grant itself more permissions. Review policy changes separately. These checks do not isolate the process or guarantee correct business logic.

The language reserves attributes and external calls for the core. It rejects closures, dynamic calls and functions passed as values when first-order analysis cannot verify them. Grants apply to whole modules. The prototype does not yet model individual resources, consumable capabilities or Rust-style ownership.

The demonstration store is volatile and private to each process. We still need to compare token use, error rates and time to a correct solution on equivalent tasks in Gleam and Aiv.

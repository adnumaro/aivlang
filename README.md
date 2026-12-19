# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

**Aiv 0.2.0-dev.11** adds nominal parameters from approved contracts, indented `case` arms and a one-line signature query. See the [syntax guide](docs/research/equations.md) and [author trials](docs/research/topics.md) for what the compiler checks and how often the resulting programs worked.

## Run a program without a project

After [building the Kit](#build-and-run), pipe a program to the fixed console profile.

```sh
./bin/aivk single <<'AIV'
main!Print = console.println(greeting("Aiv"))
greeting name = f"Hello, $name!"
AIV
```

This prints `Hello, Aiv!`. Use `./bin/aivk single --check --json` to validate stdin without execution. Only printing is available. You can inspect the equivalent concatenation in project mode with `./bin/aivk describe main.greeting examples/equations`.

## Check a rule and observe a result

[Approval](examples/approval/src/main.aivl) takes a `domain.Chapter` and a `domain.Policy`. The [project contract](examples/approval/aiv.toml) fixes both types even if the body stops reading their fields. Two copies of the same approver ID count once. The result is a Boolean. A final `~print` makes the caller return `Nil`. [Sigils](examples/sigils/src/main.aivl) shows a typed error and an optional trace without the payload.

```sh
./bin/aivk describe main.allowed examples/approval --signature
./bin/aivk run examples/approval
AIV_TRACE=1 ./bin/aivk run examples/sigils
```

The first program prints `allowed`. The second prints `rejected` and emits one JSON event on stderr. Trace sites include the operation and its byte offset in this revision. A project must explicitly authorize tracing.

## Serve a notebook

After [building the Kit](#build-and-run), run the [notebook](examples/notebook/) on a POSIX host with Python 3 and SQLite. No third-party Python packages are needed for this example. The command creates a new local database in the supplied directory if necessary. It prints a loopback URL.

```sh
./bin/aivk serve examples/notebook --state "$(mktemp -d)"
```

Open `/api/books` at that address. The response includes the journal and its first page. Stop with Ctrl+C. The [worker](examples/notebook/src/main.aivl) chooses an action. [Three contracts](examples/notebook/infra/) describe the records, related rows and HTTP response limit. All SQL and the Python host come from the Kit. This is a local read service with no authentication.

## Try a transaction

After [building the Kit](#build-and-run), send one request and the current stock to the compiled [reservation rule](examples/reservation/src/main.aivl).

```sh
printf '%s\n' '{"intent":{"action":"reserve","quantity":3},"state":{"enabled":true,"available":2}}' | ./bin/aivk run examples/reservation
```

The program returns `{"reject":"short"}`. Running the rule alone never changes a database. On POSIX, run `python3 -B bench/service/recovery.py --check` for concurrent clients, a stopped worker and a database writer killed on both sides of commit. The [runtime contract](docs/research/service.md) explains what the trusted host still controls.

## What does Aiv catch?

A query may read data. What happens when a helper quietly starts writing it?

```gleam
import aiv/store

pub query main() -> Nil {
  remember()
}

fn remember() -> Nil {
  store.put("last_chapter", "42")
}
```

Aiv rejects [this program](examples/rejected/src/main.aivl) before it runs and shows the path to the write.

```text
E201 · Write exceeds the contract of main.main (main.main → main.remember → aiv/store.put).
```

## Compiler layout

The [Aiv core](core/README.md) is maintained here. The [parser](core/compiler/src/parse.rs), [type checker](core/compiler/src/type_.rs) and [code generator](core/erlang-generation/src/lib.rs) can evolve together. The Kit reads project policy, checks effects and builds the application. Both use a single release version.

## Build and run

Install Git, [just](https://just.systems/man/en/installation.html), [stable Rust and Cargo](https://rustup.rs/) and [Erlang/OTP 28.4 or newer](https://www.erlang.org/downloads) for compilation. Install [uv](https://docs.astral.sh/uv/) for the interactive guide, tests and experiments. Check that `erlc` and `escript` are on your path. The first build downloads Rust dependencies. The parser, type checker and Erlang generator live in [Aiv core](core/README.md).

We tested with Rust 1.100.1, OTP 29 and just 1.25.2 on macOS. If you use rustup, run `rustup update stable` to update Rust. Install Gleam 1.19.2 to build stock Gleam packages or reproduce comparisons. Aiv compilation and source checks run without the Gleam CLI.

```sh
git clone https://github.com/adnumaro/aivlang.git
cd aivlang
just build
./bin/aivk check examples/intent
./bin/aivk run examples/intent
```

The [example](examples/intent) publishes a chapter and repeats the request as if the first response had been lost. The in-memory store resets on each run.

```text
Chapter published: The Threshold
Retry confirmed the same receipt.
```

To reproduce the error above, run `./bin/aivk check examples/rejected`. It should exit with status 1.

## Create a project

```sh
./bin/aivk new my_app
./bin/aivk run my_app
```

Edit `my_app/src/main.aivl` and run it again. The project manifest lives in `my_app/aiv.toml`. Run `./bin/aivk --help` for project commands.

For agents, put the repository's `bin` on your path. New projects include a short `AGENTS.md` and references from `CLAUDE.md` and `GEMINI.md`. To review the instructions for an existing project, run `./bin/aivk teach --bootstrap`. Keep your existing instructions when integrating them.

From the repository root, `just --list` shows the available tasks. Use `just demo` to build and run the publishing example or `just test` to run the compiler tests and verify the guide.

## Ask for one language example

```sh
./bin/aivk teach --function
./bin/aivk teach --function --loops --conditions
./bin/aivk teach --conditions=guard,case --loops=tail
```

The first command prints `add x y = x + y`. Combine topics in any order. Use `--conditions=guard` for ordered Boolean tests, `--conditions=case` for patterns and `--loops=list` for list recursion. Run `./bin/aivk teach` to see available selectors. Add `--layout` when introducing the examples to an unfamiliar model.

## Try one scoped change

```sh
./bin/aivk teach narrative/publish.run examples/intent
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
./bin/aivk run examples/stream
```

`teach` returns the signature, constraints and relevant direct calls. Add `--reference` for the full import reference. `focus` returns the function and its permissions. `fill` checks a replacement body without changing the source. The last command runs ten assertions about retries and rejected operations. New projects select edition 3. Use `new --edition 1 NAME` or `--edition 2` for older templates. Existing manifests without an edition keep edition 1.

For a team, issue one `aivk ticket` per operation from the same project. Keep the revision and policy with the controller. Send only the product request and the ticket's Markdown to each author. Use `aivk compose` to validate all responses in memory. The [working example](bench/team/README.md) checks two edits in the same file plus a third in another module, then tests the returned program against an independent model.

For an existing Gleam package in the [supported subset](docs/research/language.md), add a policy in `aiv.toml`, then run `aivk check-gleam .` before `gleam build --target erlang`. Gleam still compiles the original files.

## Run a native transition

The [inventory example](examples/transfer) moves units between three balances. Run the application on BEAM, then build just its pure transition with Clang and C++23. The output path must be new.

```sh
./bin/aivk run examples/transfer
./bin/aivc teach inventory.step examples/transfer
./bin/aivc build inventory.step examples/transfer -o bin/inventory
echo '10 0 0 9 2 1 4 9' | ./bin/inventory
```

The result `6 4 0 10 9 0` means six units free, four held, none sent, revision 10, previous revision 9 and status zero. Native execution rejects overflowing signed 64-bit arithmetic. Each line is a separate input. The host owns storage and concurrent updates. To build just the transition compiler, use `cargo build --locked --release -p aiv-transition` and run `target/release/aivc`.

## Two independent checks

The [entry point](examples/intent/src/main.aivl) supplies the draft and creates a request for chapter 42, revision 7. The [service](examples/intent/src/narrative/publish.aivl) receives that request as a single opaque value.

```gleam
import aiv/once/chapters

pub command run(request: chapters.Request) -> Result(chapters.Receipt, chapters.Failure) ! {Read<chapters>, Write<chapters>} {
  chapters.commit(request)
}
```

**At compile time**, the [policy](examples/intent/aiv.toml) lets the service call only `commit`. It cannot issue a request for another chapter or change the draft. Its contract records the read and write effects of calling the library.

**At execution time**, the store checks the current revision, records a successful request once and returns the same receipt on retry. The entry point checks the receipt against its original request.

Run `./bin/aivk context narrative/publish examples/intent --json` to see the service's complete list of available calls. Run `just intent-cost` to compare the example's source and context sizes with the [earlier implementation](examples/publishing).

## Scope of the prototype

Aiv trusts the manifest, the code that issues requests and the runtime. An issuer can choose the wrong target. A caller can skip confirmation or print a misleading message. One owner serializes requests on a BEAM node and retains their history in memory. An owner failure blocks operations and a VM restart loses all records. Closures and functions passed as values are currently restricted.

## Inspect and test

- `./bin/aivk context narrative/publish examples/intent --types --json` includes the public types visible to a service.
- `./bin/aivk suggest examples/intent` checks a possible grouping repair in memory. A valid program returns no edits.
- `AIV_TRACE=1 ./bin/aivk run examples/intent` writes conditional operations to standard error without draft text.
- `just core-test` tests the seven Aiv core crates. `just aiv-check` replays the [current author trials](bench/topics/README.md) with Go and Python. `just bench-check` replays the [comparative trials](bench/README.md) with additional toolchains.

The published trials include incorrect first drafts and the code that checked them. They support testing the contracts further. We have no evidence yet of a general token or performance advantage over Gleam.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/roadmap.md) or download the [interactive guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.11/Aiv.html) and open it locally. Run `just docs` to generate `docs/research/Aiv.html` at any revision. The repository tracks its sources and digest. A release attaches the standalone HTML separately.

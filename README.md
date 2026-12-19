# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

**Aiv 0.2.0-dev.12** derives a transaction service from a typed Aiv function. The Kit discovers authorized calls from the types in scope. This preview changes the three equation sigils to `~p`, `~t` and `~e`. See the [current guide](docs/research/current.md).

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

[Approval](examples/approval/src/main.aivl) takes a `domain.Chapter` and a `domain.Policy`. The [project contract](examples/approval/aiv.toml) fixes both types even if the body stops reading their fields. Two copies of the same approver ID count once. The result is a Boolean. A final `~p` makes the caller return `Nil`. [Sigils](examples/sigils/src/main.aivl) shows a typed error and an optional trace without the payload.

```sh
./bin/aivk describe main.allowed examples/approval --signature
./bin/aivk run examples/approval
AIV_TRACE=1 ./bin/aivk run examples/sigils
```

The first program prints `allowed`. The second prints `rejected` and emits one JSON event on stderr. Trace sites include the operation and its byte offset in this revision. A project must explicitly authorize tracing.

## Find a function by type

Run these in the repository after [building the Kit](#build-and-run).

```sh
./bin/aivk discover reserve.main examples/booking --from next.items --to Bool
./bin/aivk discover main.route bench/discovery/project --args crate --to Int
./bin/aivk teach --print --trace --failure
```

The first command returns `valid(List(domain.Item))->Bool`. The second shows five measurements. A compatible type cannot tell you which measurement implements your requirement.

## Run a PostgreSQL service

The [booking example](examples/booking/src/reserve.aivl) takes a key, a proposed reservation and an optional previous reservation. Its [types](examples/booking/src/domain.aivl) define the wire format. Aiv checks each vote and the runtime persists only the exact proposed record. The service uses a Postgrex pool on BEAM. Use a disposable database on loopback. The database user needs permission to create tables in `public`. This preview does not authenticate clients.

```sh
just driver
. runtime/postgres/env
# Set AIV_DATABASE_URL to your local postgresql://user:password@127.0.0.1:port/database
./bin/aivk serve examples/booking --postgres reservations --port 9186
```

In another terminal, try the same POST twice. Both receipts have version 1. To read the saved reservation, POST `{"key":"r1"}`.

```sh
curl -sS -H 'Content-Type: application/json' http://127.0.0.1:9186/ -d '{"id":"hold","key":"r1","version":0,"value":{"stage":"Held","items":[{"sku":"x","units":3}]}}'
```

To try a read endpoint with separate storage and HTTP contracts, use `./bin/aivk serve examples/notebook` and open `/api/books` on the printed loopback address. This second adapter uses the Rust PostgreSQL driver. Stop either service with Ctrl+C.

## Return a domain error

Run `./bin/aivk run examples/errors`. The [username rule](examples/errors/src/main.aivl) returns `Result(String, domain.SignupError)`. Both `~e(domain.Missing)` and `Error(domain.Missing)` construct that failure value. A structured case can include named fields. The caller must handle each variant when matching without a catch-all. A discarded intermediate Result raises T004. Use `./bin/aivk teach --payload` for a minimal example.

## Try a transaction

After [building the Kit](#build-and-run), send one request and the current stock to the compiled [reservation rule](examples/reservation/src/main.aivl).

```sh
printf '%s\n' '{"intent":{"action":"reserve","quantity":3},"state":{"enabled":true,"available":2}}' | ./bin/aivk run examples/reservation
```

The program returns `{"reject":"short"}`. Running the rule alone never changes a database. The [typed entry](examples/booking/src/reserve.aivl) adds durable storage when launched with the PostgreSQL host.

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

Install Git, [just](https://just.systems/man/en/installation.html), [stable Rust and Cargo](https://rustup.rs/) and [Erlang/OTP 28.4 or newer](https://www.erlang.org/downloads) for compilation. Use Elixir, Mix and Hex for Postgrex, Node.js 22 for the guide and Docker or a disposable local PostgreSQL database for integration tests. Check that `erlc` and `escript` are on your path. The first build downloads Rust dependencies. The parser, type checker and Erlang generator live in [Aiv core](core/README.md).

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

Run `./bin/aivk context narrative/publish examples/intent --json` to see the service's complete list of available calls.

## Scope of the prototype

Aiv trusts the manifest, the code that issues requests and the runtime. An issuer can choose the wrong target. A caller can skip confirmation or print a misleading message. In the volatile chapters example, one owner serializes requests on a BEAM node and retains their history in memory. An owner failure blocks operations and a VM restart loses all records. Closures and functions passed as values are currently restricted.

## Inspect and test

- `./bin/aivk context narrative/publish examples/intent --types --json` includes the public types visible to a service.
- `./bin/aivk suggest examples/intent` checks a possible grouping repair in memory. A valid program returns no edits.
- `AIV_TRACE=1 ./bin/aivk run examples/intent` writes conditional operations to standard error without draft text.
- `just test` checks the book and runs the workspace tests. Set `AIV_TEST_DATABASE_URL` for a disposable database or let Docker start a temporary PostgreSQL 19 container. `just bench-check` also needs Go and stock Gleam.

The published trials include incorrect first drafts and the code that checked them. They support testing the contracts further. We have no evidence yet of a general token or performance advantage over Gleam.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/current.md) or download the [interactive guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.12/Aiv.html) and open it locally. Run `just docs` to generate `docs/research/Aiv.html` at any revision. The repository tracks its sources and digest. A release attaches the standalone HTML separately.

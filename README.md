# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

The research question is whether these checks make it easier for AI to write correct software from product requirements. **The 0.2.0-dev.4 preview can check ordinary Gleam sources, constrain an edit to one typed operation and share a retry library across both languages.** [New tests](docs/research/delivery.md) found the same seven rejections in both checked variants. The [six-language baseline](docs/research/benchmarks.md) remains available.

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

From the repository root, `just --list` shows the available tasks. Use `just demo` to build and run the publishing example or `just test` to run the compiler tests and verify the guide.

## Try one scoped change

```sh
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
./bin/aivk run examples/stream
```

The first command returns one function and its permissions. The second checks a replacement body without changing the source. The last runs ten assertions about retries and rejected operations. Projects start in edition 1. Experimental grouping with parentheses requires `edition = 2` in the manifest.

For an existing Gleam package in the [supported subset](docs/research/language.md), add a policy in `aiv.toml`, then run `aivk check-gleam .` before `gleam build --target erlang`. Gleam still compiles the original files.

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
- `just core-test` tests the six Aiv core crates. `just bench-check` replays the [comparative trials](bench/README.md) with additional toolchains.

The published trials include incorrect first drafts and the code that checked them. They support testing the contracts further. We have no evidence yet of a general token or performance advantage over Gleam.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/roadmap.md) or download the [interactive guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.4/Aiv.html) and open it locally. Run `just docs` to generate `docs/research/Aiv.html` at any revision. The repository tracks its sources and digest. A release attaches the standalone HTML separately.

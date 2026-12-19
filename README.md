# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

The research question is whether these checks make it easier for AI to write correct software from product requirements. **The 0.2.0-dev.2 preview adds a library for retrying the same request without repeating a write.** It does not turn a natural language request into an application.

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

## Build and run

Install Git, [just](https://just.systems/man/en/installation.html), [stable Rust and Cargo](https://rustup.rs/), [Erlang/OTP](https://www.erlang.org/downloads) and [uv](https://docs.astral.sh/uv/). The build uses uv to regenerate the guide. Check that `erlc` and `escript` are on your path. The first build downloads dependencies.

We tested with Rust 1.100.1, OTP 29 and just 1.25.2 on macOS. If you use rustup, run `rustup update stable` to update Rust. The Gleam CLI is only needed to replay the comparison.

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

Aiv trusts the manifest, the code that issues requests and the runtime. An issuer can choose the wrong target. A caller can skip confirmation or print a misleading message. The request history lives in one BEAM process and disappears on exit. Closures and functions passed as values are currently restricted.

In a [small comparison with Gleam](docs/research/evaluation.md), both approaches passed all three tasks on the first attempt. The results do not establish an advantage for Aiv.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/roadmap.md) or download the [interactive guide](docs/research/Aiv.html) and open it locally.

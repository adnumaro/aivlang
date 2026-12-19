# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

The research question is whether these checks make it easier for AI to write correct software from product requirements. **The 0.2.0-dev.1 preview adds permissions and key types for individual stores.** It does not turn a natural language request into an application.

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
./bin/aivk check examples/publishing
./bin/aivk run examples/publishing
```

The [example](examples/publishing) tries to publish the same revision twice in one process. Its in-memory store resets on each run.

```text
Chapter published: The Threshold
This revision has already been published.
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

- **Module permissions** control direct access. The [example policy](examples/publishing/aiv.toml) lets the entry point print and call the publication service. Only the service can write to `chapters`.
- **Function contracts** include indirect effects. The [entry point](examples/publishing/src/main.aivl) declares `Read<chapters>`, `Write<chapters>` and `Print` because it invokes the service and prints its result.

The [publication service](examples/publishing/src/narrative/publish.aivl) returns `Ok(chapters.put(key, title))`. The store issues a `chapters.Receipt` after writing the value. Passing a membership key or replacing the receipt with the string `"published"` fails type checking. Run `./bin/aivk context main examples/publishing --json` to see which operations the entry point can use.

## Scope of the prototype

Aiv trusts the manifest. A program can still choose the wrong chapter, reuse an earlier receipt or print a misleading message. The original, unscoped `aiv/store` remains available for compatibility and has separate storage. Closures and functions passed as values are currently restricted.

In a [small comparison with Gleam](docs/research/evaluation.md), both approaches passed all three tasks on the first attempt. The results do not establish an advantage for Aiv.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/roadmap.md) or download the [interactive guide](docs/research/Aiv.html) and open it locally.

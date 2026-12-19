# Aiv

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

The research question is whether these checks make it easier for AI to write correct software from product requirements. **Version 0.1.0 compiles and runs Aiv programs.** It does not turn a natural language request into an application.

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

You need Git, Make, [Rust and Cargo](https://rustup.rs/), [Erlang/OTP](https://www.erlang.org/downloads) and [uv](https://docs.astral.sh/uv/). The build uses uv to regenerate the guide. Make sure `erlc` and `escript` are on your path. We tested with Rust 1.100.1 and OTP 29 on macOS. The first build downloads dependencies. The Gleam CLI is optional.

```sh
git clone https://github.com/adnumaro/aivlang.git
cd aivlang
make build
./bin/aivk check examples/chapters
./bin/aivk run examples/chapters
```

The [example](examples/chapters) tries to publish the same revision twice in one process. Its in-memory store resets on each run.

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

Edit `my_app/src/main.aivl` and run it again. The project manifest lives in `my_app/aiv.toml`. Run `./bin/aivk --help` for all commands and `make test` to run the compiler tests.

## Two independent checks

- **Module permissions** control direct access. The [example policy](examples/chapters/aiv.toml) lets the entry point print and call the publication service. Only the service can write to the store.
- **Function contracts** include indirect effects. The [entry point](examples/chapters/src/main.aivl) declares `Read`, `Write` and `Print` because it invokes the service.

## Scope of the prototype

Aiv trusts the manifest. A write permission applies to the whole store. The compiler cannot tell whether a function wrote the right record or reported success truthfully. Closures and functions passed as values are currently restricted.

In a [small comparison with Gleam](docs/research/evaluation.md), both approaches passed all three tasks on the first attempt. The results do not establish an advantage for Aiv.

Read the [syntax and command reference](docs/research/language.md), explore the [roadmap](docs/research/roadmap.md) or download the [interactive guide](docs/research/Aiv.html) and open it locally.

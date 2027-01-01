# aiv programming languaje

[![Latest stable release](https://img.shields.io/github/v/release/aiv-lang/aiv?label=stable)](https://github.com/aiv-lang/aiv/releases/latest)
[![Pull request checks](https://github.com/aiv-lang/aiv/actions/workflows/round.yml/badge.svg?event=pull_request)](https://github.com/aiv-lang/aiv/actions/workflows/round.yml)
[![Apache License 2.0](https://img.shields.io/github/license/aiv-lang/aiv)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-guide-006b7a)](https://aiv-lang.github.io/aiv/)
[![Pull requests welcome](https://img.shields.io/badge/PRs-welcome-brightgreen)](CONTRIBUTING.md)

<p align="center"><img src="pages/aiv-integrated.svg" alt="Aiv" width="480"></p>

Aiv is a statically typed language for coding agents. It runs on the Erlang VM. The compiler checks which modules can call each other and which effects each function can have.

```aiv
main!Print = greeting("Ada")
greeting!Print name = print(f"Hello, $name!")
```

`greeting` prints `Hello, Ada!`. Since `main` calls it, both functions have the `Print` effect. Write `!Print` immediately after the function name in its definition.

[Get started](https://aiv-lang.github.io/aiv/docs/introduction.html) · [Examples](examples/) · [Kit commands](docs/guide/pages/aivk-commands.md) · [Changelog](CHANGELOG.md)

**Aiv 0.3.1-dev.6 is experimental.** [Aiv 0.3.0](https://github.com/aiv-lang/aiv/releases/latest) is the latest stable release. Aiv has had no independent security audit. Use only data you can afford to lose or disclose.

## Build and run

Install Git, [just](https://just.systems/man/en/installation.html), [stable Rust](https://rustup.rs/), a C compiler and [Erlang/OTP](https://www.erlang.org/downloads) 28.4 or newer with `erlc` and `escript` on your path.

```sh
git clone https://github.com/aiv-lang/aiv.git
cd aiv
just build
bin/aivk run examples/intent
```

The example publishes a chapter and retries the request. The retry returns the original receipt.

<details>
<summary>More examples, tests and limits</summary>

### Two independent checks

The [service](examples/intent/src/narrative/publish.aivl) can only commit the request it receives. The store checks the revision and records the change once.

### Try one scoped change

Run `bin/aivk teach narrative/publish.run examples/intent` to see what the function can call. [Edit one operation](docs/guide/pages/editing-one-operation.md) or assign separate tickets to several agents.

### Run a PostgreSQL service

With OTP 29 and Docker, follow [Your first web service](docs/guide/pages/first-web-service.md). For a dedicated PostgreSQL 19 database, see [Deployment](docs/guide/pages/deployment.md).

### Inspect and test

Run `just round-check` for pull requests. For `just test`, use Docker or point `AIV_TEST_DATABASE_URL` at a disposable PostgreSQL 19 database. See [test settings](docs/research/workspace.md#running-tests).

### Scope of the prototype

A well-typed rule can still give the wrong answer. Read the [known limits](docs/guide/pages/trust-and-known-limits.md) and [research](docs/research/README.md).

</details>

## Contributing

[Report a bug](https://github.com/aiv-lang/aiv/issues) or [propose a change](CONTRIBUTING.md). Follow the [code of conduct](CODE_OF_CONDUCT.md) and [report security issues privately](SECURITY.md).

Aiv uses the [Apache License 2.0](LICENSE). The [compiler core](compiler/README.md) comes from Gleam. See [NOTICE](NOTICE) for attribution. The guide follows the structure of [Elixir’s documentation](https://elixir.hexdocs.pm).

# aiv programming languaje

[![Latest stable release](https://img.shields.io/github/v/release/adnumaro/aivlang?label=stable)](https://github.com/adnumaro/aivlang/releases/latest)
[![Pull request checks](https://github.com/adnumaro/aivlang/actions/workflows/round.yml/badge.svg?event=pull_request)](https://github.com/adnumaro/aivlang/actions/workflows/round.yml)
[![Apache License 2.0](https://img.shields.io/github/license/adnumaro/aivlang)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-guide-006b7a)](https://adnumaro.github.io/aivlang/)
[![Pull requests welcome](https://img.shields.io/badge/PRs-welcome-brightgreen)](CONTRIBUTING.md)

<p align="center"><img src="pages/aiv-integrated.svg" alt="Aiv" width="480"></p>

Aiv is an experimental programming language for software that an AI agent writes from the requirements of a person. It has static types and runs on the Erlang virtual machine. Its compiler checks which modules may call each other, and what each function may do besides computing a value, such as printing or writing to a database.

**Aiv 0.3.1-dev.3** is a development build. [Aiv 0.3.0](https://github.com/adnumaro/aivlang/releases/tag/v0.3.0) is the stable release. The language is still an experiment. A later version can refuse a program that this one accepts, and it may not open the data that this one stores. See the [changelog](CHANGELOG.md) for changes and upgrade steps.

**Not audited.** Aiv has had no security audit. Use it only with data that you can afford to lose. Read [what you trust and the known limits](docs/guide/pages/trust-and-known-limits.md) first.

## A function says what it does

```aiv
main!Print = greeting("Ada")
greeting name!Print = print(f"Hello, $name!")
```

Printing is an effect, and a function names its effects after a `!`. Here `main` and `greeting` both say `Print`, and the program prints `Hello, Ada!`.

Without those two words Aiv refuses the program before it runs, and the message shows the way from `main` to the call that prints:

```text
E201 · Print exceeds the contract of main.main (main.main → main.greeting → print).
```

## Documentation

| You want to | Read |
| --- | --- |
| know what Aiv is for and run a first program | [Introduction](docs/guide/pages/introduction.md) |
| learn the language | [Basic types](docs/guide/pages/basic-types.md) and the guides after it |
| use the command `aivk` | [Introduction to the Kit](docs/guide/pages/introduction-to-the-kit.md) |
| build a service on PostgreSQL | [Your first web service](docs/guide/pages/first-web-service.md) |
| look up a function | [Kernel](docs/guide/modules/kernel.md) and the other modules in its folder |
| see what we think and have not shown | [What counts as an assumption](docs/guide/pages/what-counts-as-an-assumption.md) |

The [website](https://adnumaro.github.io/aivlang/) shows the same pages with a menu. After [building the Kit](#build-and-run), `just guide` writes them to `pages/build/aivlang/docs`.

The research behind the documentation is in the [product book](docs/research/README.md), with the trials, the [ideas](docs/research/ideas.md) and the [roadmap](docs/research/roadmap.md). The [changelog](CHANGELOG.md) records each version.

## Build and run

You need Git, [just](https://just.systems/man/en/installation.html), [stable Rust and Cargo](https://rustup.rs/), [Erlang/OTP 28.4 or newer](https://www.erlang.org/downloads) with `erlc` and `escript` on your path, and a C compiler. On macOS the Apple Command Line Tools have one. Services need OTP 29, and the command that tries them on a disposable database needs Docker. The tests, and [the approval of a contract](docs/guide/pages/contracts.md#signing), need an OTP with OpenSSL 3.5 or newer. The documentation needs Node.js 22.

```sh
git clone https://github.com/adnumaro/aivlang.git
cd aivlang
just build
./bin/aivk run examples/intent
```

The [example](examples/intent) publishes a chapter and repeats the request as if the first answer had been lost.

```text
Chapter published: The Threshold
Retry confirmed the same receipt.
```

To start a project of your own, run `./bin/aivk new my_app` and then `./bin/aivk run my_app`. A new project has an `AGENTS.md` that tells an agent how to ask the Kit for what it needs.

## Scope of the prototype

Aiv removes some errors by construction. It proves nothing about a whole program. A rule can have the right types and the wrong answer.

[What you trust and known limits](docs/guide/pages/trust-and-known-limits.md) says what Aiv checks, what you have to trust and what is missing. The book has the [evidence for each objective](docs/research/evidence.md#which-objectives-have-evidence) and [what is still unproven](docs/research/status.md#still-unproven).

## Two independent checks

The [entry point](examples/intent/src/main.aivl) of the example supplies the draft and creates a request for chapter 42, revision 7. The [service](examples/intent/src/narrative/publish.aivl) receives that request as a single opaque value.

```aiv
run request!Read<chapters>,Write<chapters> = chapters.commit(request)
```

**At compile time**, the contract of the service lets it call only `commit`. It cannot issue a request for another chapter or change the draft.

**At execution time**, the store checks the current revision, records a successful request once and returns the same receipt on retry.

`./bin/aivk context narrative/publish examples/intent --json` lists every call that the service can make. `./bin/aivk form modules/narrative/publish --project examples/intent` lists what its form allows, and the guide on [modules and permissions](docs/guide/pages/modules-and-permissions.md) explains it.

## Try one scoped change

```sh
./bin/aivk teach narrative/publish.run examples/intent
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
```

`teach` gives the signature, the limits and the calls that matter for one operation. `focus` shows the function and its permissions. `fill` checks a new body without changing the source.

For several authors, `aivk ticket` issues one ticket for each operation, and `aivk compose` checks all the replies together in memory. The guide on [editing one operation](docs/guide/pages/editing-one-operation.md) goes through the whole exchange.

## Run a PostgreSQL service

To try a service, let the Kit start a disposable PostgreSQL 19 with Docker. Ctrl-C removes the database and its credentials.

```sh
bin/aivk new workshop --web
bin/aivk dev workshop
```

[Your first web service](docs/guide/pages/first-web-service.md) continues from there.

To install a service on a database of your own, use a dedicated PostgreSQL 19 database and two logins. The owner creates the login of the service with `CREATE ROLE aiv_booking LOGIN NOINHERIT` and sets its password with `\password aiv_booking`. Use SCRAM-SHA-256 and a password of 1–1,024 printable ASCII bytes. Never give that login CREATE, a role membership or access to other schemas.

The file [aiv.toml](examples/booking/aiv.toml) of the booking example names the variable `AIV_SECRET`, which holds the key that encrypts the records. The key is **32 random bytes written as 64 hexadecimal digits**. For a test, `export AIV_SECRET="$(openssl rand -hex 32)"` is enough. For anything else, keep a copy outside the database, because without the key nobody can read the records. No secret goes into `aiv.toml`, the repository or the arguments of a command.

The deployer reads `AIV_ADMIN_DATABASE_URL` and the service reads `AIV_DATABASE_URL`, both in the form `postgresql://user:password@127.0.0.1:port/database`. For both deploy commands, including the dry run, the operator supplies `AIV_PRIVATE_TERMS` with the path to their own [list of private terms](docs/research/terms.md).

```sh
./bin/aivk deploy examples/booking --postgres reservations --dry-run
./bin/aivk deploy examples/booking --postgres reservations
unset AIV_ADMIN_DATABASE_URL
./bin/aivk audit examples/booking --postgres reservations --deep --json
./bin/aivk serve examples/booking --postgres reservations --port 9186
```

The guides on [storage, keys and audit](docs/guide/pages/storage-keys-and-audit.md) and [deployment](docs/guide/pages/deployment.md) explain these commands. A database on another machine also needs [TLS](docs/guide/pages/deployment.md#the-connection-to-the-database).

## Contributing

Anyone can [open an issue](https://github.com/adnumaro/aivlang/issues) or propose a change from a fork. A small program that shows a compiler error, a clearer example and a regression test are useful contributions. The [contribution guide](CONTRIBUTING.md) explains how to run the same checks as GitHub and open a pull request. You need no access to the project's private terms or publishing credentials.

## Inspect and test

`just --list` shows every task. These are the usual ones.

- `just round-check` runs the unit and integration checks for a pull request. It needs Git, Rust, Node.js, Bash, jq, Erlang/OTP 29, Chromium or Google Chrome and loopback sockets. Two independent groups run at a time. Use `AIV_TEST_JOBS=1 just round-check` to run those groups in sequence. GitHub runs the same checks for proposed changes to `main`.
- `just round-commit MESSAGE_FILE` checks the staged work on a branch and commits it if the inputs stayed unchanged. Keep the message file outside the checkout.
- `just rounds` uses the GitHub CLI and the local history of `origin/main`. Fetch the branch and tags first. It lists merged PRs since the latest release. A separate release PR is the review point. Each development release needs an independent audit and the owner's explicit approval.
- `just acceptance` runs focused checks with local OTP and cached crates.
- `just offline` uses cached crates and local OTP. The delivery tests need a loopback socket.
- `just test` checks the book and runs the workspace tests. It uses jq to find the test launcher built by Cargo. Set `AIV_TEST_DATABASE_URL` to a disposable database, or let Docker start a temporary PostgreSQL 19. The two groups of shard tests run last, each with a separate pair of Docker primaries. Use `AIV_TEST_JOBS=1 just test` to run those groups in sequence with two primaries at a time. See the [test settings](docs/research/workspace.md#running-tests).
- Before each release, `just release-check` checks the book, compares OTP with Linux ARM64, runs the page tests in Chromium and runs `just test`. It also needs `jq`, cached crates, loopback sockets and an ARM64 runtime. Outside Linux ARM64, cache the [pinned image](bench/arm64/check.sh) in Docker with Linux ARM64 support. Leave `AIVK` unset to use the Kit built from the candidate. A fork needs only `just round-check` for the PR checks.
- `just guide` runs the new or changed examples of the documentation and writes its pages. `just guide-check` runs all that need no service, and `just guide-live` runs the ones that need Docker or another Kit.
- `just guard-check` tests how Aiv compiles [decisions about strings](docs/research/evidence.md#literal-emission-and-string-guards). It adds an error to six programs and passes only if it notices all six.
- `just postgres-restore` rehearses a recovery from an encrypted backup in a temporary cluster.
- `just observe` runs four [public document cases](bench/observer/README.md) against a fresh PostgreSQL 19.

`AIV_TRACE=1 ./bin/aivk run examples/intent` prints one JSON event for each operation of the store.

## Inside the repository

| Component | Responsibility |
| --- | --- |
| [Kit](tools/cli/src/main.rs), [frontend](compiler/frontend/) and [compiler core](compiler/core/Cargo.toml) | Check a program and translate it for the backends |
| [BEAM backend](backends/beam/) and [runtime](runtime/beam/) | Generate Erlang and run workers on OTP |
| [Core](packages/core/), [collections](packages/collections/) and [JSON](packages/json/) | Supply the standard modules and codecs |
| [Transition compiler](compiler/transition/Cargo.toml) | Compile a function that moves amounts between balances to a native program, with the command `aivc` |
| [Server](packages/server/) and [HTTP](packages/http/) | Generate typed routes, implement the HTTP listener and own transactions |
| [PostgreSQL](packages/postgres/README.md) | Provide the Kit's administrative client and the embedded service client |
| [BEAM adapters](packages/adapters/) | Give console programs three functions from a Gleam and an Elixir package |
| [Linux packaging](packaging/linux/Dockerfile) | Build the Kit, server or complete toolchain image |

The Kit is one command, `aivk`, and it can be built in several variants. One has no parts for services, and others add an experimental target. The [workspace map](docs/research/workspace.md) describes the boundaries between the components and [which variant a project needs](docs/research/workspace.md#select-a-kit). The [JavaScript target](docs/guide/pages/browser-clients.md) and [Linux ARM64 target](docs/guide/pages/linux-arm64.md) are experimental. A web service provides a JSON API and can have [pages and forms](docs/guide/pages/html-pages.md) written in Aiv.

## Acknowledgments

The compiler core started from Gleam. The [core notes](compiler/README.md) record the exact revision, the retained Apache 2.0 licence and what Aiv changed. Services run on Erlang/OTP and store their data in PostgreSQL. The structure of the documentation follows that of [Elixir](https://elixir.hexdocs.pm).

## Licence

Aiv is licensed under the [Apache License 2.0](LICENSE), and the [notice](NOTICE) names its authors and its origin. The compiler core started from Gleam, and the [core notes](compiler/README.md) say what Aiv changed.

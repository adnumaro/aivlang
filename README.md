# Aiv

Research preview. AI agents write and review this code, and it changes every day.

**Not audited.** Aiv has had no security audit. Use disposable data. Read [what is trusted](#what-is-trusted) and the [known limits](#known-limits) before you rely on a result.

Aiv is an experimental, statically typed programming language for the Erlang VM (BEAM). It is for software that an AI agent writes from product requirements. Its compiler checks which modules can talk to each other and what each function can do, even through a chain of calls.

**Aiv 0.3.0-dev.6** derives a transaction service from a typed Aiv function. The Kit discovers authorized calls from the types in scope. Transaction histories require authenticated encryption. The Kit generates PostgreSQL policies, audits the live installation and migrates an existing history when you change keys or algorithms. The optional access contract checks live editing rights and limits the fields each person can read. See the [guide](docs/research/current.md) and [changelog](CHANGELOG.md).

This branch is for development. [Download the stable 0.2.0 release](https://github.com/adnumaro/aivlang/releases/tag/v0.2.0) for its verified book and observation.

[Check the 0.2 release](docs/research/release.md) for the guarded review service. The [online issuer](docs/research/issuer.md) and [follower inboxes](docs/research/followers.md) are optional. Run `just publication-check` on a Unix host with Docker for the live tests.

## Goals

The [design principles](docs/research/principles.md) include these.

- **Bound what the agent needs to understand.** An application can grow without limit. The context needed to change one operation should stay bounded whenever its contracts allow.
- **Derive what the contract already determines.** A decision that the compiler can resolve correctly and deterministically should not be code that the agent writes.
- **Separate implementation freedom from authority.** The agent decides how to solve a problem within its domain. The language determines which resources it may use, which boundaries it must respect and which guarantees it must satisfy.
- **Prefer one concise spelling.** For the same operation with the same guarantees, keep the number of valid spellings small and the tokens for a correct change few.

The test is whether an agent can deliver a correct change, including recovery and verification, with less total work. A general advantage is still unproven.

## A language for an AI author

An AI agent writes Aiv. The product owner chooses the policy and the acceptance criteria. This changes what a language can be.

Languages for people carry constructs that help a person manage a large program. Aiv has no classes or inheritance. Its design leaves out constructs whose main purpose is to help a person organize a large program. The language is small, most types are inferred and the design prefers one spelling for each operation. Aiv does not need to be easy for a person to write.

An AI author also opens options that languages for people have not explored. The Kit already has some.

- The Kit teaches only the topic that the author lacks. [Ask for one language example](#ask-for-one-language-example).
- The author can [find a function by type](#find-a-function-by-type) without reading the modules.
- The Kit issues [one ticket for one operation](#try-one-scoped-change) and checks all the replies together in memory.
- The Kit [generates a finite decision](#generate-a-decision) from approved choices and checks it on every input.
- The Kit [reports a product risk](#review-a-product-rule-before-implementation) before any code exists.

No model has been trained on Aiv. Today an agent learns the language from the Kit during the session, and that lesson costs tokens in every session. The goal is that a model trained on Aiv writes it at a much lower cost than a language designed for people. Nobody has measured this yet.

## What you write

This is the complete [rule module](examples/records/src/project.aivl) of a task service.

```aiv
main project:domain.Project = project.quota >= 0 && project.closes_at > 0

open project:domain.Project now = !project.archived && now < project.closes_at

create ctx:domain.Time project:domain.Project input:domain.Title =
  open(project, ctx.now) && input.title != "" -> Ok(domain.Task(input.title, False))
  _ -> ~e(Nil)

edit ctx:domain.Review project:domain.Project old:domain.Task input:domain.Title =
  open(project, ctx.now) && ctx.actor == ctx.author && !old.approved && input.title != "" -> Ok(domain.Task(..old, title: input.title))
  _ -> ~e(Nil)

approve ctx:domain.Review project:domain.Project old:domain.Task input:domain.Approval =
  open(project, ctx.now) && ctx.actor != ctx.author && !old.approved && input.confirm -> Ok(domain.Task(..old, approved: True))
  _ -> ~e(Nil)
```

The functions are pure. Each rule receives the current project, the input and trusted facts about the time and the caller. An update also receives the stored task. A rule returns the new task or a refusal. Only the author can edit a task. The author cannot approve it. Nothing changes after the project closes or is archived.

With its [six types](examples/records/src/domain.aivl) and a [manifest](examples/records/aiv.toml), this module becomes a typed web service on PostgreSQL. The host chooses the key, time and position of each task. It binds the caller, encrypts the record and writes the record and its receipt in one transaction. A retry returns the same receipt. Create the service with `aivk new app --records` and read [records under a project](docs/research/records.md).

## Scope of the prototype

Aiv removes some errors by construction. It proves nothing about a whole program. This section says what a checked service gives you, what you must trust and what is known to be missing.

### What a checked service gives you

- **Effects follow the calls.** A function cannot write, print or read the clock beyond its contract, even through a helper. See [what Aiv catches](#what-does-aiv-catch).
- **A module calls only what its policy grants.** See [two independent checks](#two-independent-checks).
- **A transaction project cannot store plaintext by omission.** The compiler requires authenticated encryption in the [storage contract](#run-a-postgresql-service). It rejects missing settings and plaintext.
- **The rule decides. The host writes.** The runtime persists only the exact proposed record. It checks the expected revision and records one receipt for a request and its retries.
- **The database policy is generated and then checked.** The Kit generates the PostgreSQL policies. `aivk audit` compares the live roles, grants, tables, columns, constraints, indexes and policies with them.
- **Access is part of the contract.** The optional [access contract](docs/research/access.md) checks live editing rights and limits the fields each person can read.

Tests in this repository exercise each item. A passing check says which behaviors survived that exercise. Read [which objectives have evidence](docs/research/evidence.md#which-objectives-have-evidence).

### What is trusted

- **The compiler and the Kit.** A defect in the parser, the checks or a code generator can run a decision that differs from the source. `just guard-check` tests [one defect family, wrong branches in string guards](docs/research/evidence.md#literal-emission-and-string-guards), with six deliberately incorrect programs. It tests no other family.
- **The host.** The [HTTP listener](packages/http/), the [transaction code](packages/server/) and the [PostgreSQL client](packages/postgres/README.md) hold the keys and the decoded records. A compromised host with the key can read the records. The service drops its key and database URL from the BEAM environment after opening storage. This cannot guarantee erasure from memory or stop a privileged OS user.
- **The manifest and the contract.** Aiv trusts the manifest, the code that issues requests and the runtime. An issuer can choose the wrong target. A caller can skip confirmation or print a misleading message. Aiv cannot infer intent. It cannot tell whether a contract grants a right to the wrong person.
- **The operator.** The operator attests the grants and approvals and protects the keys, the identity file and the CA bundle. Token issuance, expiry and SSO verification belong to the identity provider. See the [limits of trust](docs/research/access.md#limits-of-trust).
- **PostgreSQL and its administrators.** A superuser can bypass row policies. A privileged administrator can delete a final revision or a whole stream, or restore a consistent older backup. A stolen transaction login can append invalid opaque rows and disrupt availability.
- **The clients of an ordinary service.** Ordinary transaction services trust their clients. The access profile adds end-user authorization in the host.
- **The build.** Aiv trusts the Rust toolchain, the crates pinned in `Cargo.lock`, Erlang/OTP and each optional package that `aivk prepare` installs. Keep `aivk` in a trusted directory.

### Known limits

- **Confidentiality.** There is no general confidentiality guarantee for arbitrary strings. PostgreSQL sees the namespace, role, shape identifier, algorithm, key label, key confirmation, two keyed equality indexes, revision, size, ciphertext and access patterns. It also sees each field that the access policy discloses. In an [entity projection](docs/research/storage.md#entity-projections), `Exp` adds a plaintext column. See [storage](docs/research/storage.md) for what each party holds.
- **Audit.** A valid audit describes the observed snapshot only. It does not replay business rules or prove a rule correct. Open pools do not monitor later policy changes. Private events can be lost and do not form a durable access log.
- **Keys.** Keys arrive through the environment. KMS support, automatic lifetime limits, client certificates and independent history checkpoints remain open. No production security certification is implied.
- **Profiles.** Each service profile covers one shape. The [records profile](docs/research/records.md) has one family and no listing, named queries, related lists, documents, shards or child deletion. The [UI profile](docs/research/ssr.md) edits one existing record at a time. Rich-text editing, account provisioning, rate limiting, availability under sustained load, multiple listener session sharing and public deployment are outside its tests.
- **Operation.** External channels, general online schema evolution and automatic failover remain open.
- **Language.** Closures and functions passed as values are currently restricted.
- **The first example.** In the volatile chapters example, one owner serializes requests on a BEAM node and retains their history in memory. An owner failure blocks operations and a VM restart loses all records.
- **Evidence.** A lower cost per accepted delivery is unproven. See [what is still unproven](docs/research/status.md#still-unproven).

## Open questions

- **Cost.** Can an agent deliver an accepted change at a lower total cost than with a credible library and an equivalent host? The count must include failed attempts, lessons and repairs.
- **A trained model.** What does Aiv cost when the model already knows the language?
- **Who checks the contract?** The owner approves a contract, not the code. How can a product owner who is not an engineer read a contract and see every right that it grants?
- **Who checks the Kit?** The Kit generates the service, the database policy and the browser module. `aivk audit` checks the installed policy and `just guard-check` runs deliberately incorrect programs. Which other outputs can a small independent check verify, so that a Kit defect cannot pass in silence?
- **One application, several profiles.** How should single records, records under a project, documents and shards combine in one application?
- **Operation.** How should a service handle external channels, online schema changes, failover and keys held in a KMS?

The [roadmap](docs/research/roadmap.md) says what would justify the next step.

## Use Aiv

The rest of this page is a set of short exercises. Each section stands alone. Start with [build and run](#build-and-run).

## Build and run

Install Git, [just](https://just.systems/man/en/installation.html), [stable Rust and Cargo](https://rustup.rs/) and [Erlang/OTP 28.4 or newer](https://www.erlang.org/downloads) for compilation. Use Node.js 22 for the guide and Docker or a disposable local PostgreSQL database for integration tests. Check that `erlc` and `escript` are on your path. The first build downloads Rust dependencies. Install a C toolchain for the TLS provider. Apple Command Line Tools supply one on macOS. The parser, type checker and Erlang generator live in [Aiv core](compiler/README.md).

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

To reproduce [the rejected write](#what-does-aiv-catch), run `./bin/aivk check examples/rejected`. It should exit with status 1.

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

## Run a program without a project

After [building the Kit](#build-and-run), pipe a program to the fixed console profile.

```sh
./bin/aivk single <<'AIV'
main!Print = ~p(greeting("Aiv"))
greeting name = f"Hello, $name!"
AIV
```

This prints `Hello, Aiv!`. Use `./bin/aivk single --check --json` to validate stdin without execution. Only printing is available. Inspect the same program in project mode with `./bin/aivk describe main.greeting examples/equations`.

New projects use [edition 4](docs/research/reference.md#functions-and-decisions). Keep one expression on a line. Indent pattern arms, bindings and decision rows by two spaces. Write a whole chain with a single `|>`. Try `./bin/aivk teach --pipe`. A saved project keeps its manifest edition. Run `just chain-check` to replay [three first attempts](docs/research/evidence.md#first-use-of-a-parameterized-chain).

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

## Check a rule and observe a result

[Approval](examples/approval/src/main.aivl) takes a `domain.Chapter` and a `domain.Policy`. The [project contract](examples/approval/aiv.toml) fixes both types even if the body stops reading their fields. Two copies of the same approver ID count once. The result is a Boolean. A final `~p` makes the caller return `Nil`. [Sigils](examples/sigils/src/main.aivl) shows a typed error and an optional trace without the payload.

```sh
./bin/aivk describe main.allowed examples/approval --signature
./bin/aivk run examples/approval
AIV_TRACE=1 ./bin/aivk run examples/sigils
```

The first program prints `allowed`. The second prints `rejected` and emits one JSON event on stderr. Trace sites include the operation and its byte offset in this revision. A project must explicitly authorize tracing.

## Return a domain error

Run `./bin/aivk run examples/errors`. The [username rule](examples/errors/src/main.aivl) returns `Result(String, domain.SignupError)`. Both `~e(domain.Missing)` and `Error(domain.Missing)` construct that failure value. A structured case can include named fields. The caller must handle each variant when matching without a catch-all. A discarded intermediate Result raises T004. Use `./bin/aivk teach --payload` for a minimal example. When a project fails its check, `./bin/aivk repair PROJECT` lists each diagnostic with its contract and [any prechecked edit](docs/research/reference.md#repair-a-failing-project).

## Find a function by type

Run these in the repository after [building the Kit](#build-and-run).

```sh
./bin/aivk discover reserve.main examples/booking --from next.items --to Bool
./bin/aivk discover main.route bench/discovery/project --args crate --to Int
./bin/aivk teach --print --trace --failure
```

The first command returns `valid(List(domain.Item))->Bool`. The second shows five measurements. A compatible type cannot tell you which measurement implements your requirement.

## Try one scoped change

```sh
./bin/aivk teach narrative/publish.run examples/intent
./bin/aivk focus narrative/publish.run examples/intent
echo 'chapters.commit(request)' | ./bin/aivk fill narrative/publish.run examples/intent
./bin/aivk run examples/stream
```

`teach` returns the signature, constraints and relevant direct calls. Add `--reference` for the full import reference. `focus` returns the function and its permissions. `fill` checks a replacement body without changing the source. The last command runs ten assertions about retries and rejected operations. New projects select edition 4. Set `--edition` to 1, 2 or 3 for older console templates. Existing manifests without an edition keep edition 1.

For a team, issue one `aivk ticket` per operation from the same project. Keep the revision and policy with the controller. Send only the product request and the ticket's Markdown to each author. Use `aivk compose` to validate all responses in memory. The [working example](bench/team/README.md) checks two edits in the same file plus a third in another module, then tests the returned program against an independent model.

For an existing Gleam package in the [supported subset](docs/research/language.md), add a policy in `aiv.toml`, then run `aivk check-gleam .` before `gleam build --target erlang`. Gleam still compiles the original files.

## Generate a decision

After running `just build`, preview the [visibility rule](examples/decisions/visibility.toml) with separately supplied [invariants](examples/decisions/invariants.toml).

```sh
bin/aivk decide examples/decisions/visibility.toml --invariants examples/decisions/invariants.toml
```

The Kit generates ordinary Aiv and checks the packaged rule on all twelve inputs. The [decision guide](docs/research/reference.md#generate-a-finite-decision) covers approval, generation and changing one existing operation without writing its body.

## Review a product rule before implementation

Try these after [building the Kit](#build-and-run). They need no database.

```sh
bin/aivk advise examples/review --strict
bin/aivk advise --explain ID02
bin/aivk derive examples/review --change "Require 3 approvals."
bin/aivk inspect examples/review --json
```

Compare the [product choices](examples/review/product.toml) with the [unsafe example](examples/review/unsafe.toml). The advisor checks declared choices. The preview shows the decision that changes with two reviewers. Follow the [decision workflow](docs/research/advice.md) to generate a service and check it against an approved revision. Use `aivk reading` to [compare several readings of one request](docs/research/ideas.md#read-a-request-before-implementing-it) before any code enters a project. Use `aivk check-rule` to [run a rule against cases that somebody other than its author wrote](docs/research/records.md#check-the-rule-with-independent-cases).

The [document service](docs/research/access.md) checks an operator-issued credential and [activated grants](docs/research/access.md#activate-a-directory). Fresh gated ledgers deny all requests until the operator activates a directory. [Single-use votes](docs/research/protocol.md) constrain what a function can do with a proposal. [Delivery](docs/research/dispatch.md) records opaque local inbox items. All three are opt-in experiments. A project can also call an approved external HTTPS service through an [outbound declaration](docs/research/outbound.md), where an unknown outcome has its own type.

## Try a transaction

After [building the Kit](#build-and-run), send one request and the current stock to the compiled [reservation rule](examples/reservation/src/main.aivl).

```sh
printf '%s\n' '{"intent":{"action":"reserve","quantity":3},"state":{"enabled":true,"available":2}}' | ./bin/aivk run examples/reservation
```

The program returns `{"reject":"short"}`. Running the rule alone never changes a database. The [typed entry](examples/booking/src/reserve.aivl) adds durable storage when launched with the PostgreSQL host.

## Try a web service

The local preview keeps HTTP on loopback. Configure [HTTPS](docs/research/transport.md) for an explicit network binding. Collection discovery requires [separate approval](docs/research/collection.md). Each service has one resource family and operator-managed identities. Choose fixed keys or [private records created by the owner](docs/research/owned.md).

To let the service allocate keys and enforce deadlines, create [project tasks](docs/research/records.md) with `aivk new app --records` and run `aivk dev app`. The [Aiv rules](examples/records/src/project.aivl) decide who can edit or approve. The generated service handles retries and atomic batches on one PostgreSQL primary. It can [limit the sum of a stored field](docs/research/records.md#count-records-or-units). Run `aivk inspect app --web` to discover the request types and any inferred conditions on the caller.

Use the [Linux Kit](docs/research/linux.md) to build on Linux, or use the [source checkout](#build-and-run). The [bundle command](docs/research/bundle.md) produces a single service executable for a compatible OTP installation. Its dependencies are built into the archive. The application needs PostgreSQL and operator credentials.

Install the [build tools](#build-and-run), start Docker and run these commands from the repository root.

```sh
just kit
bin/aivk new workshop --web
bin/aivk prepare workshop
bin/aivk dev workshop
```

The [starter](docs/research/starter.md) contains a typed task service, a domain module and an access contract. The Kit compiles the service, creates a disposable PostgreSQL 19 database, audits its policy and starts the listener. It prints a JSON line with the record URL and two private curl configuration paths. Follow the [request examples](docs/research/starter.md). **Ctrl-C removes the database and credentials.** Use this mode only for disposable data.

After [installing the toolchain](#build-and-run), start Docker and check that `jq`, `curl` and `openssl` are on your path. Run `just tasks` to create a disposable PostgreSQL 19 database and serve the [task tracker](examples/tasks/) on loopback. Copy the printed commands into another terminal. Compare the owner and member responses, then calculate a delivery estimate. Ctrl-C removes the service and its temporary data.

Run `just tasks-check` for the automated version. For a new service, `bin/aivk teach --service --encryption` shows the [two-module form](docs/research/web.md#start-with-two-modules). Run `just stock-check` to exercise the [inventory API](bench/web/stock-d/) and an earlier repaired version. The [web guide](docs/research/web.md) covers routes, typed errors, access, recovery and limits. Export the API locally with `bin/aivk inspect examples/tasks --web` after building.

### Choose the scope of a change

Use [one revision](docs/research/related.md) if a rule needs the whole project. Use [independent documents](docs/research/documents.md) when each document can be checked in isolation. Both examples support [shared editing](docs/research/collaboration.md). Run `bin/aivk dev examples/narrative` or `bin/aivk dev examples/documents` on disposable data.

[Document pages](docs/research/indexes.md) authenticate IDs and revisions without loading each indexed body. [Split an aggregate](docs/research/repartition.md) with the application stopped and PostgreSQL online and roll back before accepting new writes. A fresh service can [distribute projects across PostgreSQL servers](docs/research/shards.md). Run `just shards-check` for a two-server exercise and see the [benchmark results](docs/research/evidence.md#document-pages-and-placement).

For a separate database host, use its DNS name in the PostgreSQL URL and give the Kit and each instance an absolute path to the CA bundle via `AIV_PG_CA_FILE`. See [network deployment](docs/research/transport.md) and run `just remote-check` to test reconnection on a disposable network.

For [online moves](docs/research/rebalance.md), add `rebalance = true` alongside `shards` before deploying a fresh document service. Run `bin/aivk rebalance workshop --postgres studio --watch-seconds 30` with its service credentials. This balances project counts across the declared primaries. Keep backups and a recovery plan for each primary.

## Serve Aiv UI from the same HTTPS listener

Run `just editor` to try the [server-rendered editor](docs/research/ssr.md). To start your own copy, run `bin/aivk new notebook --ui` and `just editor notebook`. Its [Aiv view](examples/editor/src/screen.aivl) imports `aiv/ui` for a title, multiline text, stage selector, progress meter and expandable help. Open two separate browser profiles with the owner and editor credentials to try [shared edits](docs/research/ssr.md). One Aiv process tree serves the page, stylesheet, forms and JSON API. The service uses OTP 29 and PostgreSQL. The Kit compiles the live decisions from Aiv and serves the browser module with the page. Committed changes and shared cursors appear without navigation. Turn on autosave per tab to save after a pause in typing. A disconnected writer can recover a draft in the same authenticated tab. With browser scripting disabled the server-rendered forms still work. Run `just live-check` for a [two-browser acceptance trial](bench/live/README.md). The local launcher also uses Docker, jq, OpenSSL and curl. Run `just editor-check` for the live tests.

## Run a PostgreSQL service

The [booking example](examples/booking/src/reserve.aivl) takes a key, a proposed reservation and an optional previous reservation. Its [types](examples/booking/src/domain.aivl) define the wire format. Aiv checks each vote and the runtime persists only the exact proposed record. The generated service manages its own [PostgreSQL connection pool](packages/server/postgres.hrl) on OTP. Use a dedicated local test database. HTTP clients are trusted and unauthenticated.

Every transaction project needs a [storage contract](examples/booking/aiv.toml). The compiler accepts `aes-256-gcm` and `chacha20-poly1305`. It rejects missing settings and plaintext. A console program has no storage requirement.

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SECRET"

[postgres]
role = "aiv_booking"
```

As a deployment owner in a fresh PostgreSQL 19 database, create the service role in psql with `CREATE ROLE aiv_booking LOGIN NOINHERIT` and set a password with `\password aiv_booking`. Configure SCRAM-SHA-256 and use a password of 1–1,024 printable ASCII bytes for the [embedded client](docs/research/transport.md#connect-to-a-postgresql-host). Keep the account separate from the owner. Never grant it CREATE, role memberships or access to other application schemas.

Supply the referenced secret as **32 random bytes encoded in 64 hexadecimal digits** from a private secret store. Keep a recoverable copy outside the database. For a throwaway test only, use `export AIV_SECRET="$(openssl rand -hex 32)"` once. Losing that value loses the history. No secret goes into aiv.toml, source control or command arguments.

Use separate URLs in the form `postgresql://user:password@127.0.0.1:port/database` without options. Provide `AIV_ADMIN_DATABASE_URL` to the deployer and `AIV_DATABASE_URL` to the service. Run these commands from the repository root.

```sh
just kit
./bin/aivk deploy examples/booking --postgres reservations --dry-run
# Inject the key and deployment URL for the next command.
./bin/aivk deploy examples/booking --postgres reservations
unset AIV_ADMIN_DATABASE_URL
# Inject the service URL and the same key.
./bin/aivk audit examples/booking --postgres reservations --deep --json
./bin/aivk serve examples/booking --postgres reservations --port 9186
```

In another terminal, try the same POST twice. Both receipts have version 1. To read the saved reservation, POST `{"key":"r1"}`.

```sh
curl -sS -H 'Content-Type: application/json' http://127.0.0.1:9186/ -d '{"id":"hold","key":"r1","version":0,"value":{"stage":"Held","items":[{"sku":"x","units":3}]}}'
```

For a separate public read projection, use a different test database with its own provisioning credentials and run `./bin/aivk serve examples/notebook` and open `/api/books` on the printed loopback address. This adapter uses the Rust PostgreSQL driver and requires an explicit plaintext column list in [the manifest](examples/notebook/aiv.toml). Stop either service with Ctrl+C.

## Rotate keys or change the cipher

Back up and test recovery first. Stop the service and keep the previous manifest. Update `key_id`, `key_env` and optionally `cipher`. Supply both keys under distinct variable names and the deployment URL. Run `./bin/aivk migrate examples/booking --postgres reservations --from previous.toml`. This rewrites all revisions and receipts for one namespace under an exclusive lock in one transaction. Other namespaces and arbitrary tables stay untouched. For trusted dev.12 PostgreSQL histories use `--import-v1` instead of `--from`, with all old services stopped and their credentials retired.

Switch to the service URL and the new key alone. Run `audit --deep` before restarting. Retain the old key while backups require it. Read [recovery and limitations](docs/research/storage.md#changing-keys-and-algorithms) before using either migration command.

## Check a projection and a protected operation

These commands need no database or secrets.

```sh
./bin/aivk generate examples/entities
./bin/aivk check examples/privacy
./bin/aivk discover main.main examples/privacy --all
```

Read the [entity contract](examples/entities/infra/entities.aivl) beside `examples/entities/build/aiv_infra/schema.sql`. IDs and references are visible. `Exp` adds a plaintext column. Other fields are omitted from this projection. See [types and sizes](docs/research/storage.md#entity-projections).

The [email operation](examples/privacy/src/main.aivl) can return a bound reply or deny access. It cannot print, trace or extract the address. Running it requires a dedicated encrypted history, a read-only login and a private identity file. Follow [the protected read setup](docs/research/storage.md#reproduce-a-protected-read). It runs over a local pipe. The [ordinary HTTP service](#run-a-postgresql-service) still trusts its clients.

## Call a Gleam or Elixir package

The optional [package example](examples/external/src/main.aivl) calls Decimal and the Gleam standard library. Build the Kit first. For source installation, add Gleam, Elixir, curl and tar to PATH.

```sh
bin/aivk prepare examples/external
bin/aivk inspect examples/external --json
bin/aivk run examples/external
```

Expect `STRASSE 0.3 cba`. The [external package guide](docs/research/external.md) describes the two pins, three functions, the required `External` grant and the `strict`, `warn` and `skip` policies. Strict builds query Hex by default. All policies keep Aiv type, effect and artifact checks. This version supports these imports in edition 4 console programs only.

## Run a native transition

The [inventory example](examples/transfer) moves units between three balances. Run the application on BEAM, then build just its pure transition with Clang and C++23. The output path must be new.

```sh
./bin/aivk run examples/transfer
./bin/aivc teach inventory.step examples/transfer
./bin/aivc build inventory.step examples/transfer -o bin/inventory
echo '10 0 0 9 2 1 4 9' | ./bin/inventory
```

The result `6 4 0 10 9 0` means six units free, four held, none sent, revision 10, previous revision 9 and status zero. Native execution rejects overflowing signed 64-bit arithmetic. Each line is a separate input. The host owns storage and concurrent updates. To build just the transition compiler, use `cargo build --locked --release -p aiv-transition` and run `target/release/aivc`.

## Install only the required components

From the [multi-project workspace](docs/research/workspace.md), run `just kit-for examples/hello /tmp/aiv-hello-kit` with a fresh destination. Run `/tmp/aiv-hello-kit/bin/aivk run examples/hello`. For a service, replace the example with `examples/tasks` and choose another new directory. The checked plan selects the executable and optional packages.

[Build the Kit](#build-and-run) once with `just kit`. For Linux you can also [export the executable and notices](docs/research/linux.md#export-the-kit-without-the-image) for a compatible host with OTP. Keep `aivk` in a trusted directory. Projects can live elsewhere. `aivk prepare PROJECT --plan` lists the optional components needed by the checked program. `aivk prepare PROJECT` installs missing components next to the executable and verifies existing ones. Simple console programs and PostgreSQL services need no optional packages. The [server Kit](packages/postgres/README.md) includes the Aiv PostgreSQL client. The [component guide](docs/research/external.md#prepare-a-project) covers tool requirements, advisory checks and reuse.

## Compiler layout

The [Aiv core](compiler/README.md) is maintained here. The [parser](compiler/core/src/parse.rs), [type checker](compiler/core/src/type_.rs) and [code generator](backends/beam/src/lib.rs) can evolve together. The Kit reads project policy, checks effects and builds the application. Both use a single release version.

| Monorepo component | Responsibility |
| --- | --- |
| [Kit](tools/cli/src/main.rs), [frontend](compiler/frontend/) and [compiler core](compiler/core/Cargo.toml) | Check contracts, lower equations and resolve calls |
| [BEAM backend](backends/beam/) and [runtime](runtime/beam/) | Generate Erlang and run workers on OTP |
| [Core](packages/core/), [collections](packages/collections/) and [JSON](packages/json/) | Supply the standard modules and codecs |
| [Transition compiler](compiler/transition/Cargo.toml) | Shared checked plans and the optional `aivc` CLI |
| [Server](packages/server/) and [HTTP](packages/http/) | Generate typed routes, implement the HTTP listener and own transactions |
| [PostgreSQL](packages/postgres/README.md) | Provide the Kit's administrative client and the embedded service client |
| [BEAM adapters](packages/adapters/) | Install reviewed libraries for explicit console imports |
| [Linux packaging](packaging/linux/Dockerfile) | Build the Kit, server or complete toolchain image |

The server profile includes the Rust PostgreSQL client and service templates. The console profile omits these dependencies. Only explicit adapter imports require extra packages. See [Linux targets](docs/research/linux.md#choose-an-image) for container builds.

## Inspect and test

Use `bin/aivk evidence examples/review --profile soc2` for a [redacted project record](docs/research/evidence.md#collect-a-record). Add `--postgres chapters` to require live checks. Use [an exact change review](docs/research/reference.md#authorize-one-exact-change) to limit which Boolean decisions can change or `dispatch --status` to inspect work without delivering it.

For a guarded service, [check the identity file](docs/research/access.md#verify-the-local-directory) in the service environment with `bin/aivk audit examples/review --postgres chapters --active --json`. Add `--deep` to authenticate the retained history. See [what operators still need to verify](docs/research/evidence.md#evidence-for-a-service-operator).

- `./bin/aivk context narrative/publish examples/intent --types --json` includes the public types visible to a service.
- `./bin/aivk suggest examples/intent` checks a possible grouping repair in memory. A valid program returns no edits.
- `AIV_TRACE=1 ./bin/aivk run examples/intent` writes conditional operations to standard error without draft text.
- `just acceptance` checks [document votes and readers](docs/research/advice.md), in-memory publication decisions and [queue priority](bench/priority/README.md) with local OTP and cached crates. The fixtures are public.
- `just decision-check` needs `jq` and `shasum`. It replays [two gallery edits](bench/decisions/README.md), including the exact input missed by one submission and the correction. No model or database is required.
- `just offline` runs the compiler and Kit suites that need no sockets using cached dependencies. `just cold-check` replays the saved Luna and Astra programs with Aiv and OTP.
- `just test` checks the book and runs the workspace tests. Set `AIV_TEST_DATABASE_URL` for a disposable database or let Docker start a temporary PostgreSQL 19 container. `just bench-check` also needs Go and stock Gleam.
- `just guard-check` runs the [string decision comparison](docs/research/evidence.md#literal-emission-and-string-guards) with six deliberately incorrect programs. See the [limits of each measurement](docs/research/evidence.md#which-objectives-have-evidence).
- `just records-bench` exercises the 10,000-record upgrade. `just records-contention` compares eight clients writing to one or eight projects. Both create isolated PostgreSQL clusters. See [measurements](docs/research/evidence.md#project-contention).
- `just observe` runs four [public document cases](bench/observer/README.md) on a fresh PostgreSQL 19 cluster with Docker. It compares responses, private traces, encrypted rows and retries. The same runner accepts a precommitted package and revealed cases.
- `just vote-host` compares Aiv and stock Gleam decisions in [otherwise identical service packages](bench/vote_host/README.md). It exercises the vote directly without a database.

Use `just postgres-grants-bench` to time authorized reads and disable the active directory with two servers on a disposable cluster. Use `just postgres-restore` to rehearse recovery with an encrypted logical backup in a temporary PostgreSQL 19 cluster. This exercise needs Docker, Bash, openssl and jq. See the [performance procedure](bench/README.md) to compare the algorithms and the previous release.

The published trials include incorrect first drafts and the code that checked them. They support testing the contracts further. We have no evidence yet of a general token or performance advantage over Gleam.

Read the [syntax and command reference](docs/research/reference.md), explore the [roadmap](docs/research/roadmap.md) or open the [product book](docs/research/README.md). Run `just docs` to generate `docs/research/Aiv.html` from the checkout. Use `just chapters` to list topics and `just chapter changelog 0.3.0-dev.6` for this development build. The repository tracks the sources and digest. Standalone HTML downloads accompany [published previews](https://github.com/adnumaro/aivlang/releases).

## Acknowledgments

The compiler core started from Gleam. The [core notes](compiler/README.md) record the exact revision, the retained Apache 2.0 licence and what Aiv changed. Services run on Erlang/OTP and store their data in PostgreSQL.

## Experiments

These two targets are experiments.

### Build a client

[Aiv UI](packages/ui/INSTALL.md) is a standalone Edition 4 source package. Run `bash packages/ui/install.sh PROJECT` in a checkout to install the library offline. The console and server Kits can check the model on OTP.

Run `just kit-for examples/savia /tmp/aiv-savia-kit javascript` to [prepare a browser client](docs/research/workspace.md#build-a-browser-client) in a fresh Kit directory. For local development, run `just javascript-kit` to build a separate Kit with the optional [JavaScript backend](backends/javascript/README.md). Compile a client with `bin/javascript/aivk build PROJECT --target javascript`. For the [Prisma browser demo](docs/research/ui.md#try-prisma), `just ui` builds this Kit and packages the pages with Node and npm.

### Build for Linux ARM64

The experimental [freestanding target](docs/research/arm64.md) emits a static ARM64 executable for a subset of Edition 4. Use `just kit-for examples/arm64 /tmp/aiv-arm64-kit` for a fresh installation with notices, or `just native-kit` for a local compiler in `bin/native/`. Run `bin/native/aivk build examples/arm64 --target aarch64-linux --freestanding`. [Run Qwen2.5 in Aiv](examples/qwen/README.md) to try the BF16 and FP32 instructions. Reserve the raw `Machine` grant for trusted system code.

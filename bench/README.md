# Reproduce the language trials

This directory keeps the result, the README and the data of each trial. The sources of the old trials left the tree, because the Kit no longer reads their syntax. Links to a removed file go to its tag.

## Replay an old trial

Check out a tag in a directory of its own and use the Kit of that tag.

```sh
git worktree add ../aiv-dev3 v0.3.0-dev.3
cd ../aiv-dev3
just build
just bench-check
just cold-check
```

- Tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench) holds the trials since dev.12. Its recipes are `bench-check`, `cold-check`, `chain-check`, `decision-check`, `parcels-check`, `stock-check`, `readings-check` and `revision-check`. `bench-check` needs stock Gleam and Go.
- Tag [v0.3.0-dev.38](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.38/bench) retains the browser and graphics trials, the shared editor and the version of the call-counting trial that exercised two graphical programs.
- Tag [v0.2.0-dev.11](https://github.com/adnumaro/aivlang/tree/v0.2.0-dev.11/bench) holds the trials through dev.11 and their Python scripts. Run `just bench-check` there with uv, Gleam, Go, Elixir and Clang.

The trial of [nine authors and three outside services](outside-services/README.md) used the Kits of v0.3.0-dev.12 and v0.3.0-dev.3. Its record holds the task, the protocol and the measures, and no program to replay.

A replay runs saved answers. It makes no model call and is not a new trial. Review a saved program before you run it. The scripts use temporary directories but provide no sandbox.

## Run a check of this tree

| Question | Command |
|---|---|
| Do two decisions in the current syntax match independent references? | `just cold-check`, see [the checker](cold/oracle/README.md) |
| Can a fresh ticket preserve an obsolete decision? | `cargo test --locked --offline --test priority -- --nocapture`, see [queue priority](priority/README.md) |
| Do Aiv, Erlang, Elixir and Gleam share values on one VM? | `just beam-check`, see [shared values](beam/README.md) |
| Does a stock Gleam predicate give the same votes? | `just vote-host`, see [one replaced vote](vote_host/README.md) |
| Does a guarded service refuse, retry and store as declared? | `just observe`, see [the observer](observer/README.md) |
| What does an HTTP request to PostgreSQL cost? | `just postgres-bench` with a dedicated database |
| How many statements does each guarded request send, with the people in a file or in the database? | `bash bench/grants/run.sh` starts its own disposable database |
| How long does another key take with a million roles in the database? | `bash bench/keys/run.sh` starts its own disposable database |
| Does a parser read the page that a value of `aiv/html` describes, and how long does it take to write one? | `node bench/html/check.mjs` and `sh bench/html/time.sh`, see [the scripts](html/README.md) |

`just --list` shows the other checks, such as the ones for ARM64 and Qwen.

## Document storage on PostgreSQL 19

Use Docker, the local toolchain, `curl`, `jq` and `openssl`. Run these tasks serially from the repository root. Each launches its own disposable databases. Keep real service credentials out of the environment.

| Question | Command | What it checks |
|---|---|---|
| What does the listing index save? | `just pages-bench` | 101 large HTTP writes and seven reads per page size, including ordered IDs and the last cursor |
| Can we return to the original aggregate? | `just cutover-bench` | Interrupted copy, safe retry, 458 target rows, verified rollback |
| Are all project operations colocated? | `just shards-check` | Placement, credentials, failures, edits, concurrent membership, events and rotation |
| Can a replica substitute for an owner? | `just standby-check` | Real streaming standby, matching history and refusal of service, audit and evidence |
| Which distribution helps eight writers? | `just shards-bench` | Single, balanced and concentrated routing, followed by restarts, retries and audits |
| Can a handoff resume? | `just moves-check` | Kill the worker connection either side of release, replay receipts, check rooms and reject corrupt history |
| What happens under sustained traffic? | `just moves-bench west` then `just moves-bench east` | Two listeners, eight writers, eight readers, live balancing, a hard stop, restart and full receipt replay |

The [dev.29 observations](postgres/dev29.json) retain the first pair and the reverse order on the final build. For the methodology, time windows and interpretation see [online moves](../docs/research/evidence.md#online-project-moves). Use a separate machine or reserve CPU and I/O before making any throughput comparison.

For the [paired comparison](../docs/research/evidence.md#document-pages-and-placement), install a trusted dev.27 Kit in a separate directory with its matching driver. Run `AIVK=/absolute/path/to/old/bin/aivk sh bench/postgres/pages.sh` and `sh bench/postgres/pages.sh` against the same checkout. Repeat in reverse order. Time each request at the HTTP client. The page script includes document creation and excludes the initial project setup from the write sample.

## Reproduce field and identity measurements

Run `cargo test --locked --test visibility_tokens -- --nocapture` for the spelling comparison. Point psql at a disposable UTF-8 PostgreSQL 19 database and run `psql -X -qAt -v ON_ERROR_STOP=1 -f bench/postgres/types.sql`. All tables are temporary and the transaction rolls back. Compare [the captured sizes](postgres/types.json). Random indexes can occupy a different number of pages on each run.

For a protected read use the same local setup as below and run `just postgres-privacy-bench`. One process alternates a self read with a valid second user's denied request, checking each response. This includes the pipe, identity file and host. Only self reads reach PostgreSQL. There is no HTTP transport in this measurement.

## Reproduce the encrypted storage trial

Use a fresh loopback PostgreSQL 19 cluster with no application data. Supply its bootstrap URL in `AIV_TEST_DATABASE_URL`. The tests create restricted logins and isolated schemas. The old service creates public tables. Only the historical dev.12 service needs its matching external driver. Prepare that checkout and load its driver environment before running the comparison. Keep the benchmark process isolated from other workloads.

```sh
base=$(mktemp -d)
git archive 5f25510 | tar -xf - -C "$base"
# Prepare the historical checkout as described in its README before continuing.
out=$(mktemp -d)
sh bench/postgres/compare.sh "$base" "$out/combined"
node bench/postgres/record.mjs "$out/combined" combined
just postgres-frame-bench
just postgres-migration-bench
```

The [runner](postgres/compare.sh) exercises all six permutations of dev.12, AES and ChaCha. Each arm checks its replies and the final row count. The [recorder](postgres/record.mjs) validates the cells before computing the median across all six rounds. Inspect [the full series](postgres/combined.json) and [three final migration runs and the earlier series](postgres/migration.json). Run the migration measurement three times to reproduce that sample. The [frame measurement](postgres/frame.escript) needs only OTP and compares an in-memory round trip using the production frame functions. Take the median of the middle two sorted times for each arm across the six [recorded orders](postgres/frame.json). Timings include CLI startup and verification.

To reproduce the earlier multi-query read design, apply `git apply -p0 bench/postgres/separate.patch` in a disposable copy of this revision. Repeat with a fresh result directory and use `separate` as the recorder label. The [earlier series](postgres/separate.json) included background work. Treat comparisons across series as exploratory. Each series has its own plaintext control.

Use `just records-contention` to compare weighted creates sharing one project with the same clients writing to eight projects. Set `AIV_TEST_RECORD_KIT` to an absolute path for each trusted release. Run the same command with each executable in both orders. See the [procedure](../docs/research/evidence.md#project-contention) and [measured windows](postgres/dev33.json). The first release comparison ran during other local tests and its shared-project result changed direction after those tests ended.

Use `just postgres-restore` for the [logical restore exercise](postgres/restore.sh). It needs Docker, Bash, openssl and jq. It starts a separate PostgreSQL 19 container, uses disposable keys, streams the dump into a second database and checks missing, wrong and correct keys. This keeps the original and restored databases on the same cluster with the same roles.

## Results through dev.11

Read [the findings](../docs/research/benchmarks.md) or open the [interactive guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.11/Aiv.html) at `#benchmarks`.

- [Fresh authors](onboarding/README.md) compare exact prompt and correction packets. [Team composition](team/README.md) checks three authors against one project revision.
- [Topic selection and effort](topics/README.md) tests two programs with Luna and Astra. The [earlier low-effort study](luna/README.md) records the first five instruction profiles.
- [Nominal inputs](inputs/README.md) and [indented matches](layout/README.md) report twelve single-attempt Luna xhigh edits without lessons. [Six edits without a lesson](sigils/README.md) test prediction, printing, error handling and preservation of an authorized trace.
- [Edition replay](edition/README.md) runs seven known first drafts against both parser modes of dev.4. It measures the upper bound on past repairs.
- [Contention](contention.json) and [equal instructions](equivalence.json) keep the results of two trials of 0.2.0-dev.3. [contention.escript](contention.escript) loads the modules of a built program and measures callers that share one chapter or have one each. [opcodes.escript](opcodes.escript) compares the BEAM instructions of the modules `fee` and `ledger` from Aiv and from Gleam. The programs that started both are in [0.2.0-dev.11](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/contention.py).
- [Transfer replay](transfers/README.md) checks a request and its extension. [Native execution](native/README.md) times the two native strategies alongside the original six submissions and identical rules on BEAM.
- [Differential tests](native_validation/README.md) include overflow, output aliasing and a standalone executable. [Generated programs](counterexamples/README.md) compare the two C++ emitters with BEAM and a separate model. [Ordered streams](native_stream/README.md) check replies and final state under shared-key workloads.
- [Typed infrastructure](rooms/README.md) compares three first drafts of one local service. See [contract generation](../docs/research/infra.md).
- The [dev.4](runs/dev4/), [dev.6](runs/dev6/) and [dev.7](runs/dev7/) reports repeat the same workloads. [Auditing saved runs](runs/README.md) explains their checks.

The baseline used Apple M1 Pro, macOS 27.2.1, Rust 1.100.1, Go 1.27.5, Gleam 1.19.2, Apple Clang 21.0.0, Elixir 1.20.5, Erlang/OTP 29 (ERTS 17.0.6) and Aiv 0.2.0-dev.3. See [the recorded machine and samples](results.json).

## What was held constant

- [Two tasks](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/base.md) went to one fresh agent per language. Each received the same requirements and a language-specific file and signature card. Agents could read the assigned files and save code, with no tests, compiler, examples or internet. A separate agent implemented the [reference](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/oracle.py) from the brief. The original submitter received only a diagnostic or failing input for repairs and then [a change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/change.md). [The plan](plan.json) includes the feedback. The driver supplies state and validates every returned field.
- [Two additional first drafts](repeats.json) per language test repeatability, without repair or change. Some source hashes repeat. They are separate sessions under one model configuration, not independent samples of different AI systems.
- [The application](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/brief.md) used a fresh author for each language and a separate [reference author](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/workflow/oracle.py). The runner covers every event, including past receipts, revocation and cycles. See [saved attempts](workflow/results.json), [feedback](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/feedback.json), [scaling and compiler swaps](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/speed.md) and [the dictionary rerun](workflow/indexed.json). The latter gives three new agents per language [the same library](../packages/collections/dict.gleam) through [Aiv](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/aiv-dict.txt) or [Gleam](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/gleam-dict.txt). All six passed without feedback.
- Submissions and oracles were separated by instructions in one shared workspace. The reference was separate from the candidates but used the same model family. The tests are public now. A new measurement of model reliability needs fresh hidden cases and enforced isolation. The trials replay actual files, not a model's internal process. Provider model identifiers, hidden reasoning, cache hits, sampling seeds and billing totals were unavailable. Counted source uses `o200k_base` with tiktoken 0.14.0, including comments and whitespace. The prompts and signature cards are counted separately.
- [Mutation controls](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/mutations.py) use a separate credit operation. [The call-site study](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/scale.py) tests a compatible API change. [The contention trial](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/contention.py) uses Erlang processes exercising the actual Aiv runtime. [The equivalence study](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/equivalence.py) compares instructions and reruns the rejected drafts using a tool designed afterwards. The post-trial repairs do not change the first-pass scores.

The two microbenchmarks preload 2,048 inputs, repeat them 4,096 times and check a checksum outside the timed interval. Each cell has one warmup followed by nine samples in a process. These are submitted implementations plus their callers, data movement and checksum work. Native code can inline calls. BEAM uses dynamic dispatch and tuples. Build and launch timings include different harness work. Native drivers compile during the build while escript drivers compile at startup. [The application trial](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/workflow/speed.py) measures complete in-memory batches and separately checks every observation. Neither harness estimates real service throughput.

## Service trials in dev.4 and dev.6

- [New submissions](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/agents/plan.json) consist of twelve fresh first drafts across two languages and two library conditions. The [policy comparison](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/agents/overlay.py) compiles unchanged Gleam files, checks a separate policy and tests eight controlled changes.
- [Stock reservation](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/durable/HOST.md) uses three new submissions, including one body reused across both languages. A separate [oracle](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/durable/oracle.py) supplies the expected chronology. The runner compares state, receipts and traces and tests interruption and contention.
- The [authorization replay](https://github.com/adnumaro/aivlang/blob/v0.2.0-dev.11/bench/service/access/replay.py) rebuilds three first drafts and compares them with the saved counts. The [service chapter](../docs/research/service.md) documents how the filtered card was constructed and the limits of this comparison. The [paired design](service/paired/README.md) runs one decision interface across three implementations.

Read [the decision and limits](../docs/research/delivery.md). The authors and reference writers received separate instructions in a common workspace. Public cases serve as regression tests. No provider billing data was available. The six-language, native and reservation runs do not implement a production backend.

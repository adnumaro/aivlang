# Reproduce the language trials

Use `just bench-check` for the active discovery, absence and sigil trials. Run `just postgres-bench` against a dedicated PostgreSQL database for HTTP measurements. See [current protocols and limits](../docs/research/current.md).

Run `cargo test --locked --offline --test priority -- --nocapture` for the [queue revision](priority/README.md). It exercises scoped edits, a second Aiv program with independent decisions and a separate check on the unchanged entry point.

The unreleased compiler isolates application modules on BEAM. The direct BEAM probes understand earlier archives and the new names. Historical results retain their original driver hashes. The corresponding earlier sources are available in the [dev.15 tree](https://github.com/adnumaro/aivlang/tree/f1490e09212bc77daf05c5c391ce61ef75bf513c/bench). The strict instruction comparison includes the module name, so a name change alone can invalidate equality.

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

## Archive through dev.11

Retired scripts are available only in the history.

Read [the findings](../docs/research/benchmarks.md) or open the [interactive guide](https://github.com/adnumaro/aivlang/releases/download/v0.2.0-dev.11/Aiv.html) at `#benchmarks`. [Nominal inputs](inputs/README.md) and [indented matches](layout/README.md) report twelve single-attempt Luna xhigh edits without lessons. Run `just aiv-check` to replay them. The source files include rejected submissions. Run the checked-in drivers from the repository root. Review new submissions before executing them. The scripts use temporary directories but provide no sandbox for untrusted code.

## Current preview

[Six edits without a lesson](sigils/README.md) test prediction, printing, error handling and preservation of an authorized trace. Run `uv run bench/sigils/replay.py --check`.

[Topic selection and effort](topics/README.md) tests two programs with Luna and Astra. The [earlier low-effort study](luna/README.md) records the first five instruction profiles.

`just bench-check` includes the following trials. Use the same tool versions and flags when comparing a new result with the archived timings. The interactive guide contains separate chapters for [agent instruction](../docs/research/teaching.md) and [native compilation](../docs/research/native.md).

- [Fresh authors](onboarding/README.md) compare exact prompt and correction packets. [Team composition](team/README.md) checks three authors against one project revision.
- [Transfer replay](transfers/README.md) checks a request and its extension. [Native execution](native/README.md) times the two native strategies alongside the original six submissions and identical rules on BEAM.
- [Differential tests](native_validation/README.md) include overflow, output aliasing and a standalone executable. [Generated programs](counterexamples/README.md) compare the two C++ emitters with BEAM and a separate model. [Ordered streams](native_stream/README.md) check replies and final state under shared-key workloads.

The native tests use Clang with C++23 and UndefinedBehaviorSanitizer. Keep the results of `just bench-run OUTPUT` in a fresh directory until the inputs and observations have been reviewed.

## Environment

In addition to the [compiler prerequisites](../README.md), put Gleam, Go, Elixir, rustc and clang++ with C++23 on PATH. The baseline used Apple M1 Pro, macOS 27.2.1, Rust 1.100.1, Go 1.27.5, Gleam 1.19.2, Apple Clang 21.0.0, Elixir 1.20.5, Erlang/OTP 29 (ERTS 17.0.6) and Aiv 0.2.0-dev.3. See [the recorded machine and samples](results.json). Compiler builds are locked. uv manages Python and tiktoken. The first run may download packages and tokenizer data. Model access is unnecessary.

```sh
just build
just core-test
just test
just pilot
just intent-cost
just bench-check
just bench-run /tmp/aiv-fresh-run
```

`bench-check` recompiles the saved attempts, runs cases, races and timed inputs, and checks the saved evidence. Expected compiler failures can appear on standard error. It does not demand identical wall times. `bench-run` creates a new directory for twelve reports including the shared workflow and service comparisons, refusing to replace an existing directory. With mise and both tool versions installed, `mise exec go@1.27.5 elixir@1.20.5-otp-29 -- just bench-check` selects those versions for one command. Use a quiet host, compare raw samples and repeat on other hardware.

## What was held constant

- [Two tasks](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/base.md) went to one fresh agent per language. Each received the same requirements and a language-specific file and signature card. Agents could read the assigned files and save code, with no tests, compiler, examples or internet. A separate agent implemented the [reference](oracle.py) from the brief. The original submitter received only a diagnostic or failing input for repairs and then [a change](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/prompts/change.md). [The plan](plan.json) includes the feedback. The driver supplies state and validates every returned field.
- [Two additional first drafts](repeats.json) per language test repeatability, without repair or change. Some source hashes repeat. They are separate sessions under one model configuration, not independent samples of different AI systems.
- [The application](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/brief.md) used a fresh author for each language and a separate [reference author](workflow/oracle.py). The runner covers every event, including past receipts, revocation and cycles. See [saved attempts](workflow/results.json), [feedback](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/feedback.json), [scaling and compiler swaps](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/speed.md) and [the dictionary rerun](workflow/indexed.json). The latter gives three new agents per language [the same library](../packages/collections/dict.gleam) through [Aiv](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/aiv-dict.txt) or [Gleam](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/workflow/gleam-dict.txt). All six passed without feedback.
- Submissions and oracles were separated by instructions in one shared workspace. The reference was separate from the candidates but used the same model family. The tests are public now. A new measurement of model reliability needs fresh hidden cases and enforced isolation. The trials replay actual files, not a model's internal process. Provider model identifiers, hidden reasoning, cache hits, sampling seeds and billing totals were unavailable. Counted source uses `o200k_base` with tiktoken 0.14.0, including comments and whitespace. The prompts and signature cards are counted separately.
- [Mutation controls](mutations.py) use a separate credit operation. [The call-site study](scale.py) tests a compatible API change. [The contention trial](contention.py) uses Erlang processes exercising the actual Aiv runtime. [The equivalence study](equivalence.py) compares instructions and reruns the rejected drafts using a tool designed afterwards. The post-trial repairs do not change the first-pass scores.

The two microbenchmarks preload 2,048 inputs, repeat them 4,096 times and check a checksum outside the timed interval. Each cell has one warmup followed by nine samples in a process. These are submitted implementations plus their callers, data movement and checksum work. Native code can inline calls. BEAM uses dynamic dispatch and tuples. Build and launch timings include different harness work. Native drivers compile during the build while escript drivers compile at startup. [The application trial](workflow/speed.py) measures complete in-memory batches and separately checks every observation. Neither harness estimates real service throughput.

## Dev.4 follow-up

The same tool versions ran the [five new reports](runs/dev4/) with Aiv 0.2.0-dev.4. The following commands are included in `just bench-check`. They use reviewed public inputs. Set PATH to include the compiler toolchains and Gleam. The durable trial needs local SQLite support in Python, POSIX child processes and Erlang/OTP 29.

```sh
uv run bench/runs/check.py --check
uv run bench/edition/replay.py --check
uv run bench/agents/measure.py --check
uv run bench/agents/overlay.py --check
uv run bench/durable/trial.py --check
```

- [Rerun validation](runs/check.py) compares inputs, observed outcomes and tool versions to the baseline. It audits timing statistics without requiring equal elapsed time.
- [Edition replay](edition/README.md) runs seven known first drafts against both parser modes. It measures the upper bound on past repairs.
- [New submissions](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/agents/plan.json) consist of twelve fresh first drafts across two languages and two library conditions. [The runner](agents/measure.py) checks observations and both load shapes. [The policy comparison](agents/overlay.py) compiles unchanged Gleam files, checks a separate policy and tests eight controlled changes.
- [Stock reservation](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/durable/HOST.md) uses three new submissions, including one body reused across both languages. A separate [oracle](durable/oracle.py) supplies the expected chronology. [The runner](durable/trial.py) compares state, receipts and traces and tests interruption and contention. It intentionally exits disposable child processes. Each run uses local temporary databases.

Read [the decision and limits](../docs/research/delivery.md). The authors and reference writers received separate instructions in a common workspace. Public cases serve as regression tests. No provider billing data was available.

## Service trials in dev.6

The [rerun](runs/dev6/) includes all twelve reports. Audit it independently with `uv run bench/runs/check.py --check`. The follow-up [authorization replay](service/access/replay.py) is a separate command, `uv run bench/service/access/replay.py --check`. It rebuilds three new first drafts in temporary packages and compares them with the saved counts. The [service chapter](../docs/research/service.md) documents how the filtered card was constructed and the limits of this comparison.

Run `uv run bench/service/check.py` for two frozen first attempts. Run `python3 -B bench/service/recovery.py --check` to exercise the SQLite host, then `python3 -B bench/service/paired/run.py --check` for an identical pipe and decision interface across three implementations. See the [backend report](../docs/research/service.md) and [paired design](service/paired/README.md). These commands are part of `just bench-check`. Omitting `--check` on the latter two prints full timing reports. The tests use isolated temporary files on POSIX and send signals only to child processes they start.

The older onboarding and team replays retain the dev.5 prompts and count the original bytes. They restore the original version in compiler headings only. The team control independently recomputes both versioned source hashes, checks the live merge and compares the original envelope. The onboarding archive updates the hash of the replay script itself. Author requests, answers, retries and captured timings are unchanged.

## Typed infrastructure in dev.7

See [contract generation](../docs/research/infra.md). Reproduce the local service submissions with `uv run bench/rooms/replay.py --check`. The script starts local servers in temporary directories, inspects SQLite rows, changes the data and verifies each restart. The three recorded drafts came from separate author contexts and used the [same brief](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/rooms/brief.txt). Their language instructions and examples differed. No provider billing data is available.

The twelve [dev.7 reports](runs/dev7/) use the same workloads as dev.6. Use `just bench-run /path/to/new-directory` to capture a new run. Use `uv run bench/runs/check.py --check` to validate the recorded inputs, outcomes and statistics. The service and access replays normalize only the live Kit version in the archived teaching header. Test bodies and prompt records stay fixed. The six-language, native and reservation runs do not implement a production backend. The private service comparisons have separate fixtures and environments.

## Edition 3 and low-effort delivery

Run `just aiv-check` for the [paired Aiv programs](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/equations/results.json), the [earlier six drafts](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/drafts/results.json) and the [Luna study](luna/README.md). Python 3.13 via uv and a Go toolchain are required in addition to the Kit. The author study keeps three successive Aiv cards separate. One task, three contexts per arm, no measured billing. `just bench-check` also replays the archived workloads.

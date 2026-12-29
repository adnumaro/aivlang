# A backend that survives a lost reply

**The first application trial matched 779 HTTP responses. The hardest part was deciding which facts the host must preserve when an operation is interrupted.** Aiv now checks the decision boundary. A separate local runtime coordinates a database transaction. Neither the type checker nor the runtime can infer whether the product rule itself is right.

For the next iteration, see [generated infrastructure](infra.md). This chapter preserves the dev.6 baseline. The charts can also display the dev.7 rerun.

## What runs

A console still exports `main()`. Two opt-in [entry signatures](language.md) add persistent worker processes and a transaction vote. They use ordinary Aiv declarations. There is no new grammar. The type checker rejects a forged decision type, a grant to use a clock on a worker entry or an attempt to attach another amount to a commit. The entry must be pure through the entire checked call graph.

| Entry | Application returns | Trusted party |
|---|---|---|
| One JSON value | A JSON value, such as a filter plan | Host checks the plan against its registered operations and translates it into I/O |
| Two JSON values, intent and current facts | `Commit` or `Reject(String)` | Host checks the revision, applies the original write and stores a receipt |
| Console | The existing zero-argument result | Manifest grants, checked effects and existing built-ins |

The one-argument [worker](../../examples/worker/src/main.aivl) is appropriate for reads. The transaction [rule](../../examples/reservation/src/main.aivl) cannot return a new target or replacement data. Supplying `tx.Commit(j.num(42))` fails with T001. Changing an insufficient-stock branch to `tx.Commit` still type-checks. Keep independent business tests.

## Who owns the write

The [sixth architecture diagram](diagrams.md) follows the actual [POSIX host](../../runtime/aiv_service.py). Use a separate database or stable authenticated scope for each authority. A scope is an input supplied by the host. Aiv does not authenticate it.

1. Authenticate and authorize each invocation before submission, including a retry. Pin the deployment, allowed actions and database. Parse raw JSON with `decode` before converting to an application dictionary. Duplicate fields can otherwise disappear at the first decoder.
2. An existing receipt binds the request ID within the scope to the canonical JSON intent. Exact retries read the recorded result. A different intent with that ID fails. An ID is consumed only by a successful commit.
3. New work enters a local queue, begins an immediate SQLite transaction and repeats the receipt lookup. Processes arbitrate through SQLite. The host loads the revision and facts through a read-only hook. A stale revision fails before a vote.
4. The compiled worker sees the original intent and facts over a private pipe. Failure to obtain a valid vote rolls the transaction back. A rejected request creates no successful receipt.
5. The registered write hook receives the original input. The database mutation and receipt commit together. The optional observer receives only event name, outcome and elapsed nanoseconds after the writer is released.

The stock example uses WAL and FULL synchronization. A reader sees its snapshot while another connection commits. The host keeps one writer per database, even with multiple clients. It has a worker timeout and bounds the frame size at 1 MiB. The Erlang line reader checks size after reading a line. Keep the port private and enforce the input cap at the transport. A blank response indicates a failed frame. `null` is valid JSON. Unknown fields read back as null. Use `keys` to distinguish a missing field from an explicit null and `kind` before accepting a numeric string as a number.

**Trust boundary.** SQL hooks are trusted deployment code. The adapter blocks accidental transaction control, receipt-table writes and writes from the load hook. Python code can still misuse its privileges. One local transaction cannot commit an external message, charge a card or include a second database. There is no automatic failover, receipt expiry policy or proof against device loss.

## What the backend trial covered

A private service was reimplemented for this experiment. Its implementation and content stay outside the public compiler repository. The public evidence below consists of aggregate observations. Someone with only this repository can reproduce the generic trials further down the page.

| Check | Observation |
|---|---|
| Independent import | The candidate ran the approved content builder and validator and mapped the output to SQLite. No PHP server, database dump or recorded response is required by that path. |
| Public reads | 162 resource cases and 617 delivery cases agreed with the original on HTTP status, exact body bytes, decompressed hashes and selected headers. These included 77 cache hits, 31 missing resources and 13 validation failures. Transport details, dates and server identity were excluded. |
| Multilingual lookup | Three queries failed in the first 779-case pass. The worker had decoded UTF-8 twice. Reading raw bytes fixed all three. This is a repaired delivery. |
| Operator workflows | 56 paired searches across two languages matched ordered projections and counts. A local owner manages named read accounts. Tests cover login, logout, session revocation and separation from editing. There is no remote authentication or browser interface. |
| Private files | Five authenticated operations returned 1,681 byte-identical payloads from a trusted source tree. Three generated sounds had no file. This check compares bytes, excluding playback and the original HTTP layer. |
| Editor validation | Of 261 synthetic submissions, 239 strict decisions agreed. The remaining 22 were additional type refusals. An explicit translator for legacy input raised agreement to 261, including 80 accepted and 181 rejected. It outputs reviewable JSON and cannot submit the edit. The translator is optional. |
| Committed edits | The original models and the new ledger agreed at 27 checkpoints, including 21 committed edits, three stale rejections and three initial states. Each backend served 153 reads. The comparison checked decoded documents, visibility, invalidated links and conditional responses. The systems used their own revisions, timestamps and validators. |
| Simultaneous edits | 48 same-key requests produced one change and 47 replays. With 12 distinct request IDs for one revision, 11 writers were stale. An old receipt survived later revisions and re-import. |
| Crash and mixed traffic | The host was killed before and after commit. Reopening yielded either neither change nor receipt, or both. Eight readers completed 256 HTTP requests during 24 publications. |

Aiv selected queries, checked publication conditions, validated nested domain inputs and made access and delivery decisions. Python still supplied HTTP, SQLite, file access, resource projection, indexing and some domain-specific mapping. These measurements do not establish an Aiv-only backend or a language speedup over the original stack. The original used PHP and PostgreSQL in containers and the candidate used local Python, BEAM and SQLite. A future comparison must hold those factors fixed.

The six Aiv modules contain 10,652 source tokens. Four policies add 166. Host code and SQL account for 34,354. This makes the language and policies 23.9% of 45,172 application tokens. The shared runtime adds 4,297 separately. Counts use o200k_base per file, excluding the compiler, tests, imported content, prompts and repairs. A small decision layer can still require substantial integration code.

**The same backend also passed on checked Gleam.** The control changed six public declarations and nine grouping expressions, moved effect declarations into the policies and used the same host. Both versions matched 779 HTTP cases and passed 43 additional tests each. Both survived writer termination, retries, competing edits and reimport. The six rule modules also cost 10,652 tokens in Gleam. Four Gleam policies used 170 tokens and four package manifests another 80. The measured four-token difference in policy is insufficient to motivate separate syntax. This was a mechanical port of working rules. It did not measure independent authoring effort.

Fifteen HTTP operations ran three warmups and thirty timed samples each. The candidate had lower local median latency on all fifteen. For one list the medians were 5.26 and 56.08 ms. A separate mixed run had a read p95 of 17.61 ms. These timings include different databases and deployment environments on a shared machine. Use the matched controls for language decisions.

## Can an unfamiliar author implement a gate?

Two separate GPT-6.3 Astra Ultra sessions received the [same product requirement](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/service/brief.txt) and one generated instruction card each. They were instructed to use no other context and received no feedback before submission. The sessions were separate. An external sandbox did not enforce author isolation. Each answer was installed with `fill` and tested against an independent predicate.

| Message tokens with o200k_base | Original card | Short card |
|---|---:|---:|
| Product requirement | 122 | 122 |
| Compiler instructions | 483 | 343 |
| Submitted body | 212 | 225 |
| Sum of those three parts | 817 | 690 |
| Attempts to a passing body | 1 | 1 |

The shorter format prints the imported spelling and its inferred signature once. The second answer used 13 more tokens. The visible sum fell by 127 tokens in this pair. Neither account includes wrapper instructions, reasoning, tool calls, cached input or provider billing. Two submissions cannot estimate a population success rate. The [earlier trials](teaching.md) include controls without a full grammar lesson.

The [replay](../../bench/service/check.py) runs 3,920 decisions per answer. The original grid is biased toward invalid inputs, so 800 additional cases cover every valid order size at equality, one short, one extra and disabled. Each answer committed 411 times, refused 209 shortages and 220 disabled requests, and rejected 3,080 malformed combinations.

Three more fresh sessions received a separate [catalogue access task](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/service/access/brief.txt). Each got the same product text and one card. The [replay](../../bench/service/access/replay.py) checks strict JSON types, expiry boundaries, stale grants and operation names against an independent predicate. All three first answers passed 2,555 cases each, with 1,236 permits. The checker ran before the stock Gleam build. The experiment used fresh contexts in the same workspace and one model family. Authors were instructed to read only the supplied file. The reference cases were public after the trial.

| First answer | Requirement | Card | Body | Visible total |
|---|---:|---:|---:|---:|
| [Aiv](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/service/access/aiv-body.txt) | 134 | 315 | 352 | 801 |
| [Gleam with policy](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/service/access/gleam-body.txt) | 134 | 317 | 424 | 875 |
| [Aiv with selected signatures](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/service/access/selection-body.txt) | 134 | 197 | 334 | 665 |

For the third author the coordinator manually retained seven relevant JSON functions. The replay verifies that extraction against the compiler. Selection effort is excluded. It remains unknown whether the system can select a similarly useful subset without already knowing the solution. Across these two tasks, first-pass success shows that an unfamiliar author can use a small checked interface. It does not show that an agent can design and deliver this backend from a natural-language request in isolation.

## Reproduce the public trials

```sh
just build
uv run bench/service/check.py
uv run bench/service/access/replay.py --check
python3 -B bench/service/recovery.py --check
python3 -B bench/service/paired/run.py --check
```

The [fault suite](../../bench/service/recovery.py) inspects the actual stock, booking and receipt tables. It kills only disposable hosts and stops a worker to exercise timeout and replacement. It also checks a failed row insertion, an attempt to commit inside the adapter, an unauthorized receipt deletion and a failing observer. Separate ledgers race on the same database. The warm load measurement uses one shared ledger. Each write is followed by an exact retry.

The [matched control](../../bench/service/paired/README.md) runs 287 identical frames per implementation. Stock Gleam uses the same decision type and OTP support. Both compilers reject a replacement commit payload. Aiv and Gleam with the policy checker reject an added print in the pure rule. Stock Gleam permits it. All three checks accept the wrong shortage rule. The [product decision](decisions.md) therefore keeps checked Gleam in the comparison. The next trial should charge for writing and changing the adapter as well as the rule.

## What the dev.6 rerun measured

The [pipe comparison](../../bench/runs/dev6/paired.json) delivered 8,212 decisions per second in Aiv, 8,664 in Gleam and 15,873 in Python. Fifteen batches of 256 requests included JSON processing and local pipes, with one request in flight. None touched a database. The result gives no evidence that choosing Aiv speeds up this path.

The [storage run](../../bench/runs/dev6/recovery.json) included 6,912 calls, half new writes and half exact retries, on the same host with one SQLite database. Values below are medians of three runs. The rate counts both calls. The latency columns show the 95th percentile within each run.

| Concurrent clients | Calls per second | Write p95 | Retry p95 |
|---|---:|---:|---:|
| 1 | 474 | 4.22 ms | 1.03 ms |
| 8 | 2,320 | 10.89 ms | 0.61 ms |

After an interrupted write, the median time from observed process death to a retry reply was 158 ms before commit and 4.76 ms after commit. This includes independent table inspection and reopening. The first path must start a worker and decide again. The second can read the durable receipt.

The [separate native rerun](../../bench/runs/dev6/native.json) compared nine implementations on 9,900 correctness cases and a preloaded transfer loop. The numbers are millions of calls per second. Inspect the run selector in [native compilation](native.md) for all nine, including the compact generator and one additional BEAM implementation.

| Implementation | 1 worker | 4 workers | 8 workers |
|---|---:|---:|---:|
| Aiv native, checked integers | 165.66 | 640.41 | 689.10 |
| C++ | 178.12 | 612.98 | 672.65 |
| Rust | 160.82 | 661.00 | 941.49 |
| Go | 49.79 | 202.60 | 238.07 |
| Aiv application on BEAM | 18.58 | 73.45 | 108.91 |
| Gleam | 20.02 | 63.99 | 95.16 |
| Elixir | 18.15 | 66.44 | 88.56 |

The native compiler accepts only closed integer operations. The backend runs on BEAM. There was other development activity on this Apple M1 Pro. The crossovers between C++, Rust and native Aiv vary by worker count. Repeat on dedicated hardware before making a speed claim. In the [context trial](../../bench/runs/dev6/scale.json) adding 1,024 unrelated modules left the response at 226 bytes and raised median extraction time from 6.56 to 74.07 ms. Constant output size can hide a growing compiler cost.

## What broke during review

- Cancelling a request after writing its frame could leave its approval waiting for the next caller. The host now discards the pipe on cancellation. The regression interrupts a warm worker and then requests more than the available stock.
- A constraint using rollback could end the transaction inside a hook. A subsequent write could escape the receipt. The host now disables prepared statement reuse on writable connections and checks transaction state at SQL authorization. The regression catches the constraint and attempts the same write again.
- The private importer could retain half a schema after a process death. It now creates the schema under a single write lock. The test kills the first creator during table creation and races four replacements. A separate test checks that republishing an unchanged plan preserves the document, validator and manifest even when the intent serializer sorts its fields.

# Escapes

Each case here passed its author's tests and was then shown to be wrong by somebody else. The [review record](../../docs/research/escapes.md) explains the patterns and what Aiv could do about them. This directory keeps the smallest input that reproduces each case and the commit where it escaped.

The entries about graphical interfaces describe earlier checkouts. [v0.3.0-dev.38](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.38/bench/escapes) retains the interface examples and their checks.

All data is synthetic. No real provider, service or person appears.

## Replay

```sh
sh bench/escapes/replay.sh
```

The script replays every case that has an input here against one Kit and prints `closed`, `open` or `skipped` for each. Its first line names the Kit and the date of its file, because `bin/aivk` can be older than the sources. A case is closed when the Kit gives the answer in the last column of the table. It exits 1 while any case that the Kit can judge is open.

`AIVK` selects the Kit, so a branch can be judged before it merges:

```sh
AIVK=/path/to/branch/bin/aivk sh bench/escapes/replay.sh
```

Without a Kit the script says so and exits 2.

A Kit that lacks a command skips that group. On `fb584f8` every group but the last is skipped and the script prints `0 closed, 3 open, 4 groups skipped`. After the merge of the five branches, on `3723904`, it prints `18 closed, 12 open, 0 groups skipped`: K5, the six later inputs K6 and K7, O4 and T1. With the Changes step of `check-rule` it prints `25 closed, 5 open, 0 groups skipped`. With the outbound credential taken out of the environment, on `3ab4616`, it prints `26 closed, 5 open, 0 groups skipped`, with O5 open. With the program taken out of the dispatcher it prints `27 closed, 4 open, 0 groups skipped`. Each count is for the cases recorded at that moment. With the S and N cases below, a server Kit prints `39 closed, 4 open, 1 groups skipped`. With O11 it prints `40 closed, 4 open`, and `39 closed, 5 open` on `95fbd8b`. The open cases are K7 and T1.

N1 to N3, N5 to N11 and N13 to N19 need the native Kit and a cached Linux ARM64 image. `AIVK=bin/native/aivk` judges them and skips K5 to K7, which need the server Kit. So both Kits must run the script to judge every case. The server Kit prints `134 closed, 4 open, 1 groups skipped` and the native Kit `141 closed, 4 open, 2 groups skipped`. O5 and O11 need `aivk dispatch`, which the native Kit does not have. S19 counts as closed there, because the script replays one large file. The rest of S19 is open and not replayed. The open cases are K7 on the server Kit, N19 on the native Kit, and T1 three times on both. E1 to E8 need a Kit with the current syntax, G1 one with the functions for a list, and V1 to V10 one with `aivk check-private`. The counts of older Kits on this page were taken without them. Older native Kits leave these open, and N13 to N17 and N19 too:

| Kit | Open among N1 to N11 |
|---|---|
| `3c9445d` | N1, N2, N3, N5, N6, N7, N9, N10 |
| `c6eecb1` | N5, N6, N7, N9, N10 |
| `c8bda64` | N6, N7, N8, N10 |
| `9b00640` | N9, N10, N11 |
| `ba9c198` | N10, N11 |

N8 is closed on the first two, because they started a second container only after a stop. N9 is open there for the reason of N5, a full arena. It is closed on `c8bda64`, which started a container for each case. N11 is skipped on the first three for that reason. `9b00640` ran every case once and answers it with N008. That is no false agreement, but no finding either.

Until N5 was recorded the script did not skip K5 to K7 on the native Kit. It printed them as open, although that Kit had answered `X107` and judged nothing.

## Cases

"Escaped at" names the commit whose Kit accepted the input. "Then" is what that Kit printed. "Must print" is the answer a sound check gives.

| Id | Input | Command | Escaped at | Then | Must print |
|---|---|---|---|---|---|
| R1 | `repair/private_call` | `aivk repair` | `81a3967` | One repair of class `export` that writes `aiv.toml` | `decide` naming `modules.rules.exports` |
| R2 | `repair/opposite_name`, `repair/opposite_field` | `aivk repair` | `81a3967` | `min_votes` to `max_votes`, `minimum` to `maximum`, nothing remaining | `decide` |
| M1 | none, it needs a service. `tools/cli/tests/people_postgres/kinds.rs` repeats it | `PUT` of an editor | `103e5464` | The new value in a field that only the owner reads | A refusal |
| M2 | none, as M1 | A list of a member | `103e5464` | No record and the place of a next page | No next page |
| M3 | none, as M1 | `comment.public` of a hidden post | `103e5464` | No comment and a next page | No next page |
| M4 | none, a rule with `text.matches(next.slug, "[a-z0-9-]{1,80}")` | `aivk check` | `5c2876ee` | `OK`, and the rule accepts `No good` | A question about the missing `^` and `$`, because the count limits nothing |
| M5 | none, it needs a service with two databases. `tools/cli/tests/shards.rs` and `rebalance.rs` repeat it | `GET /projects/KEY` in JSON, with several databases | `2003c2c5` | 403 for everybody | The project |
| M6 | none, as M5 | The same without a token, for a title that everybody may read, where projects move | `2003c2c5` | 403 | The title |
| M7 | none, it needs a service. `tools/cli/tests/people_postgres/kinds.rs` asks for the reference | An order that shows `by: ctx.actor` to the staff, and one digest for each of twelve names | `983016a4` | The name of the customer | None of the twelve names |
| M8 | none, it needs a service. `tools/cli/tests/people_postgres/persons.rs` gives a used name to somebody else | `aivk people remove ana`, then `aivk people add ana` with the token of a new colleague | `4b70bad1` | The records of the first ana, and a request that they had sent as done already | A note that ana is there already, with what they have and `aivk people rename`. A name that is free again leads to nothing |
| H1 | none, it needs a service. `tools/cli/tests/people_postgres/keys.rs` asks `ps` | `aivk serve` and every other command that opens the records | `b01a28d6` | `ps` shows the root key | Nothing of the key |
| R3 | none, it needs two processes | `aivk repair --apply` | `81a3967` | 10 of 10 late edits erased, 25 of 25 concurrent pairs both `applied` | One writer wins, no edit lost |
| R4 | `repair/missing_import`, `repair/missing_qualifier` | `aivk repair` | `717cb63` | `casual` to `causal`, `contract` to `contact`, nothing remaining | `decide` naming the import or the qualified name |
| K1 | `rule/d_let` with `rule/nodenial.json` | `aivk check-rule` | `091cd19` | `ok: true` | K003 or K007 |
| K2 | `rule/r_gone` with `rule/wrap2.json`, `rule/r_time` with `rule/noedit.json`, both against `rule/base` | `aivk check-rule` | `091cd19` | `ok: true` | K003, K001 |
| K3 | `rule/d_grant` against `rule/d_noown` with `rule/nodenial.json` | `aivk check-rule` | `091cd19` | `same_as_baseline` | K005 naming `modules.app.grants` |
| K4 | `rule/own_gone` against `rule/own_copy` with `rule/own_gone_nocases.json`, `rule/cr_gone` against `rule/cr_base` with `rule/create_check_deleted.json` | `aivk check-rule` | `d5ee3bc` | `ok: true` beside `cases: 0` | K001 |
| K5 | `rule/extra_row`, `rule/extra_alternative` against `rule/own_copy` with `rule/own_honest.json` | `aivk check-rule` | `9193f32`, declared by its author as a limit | `ok: true` and `same_as_baseline` for a rule in which the title `admin` lets anyone rename a task | K005 or K007 naming the new condition |
| K6 | `rule/negated` with `rule/own_honest.json`, `rule/wanted_negated`, `rule/wanted_two_values`, `rule/wanted_strangers` with `rule/own_archived.json`, `rule/wanted_listed` with `rule/own_urgent.json`, all against `rule/own_copy` | `aivk check-rule` | `3723904`. `rule/negated` and `rule/wanted_negated` also passed unreleased versions of the K5 fix | `same_as_baseline` | K009 naming the new comparison or the undecided action |
| K7 | `rule/wanted_pair` against `rule/own_copy` with `rule/own_urgent.json` | `aivk check-rule` | The K5 fix, declared by its author as a limit | `changes_examined` for a rule in which the title `admin` with quota 7 lets anyone rename a task | K009 |
| D1 | `reading/strict.json`, `reading/loose.json` with `reading/request.toml` | `aivk reading compare` | `bf4973c` | One open decision for three separate points | Three decisions |
| D2 | `reading/o.toml`, `reading/o500_20.json`, `reading/o1000_20.json` | `aivk reading compare` | `bf4973c` | RD06, split the request | A comparison |
| D3 | `reading/dead.json` with `reading/request.toml` | `aivk reading check` | `bf4973c` | `ok: true` | RD07 |
| D4 | `reading/one.toml`, `reading/allow.json`, `reading/deny.json`, `reading/limit.json` | `aivk reading compare` | `3ddf666` | Two decisions for `allow` against `limit`, three for the equivalent `deny` | The same decisions for both |
| L1 | none, it needs a row that never returns | Server list | `6c8ceb3` | The page answers `{ui,503}` with no Next link | The slow row shows its key |
| O1 | none, see `examples/payments` at that commit | `aivk check` | `c79b88f` | `Error(_) -> failed(p)` compiles; the Kit has an `aivk pay` command | A type the wildcard cannot absorb, and no payment code in the Kit |
| O2 | `outcome/guard`, `outcome/tuple`, `outcome/one_path` | `aivk check` | `7933179` | `OK` | T005 |
| O3 | none, read from the code | `aivk dispatch` | `7933179` | A conclusion that still matches `on` is selected and sent again under a new ticket | The host refuses that conclusion |
| O4 | `planted/probe.erl` in place of a module of `outcome/base` | `aivk run`, `aivk dispatch` | `3723904`, declared by its author as a limit | The probe read the provider's credential with `os:getenv`. Inside the dispatcher it also saw both PostgreSQL connections | The probe finds no credential, key, address or connection |
| O11 | `queue/beside_effect` | `aivk check`, then `aivk dispatch` | `528dbfc` | `check` printed `OK`. `dispatch` printed Q501 for the whole queue and did not name the module with the effect | Both accept it. Without a database `dispatch` stops at Q502 |
| O12 | none, it needs PostgreSQL | `aivk dispatch` | `e302e40`. The code is older, the same lines are in `3723904` | A conclusion of 1 MiB ended every later pass with Q502, for all deliveries. A number of a million digits held one pass for 47 seconds | That delivery is `escalated`. The others are concluded in the same pass |
| O13 | none, it needs PostgreSQL | `aivk dispatch` | `3723904` to `efcf847`, found by the author | An answered call whose `settle` returned the record unchanged counted as `sent`. The record kept its waiting tag and nothing named it | `escalated`, with the record in the review |
| O14 | none, it needs PostgreSQL | `aivk dispatch --install` | `3723904` to `6d9c985`, named by the author as a risk | A new queue closed the decisions that still waited and forgot those that were `unknown`. It reported a number and no record | Q504 with each record, its state and what closes it |
| O15 | none, it needs PostgreSQL | `aivk dispatch` | up to `6d9c985`, found by measuring | Each scan had 60 seconds and one round trip for each decision. Behind 10,000 revisions on a busy machine the installation stopped with Q502. A pass that waited more than five seconds for the scan of another did too | Statements with many rows, ten minutes, and a wait that asks again |
| O16 | none, it needs PostgreSQL | `aivk dispatch` | `6d9c985`, found by an independent review | `sequence = 5` sent 40 requests for two decisions and had not stopped. A dispatcher that woke after its lease made `sequence = 8` send 118 | At most five for each decision. An answer to a withdrawn decision asks for nothing. A ticket has one conclusion |
| O17 | none, it needs a TLS provider | `aivk dispatch`, `aivk run` | `c1de84b` to `6d9c985`, found by an independent review | The test of the filter on a repeated credential passed without the filter, because the reply was wrong in another way too. A credential of digits reached the program as a number | Both tests fail without the filter. A number is compared too |
| O18 | none, it needs PostgreSQL | `aivk dispatch` | `286f72f` to `d75208c`, found by an independent review | A charge of 1200 was on its way when the person withdrew and decided 5000. Its answer settled the new decision. 5000 was never sent, the record said `Unknown` without a reference, and the review was empty | The first charge in the review with its reference, and a delivery of its own for 5000 |
| O19 | none, it needs PostgreSQL | `aivk dispatch --install --include-history` | `6649e49` to `d75208c`, found by an independent review | A delivery that an operator had closed was sent again, a second charge. With another dispatch key the installation did not notice either | It stays closed. Another key alone is refused |
| O20 | none, it needs PostgreSQL | `aivk dispatch --install` | `946d301`, found by an independent review | An operator closed a delivery. The next project had no call for its tag, and the one after that had it again. The delivery was sent a second time, and with a new dispatch key it was charged twice | It stays closed |
| O21 | none, it needs PostgreSQL | `aivk dispatch --cancel` | `946d301`, found by an independent review | The delivery was closed while its sender was still waiting. The provider charged, the record said `Draft`, and the review was empty | The delivery is back in the review with the number of the charge |
| O22 | none, it needs PostgreSQL | `aivk dispatch --install` during a pass | `6649e49` to `946d301`, found by an independent review that read the code | A pass that slept through the installation staged its tickets in the next queue | It stops with Q502 and stages nothing |
| O23 | none, it needs PostgreSQL. `AIV_PROMISES=103` on `946d301` | `aivk dispatch --install` | `6649e49` to `21b4956`, found by a test that makes up the order of events | A payment waits. The next project has no call for its tag and a new dispatch key, and the operator does not give the former key. The installation is accepted, and nobody is told that the payment will not be sent | Q504 naming the record as `removed` |
| O24 | none, it needs PostgreSQL | `aivk dispatch` | `21b4956` to `0f87123`, found by the same test. `AIV_PROMISES=102` on `21b4956` | A person sees an answer in the review and closes the delivery. The host that slept with the same answer brings it back | It stays closed |
| O25 | `queue/cases.md` | `aivk dispatch`, then `--cancel` and `--install` | `3723904` to `5657787`, found by an independent review | 64 dead calls and 10 charges with an unreadable reply. The review showed 2 of the charges and then none of the other 8. `--cancel` answered `cancelled: true` for each, and `--install` refused the same 8 again | Every charge in the review first, `more` for the rest, and no ticket named twice |
| O26 | `queue/cases.md` | `aivk dispatch` | `3723904` to `5657787`, found by the same review | The grants were disabled while a host had the answer in hand. Exit 0, `worker_failures: 1`, and nothing in any later review. The provider had charged | The answer in the review, or Q505 with the ticket and the answer |
| O27 | `queue/cases.md` | `aivk dispatch` | `286f72f` to `5657787`, found by the same review | A lookup settled the record with one charge, and the call named another one. Nothing said so | Both charges in the review until a person closes them |
| O28 | `queue/cases.md` | `aivk dispatch --install --include-history` | since `6649e49`, found by the same review | A declined payment was sent again by a new queue with a call for `Failed`. The book did not say it | The same, and the book says it |
| O29 | `queue/cases.md` | `aivk dispatch` | `e290ad6` to `5657787`, found by the same review | The review printed a reply that spells the credential with `\u0073`, in a repeated key and in a second JSON value | The size of the reply and no body |
| O30 | `queue/cases.md` | `aivk dispatch` | `946d301` to `5657787`, found by the same review | A new decision with the id of a conclusion of a closed delivery was cancelled, and nobody was told | It is sent once |
| O31 | `queue/cases.md` | `aivk dispatch`, killed after its report | since `e290ad6`, found by the same review | The answer counted as shown and nobody had seen it | The same. It is a limit, and the book names the moment |
| O32 | `queue/cases.md` | `aivk dispatch` on a busy machine | `3723904` to `4dc18bc`, found by measuring a child that starts slowly | The process of the program got no time to build the request. Three such passes, and the record said `Failed` and `not_sent`. Nobody had asked the provider | It stays `pending` with its three attempts |
| O33 | `queue/cases.md` | `aivk dispatch` on a busy machine, without a lookup | `4dc18bc`, found by the same measurement. Before it the answer was lost, see O26 | The provider had confirmed the charge, and the queue had kept that. The record stayed `Unknown` until a person acted | The next pass concludes from what was kept, and asks nobody |
| O34 | `queue/cases.md` | `aivk dispatch --install`, twice | `4dc18bc`, found by an independent review | A late host brought two charges to a queue that never knew their delivery. The review showed both, and the next installation erased them with exit 0 | Both go along until a person closes them |
| S1 | `samples/length.toml`, `samples/headers.toml`, `samples/framing.toml` over `outcome/base` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `the host decodes Unknown` |
| S2 | `samples/empty.toml`, `samples/commented.toml`, `samples/nocall.toml`. A file in the place of the folder is a case too. Two cases are not replayed since 0.3.0-dev.29, because the manifest no longer states a digest of the samples: a project without the folder, whose fields are now claims that `aivk check` names, and the refusal that printed the digest | `aivk check` | `fa408c2` | `OK`. `63342c1` refused, and its message gave the digest that clears it | N104 naming the file |
| S3 | `samples/dotted.toml` with `sku` at `item.sku`, `samples/nobody.toml`, `samples/nothing.toml`, `samples/null.toml` with `sku` at `item` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `request`. For `nothing.toml`, `compares nothing` |
| S4 | `samples/state.toml` over `outcome/base` | `aivk repair`, `aivk suggest` (no longer a command, so not replayed), `aivk evidence`, `aivk inspect --json` | `fa408c2` | `"ok":true` for a tree that `aivk check` refuses | N104 |
| S5 | `samples/optional.toml` with an optional `units` at `unit` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | `Claimed`, with `Order.units` |
| S6 | `samples/forged.toml` | `aivk inspect --samples` | `e861402` | Three replies for a file that has one | N104 without the name |
| S7 | `samples/good.toml`, and `samples/renamed.toml` with `state Status` in the types | `aivk inspect --samples` | `e861402` | The same listing for both | Two listings |
| S8 | `samples/answered.toml` | `aivk check` | `fa408c2` | `OK` without a word about the declared 409 | `OK` naming `shop.place 409` |
| S9 | `samples/state.toml` with `descrbe` for `describe` in `orders.aivl` | `aivk repair` | `e861402`. `fa408c2` offers the edit and does not report the sample | No repair, since N104 would remain | The repair, and N104 as what remains |
| S10 | `samples/good.toml` with the digest alone as `samples` in the manifest. Not replayed since 0.3.0-dev.29, because the manifest holds no contract | `aivk check`, `aivk inspect --samples` | `e861402` | The generic N101 from both | N104 saying what changed, and the listing |
| S11 | `samples/request_key.toml` | `aivk check` | `fa408c2` | N104 with a line that the file wrote, and with the value `secret-value` | N104 naming the field |
| S12 | `samples/length_text.toml` | `aivk check` | `63342c1` | N104 repeating the recorded `content-length` | N104 without it |
| S13 | `samples/unseen.toml`, whose text ends with U+3164 | `aivk inspect --samples` | `b430877` | The listing of `samples/good.toml` | A listing that shows `\u3164` |
| S14 | `samples/shop.toml` with a reply of 100,000 nested lists, over `outcome/base` | `aivk check` | `a00c04da`, and released in dev.3, dev.4 and dev.5 | More than 512 MB in the script that compares it, where the replay stops it. Without a limit it took 43 GB and filled the disk | `OK`, because the sample expects `Unknown` |
| S15 | Six replies of 40,000 numbers over `outcome/base`, and the Kit killed with signal 9 | `aivk check` | `fa408c2`, and released in dev.3, dev.4 and dev.5 | The script goes on without the Kit | It ends and leaves no result |
| S16 | A named pipe as `samples/shop.toml` | `aivk check` | `fa408c2`, and released in dev.3, dev.4 and dev.5 | No answer. The replay waits ten seconds | N104, `Expected a regular file` |
| S17 | Fifteen refusals of `place` over `outcome/base`, each an object of 60,000 keys beside `hint:Int?`, which no reply has | `aivk check` | `6cbac9a6` | `N104 · samples · … Record a smaller reply`, and no reply is too large | The same without that advice, or the field without a value |
| S18 | none, `docs/research/outbound.md` at that commit | The book | `6cbac9a6` | "A long reply is compared in any form" and "a flat reply of 1 MiB is listed" | The replies for which that is not true, with numbers |
| S19 | A sparse file of 200 MB as `samples/shop.toml` | `aivk check` | `fa408c2`, and released since dev.3 | The Kit reads all of it. One of 10 GB took 3 GB of memory in three seconds | N104, `more than 64 MiB`. Many files, or one that is hard to parse, still take gigabytes. The script does not replay that |
| N1 | `targets/alike.json` | `aivk check-targets` | `3c9445d`, declared by its author as a limit | `ok: true` for one tag `a","b` on OTP and two tags on ARM64 | N006 naming the case |
| N2 | `targets/mark.json` | `aivk check-targets` | `3c9445d`. A comment in the code said that this input ends as incomplete | `ok: true` for four cases, the third with different answers | N006 naming `differs` |
| N3 | `targets/plain.json` with a program named `docker` that exits 255 | `aivk check-targets` | `3c9445d` | N006 with the rule stopped on every case | N007 |
| N4 | none, see below | `aivk check-targets` | `3c9445d` | Two different invalid UTF-8 answers compare equal | A difference |
| O5 | none beyond `examples/payments`. The script lists the modules of the dispatcher's archive | `aivk dispatch` | `3ab4616`, whose chapter said that the dispatcher never loads the program | The archive held the whole program, and each vote ran the entry there. A planted entry sent its own charge with the real token | An archive with `aiv_entry` and `aiv_outbound` only |
| O6 | none, it needs PostgreSQL | `aivk dispatch` | `3ab4616` | A valid project with the entry and both operations in one module ended with Q502 after its charge was sent and concluded | The delivery is `sent` |
| O7 | `hostile.erl` in `tools/cli/tests/delivery` | `aivk dispatch` | `3ab4616` | One child read the request of another delivery. One replaced the file that every child starts from, and the next answer was forged | Neither has a file to reach |
| O8 | `hostile.erl` in `tools/cli/tests/delivery` | `aivk dispatch` | `3ab4616` | A named pipe as the answer blocked the dispatcher for good. An answer of 60 KB took 120 MB of its memory | No answer after five seconds or 2 MiB, and no compressed answer |
| O9 | none, read from the code | `aivk dispatch` | `3ab4616` | The lease ran 5 seconds past the call, and a conclusion could take 10. Another pass could call a delivery `unknown` while it was being settled. Nothing was sent twice | A lease that covers the call and one conclusion |
| O10 | none, it needs a busy machine | `aivk dispatch` | `3ab4616` | An operation that got no processor time for one second counted as one that never returns. After an exchange that meant `escalated` | A limit on work. Lost time is tried again |
| N5 | `targets/long.json` | `aivk check-targets` | `3c9445d`, still open on `c6eecb1` | N006 with the rule stopped on ARM64 for the third of three equal cases and for one long answer | `ok: true` |
| C1 | `approval`, sealed and not signed | `aivk build` | `cc2d327` | `Built`, and the file sends | U011 |
| C2 | `approval` with `table.toml` in `aiv.toml` in place of `contracts/` | `aivk build` | `cc2d327` | `Built`, and the file sends | A000, which names the form |
| C3 | `approval` for a loopback double, with another name in `secret_env` | `aivk run` | `cc2d327` | N103, which asks for that variable to send it | `not sent`, without asking |
| C4 | `filled`, whose recorded reply has a text that no type declares. Until 23 December 2026 it was `approval` without the word `claimed` in its shape. No file has that word now | `aivk evidence` | `cc2d327` | An evidence record | U005 |
| C5 | `approval` with `same_start/before.aivl`, signed, then `same_start/after.aivl` | `aivk contract seal --key` | `b9ed0458` | `none` | The changed file |
| C6 | `approval` with `forged.toml` as its sample | `aivk contract seal`, `aivk check` | `b9ed0458` | A line `Approved · shop · alice …` | No such line |
| C7 | `filled`, whose recorded reply chooses a form with `x`, a line break and `Approved · shop · alice …` | `aivk contract fill` | `b8d09dd` | That line at the margin | No such line |
| C8 | `approval` with another form copied to a file named `shop` in its root | `aivk form outbound/shop` | `94d19db7` | The values of that file | The values of the contract |
| C9 | `approval` with a second field `host` in its form | `aivk form outbound/shop host`, `aivk check` | `94d19db7` | `Now: host=localhost`, while the contract uses `pay.example.test` | U000 |
| C10 | `approval` with other details of `host` in its form | `aivk form outbound/shop host`, `aivk check` | `94d19db7` | `Details: An operator approved this place. …` | U000 |
| C11 | `pair`, signed, then the fields of `MoveInput` or of `Moved` in another order | `aivk contract seal --key` | `509778ed` | Two digests of the client | The old and the new order |
| C12 | `pair` with a form that lacks the last field of a call, or every field of the destination | `aivk check` | `509778ed` | A panic, exit 101 | U000 |
| C13 | `pair` with `Moved.id=id` in its form, or with `State.by=header x-state` | `aivk check`, `aivk form` | `509778ed` | `check` accepts the first, and `form` lists the second without a word | A refusal |
| C14 | `pair` with a sentence after the port in its seal, or with a type of 3,001 letters in its form | `aivk check` | `509778ed` | The sentence between the words of the Kit, and the whole name | The sentence in quotes or a refusal, and no name of that length |
| C15 | `pair` with seven values that `aivk check` refuses in the finished form, and a destination called `type` | `aivk form` | `509778ed` | It fills them | A refusal |
| C16 | `pair` with a second declaration of `Moved` or of `MoveInput` | `aivk check` | `509778ed` | It accepts both | A refusal |
| C17 | `pair`, whose reply has a field `told` and a state one record further in | `aivk form --use` | `509778ed` | One function twice, and no row for that state | Two names, and a row |
| C18 | `pair` with `LD_PRELOAD` or `DYLD_INSERT_LIBRARIES` in `secret_env` | `aivk form` | `509778ed` | It fills them | U003 |
| C19 | `pair`, whose form has a hard link outside the project | `aivk form` | `509778ed` | Both files change | The file outside stays |
| C20 | `pair` with a pipe in the place of its form or of its samples | `aivk form`, `aivk check` | `509778ed` | Nothing, for ever | An answer |
| C21 | `pair` with `test_loopback=true` and a host that is not `localhost` | `aivk check` | `509778ed` | It passes, and no call can leave | A refusal |
| C22 | `pair` with six more types of 32 fields, one inside the other | `aivk check` | `509778ed`, found by its author's random test | Nothing, for as long as anybody waited | An answer |
| C23 | `pair`, whose type for any other text calls that constructor `None` | `aivk check` | `40d65b5e` | N104 for a good reply. The host decodes it as `Unknown` | It passes |
| C24 | `pair` with 2,100 places of 64 keys, in three fills | `aivk form` | `40d65b5e` | Each fill exits 0. No command reads the form after that | The fill that crosses 1 MiB is refused |
| C25 | `pair` with one good and one wrong value in a fill | `aivk form` | `40d65b5e` | Exit 1, and the good value is in the form | The form as it was |
| C26 | `pair` with `key_env` in `aiv.toml` and the same name in `secret_env`. Not replayed any more, because `aiv.toml` names no variable with a key | `aivk form` | `40d65b5e` | It fills it, and `check` refuses the form | U003 |
| C27 | `pair` and 40 fills at the same time, each of another place | `aivk form` | `40d65b5e` | 40 times exit 0, and about 10 of the values | Each value that a fill with exit 0 gave |
| C28 | `pair` without its form, and `keep=none` | `aivk form` | `40d65b5e` | Exit 0 and no form | A form |
| C29 | `examples/gateway` and a line of its listing that ends in `· shown by charge.succeeded` | `aivk form` | `40d65b5e` | U003 | It changes nothing |
| A1 | `pair` with a second call, which sends nothing | `aivk form`, `aivk check` | `6e3d5f08`, released in dev.12 | `17 of 17 filled` and exit 0. U001 asks for a type and does not say that `lag.inputs=none` is an answer | `left: lag.inputs`, and U001 with that answer |
| A2 | `pair`, from another folder | `aivk form outbound/shop PROJECT` | `6e3d5f08`, released in dev.12 | U002, there is no field of that name | The listing |
| A3 | `pair` | `aivk form outbound/shop move.path`, `aivk teach --contract` | `6e3d5f08`, released in dev.12 | No word about `:`, `%` and `\|`, which the field refuses | Both name them |
| A4 | none | `aivk teach` | `6e3d5f08`, released since dev.8 | A list without `--syntax` | It is the first of the list |
| A5 | `syntax/paired` | `aivk check` | `6e3d5f08`, released since dev.8 | P007 with the place and the reason of row 11 and `Write let a = 3 \|> less twice`, which is row 2 | `OK`, because the Kit corrects these rows itself. Until 0.3.0-dev.17 `Write Ok(n) -> f"$n:d"`, the row of that reason |
| A6 | `examples/gateway`, whose replies come after its seal | `aivk check` | `6e3d5f08`, released in dev.12 | `Unsealed · gateway` beside a contract with which nothing is wrong | Nothing. `--json` lists the replies |
| A7 | none, `reference.md` and `language.md` at that commit | The book | `6e3d5f08`, released in dev.12 | An equation of an example as a result of a search, without a word that it is one, and "A new project uses edition 3" | Both say what holds |
| A8 | `pair` with a reply of 60 KB, made by the script | `aivk contract seal --key` | `6e3d5f08`, released in dev.12 | A review of 90 KB that prints the reply whole, with a text in it for the agent that approves | What the program reads of it, the digest, and that it is shortened |
| A9 | `pair` | `aivk form outbound/shop 'move.path=/v1/Report:Daily?of=a\|b'` | `6e3d5f08`, released in dev.12 | U003. The text had to become an input, and the contract then allows any text there | It is filled. `%3A` in the same place is refused |
| A10 | `pair` with a row for each constructor and a row `_` | `aivk check` | `6e3d5f08`, released in dev.12 | T007 with `Name each one that has no row of its own: .` | T007 that says which row goes |
| A11 | none | `aivk teach --contract` | `6e3d5f08`, released in dev.12 | No word about how to write a reply by hand | A line with `origin='written'` |
| A12 | none | `aivk teach --dict`, `aivk teach --text` | `6e3d5f08`, older | No such topic, and no `text.matches` in the other one | Both |
| W1 | none, it needs PostgreSQL and HTTPS. Rename the action of `examples/editor` from `save` to `send` | `aivk check`, then `aivk serve` | `a889c47`, older | `check` printed `OK`. Every load of the page answers 503 and `This page is temporarily unavailable`, and no log says why | A refusal that names the action |
| N6 | `shop/one.json` | `aivk check-targets` | `3c9445d`, still open on `c8bda64` | P003, an ambiguous qualifier, for a project that `aivk check` accepts | `ok: true` |
| N7 | `orders/many.json` | `aivk check-targets` | `3c9445d`, still open on `c8bda64` | N003, a stack frame too large, and nothing about the second case | N006 naming the second case, with a verdict for the first |
| N8 | `orders/two.json` with a program named `docker` that refuses its second start | `aivk check-targets` | `c8bda64` | N007 and nothing about the difference | N006 naming the difference |
| N9 | `targets/equal.json` with a program named `docker` that gives the container 1 MiB to write to | `aivk check-targets` | `9b00640` | N008 with twelve equal cases unfinished. Each one agrees alone | `ok: true` |
| N10 | `targets/plain.json` with a program named `docker` that sends Ctrl-C to the group of the Kit between creating the container and starting it | `aivk check-targets` | `ba9c198` | A container that never starts and stays | No container |
| N11 | `targets/twice.json` with a program named `docker` that lets the first run of a case print the answer of another case and end with 137 | `aivk check-targets` | `ba9c198` | `ok: true` and nothing about a second run | N006 with both answers in `two_runs` |
| N12 | none, see below | `aivk check-targets` | `ba9c198` | A write to a full disk on OTP is a stop of the rule with `badarg` | Unfinished, `failed write` |
| N13 | `patterns/lazy.json` | `aivk check-targets` | `3c9445d`, declared in the ARM64 chapter as a limit | N006 with `true` on OTP and `false` on ARM64 | A stop of the ARM64 program, or one answer |
| N14 | `patterns/named.json` | `aivk check-targets` | `3c9445d` | N006 with `false` on OTP and `true` on ARM64 | A stop of the ARM64 program, or one answer |
| N15 | `patterns/long.json` | `aivk check-targets` | `3c9445d` | N006 with `false` on OTP and `true` on ARM64 | `ok: true` |
| N16 | `numbers/float.json` | `aivk check-targets` | `3c9445d`, declared in the ARM64 chapter as a limit | N006 with `false` on OTP and `true` on ARM64 for all three | `ok: true` |
| N17 | `numbers/guard.json` | `aivk check-targets` | `3c9445d` | N006 with `false` on OTP and `true` on ARM64 | `ok: true` |
| N18 | `numbers/zeros.json` | `aivk check-targets` | `be4b7b1`, the fix for N16. Before it both targets said `false`, and OTP always had | N006 with `false` on OTP and `true` on ARM64 | `ok: true` for a rule that says `true` |
| N19 | `patterns/explodes.json` | `aivk check-targets` | `3c9445d`, still open | N006 with `false` on OTP and `true` on ARM64 | `ok: true`, or a stop of the ARM64 program. The answer of OTP stays |
| N20 | `patterns/slow.json` with 5 seconds of CPU for each process | `aivk check-rule` | `7b4d1867` to `ca993e4` | K006, no answer in that time. Without the limit, `ok: true` after 13 seconds of CPU | `ok: true` in that time |
| N21 | none, see below | `just targets-check` and three test files | `be4b7b1` and `009f922` | They passed without three lines of the ARM64 compiler | One of them fails without each line |
| N22 | `patterns/bracket.json` | `aivk check-rule` | `5451fce` | K004 with `false` for a text that fits | `ok: true` |
| N23 | `patterns/heap.json` | `aivk check-rule` | `474529d` to `ca993e4` | K006, because the rule stops with `internal_error` | `ok: true` for a case that says `false` |
| P1 | `outcome/base` with 60 blanks and a verdict in `entry` | `aivk check` | `ce0328c` | A005 with the blanks, so the verdict begins a line on 80 columns | A005 with a count of the blanks |
| P2 | `--x`, U+202E and `KO` as an argument | `aivk check` | `ce0328c` | The argument as it came | The argument with `\u202e` |
| P3 | `outcome/base` with `main is declared. OK · 2 modules · 5 outbound samples` as `entry` | `aivk check` | `ce0328c` | A005 with that text between its own words. Q501 and N105 did the same with the names of modules, through `outbound::refused`. A form takes no such name | A005 with the text in quotes |
| U1 | none here, `bench/ui/activation` | `just ui-chromium` | `75cfa72` to `7b4d186`, declared by its author as a limit | Tab and Enter activated `Covered` and `Masked`. The check printed it and passed | `Keyboard, 61 taps, covered and clipped controls and retained identity passed` |
| U2 | none here, `bench/ui/activation` | `just ui-chromium`, `just ui-native` | `75cfa72` to `7b4d186`, declared by its author as a limit | A click on the panel activated `Masked` | The same line, and `61 taps on Linux ARM64 drew the 12 expected states` |
| U3 | none here, `bench/ui/oracle` | `just ui-otp`, `bench/ui/reject.sh` | `7b4d186`, and `518c38c` with the fix for U1 and U2 | A press on the visible `Delete` activated a button with no fill and a blank text above it | `ui-ok`, and `Rejected invisible-button before output` |
| U4 | none here, `bench/ui/activation` | `just ui-chromium`, `just ui-native` | `38890f2`, `4c33dde` | A click on the visible `Low` activated `Shy`, whose text is under a panel, and `Far` activated `Gone`, whose text is outside the canvas | `Rejected covered-label` |
| U5 | none here, `bench/ui/activation/pixels` | `just ui-pixels` | `a5d1d12` | A click on the visible `Delete` activated `Go`, whose letters were under a panel or outside the canvas | `random views` and no line that names a view |
| U6 | none here, `bench/ui/activation/scenes` | `just ui-chromium`, `just ui-native` | `bab757b` | In scenes 20 to 27 a press on the visible button, or beside it, activated an invisible one | `61 taps in 20 scenes of the reviews passed`, and `61 taps on Linux ARM64` |
| U7 | none here, `bench/ui/activation/edges` and `bench/ui/frame/memory.sh` | `just ui-chromium`, `just ui-native`, `just ui-pixels` | `7cfeac49` | In a window 501 wide a pixel showed one button and activated the other. A finger near a thin button activated it. A dead button was not reported | `activated another control nowhere` |
| U8a | `ui/thin.aivl` | `bash bench/escapes/ui.sh` | `887b0657`, still open. Its author declared a smaller limit | `no pixel activates it and faults is silent` for a button of 4 x 40 units at a zoom of 90 % | A pixel that activates it, or a fault that lists it |
| U8b | `ui/panels.aivl` | `bash bench/escapes/ui.sh` | `887b0657`, still open | Status 139, no frame and no line | A frame, or a line that says why |
| U8c | none, see below | `just ui-chromium`, `just ui-pixels` | `887b0657`, still open | The checks pass without `slip`, `isPrimary`, `point = null`, `button.focus`, the `ratio` in `half` or the key comparison of `agrees` in `browser.mjs`, and without `thin` in `pack.mjs` | Each removal fails a check by name, or the line is gone |
| T1 | `result/one_path`, `result/in_tuple`, `result/in_guard` | `aivk check` | `fb584f8`, released Kit | `OK` | T004 |
| E1 | `syntax/constant` | `aivk check`, `aivk run` | `f23b6ecc`, unreleased | `OK`, then `admin` for the guest | P012 with a row that compares and a row that binds |
| E2 | `syntax/side_by_side` | `aivk check` | `f23b6ecc`, unreleased | P007 with `Write Shape = Round \| Paid \| Flat`, which makes `Paid` an alternative of `Shape` | P003 with both readings |
| E2 | `syntax/twice` | `aivk check` | `f23b6ecc`, unreleased | `OK`. The `Paid` of this module hides the one of `domain` | P008 naming both |
| E3 | `syntax/deadlock` | `aivk check` | `f23b6ecc`, unreleased | P010 with the annotation and H005 without it, so no program passes | `OK` |
| E4 | `syntax/swapped` | `aivk check`, `aivk repair` | `83a3b5aa`, unreleased | P008 with `Write Move(to, ..) -> to`, which reads the other field | P009 with a row for the names and one for the places, and no repair |
| E5 | `syntax/guarded` | `aivk check` | `83a3b5aa`, unreleased | `OK` | T008 |
| E6 | `syntax/piped` | `aivk check` | `83a3b5aa`, unreleased | `OK`, and the program never ends | T006 |
| E7 | `syntax/label`, with the row that P012 printed | `aivk check` | `83a3b5aa`, unreleased | T001, because a label counted as a name | `OK` |
| E8 | `syntax/dollar` | `aivk check` | `83a3b5aa`, unreleased | P007 with `f"total $n"` for an Int | P007 with `f"total $n:d"` |
| G1 | `lists/values.aivl` | `aivk run`, `aivk single` | `fd836c36`, unreleased | `Hello Lima of Lima` on Erlang/OTP | `Hello Ada of Lima` |
| G2 | none, see below | `aivk repartition` | `fd836c36`, unreleased | B002, because the packager looked for a module that is none | The program, which then asks for its database |
| V1 | `terms/book`, `terms/list.txt` | `just docs`, now `aivk check-private` | `474529d3` and every book before it | The book, with the name of a private project as the name of a source file | P428 naming the place, without the name |
| V2 | none here, `terms.rs` | `just docs`, `node pages/build.mjs` | `0d7ba142` | With `AIV_PRIVATE_TERMS=none` the summary of a searched book, and a site | `NOT SEARCHED`, and no site |
| V3 | none here, `terms.rs` | `just docs` | `0d7ba142` | `Possible credential in` and the path that holds the private name | P428 without the name |
| V4 | a repository with a linked worktree, made by the script | `aivk check-private` | `0d7ba142` | `OK` in one checkout for a list that lies in the other | P429 |
| V5 | none here, `push.rs` | The command for a push in `terms.md` | `0d7ba142` | `OK` for a commit that holds the name while the file on disk does not | `just push-check` refuses |
| V6 | `terms/generate` | `aivk generate` | `0d7ba142` | `"ok":true` for a project whose manifest holds the name | P428 naming `aiv.toml` |
| V7 | a list made by the script | `aivk check-private` | `0d7ba142` | `OK` for a list whose lines end with a bare carriage return | P429 |
| V8 | none here, `terms.rs` | `just docs` with a relative path of the list | `0d7ba142` | P429 after the first search had passed | The book |
| V9 | `terms/page` | `aivk check-private` | `0d7ba142` | `OK` for `Zor &amp; Blat` in a page | P428 |
| V10 | `terms/generate` | `aivk generate` | `0d7ba142` | P428 naming `build/manifest.json` | P428 naming `build/aiv_infra/manifest.json` |
| V11 | none, see below | `terms.rs` | `0d7ba142` | The tests pass without eight lines of the search | A test fails without each line |

The S cases state the digest of the approved file in the manifest when the Kit knows that key. `samples/good.toml` must pass first, or the group is skipped. On `fa408c2` the script prints `25 closed, 17 open, 0 groups skipped`. With the fix it prints `38 closed, 4 open`.

The C cases use one project whose contract names a place that does not exist, and no trusted key. On the Kit of `cc2d327` C1 to C4 escaped, C5 and C6 on that of `b9ed0458`, and C7 on that of `b8d09dd`. C5 makes a throwaway key. C2 was the last of them to be closed. The Kit of 0.3.0-dev.11 still accepts it.

C11 to C28 use `pair`, a contract whose call takes two inputs of one type. C29 uses the gateway example, because only a recorded reply gives a line that end. The script makes the forged forms from the form in that directory and computes the mark again, so a Kit with other words in its definition does not refuse them for the words. If a Kit writes a form or a seal that the script cannot forge, that case is skipped and not closed. C9 and C10 were files until 23 December 2026. They are made in the same way now, because a Kit with another definition refused those files for that alone.

On `509778ed` the server Kit prints `64 closed, 30 open, 2 groups skipped` and the native Kit `67 closed, 29 open, 2 groups skipped`, before C22, S14 and S15 were known. With the first part of the new structure they print `90 closed, 8 open, 2 groups skipped` and `93 closed, 7 open, 2 groups skipped`. C11 twice and the seal of C14 were open then. With the second part they print `93 closed, 5 open, 2 groups skipped` and `96 closed, 4 open, 2 groups skipped`, before C23 to C29 were known. With their fixes they print `100 closed, 5 open, 2 groups skipped` and `103 closed, 4 open, 2 groups skipped`. Each of the seven is open on `40d65b5e`. What is open is K7 on the server Kit, and P3 and T1 three times on both. With 0.3.0-dev.11 merged and C2 closed they print `123 closed, 5 open, 1 groups skipped` and `130 closed, 5 open, 2 groups skipped`. The native Kit has N19 open where the server Kit has K7. A destination in `aiv.toml` makes the Kit print a line of advice before its verdict, so the script leaves out lines that start with `Advisory` before it looks for `OK`.

A1 to A9 were found by the audited trial of 23 December 2026. Three fresh authors used 0.3.0-dev.12 for the same task, each with an approver of its own. They are no way past a check. The Kit misled the authors or told them too late, and each case cost failed attempts. A8 and A9 are what its approvers had to read, and a text that its authors could not write into a path. A10 to A12 were found on 24 December by three more authors, who used the same Kit outside this repository. The trial used real services. The inputs here are invented and name none of them.

S4 to S13 came later and are not in those numbers. On `e861402`, without S6 to S10, the server Kit prints `44 closed, 4 open, 1 groups skipped`. With them it prints `44 closed, 9 open, 1 groups skipped` there and `49 closed, 4 open, 1 groups skipped` with the fixes. With S11 to S13 it prints `49 closed, 8 open, 1 groups skipped` on `b430877` and `53 closed, 4 open, 1 groups skipped` with their fixes. The four are K7 and T1 three times. P1 to P3 came after that. With them the server Kit prints `53 closed, 7 open, 1 groups skipped` on `ce0328c` and `55 closed, 5 open, 1 groups skipped` with the fixes for P1 and P2. S4 replays four commands. The test `tools/cli/tests/verdicts.rs` covers every command of the Kit.

S14 to S16 came with their fix. On dev.5 the server Kit prints `55 closed, 10 open, 1 groups skipped` with them, and `58 closed, 7 open, 1 groups skipped` with the fix. The native Kit prints `67 closed, 7 open, 1 groups skipped`. S17 came with the review of that fix. With it the server Kit prints `58 closed, 8 open, 1 groups skipped` on `6cbac9a6` and `59 closed, 7 open, 1 groups skipped` with the corrected sentence, and the native Kit `68 closed, 7 open, 1 groups skipped`. The part of S19 that is replayed closes with the limit on the size of a file: `60 closed, 7 open, 1 groups skipped` and `69 closed, 7 open, 1 groups skipped`. For S14 and S15 a program named `escript` stands before the real one and ends it at 512 MB, so that an older Kit does not fill the machine. The other open cases are older than this: K7 or N19, N20, N22, P3 and T1 three times.

Cases K1 to K7 use the base and approved projects under `rule/`. The case files hold data only. K6 and K7 carry a wanted change with its own case, except `rule/negated`, so the input isolates the part that no case decides.

`bash bench/escapes/ui.sh` replays the open cases of the Aiv UI library on the tag above. It needs the JavaScript and ARM64 Kits, Chromium and Docker. On `887b0657` it prints `0 closed, 4 open`.

## What is missing

- R3, L1 and O3 have no input here. R3 and L1 depend on timing. O3 needs PostgreSQL and a local provider. The live test `a_conclusion_cannot_ask_for_a_second_send` in `tools/cli/tests/delivery_postgres.rs` covers it and counts the attempts that the provider saw.
- K5 did not escape its author, who reported it as a limit. It is here so that the limit replays.
- K6 and K7 did not escape either. The author of the K5 fix found them by attacking it before review. Two of the K6 inputs passed versions of that fix that were never committed. The other three were written with the last version. Only that version and `3723904` can be replayed.
- O4 is no checker escape. It stands in for one that nobody has found: a module that the compiler would never emit, linked where a generated module belongs. The script replays the console half. The half inside the dispatcher needs PostgreSQL. The live test `a_faulty_module_stops_the_pass_before_it_claims` and the offline tests `a_faulty_module_is_refused_before_it_loads` and `a_faulty_module_finds_nothing_that_the_dispatcher_holds` in `tools/cli/tests` cover it. The dispatcher refuses the module before it loads. The packager refuses a console program with it, with N105, and the script accepts that answer or a probe that found nothing. The tests `a_faulty_module_never_joins_a_console_program` and `a_module_reaches_only_what_the_kit_provides` cover it.
- N4 has no input here. No rule is known that prints invalid UTF-8. The unit test `two_different_invalid_bytes_are_two_answers` in `tools/cli/src/check_rule/targets.rs` holds such an output. An earlier form of it failed on the code of `3c9445d`.
- O6 to O10 have no input here. `tools/cli/tests/delivery.rs` replays O7, O8 and O10 without a network, by taking the check of the modules away. `an_entry_that_also_holds_the_operations_is_delivered` in `delivery_postgres.rs` covers O6. O9 has no test. It is the arithmetic of three constants. `a_conclusion_too_large_to_keep_ends_only_its_own_delivery`, `a_huge_number_ends_only_its_own_delivery` and `a_failure_inside_one_delivery_leaves_the_others_alone` in the same file cover O12.
- N12 has no input here. It needs a full disk. The unit test `a_failed_write_on_otp_is_not_a_stop_of_the_rule` in the same file closes the output of a case instead. It fails on the code of `ba9c198`. A disk image of 2 MB gave the same stack.
- N21 has no input here, because the Kit always answered right. What was missing were tests that notice when it stops. The row `held 5` of `bench/arm64/targets/floats.sh` and two rows in `tools/cli/tests/arm64.rs` fail without those lines.
- N1, N2 and N11 need two targets that answer differently. Since N16 was fixed their inputs get that from N19. They need another source if N19 is closed.
- The replay of N10 shows the first of its two causes. The second one, a container whose input falls silent, is a step of `bench/arm64/targets/check.sh`.
- G2 has no input here, because `aivk repartition` needs PostgreSQL to end. The unit test `the_program_builds_without_a_database` in `tools/cli/src/repartition.rs` builds its program and stops at the connection. It fails on the code of `fd836c36`.
- U8c has no input here. It is a list of lines to remove, and `bench/ui/activation/check.sh` is the place where a removed line must fail.
- U1 to U8 are not in `replay.sh`. It judges a Kit, and the UI library comes from the checkout. `just ui-otp`, `just ui-chromium`, `just ui-native` and `just ui-pixels` judge them. On the library of `7b4d186` the new checks stop at `Keyboard step 9 focus=Covered value=Covered` and at `Tap at 270,250 did not draw Flex`.
- V1 replays the search and not the publication. The original name is not kept here. The test `the_book_and_the_site_ask_the_kit` in `tools/cli/tests/terms.rs` plants an invented one in a copy of the checkout and runs both generators.
- V2, V3, V8 and V11 are tests in `tools/cli/tests/terms.rs` and have no input here. Three need Node and a copy of the checkout. V11 is a list of lines to remove. V7 also has a list that is a pipe. It has no replay, because the Kit of `0d7ba142` does not end.
- The sorting into patterns is one reviewer's judgement.

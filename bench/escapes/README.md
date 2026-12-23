# Escapes

Each case here passed its author's tests and was then shown to be wrong by somebody else. The [review record](../../docs/research/escapes.md) explains the patterns and what Aiv could do about them. This directory keeps the smallest input that reproduces each case and the commit where it escaped.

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

A Kit that lacks a command skips that group. On `fb584f8` every group but the last is skipped and the script prints `0 closed, 3 open, 4 groups skipped`. After the merge of the five branches, on `3723904`, it prints `18 closed, 12 open, 0 groups skipped`: K5, the six later inputs K6 and K7, O4 and T1. With the Changes step of `check-rule` it prints `25 closed, 5 open, 0 groups skipped`. With the outbound credential taken out of the environment it prints `26 closed, 4 open, 0 groups skipped`. The open cases are K7 and T1.

N1 to N3 and N5 to N11 need the native Kit and a cached Linux ARM64 image. `AIVK=bin/native/aivk` judges them and skips K5 to K7, which need the server Kit. So both Kits must run the script to judge every case. The server Kit prints `55 closed, 5 open, 1 groups skipped` and the native Kit `58 closed, 4 open, 1 groups skipped`. The open cases are K7 on the server Kit, and P3 and T1 three times on both. Older native Kits leave these open:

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
| S1 | `samples/length.toml`, `samples/headers.toml`, `samples/framing.toml` over `outcome/base` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `the host decodes Unknown` |
| S2 | `samples/good.toml` approved, then `samples/empty.toml`, `samples/commented.toml`, `samples/nocall.toml`, no file, or a file named `samples` | `aivk check` | `fa408c2` | `OK`. `63342c1` refused, and its message gave the digest that clears it | N104 naming the file or the directory, without that digest |
| S3 | `samples/dotted.toml` with `sku` at `item.sku`, `samples/nobody.toml`, `samples/nothing.toml`, `samples/null.toml` with `sku` at `item` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `request`. For `nothing.toml`, `compares nothing` |
| S4 | `samples/state.toml` over `outcome/base` | `aivk repair`, `aivk suggest`, `aivk evidence`, `aivk inspect --json` | `fa408c2` | `"ok":true` for a tree that `aivk check` refuses | N104 |
| S5 | `samples/optional.toml` with `units:Int?@unit` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `No recorded reply has a value at "unit"` |
| S6 | `samples/forged.toml` | `aivk inspect --samples` | `e861402` | Three replies for a file that has one | N104 without the name |
| S7 | `samples/good.toml`, and `samples/renamed.toml` with `state:Status` in the manifest | `aivk inspect --samples` | `e861402` | The same listing for both | Two listings |
| S8 | `samples/answered.toml` | `aivk check` | `fa408c2` | `OK` without a word about the declared 409 | `OK` naming `shop.place 409` |
| S9 | `samples/state.toml` with `descrbe` for `describe` in `orders.aivl` | `aivk repair` | `e861402`. `fa408c2` offers the edit and does not report the sample | No repair, since N104 would remain | The repair, and N104 as what remains |
| S10 | `samples/good.toml` with the digest alone as `samples` in the manifest | `aivk check`, `aivk inspect --samples` | `e861402` | The generic N101 from both | N104 saying what changed, and the listing |
| S11 | `samples/request_key.toml` | `aivk check` | `fa408c2` | N104 with a line that the file wrote, and with the value `secret-value` | N104 naming the field |
| S12 | `samples/length_text.toml` | `aivk check` | `63342c1` | N104 repeating the recorded `content-length` | N104 without it |
| S13 | `samples/unseen.toml`, whose text ends with U+3164 | `aivk inspect --samples` | `b430877` | The listing of `samples/good.toml` | A listing that shows `\u3164` |
| S14 | `samples/shop.toml` with a reply of 100,000 nested lists, over `outcome/base` | `aivk check` | `a00c04da`, and released in dev.3 and dev.4 | More than 512 MB in the script that compares it. Without a limit it took 43 GB and filled the disk | `OK`, because the sample expects `Unknown` |
| S15 | Six replies of 40,000 numbers over `outcome/base`, and the Kit killed with signal 9 | `aivk check` | `fa408c2`, and released in dev.3 and dev.4 | The script goes on without the Kit | It ends and leaves no result |
| N1 | `targets/alike.json` | `aivk check-targets` | `3c9445d`, declared by its author as a limit | `ok: true` for one tag `a","b` on OTP and two tags on ARM64 | N006 naming the case |
| N2 | `targets/mark.json` | `aivk check-targets` | `3c9445d`. A comment in the code said that this input ends as incomplete | `ok: true` for four cases, the third with different answers | N006 naming `differs` |
| N3 | `targets/plain.json` with a program named `docker` that exits 255 | `aivk check-targets` | `3c9445d` | N006 with the rule stopped on every case | N007 |
| N4 | none, see below | `aivk check-targets` | `3c9445d` | Two different invalid UTF-8 answers compare equal | A difference |
| N5 | `targets/long.json` | `aivk check-targets` | `3c9445d`, still open on `c6eecb1` | N006 with the rule stopped on ARM64 for the third of three equal cases and for one long answer | `ok: true` |
| C1 | `approval`, sealed and not signed | `aivk build` | `cc2d327` | `Built`, and the file sends | U011 |
| C2 | `approval` with `table.toml` in `aiv.toml` in place of `contracts/` | `aivk build` | `cc2d327` | `Built`, and the file sends | In edition 5, a refusal. Edition 4 keeps its meaning |
| C3 | `approval` for a loopback double, with another name in `secret_env` | `aivk run` | `cc2d327` | N103, which asks for that variable to send it | `not sent`, without asking |
| C4 | `filled`, whose recorded reply has a text that no type declares. Until 23 December 2026 it was `approval` without the word `claimed` in its shape. No file has that word now | `aivk evidence` | `cc2d327` | An evidence record | U005 |
| C5 | `approval` with `same_start/before.aivl`, signed, then `same_start/after.aivl` | `aivk contract seal --key` | `b9ed0458` | `none` | The changed file |
| C6 | `approval` with `forged.toml` as its sample | `aivk contract seal`, `aivk check` | `b9ed0458` | A line `Approved · shop · alice …` | No such line |
| C7 | `filled`, whose recorded reply chooses a form with `x`, a line break and `Approved · shop · alice …` | `aivk contract fill` | `b8d09dd` | That line at the margin | No such line |
| C8 | `approval` with another form copied to a file named `shop` in its root | `aivk form shop` | `94d19db7` | The values of that file | The values of the contract |
| C9 | `approval` with a second field `host` in its form | `aivk form shop host`, `aivk check` | `94d19db7` | `Now: host=localhost`, while the contract uses `pay.example.test` | U000 |
| C10 | `approval` with other details of `host` in its form | `aivk form shop host`, `aivk check` | `94d19db7` | `Details: An operator approved this place. …` | U000 |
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
| C26 | `pair` with `key_env` in `aiv.toml` and the same name in `secret_env` | `aivk form` | `40d65b5e` | It fills it, and `check` refuses the form | U003 |
| C27 | `pair` and 40 fills at the same time, each of another place | `aivk form` | `40d65b5e` | 40 times exit 0, and about 10 of the values | Each value that a fill with exit 0 gave |
| C28 | `pair` without its form, and `keep=none` | `aivk form` | `40d65b5e` | Exit 0 and no form | A form |
| C29 | `examples/gateway` and a line of its listing that ends in `· shown by charge.succeeded` | `aivk form` | `40d65b5e` | U003 | It changes nothing |
| N6 | `shop/one.json` | `aivk check-targets` | `3c9445d`, still open on `c8bda64` | P003, an ambiguous qualifier, for a project that `aivk check` accepts | `ok: true` |
| N7 | `orders/many.json` | `aivk check-targets` | `3c9445d`, still open on `c8bda64` | N003, a stack frame too large, and nothing about the second case | N006 naming the second case, with a verdict for the first |
| N8 | `orders/two.json` with a program named `docker` that refuses its second start | `aivk check-targets` | `c8bda64` | N007 and nothing about the difference | N006 naming the difference |
| N9 | `targets/equal.json` with a program named `docker` that gives the container 1 MiB to write to | `aivk check-targets` | `9b00640` | N008 with twelve equal cases unfinished. Each one agrees alone | `ok: true` |
| N10 | `targets/plain.json` with a program named `docker` that sends Ctrl-C to the group of the Kit between creating the container and starting it | `aivk check-targets` | `ba9c198` | A container that never starts and stays | No container |
| N11 | `targets/twice.json` with a program named `docker` that lets the first run of a case print the answer of another case and end with 137 | `aivk check-targets` | `ba9c198` | `ok: true` and nothing about a second run | N006 with both answers in `two_runs` |
| N12 | none, see below | `aivk check-targets` | `ba9c198` | A write to a full disk on OTP is a stop of the rule with `badarg` | Unfinished, `failed write` |
| P1 | `outcome/base` with 60 blanks and a verdict in `entry` | `aivk check` | `ce0328c` | A005 with the blanks, so the verdict begins a line on 80 columns | A005 with a count of the blanks |
| P2 | `--x`, U+202E and `KO` as an argument | `aivk check` | `ce0328c` | The argument as it came | The argument with `\u202e` |
| P3 | `outcome/base` with `main is declared. OK · 2 modules · 5 outbound samples` as `entry` | `aivk check` | `ce0328c`, still open | A005 with that text between its own words | A005 with the text in quotes |
| T1 | `result/one_path`, `result/in_tuple`, `result/in_guard` | `aivk check` | `fb584f8`, released Kit | `OK` | T004 |

The S cases state the digest of the approved file in the manifest when the Kit knows that key. `samples/good.toml` must pass first, or the group is skipped. On `fa408c2` the script prints `25 closed, 17 open, 0 groups skipped`. With the fix it prints `38 closed, 4 open`.

The C cases use one project whose contract names a place that does not exist, and no trusted key. On the Kit of `cc2d327` C1 to C4 escaped, C5 and C6 on that of `b9ed0458`, and C7 on that of `b8d09dd`. C5 makes a throwaway key. C2 escaped as an edition 4 project. The rule starts with edition 5, so the script judges an edition 5 copy and skips it on a Kit without that edition.

C11 to C28 use `pair`, a contract whose call takes two inputs of one type. C29 uses the gateway example, because only a recorded reply gives a line that end. The script makes the forged forms from the form in that directory and computes the mark again, so a Kit with other words in its definition does not refuse them for the words. If a Kit writes a form or a seal that the script cannot forge, that case is skipped and not closed. C9 and C10 were files until 23 December 2026. They are made in the same way now, because a Kit with another definition refused those files for that alone.

On `509778ed` the server Kit prints `64 closed, 30 open, 2 groups skipped` and the native Kit `67 closed, 29 open, 2 groups skipped`, before C22, S14 and S15 were known. With the first part of the new structure they print `90 closed, 8 open, 2 groups skipped` and `93 closed, 7 open, 2 groups skipped`. C11 twice and the seal of C14 were open then. With the second part they print `93 closed, 5 open, 2 groups skipped` and `96 closed, 4 open, 2 groups skipped`, before C23 to C29 were known. With their fixes they print `100 closed, 5 open, 2 groups skipped` and `103 closed, 4 open, 2 groups skipped`. Each of the seven is open on `40d65b5e`. What is open is K7 on the server Kit, and P3 and T1 three times on both.

S4 to S13 came later and are not in those numbers. On `e861402`, without S6 to S10, the server Kit prints `44 closed, 4 open, 1 groups skipped`. With them it prints `44 closed, 9 open, 1 groups skipped` there and `49 closed, 4 open, 1 groups skipped` with the fixes. With S11 to S13 it prints `49 closed, 8 open, 1 groups skipped` on `b430877` and `53 closed, 4 open, 1 groups skipped` with their fixes. The four are K7 and T1 three times. P1 to P3 came after that. With them the server Kit prints `53 closed, 7 open, 1 groups skipped` on `ce0328c` and `55 closed, 5 open, 1 groups skipped` with the fixes for P1 and P2. S4 replays four commands. The test `tools/cli/tests/verdicts.rs` covers every command of the Kit.

Cases K1 to K7 use the base and approved projects under `rule/`. The case files hold data only. K6 and K7 carry a wanted change with its own case, except `rule/negated`, so the input isolates the part that no case decides.

## What is missing

- R3, L1 and O3 have no input here. R3 and L1 depend on timing. O3 needs PostgreSQL and a local provider. The live test `a_conclusion_cannot_ask_for_a_second_send` in `tools/cli/tests/delivery_postgres.rs` covers it and counts the attempts that the provider saw.
- K5 did not escape its author, who reported it as a limit. It is here so that the limit replays.
- K6 and K7 did not escape either. The author of the K5 fix found them by attacking it before review. Two of the K6 inputs passed versions of that fix that were never committed. The other three were written with the last version. Only that version and `3723904` can be replayed.
- O4 is no checker escape. It stands in for one that nobody has found: a module that the compiler would never emit, linked where a generated module belongs. The script replays the console half. The half inside the dispatcher needs PostgreSQL. The live test `a_faulty_module_finds_no_credential_during_a_delivery` and the offline test `a_faulty_module_finds_nothing_that_the_dispatcher_holds` in `tools/cli/tests` cover it. The probe does not ask the operating system about other processes. A program that did would still find the credential, see the [limits](../../docs/research/outbound.md#limits).
- N4 has no input here. No rule is known that prints invalid UTF-8. The unit test `two_different_invalid_bytes_are_two_answers` in `tools/cli/src/check_rule/targets.rs` holds such an output. An earlier form of it failed on the code of `3c9445d`.
- N12 has no input here. It needs a full disk. The unit test `a_failed_write_on_otp_is_not_a_stop_of_the_rule` in the same file closes the output of a case instead. It fails on the code of `ba9c198`. A disk image of 2 MB gave the same stack.
- The replay of N10 shows the first of its two causes. The second one, a container whose input falls silent, is a step of `bench/arm64/targets/check.sh`.
- The sorting into patterns is one reviewer's judgement.

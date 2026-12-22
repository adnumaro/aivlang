# Escapes

Each case here passed its author's tests and was then shown to be wrong by somebody else. The [review record](../../docs/research/escapes.md) explains the patterns and what Aiv could do about them. This directory keeps the smallest input that reproduces each case and the commit where it escaped.

All data is synthetic. No real provider, service or person appears.

## Replay

```sh
sh bench/escapes/replay.sh
```

The script replays every case that has an input here against one Kit and prints `closed`, `open` or `skipped` for each. A case is closed when the Kit gives the answer in the last column of the table. It exits 1 while any case that the Kit can judge is open.

`AIVK` selects the Kit, so a branch can be judged before it merges:

```sh
AIVK=/path/to/branch/bin/aivk sh bench/escapes/replay.sh
```

A Kit that lacks a command skips that group. On `fb584f8` every group but the last is skipped and the script prints `0 closed, 3 open, 4 groups skipped`. After the merge of the five branches, on `3723904`, it prints `18 closed, 12 open, 0 groups skipped`: K5, the six later inputs K6 and K7, O4 and T1. With the Changes step of `check-rule` it prints `25 closed, 5 open, 0 groups skipped`. With the outbound credential taken out of the environment it prints `26 closed, 4 open, 0 groups skipped`. The open cases are K7 and T1.

N1 to N3 and N5 need the native Kit and a cached Linux ARM64 image. `AIVK=bin/native/aivk` judges them and skips K5 to K7, which need the server Kit. So both Kits must run the script to judge every case. With N5 fixed the server Kit prints `38 closed, 4 open, 1 groups skipped` and the native Kit `35 closed, 3 open, 1 groups skipped`. The native Kit of `3c9445d` prints `18 closed, 8 open, 2 groups skipped`, with N1, N2, N3 and N5 open. That of `c6eecb1` leaves N5 open.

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
| S2 | `samples/good.toml` approved, then `samples/empty.toml`, `samples/commented.toml`, `samples/nocall.toml`, no file, or a file named `samples` | `aivk check` | `fa408c2` | `OK` | N104 naming `samples/shop.toml` |
| S3 | `samples/dotted.toml` with `sku` at `item.sku`, `samples/nobody.toml`, `samples/nothing.toml`, `samples/null.toml` with `sku` at `item` | `aivk check` | `fa408c2` | `OK` and `1 outbound sample` | N104, `request`. For `nothing.toml`, `compares nothing` |
| N1 | `targets/alike.json` | `aivk check-targets` | `3c9445d`, declared by its author as a limit | `ok: true` for one tag `a","b` on OTP and two tags on ARM64 | N006 naming the case |
| N2 | `targets/mark.json` | `aivk check-targets` | `3c9445d`. A comment in the code said that this input ends as incomplete | `ok: true` for four cases, the third with different answers | N006 naming `differs` |
| N3 | `targets/plain.json` with a program named `docker` that exits 255 | `aivk check-targets` | `3c9445d` | N006 with the rule stopped on every case | N007 |
| N4 | none, see below | `aivk check-targets` | `3c9445d` | Two different invalid UTF-8 answers compare equal | A difference |
| N5 | `targets/long.json` | `aivk check-targets` | `3c9445d`, still open on `c6eecb1` | N006 with the rule stopped on ARM64 for the third of three equal cases and for one long answer | `ok: true` |
| C1 | `approval`, sealed and not signed | `aivk build` | `cc2d327` | `Built`, and the file sends | U011 |
| C2 | `approval` with `table.toml` in `aiv.toml` in place of `contracts/` | `aivk build` | `cc2d327` | `Built`, and the file sends | In edition 5, a refusal. Edition 4 keeps its meaning |
| C3 | `approval` for a loopback double, with another name in `secret_env` | `aivk run` | `cc2d327` | N103, which asks for that variable to send it | `not sent`, without asking |
| C4 | `approval` without the word `claimed` in its shape | `aivk evidence` | `cc2d327` | An evidence record | U005 |
| C5 | `approval` with `same_start/before.aivl`, signed, then `same_start/after.aivl` | `aivk contract seal --key` | `b9ed0458` | `none` | The changed file |
| C6 | `approval` with `forged.toml` as its sample | `aivk contract seal`, `aivk check` | `b9ed0458` | A line `Approved · shop · alice …` | No such line |
| T1 | `result/one_path`, `result/in_tuple`, `result/in_guard` | `aivk check` | `fb584f8`, released Kit | `OK` | T004 |

The S cases state the digest of the approved file in the manifest when the Kit knows that key. `samples/good.toml` must pass first, or the group is skipped. On `fa408c2` the script prints `25 closed, 17 open, 0 groups skipped`. With the fix it prints `38 closed, 4 open`.

The C cases use one project whose contract names a place that does not exist, and no trusted key. On the Kit of `cc2d327` C1 to C4 escaped, and C5 and C6 on that of `b9ed0458`. C5 makes a throwaway key. C2 escaped as an edition 4 project. The rule starts with edition 5, so the script judges an edition 5 copy and skips it on a Kit without that edition.

Cases K1 to K7 use the base and approved projects under `rule/`. The case files hold data only. K6 and K7 carry a wanted change with its own case, except `rule/negated`, so the input isolates the part that no case decides.

## What is missing

- R3, L1 and O3 have no input here. R3 and L1 depend on timing. O3 needs PostgreSQL and a local provider. The live test `a_conclusion_cannot_ask_for_a_second_send` in `tools/cli/tests/delivery_postgres.rs` covers it and counts the attempts that the provider saw.
- K5 did not escape its author, who reported it as a limit. It is here so that the limit replays.
- K6 and K7 did not escape either. The author of the K5 fix found them by attacking it before review. Two of the K6 inputs passed versions of that fix that were never committed. The other three were written with the last version. Only that version and `3723904` can be replayed.
- O4 is no checker escape. It stands in for one that nobody has found: a module that the compiler would never emit, linked where a generated module belongs. The script replays the console half. The half inside the dispatcher needs PostgreSQL. The live test `a_faulty_module_finds_no_credential_during_a_delivery` and the offline test `a_faulty_module_finds_nothing_that_the_dispatcher_holds` in `tools/cli/tests` cover it. The probe does not ask the operating system about other processes. A program that did would still find the credential, see the [limits](../../docs/research/outbound.md#limits).
- N4 has no input here. No rule is known that prints invalid UTF-8. The unit test `two_different_invalid_bytes_are_two_answers` in `tools/cli/src/check_rule/targets.rs` runs a program that does. It failed on the code of `3c9445d`.
- The sorting into patterns is one reviewer's judgement.

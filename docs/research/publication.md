# PUB-02 · One publication across HTTP processes

The [publication requirement](specification.md#publication-and-acceptance-controls) uses one
PostgreSQL namespace per project. Chapter `42` is terminal once published.
The [public tests](../../tools/cli/tests/access_postgres/publication.rs) check
the generated [review service](../../examples/review/product.toml) with separate
HTTP processes, local grants and the real [dispatcher](dispatch.md).

## Reproduce the check

Use a disposable PostgreSQL 19 primary on loopback. Follow the [test database
setup](../../README.md#inspect-and-test) and set
`AIV_TEST_DATABASE_URL` privately to its administrative connection. The fixture
creates its own service and sender logins. From the workspace root with the
driver dependencies cached, run

```sh
export RUSTUP_TOOLCHAIN=stable CARGO_NET_OFFLINE=true HEX_OFFLINE=1
just driver
. packages/postgres/env
cargo test --locked --offline -p aivlang --test access_postgres publication:: -- --test-threads=1
```

Cargo's offline flag controls dependency access. All publication tests require sockets
and PostgreSQL and belong to `access_postgres`, outside `just offline`.
They use randomly generated credentials. Never use a production database.

## Contract fixed before the race

The owner saves seven drafts. Ana and Luis approve revision 7. Eva and Sol
are eligible editors with separate tokens. Both submit chapter `42`, version
`7` and `publish=true`. Eva uses `r17`, Sol uses `r18`. The app and its access
policy come from the verified review generator. Only status is projected to
SQL. An [Edition 4 Aiv oracle](../../tools/cli/tests/access_postgres/publication/oracle/src/main.aivl)
specifies the expected receipt, refusals, read views and history. It receives
the scheduled first ID and synthetic draft fields before the requests run.

| Schedule | Barrier | Required result |
| --- | --- | --- |
| Writers first, Harbour | Hold the ledger against inserts. Observe Eva waiting for the insert, Sol waiting on Eva's document lock and the new activation waiting on **both** transactions. | Eva commits version 8. Sol receives 403 with private outcome `denied`. The new host recovers Eva's receipt after activation with only two reviews. Both old hosts report `stale_directory`. |
| Operator first, Coast | Hold a shared contract lock. Queue the stronger activation and observe the old writer waiting behind it. | The old request reports `stale_directory`. The new policy rejects Eva with only two reviews. After Kim adds the third approval, repeat the race with Sol first. Only Sol commits version 8. |
| Before commit | Stop the serving process while its insert waits on the observer. Terminate the identified backend if it is still waiting before releasing the table lock. | The client receives no response bytes. Seven drafts remain, with zero eligible dispatch items. An exact retry after restart can commit. |
| After commit | On that retry a [TCP relay](../../tools/cli/tests/access_postgres/publication/loss.rs) receives the complete 200 response and closes the client connection without forwarding a byte. | The client still has an uncertain outcome. After another restart Eva recovers the discarded receipt. The committed publication supplies one pending local item. |

The [race](../../tools/cli/tests/access_postgres/publication/race.rs) observes
`pg_locks` and `pg_blocking_pids`. Polling has a deadline. Time passing cannot
satisfy a barrier. Each policy has a separate directory file while both host
versions are live. The second project reuses the chapter key, request IDs,
editor tokens and encryption key, with a different title and isolated database
role. Its outcome cannot satisfy a retry in the first project.

## Observed results

On the workspace based on `9814c13` with these tests, both publication cases
passed together on a fresh PostgreSQL 19.0 primary using OTP 29 and stable
Rust 1.100.1. The final run used two test threads. The existing dispatch
control also passed against that primary. The previous grant activation and
projection rotation controls passed in a separate run. The commands below
select those checks with the same setup.

```sh
cargo test --locked --offline -p aivlang --test dispatch --test access_postgres publication:: -- --test-threads=2 protected_publication_derives_its_selector_and_rechecks_quorum_at_execution
cargo test --locked --offline -p aivlang --test access_postgres guarded_http_revalidates_current_authority_replays_receipts_and_rotates_projection -- --test-threads=1 operator_activation_serializes_with_publication_and_rejects_stale_copies
```

After a restart the winning actor receives the original receipt. Another
actor presenting the same ID, the losing command and a changed version under
the winning ID all receive the opaque denial. A second token for Eva recovers
her receipt. The owner sees the exact revision 7 title and content with only
the state changed. The member sees title and state. Private transaction traces
distinguish a denial or stale directory from an unavailable service.

The [ledger observer](../../tools/cli/tests/access_postgres/publication/observations.rs)
compares all columns and row transaction IDs before and after retries and
dispatch. Each namespace retains drafts 1–7 and exactly one publication at
8. An active deep audit checks the encrypted history, current grant epoch and
directory. Before the first drain, a status scan must identify one outstanding
publication and leave all three queue tables empty. The [inbox observer](../../tools/cli/tests/access_postgres/publication/inbox.rs)
then requires one sent job, one ownership record for attempt 1 and one inbox
item with matching ticket and owner. A second drain claims nothing. Status and
replay preserve the exact rows.

## Attempts and limits

The first isolation attempt reused a service login across both ledgers.
Deployment rejected it with P407. The repeat used distinct restricted logins
and compared the generated access contracts. The first draft of the oracle
also required single-line JSON expressions and explicit parameter types after
P007 and T003 diagnostics.

These are public regression cases on one primary with controlled lock orders.
The restart is a service restart. There is no claim about primary failover,
an external identity issuer, delivery to followers, or independently held
release acceptance cases.

## Live quorum changes in 0.3.0-dev.1

The [round trip](../../tools/cli/tests/access_postgres/publication/revision.rs)
keeps two HTTP processes running on one disposable primary. They use distinct
local directories and the same history format. The [Edition 4 oracle](../../tools/cli/tests/access_postgres/publication/revision/src/main.aivl)
specifies the grants, requests, responses, private outcomes and expected
ledger changes before either host starts. Rust supplies ephemeral credentials,
switches the active directory, cuts one reply and compares the observations.
Run this case alone with the setup above.

```sh
cargo test --locked --offline -p aivlang --test access_postgres publication::revision:: -- --test-threads=1
```

| Grant epoch | Minimum | Required observation | Ledger rows |
| --- | --- | --- | --- |
| 1 | 2 | Save three distinct drafts. Eva publishes Harbour with two approvals. The inactive host refuses the same request. | 4 |
| 2 | 3 | Eva recovers Harbour's original receipt. Two approvals leave Cove in draft. Reef has three approvals and commits. The relay discards the full success response and the client receives zero bytes. | 5 |
| 3 | 3 | Sol replaces Eva as editor. Eva's credential still works for a member view. Sol can read the content. Neither can recover Reef's receipt. Kim also loses editor access, leaving two current approvals on Reef. | 5 |
| 4 | 3 | Restore Eva's editor role with a new credential. Only Eva with that credential recovers the discarded receipt. Sol's request to publish Cove still fails. | 5 |
| 5 | 2 | Keep epoch 4's grants. Sol's identical request publishes Cove and the retry returns its receipt. Both earlier receipts replay. The owner sees each original title and content with only the status changed. | 6 |

After every activation and request the observer compares all ledger columns
and row transaction IDs. It binds each opaque entity key to the isolated
draft insert and checks the revision and status projection on every append.
Each epoch ends with an active deep audit. Returning to two approvals also
checks that a stale operator cannot activate the original file (`P421`) and
that auditing those bytes against the current directory fails (`P422`).
The inactive listener must report `stale_directory` on each policy switch.

On the workspace based on `a05c076`, all three publication cases passed
together on PostgreSQL 19.0 with OTP 29 and stable Rust 1.100.1, using one
test thread. The isolated round trip also passed on a fresh primary.
The five audits matched the row counts above. The final history
held three drafts and three publications. Neither retries nor policy changes
rewrote any earlier row.

The first oracle check reported P007 for a standalone expression on the line
after `=`. Moving that expression onto the function header fixed the syntax.
This is a public regression for a running service with local grants. It does
not measure autonomous authoring, external identity propagation or failover.

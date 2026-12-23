# Ten cases of the queue

The sixth review of the outbound queue found the first seven on `5657787`. A measurement with a process that starts slowly found the next two on `4dc18bc`, and a seventh review the last one. They need PostgreSQL 19 and a local provider, so `replay.sh` does not run them. Each one is a live test that judges from outside, by the provider's log, the reports, the records and the exit codes.

Set `AIV_TEST_DATABASE_URL` to a disposable database and run a line as it stands.

| Case | Command | Before |
|---|---|---|
| O25 | `cargo test -p aivlang --test delivery_postgres -- review::dead_calls review::more_charges review::whatever` | 32 places full of dead calls, and Q504 with the same tickets after they were closed |
| O26 | `cargo test -p aivlang --test delivery_postgres -- review::an_answer_in_hand review::a_host_that_fails review::every_answer` | Exit 0 and the answer is gone |
| O27 | `cargo test -p aivlang --test delivery_postgres -- review::two_charges review::a_charge_behind` | One charge on the record, the other one nowhere |
| O28 | `cargo test -p aivlang --test delivery_postgres -- review::the_history_includes` | Two requests, and no sentence about it. The code is the same now |
| O29 | `cargo test -p aivlang --test delivery_postgres -- review::no_printed_reply review::an_escaped_credential` | The body with the escape |
| O30 | `cargo test -p aivlang --test delivery_postgres -- review::a_decision_with_the_id review::an_installation_sees` | No request for the new decision |
| O31 | None. Kill the host between `ok = After()` and its end | The answer counts as shown. It is a limit |
| O32 | `cargo test -p aivlang --test delivery_postgres -- review::a_busy_machine` | `Failed` and `not_sent` after three busy passes |
| O33 | `cargo test -p aivlang --test delivery_postgres -- review::a_clear_answer review::a_host_that_was_busy` | `Unknown` until a person acts |
| O34 | `cargo test -p aivlang --test delivery_postgres -- review::an_answer_without_a_delivery` | An empty review after the second installation |

The whole table of O25, with 0, 31, 32, 33, 64 and 200 dead calls before 1, 10 and 40 charges, takes some minutes: `cargo test -p aivlang --test delivery_postgres -- --ignored review::every_charge`.

What would have caught each one is in the [review record](../../../docs/research/escapes.md#the-credential-isolation).

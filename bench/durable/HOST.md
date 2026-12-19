# How the reservation host works

The [brief](brief.md) assigns a small pure decision to the candidate. A trusted issuer supplies identity, revision and authorization independently. The [Python host](host.py) owns the SQLite transaction. The [driver](driver.escript) calls the same two-argument function for both languages. These checks test a host contract shared by Aiv and Gleam. Neither compiler supplies the durability.

## Run the crash and race tests

Use reviewed application builds with one self-contained module named `allocation` exporting `decide/2`. Supply the Aiv executable archive or the Gleam directory containing `allocation.beam`. With Python 3, SQLite, Erlang/OTP 29, escript and erlc on a POSIX host, run the following from the repository root.

```sh
python3 -B bench/durable/test_host.py aiv "$AIV_ESCRIPT"
python3 -B bench/durable/test_host.py gleam "$GLEAM_EBIN"
```

[The test runner](test_host.py) creates separate transient databases and removes them on success or exception. It launches four child hosts that intentionally exit during one operation. Use only disposable test data. The command does not need a production database or network service.

## What crosses the boundary

`Host(db_path, program_path, lang)` accepts a file-backed database path, an artifact path and either `aiv` or `gleam`. Create a separate host for each client thread. Use a context manager or call `close()` on every host.

- `apply((account, actor, id, expected, amount), authorized)` takes signed 64-bit integers, positive identifiers and a real Boolean. The trusted caller supplies authorization for **each** attempt. Request IDs are unique within an account and actor.
- The worker receives only a sequence number, current stock and requested quantity. Only stock and quantity reach the candidate function. The driver loads just the decision module. Host and worker compare SHA-256 digests of the module bytes on startup. The hash identifies the loaded bytes. Trust in which artifact and policy should run remains with the launcher.
- A valid success must subtract exactly the issued quantity, keep stock nonnegative and respect the amount limit. The worker may also reject with 13 or 14. The [separate reference](oracle.py) checks whether each rejection was warranted. A bad response, exception, false success, timeout or protocol failure aborts the transaction, closes the client and raises `DecisionError`.
- The returned fields are status, revision and stock. An exact authorized replay returns the historical revision and balance from its receipt. A failure returns current state. `read(account)` opens a separate connection to observe committed state. The independent evaluator can inspect `accounts(account, version, stock)` and `receipts(account, actor, id, expected, amount, version, stock)` directly.
- `trace` contains an ordered list of event names, status codes, write flags and the module digest. The events distinguish applied, replayed, forbidden, conflict, stale, rejected and fault outcomes. No customer identifiers, balances or quantities enter the trace. Process termination can lose this in-memory evidence. The durable tables retain the actual request content.

## What the tests require

The host enters `BEGIN IMMEDIATE` before selecting state and checking authorization, receipt identity and revision. It holds the SQLite writer lock while calling the decision function. One transaction updates the account and inserts the receipt with synchronous mode set to FULL. The schema also enforces a unique revision per account.

| Probe | Required observation |
|---|---|
| Process exit before writing, between updating stock and inserting the receipt, or immediately before commit | Both tables empty after recovery. Retrying twice leaves one reservation and one receipt. |
| Process exit immediately after commit and before the caller sees a response | Both rows already present after recovery. Neither retry changes them. |
| Revocation and later restoration after another actor advances the revision | Revoked retry sees a denial. Authorized retry recovers the historical result. Current stock stays unchanged. |
| Eight clients with the identical request | One write and eight successful responses |
| Eight distinct request IDs for one revision | One write and seven stale revisions |
| Eight quantities under one ID | One write and seven conflicts |
| Eight different accounts | Eight successful writes |

The race probes synchronize eight clients at a barrier. They assert outcomes and the final rows, regardless of which client wins. A separate Erlang test double returns unchanged stock, an invalid error code, a thrown success tuple, unexpected output, a delayed response and an invalid reservation above the limit. All six must leave both tables empty. Only the timeout test shortens the normal five-second decision deadline to 100 ms.

## Limits

These tests simulate user process loss on one machine. They do not measure power loss, disk failure, distributed transactions or exactly-once external delivery. SQLite serializes writers even for different accounts. Receipts and traces have no retention limit. A synchronous decision can temporarily block all other writers. The authorization Boolean represents an external decision made for the attempt. Identity validation, policy changes during a transaction, process isolation and protection of the issuing service are deployment responsibilities. The worker protocol and digest provide useful checks for reviewed programs but no sandbox for untrusted native code.

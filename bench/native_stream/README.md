# Ordered ledger streams

The [throughput benchmark](../native/README.md) runs independent invocations.
This correctness check feeds each result back into the next request for the
same account. It checks the generated [transfer rules](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/rules/1/changed.aivl)
and the [handwritten C++ ledger](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/submissions/cpp/change/ledger.cpp)
against a serial [Python reference](../oracle.py).

## Reproduce

Run from the repository root with a built `bin/aivc`, Python 3 and Clang
with C++23, threads and the undefined behavior sanitizer. The script uses
the Python standard library and writes generated files to a temporary directory.

```sh
python3 -B bench/native_stream/check.py
```

The script generates a header with `bin/aivc cpp ledger.step <root>` using
the [transfer contract](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/transfers/contract.toml). It links the [same test
scheduler](stream.cpp) separately with the [native adapter](../native/adapter.cpp)
and the handwritten submission. The inputs and stream lengths bound the
unchecked reference arithmetic well within the signed 64-bit range.

## What is checked

Each fixture has 32,768 deterministic requests, including all six successful
routes, exact retries, conflicting and older IDs, stale versions, malformed
requests, shortages and invalid bundle sizes. A request supplies an account
key and four command fields. The C++ worker obtains the current eight state
fields from its own history. It receives no intermediate Python states.

| Accounts | Workers | Workers with events | Requests per run |
|---|---|---|---|
| 1 hot account | 1, 4, 8 | 1 in every run | 32,768 |
| 257 interleaved accounts | 1, 4, 8 | 1, 4, 8 respectively | 32,768 |

Worker `account % workers` owns that account for the entire run. Threads
start at a barrier and process their partitions in input order. Each request
has a dedicated output slot. After the threads join, the driver emits each
reply in request order and then every final account state in key order.
The comparison covers all eight returned fields and the status on every
request, including rejected requests. Across the two implementations and
three worker counts this checks 393,216 replies and 1,548 final account
states over 65,536 distinct request positions. Replays use identical inputs.

## Lost-update control

Two commands expect version zero on an account with 100 units. The first
reserves 10 and the second requests a shipment of 9. Ordered processing
produces statuses `0, 13` and balances `90, 10, 0, 0`. In the control, two
workers evaluate the same immutable starting state and write separate reply
slots. After joining, the driver publishes their snapshots in request order.
Both report success and the last snapshot leaves balances `91, 0, 9, 0`.
The first reservation disappears. The test requires this difference in
both responses and final state from both implementations.

The scheduler supplies single ownership, ordering and reply buffering.
The transition alone cannot serialize concurrent commits. These checks cover
bounded histories with one account per command. They make no claims about
throughput, arbitrary interleavings, online response delivery, cross-account
atomicity, durability or crash recovery.

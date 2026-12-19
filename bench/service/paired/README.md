# Reservation gate over a worker pipe

From the repository root, build the local Kit and put stock Gleam, Erlang/OTP
with `json`, and Python 3 on PATH. The runner needs POSIX pipes and no external
packages. The PATH line uses the local Gleam installation when present.

```sh
just build
export PATH="$PWD/.tools/bin:$PATH"
python3 bench/service/paired/run.py --check
python3 bench/service/paired/run.py
```

The first invocation verifies the protocol, compiler probes and a short load.
The second prints JSON with tool versions, input hashes and timings. Builds
and mutations live in temporary directories.

The Gleam control changes only `pub pure main` to `pub fn main` in the
reservation source. It uses the same `Decision` definition, JSON helpers,
Erlang worker, transaction adapter and packager. Stock Gleam checks and
compiles its application. Python implements the same protocol with its
standard library. Each child receives one JSON line containing `intent` and
`state` and returns a vote. The host retains the original write.

| Isolated edit | Aiv | Stock Gleam | Gleam with policy |
| --- | --- | --- | --- |
| Supply a payload with `tx.Commit(j.num(42))` | T001 | Type mismatch | T001 |
| Insert `echo "trace"` in the pure gate, granting Print to both policies | E201 | Accepted | E201 |
| Approve requests exceeding stock | Accepted | Accepted | Accepted |

The policy check reads the same Gleam file and the two exact library
declarations before the trusted builder stages the OTP adapter. Its sidecar
declares `effects.main = []`. The two Gleam checks share one executable and
one timing column. This checks source only. The wrapper and builder are trusted.

The shared type rules out a replacement payload in both programs. Aiv also
checks the effect contract. The shortage edit shows why behavior still
needs tests. These are compile probes on a fixed interface. They say
nothing about changing the host or author effort.

The runner compares all 287 output lines byte for byte with expected replies,
including malformed frames, duplicate keys and strict numeric boundaries.
Timing uses a balanced subset of 256 requests with 64 each for approval,
invalid input, closed stockroom and insufficient stock. It warms one process
per language for one batch, then rotates the starting language over 15 rounds.
Every batch makes 256 sequential `aiv_service.Worker` calls, one request
in flight. Elapsed time includes host encoding, pipe I/O, worker decoding,
the decision and the return path through host decoding. Verification follows
each timed batch. Throughput divides total decisions by summed batch time.

This measures a local gate on one synthetic mix. It excludes builds, startup,
SQLite, concurrent clients and recovery. Scheduling and JSON/pipe costs can
dominate. Differences between runs cannot establish a compiler speedup.

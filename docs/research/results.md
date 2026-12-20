# Lab · What the experiments measured and what remains unknown

The [lab scripts](lab/) ran locally without changing the compiler, its examples, or Aiv's behavior. The original measurements below represent three levels of evidence. Aiv probes invoke `aivk 0.1.0`. SQLite and BEAM experiments exercise real platform mechanisms. The protocol and timing window models check only the assumptions encoded in them.

## 1. Information missing from an effect set

The [first experiment](lab/confirmation.py) builds two temporary applications. Both allow `Write` in `publish` and write on the approved branch. Only the Boolean returned when the business rule denies permission changes.

```text
case approved {
    True  -> { store.put("chapter:42", "published") True }
    False -> False
}
```

The second version replaces the last `False` with `True`. Both run `publish(False)`. The [saved result](lab/confirmation.json) shows that `aivk inspect --json` returns exactly the same document, including all permissions and effects. The first application prints `denied` and the second prints `published`. Neither writes on the tested branch. This exposes a limit of the available contract. Module permission enables the primitive. The parameter represents a business decision and carries no credentials.

**Proposed decision.** For an operation that promises persistence, a success response should require a value only the adapter can issue after confirming that change. The component that converts the result into a public response must also respect that type. An unrestricted interface can still print a lie. This distinction defines the scope of the verifiable guarantee.

## 2. How context grows as the interface expands

The [generator](lab/context.py) builds eight temporary projects. Each has `main` and N helper modules with one pure function each. The `main` module always calls the same function and takes 21 tokens. Only N and the import permissions of `main` vary. Each pair has identical source trees. The original experiment counted the full `context` output, including newlines, using `o200k_base` from `tiktoken` 0.14.0.

| Helpers | Available API functions | Text tokens | JSON tokens | Median check, ms | Median JSON context, ms | Context p95, ms |
|---:|---:|---:|---:|---:|---:|---:|
| 8 | 1 | 37 | 49 | 6.5 | 6.8 | 7.2 |
| 8 | 8 | 135 | 175 | 6.5 | 6.8 | 7.5 |
| 64 | 1 | 37 | 49 | 10.1 | 10.3 | 11.5 |
| 64 | 64 | 919 | 1,183 | 10.4 | 9.9 | 11.1 |
| 256 | 1 | 37 | 49 | 22.6 | 21.5 | 26.4 |
| 256 | 256 | 3,607 | 4,639 | 21.5 | 22.8 | 25.3 |
| 1,024 | 1 | 37 | 49 | 74.7 | 79.3 | 88.3 |
| 1,024 | 1,024 | 14,383 | 18,487 | 75.9 | 77.5 | 89.0 |

Each measurement covered a fresh CLI process, including startup, file reads, analysis, and output capture. Each command and project had 3 warm-ups and 21 measured runs. The p95 is the 20th observation after sorting the 21 measurements. The original environment used Darwin 27.2.0 arm64, Python 3.13.12, and a local release binary. The [full samples](lab/context.json) allow recalculation. Machine load was uncontrolled and the order was fixed. Small timing differences between pairs cannot establish which implementation is faster.

**What the results support.** With a narrow interface, permissions limit response size in this example. With a wide interface, sending everything authorized is expensive even when the program calls only one operation. In all eight projects, introducing a type error in the last helper, which `main` never calls, blocked context retrieval with `T001`. This happened even when the helper was unauthorized. The [current CLI](../../tools/cli/src/main.rs) checks the entire project before querying [context](../../tools/cli/src/context.rs).

**What remains unknown.** The 49 tokens cover only the context response. Each wider variant legitimately offers more options. Restricting permissions to improve the context figure would change the task being measured. Access control and information selection must be evaluated separately. The experiment measures neither generated code performance nor performance relative to Gleam.

## 3. One obligation across different exit paths

The [experimental checker](lab/protocols.py) takes small, hand-written graphs. Each node represents an operation with a resource identity, a decision, or an exit. A state table defines when an operation is available and what an exit requires. The algorithm uses a queue to traverse the product of nodes and states, retaining a diagnostic path. The publication and image return examples use the same traversal with different tables.

| Case | Operation set membership check | Prototype checker |
|---|---|---|
| Publication with conflict, success, and uncertainty branches | Accepts | Accepts |
| Return success without a receipt or after a conflict | Accepts | Rejects both paths |
| Treat a lost response as a denial | Accepts | Rejects |
| Reuse a receipt for a different request or revision | Accepts | Rejects both identities |
| Lack permission to prepare | Rejects | Rejects |
| Lack the required atomic commit support | Accepts | Rejects that adapter |
| Cancel rendering and return its resource | Accepts | Accepts |
| Forget to return the resource, return it while mapped, or return it twice | Accepts | Rejects all three cases |
| Use a different image generation | Accepts | Rejects |
| Hold the image forever in a loop | Accepts | Accepts, an important limitation |

Of [14 designed cases](lab/protocols.json), the checker rejected 11 and the basic membership check rejected 1. The latter is a teaching comparison. Aiv 0.1 lacks the syntax to run these 14 cases directly. Expected labels were set when the cases were designed. These counts cannot estimate detection rates on real projects.

For one resource, the traversal visits at most `nodes × states` pairs. Keeping entire paths in this prototype uses more memory than storing predecessors. A naive combination of resources multiplies the number of states. The model omits arbitrary aliases, exceptions hidden by libraries, loops over infinite data, and exhaustive interleavings of multiple agents. Confirmation actions represent branches identified by the adapter. The prototype trusts the input labels. In a real compiler, a user could not write “confirmed” on the adapter's behalf.

The final case is deliberate. Checking every reachable exit does not prove that an exit exists. A timing profile needs to exclude unbounded loops, delegate cleanup, and provide a strategy for blocking or process death. The [timing window experiment](interaction.md) explains why checking validity before enqueueing also falls short.

## 4. Evidence required from storage

The second part of [confirmation.py](lab/confirmation.py) used SQLite 3.54.0 with a temporary on-disk database. Each participant had a connection, and two threads met at a barrier before starting a transaction. `BEGIN IMMEDIATE` serialized the writers. Inside the transaction, the code checked permission, conditioned the change on state and version, and inserted a receipt and pending event before committing. The test deliberately covered only one actor and one database. [SQLite isolation](https://www.sqlite.org/isolation.html).

| Situation | Observed outcome |
|---|---|
| Same request, 10 races with two participants | Both received the same committed revision. One change, one event, and one request record per race |
| Different requests for the same revision, 10 races | One success and one conflict in each race |
| Interruption between change and event, or between event and request record | Transaction rolled back. Retry produced a single commit |
| Interruption after commit and before response | Retry recovered the receipt without adding another event |
| Reuse of a request with another revision | Rejected the data mismatch |
| Stale revision or permission revoked before the attempt | Conflict or denial with no change to the chapter |

The interruptions were controlled exceptions. The test excluded power failures, network partitions, multiple owners, and revocations in an external service. The test receipt is an integer revision in a local store that also retains the link to the request. It implements no Aiv opaque type. One outbox row cannot establish delivery to the recipient.

The [BEAM experiment](systems.md) provides another control. Two writers can both observe success and leave only one row. Counting final rows cannot establish which response each client saw.

## 5. The cost of moving data on the BEAM

The [Erlang microbenchmark](lab/messages.escript) sends a message from one process to another on the same node and waits for a reply containing the first byte. Three representations carry the same logical sequence. The list and binary are prepared before measurement. The third option converts the list to a binary on every send. The receiver reads only the first byte. The original run used OTP 29 with two schedulers, one request in flight, 30 warm-up iterations per option, and 21 batches of 100 round trips per size and option. Option order rotates. The figures show the median of the batch means in microseconds per round trip.

| Logical bytes | Integer list | Prepared binary | Conversion on every send |
|---:|---:|---:|---:|
| 128 | 1.28 | 0.66 | 1.18 |
| 4,096 | 18.30 | 0.67 | 13.19 |
| 65,536 | 275.28 | 0.78 | 195.63 |

The [Erlang documentation](https://www.erlang.org/doc/system/eff_guide_processes.html) explains local exceptions to copying, including reference-counted binaries. The list represents each byte as an integer in a cell. The physical memory difference is part of the experiment. A large existing binary can be passed locally without traversing all 65,536 bytes. Starting with a list and converting it on every send consumes much of that advantage. The [189 original batches](lab/messages.csv) do not characterize saturated queue latency, native calls, network distribution, GPU access, or frame rates. The experiment measured neither retained memory nor Aiv compilation. Reusing identical data favors the cache.

**Design implication.** Show where conversions originate as well as which type reaches the receiver. Measure with real producers and consumers before prescribing a format. When a reference suffices, track its lifetime and retention limit. Eliminating a copy can keep a large buffer alive.

## Reproduction

Run from `aivlang/` with the binary built and Erlang/OTP on `PATH`. The confirmation, protocol, and report tests use the Python standard library. The context measurement requires a tokenizer. The message microbenchmark uses Erlang/OTP. The programs write reports to standard output and use temporary directories for data.

```sh
python3 docs/research/lab/confirmation.py
python3 docs/research/lab/protocols.py
python3 docs/research/lab/reports.py
escript docs/research/lab/messages.escript
uv run --isolated --with tiktoken==0.14.0 python docs/research/lab/context.py
```

Set `AIVK` to use a different binary path. Run the tests without `-O`. A version that changes the contracts or expected behavior may cause assertions to fail. Review the difference before updating the baseline.

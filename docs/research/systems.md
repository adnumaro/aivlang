# Operating systems and low-level software · What can a write promise?

Research for Aiv 0.1.0. The proposals in this chapter await evaluation.

Two processes try to publish revision 7 of chapter 42. Both have permission. How many can receive confirmation? What does the client know if the reply is lost? The answers depend on where the record lives, how the winner is chosen, and how long that decision is retained. Implementations with different answers have the same `{Read, Write}` effect set.

In [the current example](../../examples/chapters/src/narrative/publish.aivl), `publish` looks up a key and then writes. [The manifest](../../examples/chapters/aiv.toml) allows `main` to call `run` and reserves direct store access for the publication module. [The verifier](../../tools/cli/src/effects.rs) propagates the effects of those calls. [The Erlang primitive](../../runtime/beam/aiv_rt.erl) uses each process's private dictionary. Both processes can perform both operations correctly and announce two publications.

## What to check

| System | Concrete problem | Deciding mechanism | Question for Aiv |
|---|---|---|---|
| [seL4](https://docs.sel4.systems/Tutorials/capabilities.html) | Two clients share an object with different rights | Kernel capabilities | Which object does the permission cover? |
| [Fuchsia](https://fuchsia.dev/fuchsia-src/development/components/connect#route-capability) | The requested provider may be missing | Component routing | Which link is missing or grants too much? |
| [Linux](https://docs.kernel.org/RCU/whatisRCU.html) | A reader retains a retired version | RCU grace period | How long is the previous version acceptable? |
| [Hubris](https://hubris.oxide.computer/reference/#death) | The server restarts during a request | Task generation | What evidence remains of the result? |
| [Zephyr](https://docs.zephyrproject.org/latest/kernel/services/data_passing/message_queues.html) | The producer outpaces the consumer | Bounded queue and waiting policy | What happens when capacity runs out? |
| [SQLite](https://www.sqlite.org/isolation.html) | A reader tries to write against an old view | Isolation and write serialization | Does the decision need reevaluation? |

## Authority and availability

### seL4 and the scope of a reference

In seL4 a thread designates a slot in its capability space, or `CSpace`. The kernel resolves the reference. Several capabilities can point to the same object with different rights. A numeric slot is meaningful only within the space interpreting it. See [capability spaces and addressing](https://docs.sel4.systems/Tutorials/capabilities.html#cspaces).

Delegation requires tracking. [Copying a capability](https://docs.sel4.systems/projects/sel4/api-doc.html#copy) determines the inherited rights. [Deleting a capability](https://docs.sel4.systems/projects/sel4/api-doc.html#delete) affects that entry, while [revocation](https://docs.sel4.systems/projects/sel4/api-doc.html#revoke) removes child capabilities. Understanding who retains access requires knowing how references were distributed.

In Aiv I would separate the resource name, an instance key, and the authority to perform an operation. `ChapterKey` could prevent confusing a revision with a membership. A user might still supply another person's chapter identifier. The adapter needs an authenticated identity and a permission check on that instance. I would reserve revocable delegation for a design that records who issued each grant and how to invalidate it.

### Fuchsia and incomplete dependencies

Fuchsia distributes configuration among components. The provider declares a capability. `expose` makes it accessible to the parent, `offer` routes it to a child, and `use` expresses the consumer's dependency. The manager can resolve the route lazily. See [connecting components](https://fuchsia.dev/fuchsia-src/development/components/connect#capabilities).

If a consumer requires a capability its parent offers as optional, the [static analyzer detects the mismatch](https://fuchsia.dev/fuchsia-src/development/components/connect#consuming-optional-capabilities). Even [the absence of an optional capability](https://fuchsia.dev/fuchsia-src/concepts/components/v2/capabilities/availability#optional) is declared through a route to `void`. The [`transitional` mode](https://fuchsia.dev/fuchsia-src/concepts/components/v2/capabilities/availability#transitional) tolerates incomplete routes during migration and suppresses potentially important diagnostics.

I would apply this distinction to [`aivk context`](../../tools/cli/src/context.rs). For a required operation, show who can invoke it, which module accesses the resource, and which adapter satisfies the contract. If a link is missing, identify it while retaining the other known segments. A valid route may still end at a provider that [fails to start](https://fuchsia.dev/fuchsia-src/development/components/connect). The client must represent that failure.

## Time, concurrency, and cost

### Linux RCU and retiring versions

In a read-heavy list, freeing a node as soon as it is unlinked would leave an earlier reader with an invalid reference. Read-Copy Update separates removal from memory reclamation. The writer removes access to the node and waits for preexisting read-side critical sections to finish. `synchronize_rcu()` can return while later readers remain active. See [RCU fundamentals](https://docs.kernel.org/RCU/whatisRCU.html#what-is-rcu-s-core-api).

This reduces reader synchronization and requires retaining old versions. Waiting naturally throttles writers. With `call_rcu()`, work is deferred and the producer must limit the update rate to prevent a backlog. See [reader costs](https://www.kernel.org/doc/html/latest/RCU/rcu.html) and [update control](https://docs.kernel.org/RCU/whatisRCU.html#what-is-rcu-s-core-api).

For reloadable BEAM permission policies, I would distinguish two milestones. First stop admitting requests under the old policy. Then wait for previously accepted requests to finish. If revocation must prevent all subsequent writes, check permission validity in the same step that commits the change. A consistent copy of the old policy could still authorize a newly prohibited action. I would leave memory barriers and node reclamation to the implementation that requires them.

### Hubris and lost replies

Hubris keeps the sender waiting during a synchronous exchange. This limits each task to one outstanding request and avoids sizing a kernel message queue. The receiver may take time to accept the request and reply. See the [synchronous design rationale](https://hubris.oxide.computer/reference/#_why_synchronous) and [send sequence](https://hubris.oxide.computer/reference/#_sending_messages).

A task identifier includes a generation that changes after a restart. A send can detect that change before delivery or after the receiver received the message but before it replied. The sender receives the same notification in both cases. See [restarts during communication](https://hubris.oxide.computer/reference/#death).

If the receiver were publishing chapters, an automatic retry could duplicate the operation. I would distinguish a confirmed rejection from an unknown outcome. To recover a reply after restart, store the outcome with the change under a stable request ID on a medium that survives the expected failure. Two distinct requests can target the same revision. When retrying either one, the client needs to know which published it.

### Zephyr and the cost of accepting work

A Zephyr message queue fixes the size of each item and the number of slots. The kernel copies data directly to a waiting receiver or into a ring buffer if space remains. Copy cost grows linearly with size and may increase interrupt latency. See [queue operation](https://docs.zephyrproject.org/latest/kernel/services/data_passing/message_queues.html#concepts) and [sizing guidance](https://docs.zephyrproject.org/latest/kernel/services/data_passing/message_queues.html#suggested-uses).

The [producer example](https://docs.zephyrproject.org/latest/kernel/services/data_passing/message_queues.html#writing-to-a-message-queue) purges pending messages when the queue fills. That is defensible for replaceable samples and disastrous for accepted publication requests. The [queue API](https://docs.zephyrproject.org/latest/doxygen/html/group__msgq__apis.html) supports bounded waiting or immediate return.

If Aiv adds processes, the admission contract should specify whether overload permits rejection before work is accepted. A limit inside the consumer comes too late if a message already occupies mailbox memory. Within a node, Erlang copies sent data except literals and certain binaries shared by reference. Selective receive may scan many messages. I would measure retained bytes and waiting time alongside request counts. See the [Erlang efficiency guide](https://www.erlang.org/doc/system/eff_guide_processes.html#sending-messages).

### SQLite as a counterexample to automatic composition

In SQLite's write-ahead logging (WAL) mode, a reader retains a snapshot while another connection commits a change. If the reader attempts to write against that stale snapshot, it may receive `SQLITE_BUSY_SNAPSHOT`. It must release the snapshot and begin another transaction. Successfully reserving the write at the outset with `BEGIN IMMEDIATE` blocks other writers. See the [two-connection example](https://www.sqlite.org/isolation.html).

[WAL permits one writer at a time](https://www.sqlite.org/wal.html#concurrency). Continuous overlapping readers may prevent checkpoints from completing and the log from being reused. The file grows and queries slow down. See [checkpoint starvation](https://www.sqlite.org/wal.html#avoiding_excessively_large_wal_files).

For these reasons I would avoid inferring a transaction from consecutive `Read` and `Write` effects. Retrying the write alone retains a decision based on stale data. Repeating the entire function might also repeat a print operation. A retryable operation needs explicit boundaries around the read, the rule to reevaluate, and the conditional change.

## Reproducible BEAM experiment

Run with Erlang/OTP 29 from the Aivlang root. Two processes check for absence, write, and reread their local value through the existing primitives compiled in memory. They then share two Erlang Term Storage (ETS) tables. In the first, the parent waits until both processes observe absence before allowing either to write. In the second, each process attempts to reserve the revision atomically.

```sh
erl -noshell -eval '
{ok, aiv_rt, Bin} = compile:file("runtime/aiv_rt.erl", [binary]),
{module, aiv_rt} = code:load_binary(aiv_rt, "aiv_rt.erl", Bin),
Parent = self(),
Split = ets:new(split, [set, public]),
T = ets:new(test, [set, public]),
Key = <<"42/7">>,
Run = fun() ->
    {error, nil} = aiv_rt:get_value(Key),
    nil = aiv_rt:put_value(Key, <<"published">>),
    {ok, <<"published">>} = aiv_rt:get_value(Key),
    [] = ets:lookup(Split, {chapter, Key}),
    Parent ! {ready, self()},
    receive go -> ok end,
    true = ets:insert(Split, {{chapter, Key}, self()}),
    Parent ! {self(), ets:insert_new(T, {{chapter, Key}, true})}
end,
Pids = [spawn(Run), spawn(Run)],
[receive {ready, Pid} -> ok after 5000 -> error(timeout) end || Pid <- Pids],
[Pid ! go || Pid <- Pids],
Results = [receive {Pid, X} -> X after 5000 -> timeout end || Pid <- Pids],
Sorted = lists:sort(Results),
[false, true] = Sorted,
true = ets:insert_new(T, {{membership, Key}, true}),
io:format("local=~p split_rows=~p chapter=~p keys=~p~n",
          [length(Results), ets:info(Split, size), Sorted, ets:info(T, size)]),
halt().'
```

Observed output follows.

```text
local=2 split_rows=1 chapter=[false,true] keys=2
```

Both processes completed the local sequence. In the first table both writes succeeded and a single row remained. Counting rows would conceal the double confirmation. In the second, [`ets:insert_new/2`](https://www.erlang.org/doc/apps/stdlib/ets.html#insert_new/2) combined the absence check and insertion atomically. Only one process won. The second key belongs to a different resource with the same identifier.

Public tables allow any process with access to change their rows. Without a configured heir they disappear when their owner dies. See [ETS ownership and protection](https://www.erlang.org/doc/apps/stdlib/ets.html#new/2). The test checks functional outcomes. Authorization, persistence, and performance remain outside its scope.

## Proposed experiment and rejection criterion

As a control, `./bin/aivk check examples/rejected --json` already exits with code 1 and returns `E201` when it finds `main.main → main.remember → aiv/store.put` in [a query](../../examples/rejected/src/main.aivl). The new trial would keep the effect authorized and test an additional guarantee. Aiv does not yet have syntax for this experimental contract.

- **Guarantee.** During the table's lifetime, at most one call receives `Registered` per resource, chapter, and revision combination. Later authorized requests receive `AlreadyRegistered` if a reply arrives. Entries cannot be deleted while the table lives.
- **Compiler.** An approved policy outside the agent's reach binds the operation to a nominal resource and an adapter declaring shared conditional insertion. The verifier resolves aliases and helpers by identity, propagates effects, and rejects generic primitives that could bypass the operation. `aivk context` shows the agent the authorized route and its lifetime.
- **Runtime.** A trusted owner holds a private table, validates the requester, and builds the key with the adapter's fixed resource. A lost reply yields `Unknown`. Restarting without restoring the table begins a new period of validity. A guarantee that must survive restart requires another adapter.

**Proposed rejection test.** Keep signatures, effects, and permissions unchanged. Replace only the shared adapter with one using [the current dictionary](../../runtime/beam/aiv_rt.erl) and declaring local scope. Verification should fail before Erlang generation and identify the operation, required shared scope, and offered local scope. As a control, restore the valid adapter and require a single winner with two authorized clients in the absence of failures. If the local adapter falsely declares shared scope, the compiler depends on that declaration. The two-process test can expose the discrepancy.

To evaluate cost, compare the private owner with the test's direct concurrent access using identical key sequences, varying client counts and duplicate ratios. Record throughput, 99th-percentile latency, memory, and maximum mailbox length. The public variant provides a cost baseline under different access rights. Reject any design that improves these figures by admitting two winners.

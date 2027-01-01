# Delivery and recovery

In this guide a person decides something, and an outside service has to hear about it. We want that to happen once, even if a program stops halfway.

## A decision and its request

Somebody presses "Pay". If the service called the bank at that moment and stopped before it stored the answer, nobody would know whether the money moved. So it works in two steps. First the decision is stored, as any other change. Later a separate command, `aivk dispatch`, looks for decisions that are waiting and sends their requests.

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"
```

```forms
aivk form modules/payment exports=main imports=aiv/tx,shop
aivk form modules/shop exports=none
aivk form modules/bank exports=charge,charged imports=aiv/outbound/gateway,shop
```

The bank is described in [a contract](contracts.md) called `gateway`, with one call:

```text shop/contracts/outbound/gateway.aivl
ChargeInput(key Key, amount Int)
Key(String)
Charge(id String, amount Int)
Problem(code String)
```

```run
cd shop
aivk form outbound/gateway host=localhost port=8443 test_loopback=true timeout_ms=3000 max_bytes=16384 secret_env=GATEWAY_KEY body=json fixed=none error=Problem | sed -n '1p'
aivk form outbound/gateway charge.method=POST charge.path=/v1/charges charge.reply=Charge charge.accept=200 charge.refuse=402 ChargeInput.key="header idempotency-key" | sed -n '1p'
```

```output
outbound/gateway · 10 of 10 filled.
outbound/gateway · 17 of 17 filled.
```

[Two more forms](access-and-roles.md) make it a service with roles:

```run
cd shop
aivk form access/payment stage=member amount=member
aivk form web/payments list=false
```

```output
access/payment · 10 of 10 filled.
web/payments · 6 of 6 filled.
```

Another form connects the two steps, the *queue*. It has the name of the record, `payment`. Each state that asks for a call has fields of its own, with the name of the state in front:

```run
cd shop
aivk form queue/payment on=stage deadline_seconds=86400 people=Draft,Pending
aivk form queue/payment Pending.send=gateway.charge Pending.key=key Pending.request=bank.charge Pending.settle=bank.charged
```

```output
queue/payment · 3 of 3 filled.
No state yet. Give one a name: aivk form queue/payment Pending.send=..
queue/payment · 11 of 11 filled.
```

A payment whose `stage` is `Pending` is waiting. `send` names the call, `request` the function that builds the request and `settle` the one that reads the outcome. `key` names the input in which the queue puts the key of the delivery.

```aiv shop
Stage = Draft | Pending | Paid | Failed | Unclear
Payment(stage Stage, amount Int, reference String)
```

These are the two functions. They are pure, and neither of them sends anything:

```aiv bank
charge key payment Payment = ChargeInput(key: Key(key), amount: payment.amount)
charged payment Payment result = case result
  Answered(reply: Charge(id, amount), ..) if amount == payment.amount -> Payment(..payment, stage: Paid, reference: id)
  Answered(..) -> Payment(..payment, stage: Unclear)
  Refused(refusal: Problem(_), ..) -> Payment(..payment, stage: Failed)
  Unsent(_) -> Payment(..payment, stage: Failed)
  Unknown(..) -> Payment(..payment, stage: Unclear)
```

`charged` returns the payment as it should be stored now. The rule of the service votes on it like on any other change:

```aiv payment
main key next Payment prior =
  allowed = case prior
    Error(Nil) -> next.stage == Draft && next.reference == ""
    Ok(old) -> follows(old, next)
  allowed && next.amount > 0 -> Commit
  _ -> Reject("not allowed")
follows old Payment next = case old.stage
  Draft -> next == Payment(..old, stage: Pending)
  Pending -> next.stage != Draft && next.amount == old.amount
  _ -> False
```

```run
aivk check shop
```

```output
Claimed · gateway · 5 without a recording: Charge.id String, Charge.amount Int, Problem.code String, charge.accept 200, charge.refuse 402
Advisory · gateway · Your part is done. Until an operator reviews and signs, it reaches only a test double, with the credential aiv-test-credential.
OK · 3 modules · 4 functions · types, architecture, and effects · no recorded reply for gateway.charge 200, gateway.charge 402
```

`people=Draft,Pending` says which stages a person may write. Only the queue can write `Paid`. Otherwise somebody could mark a payment as paid without paying.

## Running it

The person who operates the service installs the queue once, for a login of its own. After that, run the second command to send a batch of waiting requests.

```sh
aivk dispatch shop --postgres payments --install shop_sender
aivk dispatch shop --postgres payments
```

Nothing runs the second command by itself. Use the scheduler of your system.

The command prints a report. If something needs a person, it is in the report, with what the service answered and a *ticket*, the code of that delivery. When the person has settled it, they close it with `aivk dispatch shop --postgres payments --cancel TICKET`.

## How long a run takes

Each delivery run first opens every version of every record, including those that ask for nothing. It starts sending only after that scan succeeds.

The Kit gives each database transaction for the scan ten minutes. A run can take longer. If a timeout interrupts the initial scan, this run sends nothing and the next run reads the history from the beginning.

`Q502` means the Kit could not confirm completion. It can also occur after a request has left. Check the queue and retry with the same selector and dispatch key.

There is no fixed number of versions that fit in a scan. Count them with `aivk audit --deep` and measure the time on your system as the history grows.

## If something stops

Just before the first byte leaves, the queue notes in the database that it is sending. That note is what makes the rest possible:

- If the command stops before the note, nothing has left on that attempt. A later run can try again if the decision still stands and attempts remain.
- If it stops after the note, nobody can know whether the request arrived. The delivery becomes `unknown`, and the queue never sends it again.

The queue gives each attempt a limited time called a lease. Each search for expired leases uses the time when PostgreSQL starts that statement. A lease that ends while the search waits can stay until the next search. A new lease starts when the queue grants it.

An unknown delivery can be settled by asking. If the service has a call that searches, `Pending.lookup` in the form names it, and the next runs use it until there is an answer. After `deadline_seconds`, a person has to look.

A long failure of the service can leave many unknown deliveries. Each run asks about 64 of them at most, two at a time, and starts with those that have waited longest since they were sent or last asked about. The options `--limit` and `--workers` change the two numbers, for these questions as for the requests. With more unknown deliveries than that, a delivery whose deadline has passed can wait a few runs before the report says that a person has to look.

The command reads open deliveries and saved answers in batches. The limit on new attempts applies across those batches. The run still reads the history and keeps the identifiers of the open deliveries in memory.

## What the queue promises

- One decision makes one request, and that request leaves the machine once at most.
- If a rule lets a person take a decision back and that change is stored before the queue marks the request as sending, nothing leaves. The queue checks the decision while it holds the same lock as a change to that record. It releases the lock before sending.
- Once a person closes a delivery, nothing more leaves for that decision.
- Every answer that the service gave ends up in the record or in the report.
- If the project changes and the new queue would forget an open delivery, the installation stops and names it.

A test makes up orders of events, such as a crash or a change of mind at a bad moment, and checks these promises after each step.

## What it does not promise

- After the queue has marked the request as sending, taking the decision back may be too late, even if the first byte has yet to leave. A charge can still happen and appear in the report.
- A database restored from an old copy does not know what was sent after that copy. It sends those requests again, with the same key. Whether that charges twice depends on the service.
- If the key of the queue is lost, it cannot read its own notes.
- The queue has been tried with a server on the same machine. It has not been tried with a service that somebody else runs, nor with a real restart of a database.

## Telling the readers

There is another kind of delivery, for a service that [publishes with approvals](access-and-roles.md#approving-a-publication). Readers can follow a chapter and get a notice in an inbox of the service for each new publication. It uses the same command, with `--followers`. The notice stays inside the service, and nothing goes out by mail.

To deliver these notices, the Kit also reads the whole history. It gives that read transaction one minute.

@checks just delivery-check, just dispatch-load, tools/cli/tests/contracts.rs, just publication-check, tools/cli/tests/delivery.rs, tools/cli/tests/dispatch.rs, tools/cli/tests/delivery_postgres/review.rs

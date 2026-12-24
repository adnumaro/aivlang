# aiv/protocol

Values that you have to use exactly once.

Some mistakes are about order. A program votes twice on the same change, forgets to vote, or uses the answer to a question about a screen that is no longer there. The values of this module cannot be copied or forgotten. Aiv follows each one through the function and refuses the program if it is used twice, used too late or left open.

There are two groups. A `Transaction` is a vote on a change. A `View` is a screen that can ask questions.

## A view and its questions

Each time a screen opens again, it gets a new number, its *generation*. A question belongs to one generation, and an answer that comes later than that is worth nothing:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/protocol"]
grants = ["Print"]
```

```aiv
main!Print = print(show(answer(4, 5)) <> " / " <> show(answer(4, 4)))
show result = case result
  Ok(text) -> text
  Error(Expired) -> "too late"
answer generation current =
  let old = protocol.open("screen", generation)
  let view = protocol.reopen(old)
  let question = protocol.ask(view)
  let result = protocol.reply(view, question, current, "applied")
  let _ = protocol.close(view)
  result
```

```output
applied / too late
```

The screen starts at generation 4 and opens again, so the view is at 5. When the answer arrives, the program tells `reply` which generation the screen has at that moment. If it says 5, the answer counts. If it says 4, the numbers do not agree, and the answer is worth nothing.

Aiv finds the other mistakes before the program runs. If we forget to close the view:

```aiv
main!Print = 4 |> answer show print
show result = case result
  Ok(text) -> text
  Error(Expired) -> "too late"
answer generation =
  let view = protocol.open("screen", generation)
  let question = protocol.ask(view)
  protocol.reply(view, question, generation, "applied")
```

```output
L004 · main.answer · Commit or cancel the transaction and close each view.
```

And if we use it after closing it:

```aiv
main!Print = 4 |> answer show print
show result = case result
  Ok(text) -> text
  Error(Expired) -> "too late"
answer generation =
  let view = protocol.open("screen", generation)
  let question = protocol.ask(view)
  let _ = protocol.close(view)
  protocol.reply(view, question, generation, "applied")
```

```output
L003 · main.answer · The handle was moved, consumed or invalidated. Use its live binding.
```

The check covers one function. The program still has to supply the right generation, and Aiv cannot know whether it did.

## A vote on a change

A service on PostgreSQL asks the program whether to save a record. With this module the program has to answer exactly once, on every path:

```toml
entry = "reserve"

[modules.reserve]
exports = ["main"]
imports = ["aiv/protocol", "domain"]

[modules.domain]
exports = []

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_PROTOCOL_SECRET"

[postgres]
role = "aiv_reservations"
```

```aiv domain
Reservation(seats Int)
```

```aiv
valid r Reservation = r.seats > 0 && r.seats <= 8

main key next Reservation prior =
  let t = protocol.begin(next)
  key != "" && protocol.inspect(t, valid) -> protocol.commit(t)
  _ -> protocol.cancel(t, "invalid")
```

```output
OK · 2 modules · 2 functions · types, architecture, and effects
```

`begin` opens the vote on the new record, and `commit` and `cancel` close it. The guide on [transactions and votes](transactions-and-votes.md) explains the rest of this program.

Most rules do not need this module. They return one of the two values of [aiv/tx](aiv-tx.md), and that is the answer. Use this one if the rule has several steps and you want Aiv to check that each path votes once.

## Types

### Borrow

Permission to read the record of a transaction. `borrow` returns one.

### Failure

`Expired` says that an answer belongs to a view that is no longer the current one.

### Request

A question that a view has asked. It ends with an answer or with `drop`. It also ends when its view is closed or opened again.

### Transaction

An open vote on a change. It has to end in `commit` or `cancel`.

### View

An open screen, with a name and a generation. It has to be closed.

## Functions

### ask

Opens a question for a view and returns it as a `Request`.

Pass the request to `reply` when the answer arrives, or to `drop` if you no longer need it.

### begin

Opens the vote on a new record.

### borrow

Lends the record of a transaction for reading, while the vote stays open.

### cancel

Closes the vote and refuses the change, with a reason.

### close

Closes a view. The questions that are still open stop being valid.

### commit

Closes the vote and accepts the change.

### drop

Gives up on a question.

### inspect

Passes the record of a transaction to a pure function and returns its result.

### open

Opens a view with a name and a generation.

### read

Returns the record behind a `Borrow`.

### reopen

Opens the view again, with the next generation. The old view and its questions stop being valid.

### reply

Answers a question, if the view is still current.

It takes the view, the question, a generation and the answer. The generation is the one that the screen has when the answer arrives, and the program has to know it. If it is the generation of the view, the result is `Ok` with the answer. If not, it is `Error(Expired)`.

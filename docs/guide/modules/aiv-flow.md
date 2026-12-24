# aiv/flow

Process a list of events in order, with safe repeats.

Many programs receive events that change something: add two seats, remove one, add two again. Three things go wrong all the time. The same event arrives twice. Two events with the same number say different things. An event is based on a state that has changed in the meantime.

`flow.run` takes care of those three. You supply four small functions that know about your data.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/flow"]
grants = ["Print"]
```

```aiv
Event = Add(id Int, seen Int, seats Int)
main!Print =
  let first = Add(id: 1, seen: 0, seats: 2)
  let second = Add(id: 2, seen: 1, seats: 3)
  let changed = Add(id: 1, seen: 0, seats: 9)
  let late = Add(id: 3, seen: 0, seats: 1)
  let codes = Codes(success: "ok", conflict: "conflict", stale: "stale")
  [first, second, first, changed, late], 0, hall, gate, add, show, codes |> flow.run lines print
hall _event = "main hall"
gate _seats event = case event
  Add(id, seen, ..) -> Change(id, seen)
add seats event _version = case event
  Add(seats: more, ..) -> Ok(seats + more)
show seats version code = f"$code: $seats:d seats, version $version:d"
lines replies = case replies
  [] -> ""
  [reply] -> reply
  [reply, ..rest] -> reply <> "\n" <> lines(rest)
```

```output
ok: 2 seats, version 1
ok: 5 seats, version 2
ok: 2 seats, version 1
conflict: 5 seats, version 2
stale: 5 seats, version 2
```

There is one reply for each event:

- The first two events add seats, and the version goes up by one each time.
- The third is the first one again. It changes nothing and gets the reply that it got before.
- The fourth has the number of the first one and other data, so it is a conflict.
- The fifth was based on version 0, and the hall is already at version 2, so it is stale.

`flow.run` works on a list in memory. It is one of the few functions that accept other functions, and those have to be pure.

## Types

### Codes

The three answers that `run` gives by itself.

`success` is for a change that worked, `conflict` for a number that comes back with other data, and `stale` for a change based on an old version. They can be strings, numbers or a type of yours.

### Gate

What to do with an event.

`Read` replies with the current state and the code `success`, and changes nothing. `Deny` refuses the event with a code. `Change` accepts it, with the number of the event and the version that it is based on.

## Functions

### run

Processes the events in order and returns one reply for each.

It takes seven arguments:

1. the list of events
2. the state at the start, which has version 0
3. a function that says which thing an event is about, such as one hall among several. Each one has its own state and version
4. a function that receives the state and the event and returns a `Gate`
5. a function that receives the state, the event and the new version. It returns `Ok` with the new state, or `Error` with a code
6. a function that builds the reply from the state, its version and a code
7. the `Codes`

A change that returns `Error` leaves the state and the version as they were. Only successful changes are remembered, so an event that failed can be sent again.

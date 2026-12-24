# aiv/tx

The answer of a program when a service asks whether to store a change.

A service that stores records asks the program about each change. The program answers with one of the two values of this module. It never writes anything by itself. The guide on [transactions and votes](transactions-and-votes.md) shows a complete one.

```toml
entry = "seat"

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_SHOP_KEY"

[postgres]
role = "aiv_shop"
```

```forms
aivk form modules/seat exports=main imports=aiv/tx,shop
aivk form modules/shop exports=none
```

```aiv shop
Booking(seats Int)
```

```aiv
main key next Booking prior = case prior
  Error(Nil) if next.seats > 0 && next.seats <= 8 -> Commit
  Error(Nil) -> Reject("Between 1 and 8 seats")
  Ok(_) -> Reject("A booking does not change")
```

```output
OK · 2 modules · 1 function · types, architecture, and effects
```

If the project has a form in [`contracts/access`](access-and-roles.md) and the rule needs only the new record, it can be shorter. `main next Booking = next.seats > 0` returns a `Bool`, and the service reads `True` as a commit.

For a rule with several steps, [aiv/protocol](aiv-protocol.md#a-vote-on-a-change) gives the same answer in another way. With it, Aiv checks that each path votes exactly once.

## Types

### Decision

The answer of the program.

`Commit` accepts exactly the record that the program received. `Reject` refuses it, with a reason. The person who asked does not see the reason.

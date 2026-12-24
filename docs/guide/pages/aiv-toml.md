# aiv.toml

This page lists what the file `aiv.toml` of a project can hold. The guide on [modules and permissions](modules-and-permissions.md) explains how to use the first tables.

The file says what a program may do, and the source cannot go beyond it. It is an ordinary [TOML](https://toml.io) file. The Kit refuses a name that it does not know, so a typing mistake cannot pass unnoticed:

```toml
entry = "main"

[modules.main]
export = ["main"]
```

```aiv
main = 1
```

```output
A000 · aiv.toml · TOML parse error at line 4, column 1
  |   |
  | 4 | export = ["main"]
  |   | ^^^^^^
  | unknown field `export`, expected one of `imports`, `exports`, `grants`, `calls`
```

## A project

### entry

The module in which the program starts. It has to export `main`.

### modules

One table for each module under `src`, with the path of its file as the name. A path with `/` goes in quotes, as in `[modules."shop/order"]`.

| Field | Holds | If you leave it out |
|---|---|---|
| `exports` | the functions that other modules can use | nothing |
| `imports` | the modules that this one can use, of the project or of Aiv | nothing |
| `calls` | the functions of other modules of the project that it may call. Aiv's own modules do not need it, except [aiv/once/NAME](aiv-once-name.md) | everything that they export |
| `grants` | the effects that it may have | none |

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "shop/order"]
calls = ["shop/order.label"]
grants = ["Print"]

[modules."shop/order"]
exports = ["label", "total"]
```

```aiv shop/order
label id = "Order " <> id
total seats = seats * 8
```

```aiv
main!Print = "a7" |> order.label print
```

```output
Order a7
```

These are the grants:

| Grant | Lets the module |
|---|---|
| `Print` | print |
| `Trace` | [log a place](aiv-observe.md) of the program |
| `Clock` | read [the time](aiv-clock.md) |
| `Abort` | stop the program |
| `Read`, `Write` | use [the store](aiv-store.md) that all modules share |
| `Read<NAME>`, `Write<NAME>` | use [a store of its own](aiv-store-name.md) |
| `Http<NAME>` | call [an outside service](contracts.md#using-it-in-the-program) |
| `External` | use [Gleam and Elixir packages](gleam-and-elixir-packages.md) |
| `Machine` | use the memory and the kernel on [Linux ARM64](linux-arm64.md#talking-to-the-machine) |

### inputs

The parameters of a function, in order, each with a type of the project. The source then writes only their names, and cannot change them:

```toml
entry = "main"

[modules.main]
exports = ["main", "total"]
imports = ["aiv/console", "shop"]
grants = ["Print"]

[modules.shop]
exports = []

[inputs]
"main.total" = ["order:shop.Order", "price:shop.Price"]
```

```aiv shop
Order(seats Int)
Price(euros Int)
```

```aiv
main!Print = Order(3), Price(8) |> total label print
total order price = order.seats * price.euros
label n = f"$n:d euros"
```

```output
24 euros
```

The types have to come from a module that holds only types. `Int` or `String` alone are refused, because two of them could be swapped.

### intent

What a function is for. `goal` and `params` are sentences for whoever reads the function with `aivk describe`. `via` names a function that it has to call directly, and Aiv checks that:

```toml
entry = "main"

[modules.main]
exports = ["main", "bill"]
imports = ["aiv/console"]
grants = ["Print"]

[intent."main.bill"]
goal = "Write the amount that a group pays"
params = { seats = "people in the group" }
via = "main.total"
```

```aiv main
main!Print = 3 |> bill print
bill seats = seats |> total label
total seats = seats * 8
label n = f"$n:d euros"
```

```run
aivk describe main.bill shop
```

```output
public main.bill(seats Int) -> String
Pure
Calls main.label,main.total
Called by main.main
Declared {"goal":"Write the amount that a group pays","params":{"seats":"people in the group"},"via":"main.total"}
```

## A service

A service on PostgreSQL has more tables. Its guides explain them. They stay in this file: contracts, in the folder `contracts`, are only for services outside the program.

| Table | Says |
|---|---|
| `encryption` | the cipher, a name for the key, and the variable that holds it. The key itself never goes into the file |
| `postgres` | the role of the database that the service uses |
| `access` | which readers see each field, and how many reviews a publication needs |
| `web` | the address of the service and what it offers there |
| `web.ui` | the page that the server renders |
| `web.records` | the operations on the records of a project |
| `web.collections` | the lists that belong to a record |

A transaction needs the first two, and Aiv refuses a project that leaves them out:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/tx", "shop"]

[modules.shop]
exports = []
```

```aiv shop
Order(seats Int)
```

```aiv
main key next Order prior =
  next.seats > 0 -> Commit
  _ -> Reject("empty")
```

```output
P401 · Transactions and protected replies require [encryption] cipher, key_id, key_env and [postgres] role in aiv.toml. Plaintext is unavailable.
```

## Other services and packages

| Table | Says |
|---|---|
| `outbound.NAME` | another way to describe an outside service. Nobody can sign this table, so it reaches only a test server on the same machine. Use [a contract](contracts.md) instead |
| `dispatch` | which decisions the [queue of deliveries](delivery-and-recovery.md) sends, and where |
| `external` | with `policy`, how strictly to check the published warnings about the Gleam and Elixir packages that Aiv can use: `strict`, `warn` or `skip` |
| `transitions` | for a function that moves amounts between balances, the names of its balances, of its other numbers and of its inputs. The command `aivc` compiles such a function to a native program. The repository has one in `examples/transfer` |

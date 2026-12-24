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

A service on PostgreSQL has more tables:

| Table | Says |
|---|---|
| `encryption` | the cipher, a name for the key, and the variable that holds it. The key itself never goes into the file |
| `postgres` | the role of the database that the service uses |
| `ui` | with `compatibility`, for which browsers the page of the service is made: `baseline` or `modern` |

`postgres` can also name [several servers](deployment.md), with `shards` and `rebalance`.

Who may see what, and what the service offers, is no setting. It is in [forms](#forms-in-contracts) that only the Kit writes.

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
| `external` | with `policy`, how strictly to check the published warnings about the Gleam and Elixir packages that Aiv can use: `strict`, `warn` or `skip` |

## Forms in contracts

Who sees what, what a program offers and what it calls outside are contracts. Each of them has a form in the folder `contracts`, and only the command `aivk form` writes one. `aivk form` without a name lists the forms of a project and what is still open in them.

The file of a form holds the names of its fields and their values. If a later version of the Kit has other fields, it says so with the code `U012`, and `aivk form NAME --update` writes the form with the new fields. It keeps every value that still has a field.

| Form | Says |
|---|---|
| [`access/RECORD`](access-and-roles.md) | who may read each field of a record, and how many people approve a publication |
| [`web/NAME`](first-web-service.md) | that the program answers under this address, and whether it lists its records |
| [`queries/NAME`](access-and-roles.md) | a function that the service offers, and the fields that it reads |
| [`collections/NAME`](lists-and-documents.md) | a list inside a record, with its size and who changes it |
| [`records/NAME`](records.md) | child records that only operations of the program create and change |
| [`pages/NAME`](server-rendered-pages.md) | the functions that draw and change the page of a service |
| [`outbound/NAME`](contracts.md) | a service outside the program, with its address and its calls |
| [`queue/RECORD`](delivery-and-recovery.md) | which call a record asks for in each state |
| `visible/TABLE` | the columns of a table that SQL can show |
| `transitions/MODULE` | the balances of a function that moves amounts between them. Its other numbers and its inputs are types in a file beside the form. The command `aivc` compiles such a function to a native program. The repository has one in `examples/transfer` |

# aiv.toml

This page lists what the file `aiv.toml` of a project can hold, and then the forms in the folder `contracts`, which say what the program may do.

`aiv.toml` is an ordinary [TOML](https://toml.io) file with the settings of a project. The Kit refuses a name that it does not know, so a typing mistake cannot pass unnoticed:

```toml
entry = "main"
start = "main"
```

```forms
aivk form modules/main exports=main
```

```aiv
main = 1
```

```output
A000 · aiv.toml · It has no start. It holds entry, [design], [encryption] and [postgres], and a contract is a form in contracts/.
```

## Settings

| Name | Says |
|---|---|
| `entry` | the module in which the program starts. It has to export `main`, except in a project whose program is [the pages of a site](a-site.md). A service with [roles](access-and-roles.md) has no `entry`: a form such as `access/task` says that it starts with `main` in `src/task.aivl`, which is the rule of a task |
| `design` | the [contrast](#the-contrast-of-a-text) that a text of a site needs |
| `encryption` | the cipher, a name for the key, and the variable that holds it. The key itself never goes into the file |
| `postgres` | the role of the database that the service uses |

Only a service on PostgreSQL needs `encryption` and `postgres`. `postgres` can also name [several servers](deployment.md), with `shards` and `rebalance`, and say in `backup_days` for how many days [your backups](erasing-a-person.md#backups) live.

A transaction needs `encryption` and `postgres`, and Aiv refuses a project that leaves them out:

```forms
aivk form modules/main exports=main imports=aiv/tx,shop
aivk form modules/shop exports=none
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

### The contrast of a text

Every text of a site needs a contrast of 4.5:1 with the color behind it, except on a button that is [out of use](icons-and-states.md#chosen-on-and-out-of-use). `aivk check` refuses less, in a [pair of colors](aiv-style.md#measure-every-pair) with `H015` and [in Chromium](judging-a-page.md#text-and-background-colors) with `Y025`. The table `design` changes that for a project:

| Name | Says |
|---|---|
| `contrast` | the least contrast, a number from 1 to 21. Without it, 4.5 |
| `low_contrast` | the pairs that pass with less, each as the Kit prints it, first the text and then the color behind it |

This site has the gray of a brand, which the owner of the design wants to keep:

```toml
entry = "main"

[design]
low_contrast = ["#777777 on #ffffff"]
```

```forms
aivk form modules/sitemap exports=none
aivk form modules/looks exports=none
aivk form modules/main exports=view imports=aiv/html,sitemap,looks
aivk form modules/brand exports=dress imports=looks,aiv/colors,aiv/style
aivk form pages/sitemap view=main.view Home.path=/
aivk form looks/looks dress=brand.dress
```

```aiv sitemap
Page = Home
```

```aiv looks
Look = Card
```

```aiv brand
dress look = case look
  Card -> [On(colors.pair("#ffffff", "#777777"))]
```

```aiv main
view page = case page
  Home -> Html(lang: "en", title: "Ferry", head: html.stylesheet("/look.css"), before: [], main: title, after: [])
title = [html.look(Card), html.text("Ferry")] |> html.h1
```

```run
aivk check shop --no-browser | grep '^Contrast'
```

```output
Contrast · Card · #777777 on #ffffff · 4.48:1
Contrast · aiv.toml accepts #777777 on #ffffff
```

A check that passes still lists the exceptions and any change to the minimum, including a higher one. With `--json`, look in `judged.design`. Prefer a pair to a lower number, which also lets through every other text of the site. No setting accepts a text with the color behind it. In a [service with pages](pages-of-a-service.md) these settings change no rule, so nobody has to activate anything.

An agent that writes the program can also write this file. In a project with [an outside service](contracts.md) the approval of its contract covers `aiv.toml`. Elsewhere somebody has to read these lines.

## Forms in contracts

What a module may do, who sees what, what a program offers and what it calls outside are contracts. Each of them has a form in the folder `contracts`, and only the Kit writes one, mostly with the command `aivk form`. `aivk form` without a name lists the forms of a project and what is still open in them.

The file of a form holds the names of its fields and their values. If a later version of the Kit has other fields, it says so with the code `U012`, and `aivk form NAME --update` writes the form with the new fields. It keeps every value that still has a field.

| Form | Says |
|---|---|
| [`modules/MODULE`](modules-and-permissions.md) | what a module may use and do, and what others may use of it |
| [`access/RECORD`](access-and-roles.md) | who may read each field of a record, who may share it, and how many people approve a publication |
| [`web/NAME`](first-web-service.md) | that the program answers under the address `/NAME`, and whether it lists its records |
| [`queries/NAME`](access-and-roles.md) | a function that the service offers, and the fields that it reads |
| [`collections/NAME`](lists-and-documents.md) | a list inside a record, with its size and who changes it |
| [`records/NAME`](records.md) | child records that only operations of the program create and change |
| [`outbound/NAME`](contracts.md) | a service outside the program, with its address and its calls |
| [`pages/MODULE`](a-site.md#the-address-of-each-page) | the address of each page of a site in `path`, and the fields after the `?` in `state`. `view` names the function that gives the pages, `write` the values of the pages that become files, `missing` the page for a wrong address, `failed` the one for a view that stops and `sign_in` the one for somebody who has to sign in. `session_minutes` says how long a browser [stays signed in](pages-of-a-service.md#signing-in-with-a-browser) to a service. `img` lists the other sites whose images a page can show |
| [`acts/MODULE`](forms-and-acts.md#what-each-act-does) | what the service does for each act of a form, in `does`, and the functions `done`, `refused` and `say` with what a person reads |
| [`people/service`](erasing-a-person.md#the-days-to-think-again) | for how many days somebody can come back after an operator has closed them, in `erase_days`. A service with its people in the database can have one such form. Without it there are 7 days |
| [`queue/RECORD`](delivery-and-recovery.md) | which call a record asks for in each state |
| `visible/TABLE` | the columns of a table that SQL can show |
| `transitions/MODULE` | the balances of a function that moves amounts between them. Its other numbers and its inputs are types in a file beside the form. The command `aivc` compiles such a function to a native program. The repository has one in `examples/transfer` |

## The form of a module

Every module under `src` has a form with the path of its file as the name, as in `modules/shop/order`. The source cannot go beyond it. The guide on [modules and permissions](modules-and-permissions.md) explains how to use it.

| Field | Holds | If you leave it out |
|---|---|---|
| `exports` | the functions that other modules can use, or `none` | the form stays open |
| `imports` | the modules that this one can use, of the project or of Aiv | none |
| `calls` | the functions of other modules of the project that it may call, or `any` for each one that they export. Aiv's own modules do not need it, except [aiv/once/NAME](aiv-once-name.md) | none |
| `grants` | the effects that it may have | none |
| `advisories` | how strictly to check the published warnings about the [Gleam and Elixir packages](gleam-and-elixir-packages.md) that the module uses: `strict`, `warn` or `skip`. If modules differ, the strictest one counts | `strict` |

```forms
aivk form modules/main exports=main imports=aiv/console,shop/order calls=shop/order.label grants=Print
aivk form modules/shop/order exports=label,total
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
| `Person` | ask whether [somebody has signed in](aiv-person.md) |
| `Abort` | stop the program |
| `Read`, `Write` | use [the store](aiv-store.md) that all modules share |
| `Read<NAME>`, `Write<NAME>` | use [a store of its own](aiv-store-name.md) |
| `Http<NAME>` | call [an outside service](contracts.md#using-it-in-the-program) |
| `External` | use [Gleam and Elixir packages](gleam-and-elixir-packages.md) |
| `Machine` | use the memory and the kernel on [Linux ARM64](linux-arm64.md#talking-to-the-machine) |

### Parameters

A file beside the form, `contracts/modules/NAME.aivl`, can fix the parameters of a function, in order, each with a type of the project. Those of `total` have the name `TotalInput`. The source then writes only their names, and cannot change them:

```forms
aivk form modules/main exports=main,total imports=aiv/console,shop grants=Print
aivk form modules/shop exports=none
```

```aiv contracts/modules/main
TotalInput(order Order, price Price)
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

The types have to come from a module that holds only types. `Int` or `String` alone are refused, because two of them could be swapped. If two modules declare a type with the same name, write the module too, as in `shop.Order`.

### What a function is for

A form can also say something about one function, with the name of the function in front. `goal` and `params` are sentences for whoever reads the function with `aivk describe`. `via` names a function that it has to call directly, and Aiv checks that:

```forms
aivk form modules/main exports=main,bill imports=aiv/console grants=Print bill.via=main.total 'bill.goal=Write the amount that a group pays' 'bill.params=seats "people in the group"'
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

`effects` is for the sources in [Gleam](gleam-and-elixir-packages.md). It lists what an exported function does, and without it the function has to be pure. In an Aiv source the header says that. A project in Gleam has the same `aiv.toml`, and no other forms than those of its modules and `visible/TABLE`. `aivk check-gleam` checks it, and `aivk generate --gleam` makes the plan of its tables.

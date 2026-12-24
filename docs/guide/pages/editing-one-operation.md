# Editing one operation

In this guide we change a single function and check the change before it reaches the project. This is how several agents can work on one program without getting in each other's way.

We use the shop of the guide on [learning on demand](learning-on-demand.md):

```forms
aivk form modules/main exports=bill,main imports=aiv/console,price calls=price.discount,price.total grants=Print
aivk form modules/price exports=discount,total
```

```aiv price
total seats = seats * 8
discount total member =
  member && total > 20 -> total - 5
  _ -> total
```

```aiv main
main!Print = 3, True |> bill print
bill seats member = seats |> price.total price.discount(member) label
label total = f"$total:d euros"
```

## Trying a new body

`aivk fill` reads a new body for a function and checks the whole project with it. We write only what goes after the `=`:

```run
echo 'seats |> price.total label' | aivk fill main.bill shop
```

```output
{"ok":true,"operation":"main.bill"}
```

The body fits. The Kit has not written anything, and the project is as it was.

A body cannot do more than the function was allowed to do. `bill` has no effects, so this one is refused:

```run
echo 'print("free")' | aivk fill main.bill shop
```

```output
{"code":"E201","column":30,"file":"src/main.aivl","line":2,"message":"Print exceeds the contract of main.bill (main.bill → print).","ok":false}
```

With `--emit`, the command prints the whole module with the new body, and you decide where to save it:

```run
echo 'seats |> price.total label' | aivk fill main.bill shop --emit
```

```output
main!Print = 3, True |> bill print
bill seats member Bool = seats |> price.total label
label total = f"$total:d euros"
```

Look at `member Bool`. The new body does not use `member`, so its type can no longer be worked out. The Kit writes it down, because the function has to keep the same parameters.

## A ticket for an agent

`aivk ticket` prints everything that an agent needs for one function: the same card as `aivk teach`, and a `base` that identifies the state of the project.

```run
aivk ticket main.bill shop
```

```output
{"base":"…",
 "markdown":"bill seats Int member Bool->String\nBody only.…",
 "operation":"main.bill",…}
```

You can send it to an agent that does not see the project at all. The agent answers with a body.

## Putting answers together

`aivk compose` checks several answers at once. Each one has the operation, the `base` of its ticket and the body:

```json answers.json
[{"operation": "main.bill", "base": "BASE", "body": "seats |> price.total label"}]
```

```run
aivk compose shop --allow main.bill < answers.json
```

```output
{"base":"…",
 "modules":{"main":"main!Print = 3, True |> bill print\nbill seats member Bool = seats |> price.total label\n…"},
 "ok":true}
```

`--allow` names each operation that may change, and the answers have to cover exactly those. If the project has changed since the ticket, the `base` no longer matches and the Kit asks for a new one:

```aiv price
total seats = seats * 9
discount total member =
  member && total > 20 -> total - 5
  _ -> total
```

```run
aivk compose shop --allow main.bill < answers.json
```

```output
{"code":"C006","column":null,"file":null,"line":null,"message":"The project or compiler changed. Issue fresh tickets and review the bodies against the new base.","ok":false}
```

Like `fill --emit`, `compose` prints the result and does not write it to the project.

## What the change reaches

After a change, `aivk impact` compares two copies of the project and lists what is worth reading. We keep a copy, and then change the discount:

```run
cp -R shop before
```

```aiv price
total seats = seats * 9
discount total member =
  member && total > 20 -> total - 6
  _ -> total
```

```run
aivk impact shop --baseline before
```

```output
callers 3/5 functions · verify all
* price.discount
+ main.bill
+ main.main
```

The star marks the function that changed, and the plus signs those that call it, directly or not. `verify all` is a reminder. The list says where to look first, and the whole program still needs its tests.

# Modules and permissions

In this guide we divide a program into modules and decide what each one may use, call and look at.

## One file, one module

Each file under `src` is a module, and its name is the path of the file. `src/price.aivl` is the module `price`, and `src/shop/order.aivl` is `shop/order`.

Each module has a form, `contracts/modules/NAME.aivf`. There we say what it offers to the others and what it uses. Only the Kit writes a form. The command for it is `aivk form`, and we run it in the folder of the project:

```forms
aivk form modules/main exports=main imports=aiv/console,price calls=price.total grants=Print
aivk form modules/price exports=total
```

This is `src/price.aivl`:

```aiv price
total seats = seats * each
each = 8
```

And this is `src/main.aivl`. It writes the name of the module before the function:

```aiv
main!Print = 3 |> price.total label print
label n = f"$n:d euros"
```

```output
24 euros
```

`price` exports `total` and nothing else, so `main` cannot use `each`:

```aiv
main!Print = price.each |> label print
label n = f"$n:d euros"
```

```output
T001 · Use of private value
  `price` does define `each`, but it is private and cannot be accessed by
  other modules.
  src/main.aivl:1:20
  | main!Print = price.each |> label print
  |                    ^
  If the contract should allow it: aivk form modules/price exports+=each
```

The last line is the command that would allow it, with the real names. `+=` adds one entry to a list and keeps the others, and `-=` takes one out. Aiv never runs the command by itself. Whether `each` should be public is a decision, so somebody has to make it.

A file without a form is not allowed to do anything, and Aiv refuses the project until it has one. The message names that command too.

In every guide so far the source had no import lines, and there are none here either. The imports are in the forms. `aivk form modules/main` shows what the module `main` may do.

If an import is missing, Aiv names the module:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
aivk form modules/price exports=total
```

```aiv price
total seats = seats * 8
```

```aiv
main!Print = 3 |> price.total label print
label n = f"$n:d euros"
```

```output
A002 · main does not import price.
  src/main.aivl:1:19
  | main!Print = 3 |> price.total label print
  |                   ^
  If the contract should allow it: aivk form modules/main imports+=price
```

The operator is the person who decides what a program may do, so the command is theirs. Aiv's own modules have to be in `imports` too, so `dict.new` without `aiv/dict` gives the same message.

## Allowing some calls

A module can import another one and still not be allowed to call everything in it. `calls` lists the operations that it may use. The functions of Aiv's own modules, such as `print`, do not have to be in the list:

```forms
aivk form modules/main exports=main imports=aiv/console,price calls=price.total grants=Print
aivk form modules/price exports=total,discount
```

```aiv price
total seats = seats * 8
discount total = total - 5
```

```aiv
main!Print = 3 |> price.total price.discount label print
label n = f"$n:d euros"
```

```output
A010 · main.main calls price.discount, and the contract of main does not allow that call. It allows price.total.
  src/main.aivl:1:31
  | main!Print = 3 |> price.total price.discount label print
  |                               ^
  If the contract should allow it: aivk form modules/main calls+=price.discount
```

A form that says nothing about `calls` allows none. With `calls=any`, the module may use everything that its imports export. Aiv's own module [aiv/once/NAME](aiv-once-name.md) is an exception, and its functions have to be in the list.

## Grants belong to a module

`main` has the grant `Print`. That does not let `price` print:

```forms
aivk form modules/main exports=main imports=aiv/console,price calls=price.total grants=Print
aivk form modules/price exports=total imports=aiv/console
```

```aiv price
total!Print seats =
  _ = print("Calculating")
  seats * 8
```

```aiv
main!Print = 3 |> price.total label print
label n = f"$n:d euros"
```

```output
E301 · price.total uses print, and the contract of price does not grant Print.
```

This is why it pays to have small modules. The one that calculates prices has no grants, so no change to it can start to print or to write.

## Sharing types

A module that holds only types shares them with every module that imports it:

```forms
aivk form modules/main exports=main imports=aiv/console,price,shop calls=price.total grants=Print
aivk form modules/price exports=total imports=shop
aivk form modules/shop exports=none
```

```aiv shop
Order(id String, seats Int)
```

```aiv price
total order Order = order.seats * 8
```

```aiv
main!Print = Order(id: "a7", seats: 3) |> price.total label print
label n = f"$n:d euros"
```

```output
24 euros
```

We write `Order`, without the module. Functions carry the name of their module, and types do not, unless two modules declare a type with the same name. The types of [a store](aiv-store-name.md) always do, as in `pages.Key`, because every store has its own.

## Types that belong to a module

If a type stands next to functions, it belongs to that module. Others can hold a value and pass it on, but only its own module can build one or look inside.

That is useful when a value is proof of something. Here only `review` can produce a `Reviewed`, and it asks for a name:

```forms
aivk form modules/main exports=main imports=aiv/console,chapter calls=chapter.review,chapter.title grants=Print
aivk form modules/chapter exports=review,title
```

```aiv chapter
Reviewed(title String, by String)
review title by =
  by == "" -> Error("A review needs a name")
  _ -> Ok(Reviewed(title, by))
title item Reviewed = item.title
```

```aiv
main!Print = "The Threshold", "Bo" |> chapter.review show print
show result = case result
  Ok(item) -> "Ready: " <> chapter.title(item)
  Error(why) -> why
```

```output
Ready: The Threshold
```

`main` cannot make up a chapter that nobody reviewed:

```aiv
main!Print = print("Ready: " <> chapter.title(item))
item = Reviewed(title: "The Threshold", by: "nobody")
```

```output
T008 · Only chapter builds Reviewed. Call chapter.review(title,by).
```

A function that takes a `Reviewed` does not have to check again. If it has the value, somebody has reviewed the chapter.

## Fixing the shape of an operation

A contract can also fix the parameters of a function. They are types in a file with the name of the form, `contracts/modules/main.aivl`. `FitsInput` holds the parameters of `fits`:

```forms
aivk form modules/main exports=fits,main imports=aiv/console,shop grants=Print
aivk form modules/shop exports=none
```

```aiv contracts/modules/main
FitsInput(party Party, room Room)
```

```aiv shop
Party(size Int)
Room(size Int)
```

The code then lists only their names:

```aiv
main!Print = Party(4), Room(6) |> fits show print
fits party room = party.size <= room.size
show ok =
  ok -> "They fit"
  _ -> "Too many people"
```

```output
They fit
```

Nobody can change what `fits` receives by editing the source, not even the order:

```aiv
main!Print = Party(4), Room(6) |> fits show print
fits room party = party.size <= room.size
show ok =
  ok -> "They fit"
  _ -> "Too many people"
```

```output
D002 · main.fits · Expected party:shop.Party from the input contract.
```

In the same way, `via` makes a call obligatory. Here `main` has to go through `sign`:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print main.via=main.sign
```

```aiv
main!Print = print("To Lima")
sign town = "To " <> town
```

```output
D001 · main.main · Expected a direct call to main.sign.
```

The string is the same as the one that `sign` would build, and Aiv refuses it all the same. It checks the call, not the result.

So a person who approves the forms knows the limits of the program, however its code changes. In the last guide of this group we use what we know to write a program that answers requests.

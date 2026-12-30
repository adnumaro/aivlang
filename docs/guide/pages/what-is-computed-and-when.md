# What is computed and when

In this guide we look at what a built program does with each definition. Some values are ready before the program starts, others are computed at their first use and kept, and a name that changes cannot be written at all. The guide describes a program that `aivk build` makes for the Erlang virtual machine, and one section says what is different on the other targets.

## A value is a function without parameters

This project has two modules. `price` exports four values and one function:

```forms
aivk form modules/main exports=main,heading imports=aiv/console,price calls=price.title,price.total grants=Print
aivk form modules/price exports=title,each,label,fares,total imports=aiv/dict
```

```aiv price
title = "Fares"
each = 4 * 2
label = title <> note
note = " of the day"
fares = fill(3, dict.new)
total seats = seats * each
fill seat table = case seat
  0 -> table
  _ -> fill(seat - 1, dict.insert(table, seat, seat * each))
```

```aiv main
main!Print = 3 |> price.total line print
line sum = f"$sum:d euros, " <> heading
heading = price.title <> " today"
```

`aivk context` lists what a module has:

```run
aivk run shop
aivk context price shop
```

```output
24 euros, Fares today
price · direct grants {}
Local functions
  price.each  fn() -> Int ! {}
  price.fares  fn() -> Dict(Int, Int) ! {}
  price.fill  fn(Int, Dict(Int, Int)) -> Dict(Int, Int) ! {}
  price.label  fn() -> String ! {}
  price.note  fn() -> String ! {}
  price.title  fn() -> String ! {}
  price.total  fn(Int) -> Int ! {}
...
```

`title` and `total` have the same shape in that list: `fn`, the types of the parameters, the type of the result, and the effects between braces. Aiv has one kind of definition, and a value is a function that takes nothing. So a use of `title` means a call.

That does not mean that every use computes the value. The program computes it once, or not at all.

## A value that is written out

The repository has a small program that asks a built project about a definition without parameters. We write `$AIV` for the folder of the repository:

```run
aivk build shop
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.title price.each
```

```output
Built · …
price.title is a constant
price.each is a constant
```

The build multiplied `4 * 2`, and the built module holds `8`. A use hands over what is there. It computes nothing and takes no memory, however often the program uses the name. That is what the answer calls a constant.

You can see in the source which definitions are constants. Their value is written out: strings, numbers, `True` and `False`, constructors, tuples, records, lists, and operators between them. It names no other definition, calls nothing, and has no `case` and no names of its own. Its length makes no difference, and neither does whether the definition is exported.

## A value that is computed once

The other two values that `price` exports, `label` and `fares`, are not written out:

```run
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.label price.fares price.fares=aiv/dict.insert/3
```

```output
price.label is computed once
price.fares is computed once
price.fares calls aiv/dict.insert 3 times
```

The first use computes the value and keeps it, and every later use finds it. `fares` needs a call. `label` only names two other definitions, and that is enough: every definition without parameters and without effects that is not written out is computed once.

A definition with an effect is not one of these values, and that is also true while its header does not say the effect. We look at one [below](#a-name-that-changes).

The last argument of the command has a `=`. It asks how often the first use of the name before the `=` calls the function after it. The `/3` is the number of parameters of `dict.insert`, and not a number of calls. The answer `is computed once` above says that a second use called nothing and gave the same value.

The rule does not depend on the module. `heading` in `main` names the title of `price`, and it is computed once too:

```run
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript main.heading main.heading=price.title/0
```

```output
main.heading is computed once
main.heading calls price.title 1 time
```

All processes of the program share the value. If several of them reach the first use at the same moment, one process computes the value and the others wait for it. We let 100 processes ask for the dictionary at once, and we count how often all of them together call `dict.insert`. `*100` after a name stands for the 100 processes, and the quotes keep the shell from reading the `*`:

```run
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript 'price.fares*100' 'price.fares*100=aiv/dict.insert/3'
```

```output
price.fares is one value in 100 of 100 processes
100 uses of price.fares call aiv/dict.insert 3 times
```

The three calls are those of one computation.

The program computes the value in a process of its own, and not in the one that asked first. So the computation goes on if that one ends. A service ends the code of a request after one second. A value that takes longer fails that request, and it is there for a later one.

## When a value fails

If the code of a value fails, every process that waits for the value gets the same failure. The program keeps nothing, and the next use starts again. The message of a console program names the definition or a function that it needed. It does not say who used the value.

The process that computes can also be ended from outside, for example because it needs more memory than it may use. That is no failure of the code. Each process that waits then has the value computed once more, and it fails if that computation is ended too.

Two values that need each other can never be ready, and `aivk check` refuses them:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
```

```aiv
main!Print = print(tide)
tide = "tide of " <> moon
moon = "moon of " <> tide
```

```output
T006 · tide always uses moon, and moon always uses tide, so neither ever gives a value. Remove one of these uses.
```

A condition does not help here. A definition without parameters takes the same rows each time, because nothing that it decides on can change. So `aivk check` also refuses a use in a row of a decision, in an arm of a `case` or on the right of `&&` and `||`:

```aiv
main!Print = print(tide)
tide = "tide of " <> moon
moon =
  north -> "moon of " <> tide
  _ -> "moon"
north = True
```

```output
T006 · tide always uses moon, and moon uses tide behind a condition. A definition without parameters takes the same rows each time. So either moon never uses tide, or neither ever gives a value. Remove one of these uses.
```

With `north = False` this program would print `tide of moon`, and the check refuses it all the same. The first row of `moon` would never run, and we can leave it out.

A function can take another row in its next call. So the check accepts a function that uses one of the values behind a condition, and it does not work out which row applies. Here `pick` decides with its parameter whether it uses `moon`. For `pick(3)` the program prints `x`, and for `pick(9)` the values need each other:

```aiv main
main!Print = print(tide)
tide = pick(9)
pick n =
  n > 5 -> moon
  _ -> "x"
moon = tide <> "!"
```

```run exit=1
aivk run shop
```

```output
tide needs moon, and moon needs tide, so neither can be computed. Remove one of these uses.
R001 · The program exited with exit status: 1.
```

Such a circle shows only when the program runs. The message names every value of the circle, and `pick` is missing because it is a function. If one of the values is in a module other than `main`, each name has its module before it, as in `price.fares`.

A worker writes the message too, answers that line with an empty one and goes on with the next. A service refuses the request as after any other failure and goes on, and the message is in its error output.

## Where it counts

The rule is about definitions without parameters. A function with parameters computes its result in each call, even if the values are the same as before. In this module the fares depend on the price of a seat:

```forms
aivk form modules/main exports=main imports=aiv/console,price calls=price.sum grants=Print
aivk form modules/price exports=sum imports=aiv/dict
```

```aiv price
sum = add(8, 1000, 0)
add each seat total = case seat
  0 -> total
  _ -> add(each, seat - 1, total + fare(each, seat))
fare each seat = case dict.get(fares(each), seat)
  Ok(amount) -> amount
  Error(_) -> 0
fares each = fill(each, 1000, dict.new)
fill each seat table = case seat
  0 -> table
  _ -> fill(each, seat - 1, dict.insert(table, seat, seat * each))
```

```aiv main
main!Print = price.sum |> line print
line sum = f"$sum:d euros"
```

```run
aivk build shop
escript shop/build/main.escript
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.sum=aiv/dict.insert/3
```

```output
Built · …
4004000 euros
price.sum calls aiv/dict.insert 1000000 times
```

`fare` calls `fares` once for each seat. So the program builds a thousand dictionaries of a thousand fares to add them up once. Aiv does not report this. The result is right, and only the work is wasted.

If the price is always the same, we take the parameter away. Then `fares` is a value, and we can use it by its name wherever we need it:

```aiv price
sum = add(1000, 0)
add seat total = case seat
  0 -> total
  _ -> add(seat - 1, total + fare(seat))
fare seat = case dict.get(fares, seat)
  Ok(amount) -> amount
  Error(_) -> 0
fares = fill(1000, dict.new)
fill seat table = case seat
  0 -> table
  _ -> fill(seat - 1, dict.insert(table, seat, seat * 8))
```

```run
aivk build shop
escript shop/build/main.escript
escript $AIV/tools/cli/tests/fixtures/definitions.escript shop/build/main.escript price.sum=aiv/dict.insert/3
```

```output
Built · …
4004000 euros
price.sum calls aiv/dict.insert 1000 times
```

If the price does change, we build the dictionary once and hand it on. The value of a parameter is computed once, before the call, and so is the value of a [name inside a function](functions.md#names-inside-a-function) in each call of that function. In the version of `price` with the parameter `each`, `sum` would build the dictionary and pass it to `add`, and `add` would pass it to `fare`.

## A name that changes

Nothing in Aiv changes the value of a name. Inside a function, a line can use a name again, and that creates a new one for the lines below it:

```aiv
main!Print =
  seats = 2
  print(f"$seats:d of " <> total)
seats = 40
total = f"$seats:d"
```

```output
2 of 40
```

The `seats` of `main` hides the other one in the line below it. `total` still finds 40. Outside a function a name can have only one definition:

```aiv
main!Print = print(f"$seats:d")
seats = 40
seats = 39
```

```output
P003 · Duplicate equation for seats.
```

So a value that changes while the program runs is not a definition. It lives outside the program, for example in a [store](effects.md#following-the-calls), and reading it is an effect. Here we write `left` as if it were a value:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/store grants=Print,Read,Write
```

```aiv main
main!Print,Read,Write =
  _ = store.put("seats", "3")
  before = left
  _ = store.put("seats", "2")
  print(before <> " then " <> left)
left = case store.get("seats")
  Ok(text) -> text
  Error(_) -> "none"
```

```run
aivk build shop
cat shop/src/main.aivl
escript shop/build/main.escript
```

```output
Corrected src/main.aivl · 3 lines · header of left
  2 lines in src/main.aivl · Each use of a declaration with effects runs them again.
    -   before = left
    +   before = left()
The files on disk have the new lines. A copy from before this build is out of date.
Built · …
main!Print,Read,Write =
  _ = store.put("seats", "3")
  before = left()
  _ = store.put("seats", "2")
  print(before <> " then " <> left())
left!Read = case store.get("seats")
  Ok(text) -> text
  Error(_) -> "none"
3 then 2
```

`aivk` saw that `left` reads the store. So the build wrote `!Read` after the name and `()` at each use. If `left` had been a value at the last check, `aivk` would also have [asked whether we meant the change](effects.md#when-a-private-function-does-not-say-it). A definition with an effect is never a constant. Each `left()` reads the store again, and that is why the two uses give different answers.

## What it costs

- The first use waits for the whole computation. In a service, that is every request that needs the value before it is ready.
- A service limits the memory of each request, and the value has to fit in the limit of the request that needs it first. If it does not fit, the computation is ended. Each request that waits has the value computed once more, and it fails if that computation is ended too.
- If the computation of a value never ends, every use waits for it, and one processor core stays busy until the program ends. Nothing that a user sends can change the value, so this happens in the first run that uses it.
- The value stays in memory until the program ends. Nothing removes it, and a value that is used once stays too.
- A kept value that holds another one has a copy of it. If `pair` is `#(fares, 1)`, the program keeps the dictionary twice.
- A later use looks the value up. On a Mac with OTP 29 that took between 23 and 30 nanoseconds, and a constant took 1. If a loop uses the value millions of times, take it once before the loop and pass it to the loop as a parameter.
- The first uses of 10,000 small values took about 40 milliseconds together. The last one took 4 microseconds, as the first did, and the longest took about half a millisecond.
- OTP reserves 1 GB for the constants of all modules and the kept values together. A program that needs more stops. The option `+MIscs` of Erlang reserves more.
- One list in the source can name about a thousand kept values. The Erlang compiler refuses a longer one, and the Kit reports `B002`. It does the same with a list of more than a thousand calls.

`sh bench/values/check.sh` in the repository measures the times and the copy again.

## On the other targets

In a program for [the browser](browser-clients.md) or for [Linux ARM64](linux-arm64.md), a definition without parameters and without effects is computed once too. The first use computes the value, and the program keeps it until the page closes or the program ends. That includes a list or a record that is written out, because these targets would build it again at each use. Values that need each other give the same message there. JavaScript has it in an `Error`, and a program for Linux ARM64 prints it and ends with the status 117.

There is one exception. If the form of a module grants `Machine`, a program for Linux ARM64 keeps no value and computes it at each use. Such a program has no message for values that need each other: it uses up its stack and crashes. Such a program can [give back memory](aiv-machine.md#reset) that a kept value still needs. The grant exists only for that target.

## In short

| What you write | What it is in the built program | What a use does |
|---|---|---|
| A value that is written out | A constant of its module | Takes the constant and computes nothing |
| Any other definition without parameters and without effects | A value that the program keeps | The first one computes the value, and the others look it up |
| A definition with parameters | A function | Computes its result |
| A definition with an effect and without parameters | A function that you call with `()` | Performs the effect again |
| A name inside a function | The result of one line | Uses the result, which each call of the function computes once |
| A name that changes | Nothing, because Aiv has none | |

@checks tools/cli/tests/definitions.rs

The next guide introduces the Kit, the program that checks, runs and builds what we write.

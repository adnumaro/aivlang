# Going through a list

In this guide we do something with every element of a list. Aiv has six functions for that, and each one takes the name of a function that you write.

## Something for each element

`map` calls a function for every element and gives a list with the results:

```aiv
main!Print = ["Ada", "Bo"] |> map(greet) map(print)
greet name = "Hello " <> name
```

```output
Hello Ada
Hello Bo
```

`map(greet)` calls `greet("Ada")` and then `greet("Bo")`. The calls always run in the order of the list, so `map(print)` prints the first line first. Outside a chain the list goes first, as in `map(names, greet)`.

## More values

A function often needs more than the element. Those values follow its name in parentheses, as they do for [a later function of a chain](chains.md#more-values-later-on). The element is always the first value:

```aiv
main!Print = ["Ada", "Bo"] |> map(invite("Lima", 4)) map(print)
invite name town day = f"$name flies to $town on day $day:d"
```

```output
Ada flies to Lima on day 4
Bo flies to Lima on day 4
```

These values are computed once, even when the list is empty. Put any work that should run for each element inside the named function. If rewriting an anonymous function would move that work outside the loop, the Kit asks for a named equation with P007.

The sign `#` stands for the position of the element. Positions start at zero, as in a tuple:

```aiv
main!Print = ["Ada", "Bo"] |> map(line(#)) map(print)
line name at =
  place = at + 1
  f"$place:d. $name"
```

```output
1. Ada
2. Bo
```

## Keeping some and asking about all

`filter` keeps the elements for which the function gives `True`. `all` and `any` ask whether that is so for every element or for at least one. `find` looks for the first one:

```aiv
Seat(row Int, free Bool)
main!Print =
  _ = seats |> filter(is_free) map(label) map(print)
  _ = seats |> any(behind(20)) answer print
  seats |> find(behind(8)) first print
seats = [Seat(row: 4, free: True), Seat(row: 9, free: False), Seat(row: 12, free: True)]
is_free seat Seat = seat.free
behind seat Seat row = seat.row > row
label seat Seat = seat.row |> f"Row $0:d"
answer yes =
  yes -> "yes"
  _ -> "no"
first found = case found
  Ok(seat) -> label(seat)
  Error(Nil) -> "none"
```

```output
Row 4
Row 12
no
Row 9
```

`find` gives `Ok` with the element, or `Error(Nil)` if there is none, and the guide on [results](results-and-errors.md) explains that type. `all`, `any` and `find` stop at the first element that decides the answer. For an empty list `all` gives `True` and `any` gives `False`.

## One result from a list

`fold` carries a result through the list. It starts with a first result, and the function gets the result so far and then the element:

```aiv
main!Print = prices |> fold(0, add) label print
prices = [12, 7, 30]
add total price = total + price
label total = f"$total:d euros"
```

```output
49 euros
```

`add` gets `0` and `12`, then `12` and `7`, then `19` and `30`.

## A list inside a list

One of the six can stand where a function goes. Then it works on each element, which has to be a list:

```aiv
main!Print = [[12, 7], [], [30]] |> map(fold(0, add)) map(label) map(print)
add total price = total + price
label total = f"$total:d euros"
```

```output
19 euros
0 euros
30 euros
```

## Only a name

[A function is not a value](functions.md#a-function-is-not-a-value), and these six do not change that. They take the name of a function where they are called, and nothing can store it or hand it on:

```aiv
main!Print = print("Ready")
greet_all = map(greet)
greet name = "Hello " <> name
```

```output
P003 · map needs its list and gives a result, never a function. Write map(xs, f), or give the list with a pipe, as in xs |> map(f) g.
```

So a function has to have a name before you can use it here. If the names or the types do not fit, Aiv says what the function takes and what it gets:

```aiv
main!Print = ["Ada", "Bo"] |> map(invite) map(print)
invite name town = name <> " flies to " <> town
```

```output
T001 · invite takes 2 values, and map gives it 1 value: the element. Write the others after its name, as in map(xs, f(y)).
```

The Kit knows some other ways to write the same. If the function only calls another one, `aivk build` writes its name:

```aiv
main!Print = ["Ada", "Bo"] |> map(name => invite(name, "Lima")) map(print)
invite name town = name <> " flies to " <> town
```

```output
Ada flies to Lima
Bo flies to Lima
```

```built
main!Print = ["Ada", "Bo"] |> map(invite("Lima")) map(print)
invite name town = name <> " flies to " <> town
```

## What they may do

A function with [effects](effects.md) works here too. Whoever calls `map(print)` has the effect `Print`, as with a call of `print`, and needs the same permission.

If the function gives a [result that can fail](results-and-errors.md), the list has one for each element. Aiv does not let you drop them, as it does not with a single one:

```aiv
main!Print =
  _ = map([1, 2], save)
  print("Saved")
save seat =
  seat > 1 -> Error("full")
  _ -> Ok(seat)
```

```output
T004 · main.main discards a Result. Return it, match Ok and Error, or pass it to a handler.
```

A list of any length works, in a browser and on ARM64 as well. Some things need more than one element at a time, and for those a function calls itself. That is the next guide.

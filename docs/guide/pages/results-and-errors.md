# Results and errors

In this guide we write functions that can fail, and we handle the failure.

## A function that can fail

In Aiv a failure is an ordinary value. There are no exceptions to throw or to catch. A function that can fail says so in its result. It returns `Ok` with a value or `Error` with a reason:

```aiv
main!Print = print(show(seats("4")) <> " / " <> show(seats("many")))
seats text = case text
  "4" -> Ok(4)
  _ -> Error("not a number of seats")
show result = case result
  Ok(n) -> f"$n:d seats"
  Error(reason) -> "Sorry, " <> reason
```

```output
4 seats / Sorry, not a number of seats
```

The type of this result is `Result(Int, String)`: the type of the value first, then the type of the reason. To reach the number, `show` has to go through a `case`, and a `case` has to cover both `Ok` and `Error`. So nobody can use the value and forget that it may be missing.

## Reasons with a type

A string is fine for a person, but a program cannot do much with it. When the caller should react in different ways, declare the reasons as alternatives:

```aiv
Problem = Empty | TooLong(Int)
main!Print = print(reply(check("", 0)) <> " / " <> reply(check("Ada Lovelace", 12)))
check name size =
  name == "" -> Error(Empty)
  size > 10 -> Error(TooLong(size - 10))
  _ -> Ok(name)
reply result = case result
  Ok(name) -> "Welcome, " <> name
  Error(Empty) -> "Please write a name"
  Error(TooLong(extra)) -> f"Remove $extra:d letters"
```

```output
Please write a name / Remove 2 letters
```

If we add a reason later, Aiv points at every `case` that does not handle it.

When there is nothing to say about the failure, use `Nil`, as `dict.get` does:

```aiv
main!Print = "tea" |> price label print
price drink = case drink
  "coffee" -> Ok(3)
  _ -> Error(Nil)
label result = case result
  Ok(n) -> f"$n:d euros"
  Error(Nil) -> "We do not have that"
```

```output
We do not have that
```

## Passing a failure on

Often a function cannot do anything about a failure except return it. Give the reason back as it came:

```aiv
main!Print = print(show(bill("coffee", 2)) <> " / " <> show(bill("tea", 2)))
price drink = case drink
  "coffee" -> Ok(3)
  _ -> Error(drink <> " is not on the menu")
bill drink cups = case price(drink)
  Ok(one) -> Ok(one * cups)
  Error(reason) -> Error(reason)
show result = case result
  Ok(total) -> f"$total:d euros"
  Error(reason) -> reason
```

```output
6 euros / tea is not on the menu
```

## Ignoring a result

Aiv refuses a program that ignores a result:

```aiv
main!Print =
  _ = save("")
  print("Saved")
save text =
  text == "" -> Error("nothing to save")
  _ -> Ok(text)
```

```output
T004 · main.main discards a Result. Return it, match Ok and Error, or pass it to a handler.
```

This check has a gap that we know of. It does not notice a result that goes into a tuple or a comparison and is never looked at. This program says that it saved the text, and it did not:

```aiv
main!Print = print(#("Saved", save("")).0)
save text =
  text == "" -> Error("nothing to save")
  _ -> Ok(text)
```

```output
Saved
```

So handle each result where you get it, with a `case`.

## Stopping the program

`panic` stops the whole program, and nothing can catch it. A module needs a permission of its own to use it, called `Abort`, which most programs never ask for:

```aiv
main!Print = 0 |> half print
half n =
  n > 0 -> "half"
  _ -> panic
```

```output
E301 · main.half uses panic, and the contract of main does not grant Abort.
```

With the permission, the program prints where it stopped and ends with the status 1:

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print,Abort
```

```aiv main
main!Print,Abort = 0 |> half print
half n Int!Abort =
  n > 0 -> "half"
  _ -> panic as "Nothing to divide"
```

```run
aivk build shop
escript shop/build/main.escript; echo "status $?"
```

```output
Built · …
main.half stopped with panic in src/main.aivl, line 4: Nothing to divide
status 1
```

Use `Error` for everything that can happen while the program is used.

## Mistakes that are not failures

Some things that stop a program in other languages do not fail in Aiv. Dividing by zero gives zero. If zero makes no sense in your program, check the divisor and return an `Error`:

```aiv
main!Print = 12, 0 |> share show print
share cakes people =
  people == 0 -> Error("There is nobody to share with")
  _ -> Ok(cakes / people)
show result = case result
  Ok(n) -> f"$n:d each"
  Error(reason) -> reason
```

```output
There is nobody to share with
```

The functions so far compute a value and do nothing else, apart from printing. The next guide is about functions that do more.

# Recursion

In this guide we repeat something that the six functions of the [last guide](going-through-a-list.md) do not cover. Aiv has no loops, so a function that needs to repeat something calls itself. That is called *recursion*.

## Looking at the rest

A list is empty, or it has a first element and a rest. A `case` with those two rows covers every list. Here we ask whether a name is in the list twice, so each name has to be compared with the ones after it:

```aiv
main!Print = ["Ada", "Bo", "Ada"] |> repeats label print
repeats names = case names
  [] -> False
  [name, ..rest] -> any(rest, same(name)) || repeats(rest)
same other name = other == name
label found =
  found -> "A name is there twice"
  _ -> "All different"
```

```output
A name is there twice
```

Let's follow it. The first name is `"Ada"`, and the rest has another one, so the answer is `True`. If it had none, `repeats` would go on with the rest. The rest is shorter each time, and for an empty list the answer is `False`.

A list can also have rows of its own for one element or for two. Here only the last name has no comma after it:

```aiv
main!Print = ["Ada", "Bo", "Cy"] |> join print
join names = case names
  [] -> ""
  [name] -> name
  [name, ..rest] -> name <> ", " <> join(rest)
```

```output
Ada, Bo, Cy
```

## Keeping several results on the way

A function can carry results along as more parameters. Each step passes on new ones:

```aiv
main!Print =
  sums = split([12, 7, 30], 0, 0)
  sums.0, sums.1 |> f"$0:d and $1:d euros" print
split prices cheap dear = case prices
  [] -> #(cheap, dear)
  [price, ..rest] if price > 10 -> split(rest, cheap, dear + price)
  [price, ..rest] -> split(rest, cheap + price, dear)
```

```output
7 and 42 euros
```

With this form nothing is left to do after the call, so it goes through a long list without using more memory for each element. The function `join` above has to add a name after each call of itself, so a long list costs it memory. In a browser it stops with an error if the list is too long.

## Repeating without a list

The same idea counts, or tries again, until a condition holds:

```aiv
main!Print = 1, 1000 |> years label print
years n savings =
  savings >= 2000 -> n
  _ -> years(n + 1, savings + savings / 10)
label n = f"It takes $n:d years"
```

```output
It takes 9 years
```

## When one of the six says the same

If a recursion only calls another function for each element, `aivk build` writes the function that does this:

```aiv
main!Print = ["Ada", "Bo"] |> greet_all map(print)
greet_all names = case names
  [] -> []
  [name, ..rest] -> [greet(name), ..greet_all(rest)]
greet name = "Hello " <> name
```

```output
Hello Ada
Hello Bo
```

```built
main!Print = ["Ada", "Bo"] |> greet_all map(print)
greet_all names = map(names, greet)
greet name = "Hello " <> name
```

It does this for `map`, `all`, `any` and `fold`, and for a recursion that puts one list before another, which is `[..first, ..second]`.

The empty row sees the empty list. If it uses the name of the list, the Kit keeps the recursion. It also keeps a call in the repeated step when moving it outside would change how often it runs. A name without parentheses can itself be [a call](what-is-computed-and-when.md#a-value-is-a-function-without-parameters).

## When it never ends

A common mistake is to pass the whole list again instead of the rest. Aiv sees that this function would take the same row forever:

```aiv
main!Print = [1, 2], 0 |> sum label print
sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(xs, total)
label n = f"$n:d"
```

```output
T006 · sum(xs, total) never ends. It gets the same xs and takes this row again. Pass rest.
```

It also refuses functions without effects that always use each other, as in [two values that need each other](what-is-computed-and-when.md#when-a-value-fails). If a function calls itself, the check refuses only a call with exactly the same values. It does not refuse two functions that pass the same value to each other behind a condition, and such a program does not stop either. If a value changes each time and still never reaches the end, the program compiles and does not stop.

In the next guide we fill a dictionary from a list.

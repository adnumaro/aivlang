# Lists and recursion

In this guide we build lists and go through them. Aiv has no loops, so a function that needs to repeat something calls itself.

## Building a list

A list goes between square brackets, and all its elements have the same type. Two dots add elements in front of another list:

```values
["Ada", ..["Bo", "Cy"]] == ["Ada", "Bo", "Cy"]
[1, 2] != [2, 1]
```

The dots work only at the end. To add an element after the others, we have to go through the list.

## Going through a list

A list is empty, or it has a first element and a rest. A `case` with those two rows covers every list:

```aiv
main!Print = ["Ada", "Bo", "Cy"] |> count label print
count names = case names
  [] -> 0
  [_, ..rest] -> 1 + count(rest)
label n = f"$n:d people"
```

```output
3 people
```

Let's follow it. The list has a first element, so the result is one more than the count of the rest. The rest is shorter each time. When it is empty, the count is zero, and Aiv adds everything up.

This form also builds a new list. Here we greet everybody and join the result:

```aiv
main!Print = ["Ada", "Bo"] |> greet join print
greet names = case names
  [] -> []
  [name, ..rest] -> ["Hello " <> name, ..greet(rest)]
join lines = case lines
  [] -> ""
  [line] -> line
  [line, ..rest] -> line <> ", " <> join(rest)
```

```output
Hello Ada, Hello Bo
```

## Keeping a result on the way

Another way is to carry the result along as one more parameter. It starts with a first value, and each step passes on a new one:

```aiv
main!Print = [12, 7, 30], 0 |> sum label print
sum prices total = case prices
  [] -> total
  [price, ..rest] -> sum(rest, total + price)
label total = f"$total:d euros"
```

```output
49 euros
```

With this form nothing is left to do after the call, so it goes through a long list without using more memory for each element. Prefer it when a list can be long.

## Stopping early

A function does not have to reach the end. This one stops at the first order over a limit:

```aiv
main!Print = [12, 45, 30], 40 |> over label print
over prices limit = case prices
  [] -> False
  [price, ..rest] -> price > limit || over(rest, limit)
label found =
  found -> "Ask a manager"
  _ -> "Go ahead"
```

```output
Ask a manager
```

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

It only refuses a call that repeats exactly the same values. If a value changes each time and still never reaches the end, the program compiles and does not stop.

A list has any number of elements of one type. For a fixed number of values with different types, we use a tuple.

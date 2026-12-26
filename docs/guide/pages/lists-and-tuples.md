# Lists and tuples

In this guide we learn about two types that hold other values. A list has any number of values of one type. A tuple has a fixed number of values, and each one can have its own type.

```types
["Ada", "Bo"]        List(String)
[]                   List(a)
[[1, 2], [3]]        List(List(Int))
#("Lima", 4)         #(String, Int)
#("Lima", 4, True)   #(String, Int, Bool)
```

The `a` in `List(a)` stands for any type. An empty list can become a list of strings, of integers or of anything else.

## Lists

A list goes between square brackets, with commas between its values. All of them have the same type:

```aiv
main!Print = print("Ready")
mixed = [1, "two"]
```

```output
T001 · Expected Int and found String.
```

Two dots put values in front of a list that already exists:

```values
["Ada", ..["Bo", "Cy"]] == ["Ada", "Bo", "Cy"]
[0, ..[]] == [0]
```

This does not change the old list. It gives a new one, because no value in Aiv ever changes.

The dots work only at the end. There is no form that adds a value after a list that has a name:

```aiv
main!Print = print("Ready")
people = [..team, "Cy"]
team = ["Ada", "Bo"]
```

```output
P003 · A list ends with ..rest. Elements go before it, as in [x, ..rest]. To add an element at the end, write an equation that calls itself.
```

If all the values are in the source, there is nothing to add. The Kit writes them as one list:

```aiv
main!Print = people |> size print
people = [..["Ada", "Bo"], "Cy"]
size names = case names
  [_, _, _] -> "three"
  _ -> "another number"
```

```output
three
```

```built
main!Print = people |> size print
people = ["Ada", "Bo", "Cy"]
size names = case names
  [_, _, _] -> "three"
  _ -> "another number"
```

Two lists are equal if they have the same values in the same order:

```values
[1, 2] == [1, 2]
[1, 2] != [2, 1]
```

You cannot ask a list for its third value by its position. To look inside a list you use [a pattern](pattern-matching.md#lists-and-tuples), and to do something with all of them you use [`map` and five more functions](going-through-a-list.md).

## Tuples

A tuple goes between `#(` and `)`. A dot and a position read one of its values, and positions start at zero:

```values
#("Lima", 4).0 == "Lima"
#("Lima", 4).1 == 4
```

Aiv knows how many values a tuple has, so a wrong position is found before the program runs:

```aiv
main!Print = print(#("Lima", 4).2)
```

```output
T001 · Out of bounds tuple index
  This index is too large
  The index being accessed for this tuple is 2, but this tuple has 2 elements
  so the highest valid index is 1.
```

The number of values is part of the type. Tuples with two and three values have different types, and we cannot even compare them:

```aiv
main!Print = print("Ready")
same = #("Lima", 4) == #("Lima", 4, True)
```

```output
T001 · Expected #(String, Int) and found #(String, Int, Bool).
```

## Which one to use

Use a list for things of the same kind when you do not know how many there will be, such as the orders of a day. Use a tuple for a few values that belong together for a moment, such as the two results of a division.

Two more tools hold several values, and we meet them later:

- If the values travel through the program, [declare a type with fields](declaring-types.md). Then each value has a name instead of a position. Aiv has no objects, and this is what takes their place.
- If you look for values by a key, use [a dictionary](dictionaries.md).

Now that we have values, let's do something with them.

# Functions

In this guide we define functions, give names to values inside them and see when Aiv needs to know a type.

## Defining a function

A function has a name, its parameters and a result after `=`:

```aiv
main!Print = print("Next: " <> board("Lima", "B2"))
board town gate = town <> " at " <> gate
```

```output
Next: Lima at B2
```

The name starts in the first column. In the definition, spaces separate the parameters. In a call, commas separate the values, and the parenthesis touches the name.

There is no `return`. The expression after `=` is the result. The order of the definitions does not matter, so `main` can use `board` before we define it.

Every call passes all the values, and each one has the type that the function needs:

```aiv
main!Print = print("Next: " <> board("Lima", 2))
board town gate = town <> " at " <> gate
```

```output
Next: Lima at 2
```

```built
main!Print = print("Next: " <> board("Lima", "2"))
board town gate = town <> " at " <> gate
```

`gate` is a string here, because `<>` joins strings. The Kit writes our `2` as one, and `aivk build` leaves it like that in the file. It does so only for an integer. Any other type that does not fit is refused:

```aiv
main!Print = print("Next: " <> board("Lima", True))
board town gate = town <> " at " <> gate
```

```output
T001 · Expected String and found Bool.
```

## Values

A definition without parameters or [effects](effects.md) is a value. We use it by its name alone:

```aiv
main!Print = print(ready)
ready = "All " <> group
group = "aboard"
```

```output
All aboard
```

The guide [What is computed and when](what-is-computed-and-when.md) says what a built program does with such a value.

There is nothing to call, so it needs no parentheses. If we write them, the program runs all the same:

```aiv
main!Print = print(ready())
ready = "All aboard"
```

```output
All aboard
```

```built
main!Print = print(ready)
ready = "All aboard"
```

This is a good place to notice how Aiv works. Aiv aims to have one way to write each thing, and the Kit knows how to get there from many others. `aivk build` leaves that one in the file. [What the Kit corrects itself](repairing-a-project.md#what-the-kit-corrects-itself) has the rule.

## Names inside a function

Inside a function, `=` also gives a name to a value. Each name has its own line, two spaces in, and the last line is the result:

```aiv
main!Print = "B2" |> ticket print
ticket gate =
  label = "Gate " <> gate
  line = "[" <> label <> "]"
  line <> " " <> line
```

```output
[Gate B2] [Gate B2]
```

A value never changes once it has a name. A second line with the same name does not change the first value. It creates a new one, and the lines below see only that one.

A function cannot end with a line that names a value, because then it has no result:

```aiv
main!Print =
  label = "Gate B2"
```

```output
P007 · A body ends with its result, and this row only names a value. Write the result below it, or == to compare.
```

One `=` gives a name, and `==` compares two values.

## Types

We have not written any type so far. Aiv works them out from what each function does. `board` joins its parameters to a string, so both of them are strings.

The next `aivk build` removes a type that adds nothing:

```aiv
main!Print = "Ada" |> sign print
sign name String = "Hello " <> name
```

```output
Hello Ada
```

```built
main!Print = "Ada" |> sign print
sign name = "Hello " <> name
```

There are places where the function alone does not say the type. The most common one is a function that reads a field, because several types can have a field with the same name. If only one type of the program has it, the Kit adds that one:

```aiv
Order(id String, total Int)
main!Print = Order(id: "a7", total: 30) |> label print
label order = "Order " <> order.id
```

```output
Order a7
```

```built
Order(id String, total Int)
main!Print = Order(id: "a7", total: 30) |> label print
label order Order = "Order " <> order.id
```

A type stands after the name of the parameter, with a space between them. With two types that have the field, only you know which one is meant:

```aiv
Order(id String, total Int)
Seat(id String, row Int)
main!Print = Order(id: "a7", total: 30) |> label print
label order = "Order " <> order.id
```

```output
T001 · Reading order.id needs the type of order. Order and Seat have id. Write one after order in the header.
```

A function that reads a position of a tuple needs the type too:

```aiv
main!Print = #("Lima", 4) |> town print
town flight #(String, Int) = flight.0
```

```output
Lima
```

There is no place for the type of the result. Aiv always works it out.

## A function is not a value

In many languages you can pass a function to another one. You cannot do that in Aiv:

```aiv
main!Print = "Ada",greet |> apply print
greet name = "Hi " <> name
apply name f = f(name)
```

```output
E203 · main.apply accepts a function without an effect contract. Use a direct call. For each element of a list, name the function in map(xs, f) or map(xs, f(y)).
```

Aiv follows every call to find out what a function may do, and here it would not know which function `f` is. So you call each function by its name. Six functions of the language [go through a list](going-through-a-list.md) and take the name of a function, and so does the one in [aiv/flow](aiv-flow.md). Aiv knows at each of these places which function it is.

## There are no comments

A program with a comment runs, and `aivk build` takes the comment away:

```aiv
main!Print = print("Hello") // greet the user
```

```output
Hello
```

```built
main!Print = print("Hello")
```

Aiv is written by agents, and a comment is a second description that nobody checks. What an operation is for, and what it has to call, can go in [the form of its module](aiv-toml.md#what-a-function-is-for), and Aiv checks the second part.

Several of these examples pass a value to a function with `|>`, and the guide on [chains](chains.md) explains when to use it. Before that, we look at strings more closely.

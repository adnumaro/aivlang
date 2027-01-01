# Operators

This page lists every operator of Aiv, from the one that binds most tightly to the one that binds least.

| Level | Operators | Work with | Result |
|---|---|---|---|
| 1 | `!` and `-` before a value | `Bool`, `Int` | the same type |
| 2 | `*` `/` `%` | `Int` | `Int` |
| 2 | `*.` `/.` | `Float` | `Float` |
| 3 | `+` `-` | `Int` | `Int` |
| 3 | `+.` `-.` | `Float` | `Float` |
| 4 | `<>` | `String` | `String` |
| 5 | `<` `<=` `>` `>=` | `Int` | `Bool` |
| 5 | `<.` `<=.` `>.` `>=.` | `Float` | `Bool` |
| 6 | `==` `!=` | two values of the same type | `Bool` |
| 7 | `&&` | `Bool` | `Bool` |
| 8 | `||` | `Bool` | `Bool` |

Operators of the same level go from left to right. Parentheses change the order:

```values
2 + 3 * 4 == 14
(2 + 3) * 4 == 20
10 - 3 - 2 == 5
1 + 1 == 2 && 3 > 2
True || False && False
```

In a division or a remainder, the program computes the left operand first, then the right one. Each runs once, even when the divisor is zero. If the left operand fails, the program stops before it gets to the divisor. For instance, a product of two `Float` values can be too large. Inside a [guard](patterns-and-guards.md#guards) that failure rules out the row.

A `!` takes only the value next to it. Put a comparison in parentheses:

```values
!(1 == 2)
```

There is one set of operators for `Int` and another one, with a point, for `Float`. Beside a float only the second one fits, so the Kit adds the point if it is missing:

```aiv
main!Print =
  2.5 * 2 == 5.0 -> print("yes")
  _ -> print("no")
```

```output
yes
```

```built
main!Print =
  2.5 *. 2.0 == 5.0 -> print("yes")
  _ -> print("no")
```

With two integers around `*.`, either the numbers or the operator can be wrong. The Kit does not choose:

```aiv
main!Print =
  2 *. 3 == 6.0 -> print("yes")
  _ -> print("no")
```

```output
T001 · Type mismatch
  Use * instead
  The *. operator can only be used on Floats.
```

You cannot define new operators or change what these do. The section on operators in [Kernel](kernel.md#operators) shows how each one behaves at the edges, such as a division by zero.

These signs look like operators and are part of the syntax:

| Sign | Use |
|---|---|
| `|>` | starts [a chain](chains.md) |
| `->` | separates a condition or a pattern from its result |
| `|` | separates alternatives in a type or in a pattern |
| `..` | stands for the rest of a list or the other fields |
| `!` after the function name in a definition | starts the list of [effects](effects.md) |
| `@` | reads a field of a [JSON value](json-and-workers.md) |
| `?` | a hole, for something not written yet |

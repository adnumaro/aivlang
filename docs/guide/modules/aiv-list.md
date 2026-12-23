# aiv/list

Count the elements of a list.

This module has one function. Everything else about a list is done with [patterns and recursion](lists-and-recursion.md). There is no `map` or `filter`, because a function in Aiv [cannot receive another one](functions.md#a-function-is-not-a-value).

## Functions

### length

Counts the elements of the list.

It goes through the whole list, so a longer list takes longer. To find out whether a list is empty, compare it with `[]`.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/list"]
grants = ["Print"]
```

```values
list.length([]) == 0
list.length(["a", "b"]) == 2
```

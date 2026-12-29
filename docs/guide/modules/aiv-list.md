# aiv/list

Count the elements of a list.

This module has one function. `map`, `filter`, `all`, `any`, `find` and `fold` belong to the language and need no module. [Kernel](kernel.md#lists) describes them, and the guide on [going through a list](going-through-a-list.md) explains them.

## Functions

### length

Counts the elements of the list.

It goes through the whole list, so a longer list takes longer. To find out whether a list is empty, compare it with `[]`.

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/list grants=Print
```

```values
list.length([]) == 0
list.length(["a", "b"]) == 2
```

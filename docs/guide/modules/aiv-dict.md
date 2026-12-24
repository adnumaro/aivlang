# aiv/dict

Find values by a key.

A dictionary holds pairs of a key and a value. All its keys have one type, and so do all its values. It never changes: `insert` and `delete` return a new dictionary.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/dict"]
grants = ["Print"]
```

```aiv
main!Print = print(owner("B7") <> ", " <> owner("B8"))
seats = dict.insert(dict.new, "B7", "Ada")
owner seat = case dict.get(seats, seat)
  Ok(name) -> name
  Error(_) -> "free"
```

```output
Ada, free
```

Two dictionaries with the same pairs are equal, whatever the order in which you inserted them:

```values
dict.insert(dict.insert(dict.new, "a", 1), "b", 2) == dict.insert(dict.insert(dict.new, "b", 2), "a", 1)
```

There is no function that lists the keys or the values. Keep a list as well if you need them.

## Types

### Dict

A dictionary. In the header of a function, write the type of the keys and then the type of the values, as in `Dict(String, Int)`.

## Functions

### delete

Returns the dictionary without a key.

If the key is not there, the result is equal to the original.

```values
dict.size(dict.delete(dict.insert(dict.new, "a", 1), "a")) == 0
dict.delete(dict.insert(dict.new, "a", 1), "b") == dict.insert(dict.new, "a", 1)
```

### get

Looks for the value of a key.

The result is `Ok` with the value, or `Error(Nil)` if the key is not there.

```values
dict.get(dict.insert(dict.new, "a", 1), "a") == Ok(1)
dict.get(dict.insert(dict.new, "a", 1), "b") == Error(Nil)
```

### insert

Returns the dictionary with a value for a key.

If the key was already there, the new value takes the place of the old one.

```values
dict.get(dict.insert(dict.insert(dict.new, "a", 1), "a", 2), "a") == Ok(2)
```

### new

An empty dictionary.

It is a value and not a function, so it has no parentheses.

```values
dict.size(dict.new) == 0
```

### size

Counts the keys of the dictionary.

```values
dict.size(dict.insert(dict.insert(dict.new, "a", 1), "b", 2)) == 2
```

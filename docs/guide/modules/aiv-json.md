# aiv/json

Read and build JSON values.

A value of the type `Value` can hold anything that JSON can: a string, a number, `true`, `false`, `null`, a list or an object. The guide on [JSON and workers](json-and-workers.md) shows how to use them in a program. 

No function here reads JSON from a string or writes it to one. A [worker](json-and-workers.md) receives each line already as a `Value`, and Aiv writes its result as JSON.

Two short forms cover most needs, and both belong to the language:

- `#{name: value}` builds an object.
- `order@seats(0)` reads a field, with a default.

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/json"]
grants = ["Print"]
```

```aiv
main!Print =
  let order = #{id: "a7", seats: 3}
  order@seats(0), order@id("") |> f"$0:d seats for $1" print
```

```output
3 seats for a7
```

Use the functions below for names that you know only when the program runs, for lists and to convert single values. A few of them, such as `split` and `trim`, work on ordinary strings.

Reading never fails. If a value has another type, or is missing, you get the default that you pass, an empty list or `null`.

## Types

### Value

A JSON value. Only this module can look inside it.

## Functions

### array

Builds a JSON list from a list of JSON values.

```values
json.size(json.array([json.num(1), json.str("a")])) == 2
```

### at

Reads one element of a JSON list by its position.

Positions start at zero. If the position is not in the list, or the value is not a list, the result is `null`.

```values
json.at(json.array([json.num(1), json.num(2)]), 1) == json.num(2)
json.at(json.array([json.num(1)]), 5) == json.null
```

### bool

Reads `true` or `false`, or returns the default.

```values
json.bool(json.flag(True), False)
json.bool(json.num(1), False) == False
```

### decimal

Reads a number as a `Float`, or returns the default.

An integer becomes a `Float`. A string does not, even if it looks like a number.

```values
json.decimal(json.num(2), 0.5) == 2.0
json.decimal(json.str("2.5"), 0.5) == 0.5
```

### flag

Turns a `Bool` into a JSON value.

```values
json.kind(json.flag(True)) == "boolean"
```

### get

Reads a field of an object by its name.

If the field is missing, or the value is not an object, the result is `null`. When you know the name in advance, `order@seats` does the same.

```values
json.get(#{seats: 3}, "seats") == json.num(3)
json.get(#{seats: 3}, "row") == json.null
json.get(json.num(1), "row") == json.null
```

### has

Checks whether an object has a field.

It tells a field that is missing from a field with the value `null`, which `get` cannot do.

```values
json.has(#{row: json.null}, "row")
!json.has(#{seats: 3}, "row")
```

### int

Reads an integer, also from a string, or returns the default.

A string counts if it holds an integer and nothing else, not even a space. Use `integer` to accept only numbers.

```values
json.int(json.str("12"), 0) == 12
json.int(json.str("1.5"), 0) == 0
json.int(json.str(" 12"), 0) == 0
```

### integer

Reads an integer, or returns the default.

A string is not a number here. `order@seats(0)` works like this function.

```values
json.integer(json.num(12), 0) == 12
json.integer(json.str("12"), 0) == 0
```

### items

Turns a JSON list into a list of JSON values.

Anything that is not a list gives an empty one.

```values
json.items(json.array([json.num(1)])) == [json.num(1)]
json.items(json.str("a")) == []
```

### keys

Lists the names of the fields of an object, sorted by name.

The order in which you wrote them does not matter.

Anything that is not an object gives an empty list.

```values
json.keys(#{b: 1, a: 2}) == ["a", "b"]
json.keys(json.num(1)) == []
```

### kind

Says what the value is.

The result is `"string"`, `"number"`, `"boolean"`, `"array"`, `"object"` or `"null"`.

```values
json.kind(json.null) == "null"
json.kind(#{a: 1}) == "object"
json.kind(json.str("a")) == "string"
```

### matches

Checks whether a string contains something that fits a regular expression.

It is the same function as `matches` in [aiv/text](aiv-text.md#matches).

```values
json.matches("B12", "^[A-Z][0-9]+$")
```

### null

The value `null`.

```values
json.kind(json.null) == "null"
```

### num

Turns an `Int` into a JSON value.

```values
json.integer(json.num(7), 0) == 7
```

### obj

Builds an object from a list of names and values.

Use it when you know the names only when the program runs. If a name appears twice, the last value stays.

```values
json.obj([#("a", json.num(1))]) == #{a: 1}
json.obj([#("a", json.num(1)), #("a", json.num(2))]) == #{a: 2}
```

### size

Counts the elements of a list, the fields of an object or the code points of a string.

Any other value has size zero.

```values
json.size(json.array([json.num(1), json.num(2)])) == 2
json.size(#{a: 1, b: 2, c: 3}) == 3
json.size(json.str("Zoé")) == 3
json.size(json.num(7)) == 0
```

### split

Divides a string at each separator.

Two separators in a row give an empty string between them. An empty separator does not divide anything.

```values
json.split("a,b,,c", ",") == ["a", "b", "", "c"]
json.split("", ",") == [""]
json.split("abc", "") == ["abc"]
```

### str

Turns a `String` into a JSON value.

```values
json.text(json.str("a"), "") == "a"
```

### text

Reads a string, or returns the default.

```values
json.text(json.str("a"), "?") == "a"
json.text(json.num(1), "?") == "?"
```

### trim

Removes spaces, tabs and line breaks from both ends of a string.

It is the same function as `trim` in [aiv/text](aiv-text.md#trim).

```values
json.trim("  a b ") == "a b"
```

### utf16

Counts the units that the string takes in UTF-16.

JavaScript measures its strings this way, so it helps to apply the same limit as a page in the browser.

```values
json.utf16("é") == 1
json.utf16("\u{1f600}") == 2
```

### value

Turns a `String`, an `Int` or a `Bool` into a JSON value.

A value that is JSON already stays as it is. Aiv refuses any other type:

```values
json.value(True) == json.flag(True)
json.value("a") == json.str("a")
```

```aiv
main!Print = [1, 2] |> json.value json.kind print
```

```output
T003 · JSON fields require a concrete String, Int, Bool or json.Value. Annotate unresolved parameters or construct an explicit JSON value.
```

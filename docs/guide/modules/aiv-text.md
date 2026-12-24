# aiv/text

Measure, trim and check strings.

Aiv stores a string as UTF-8. That gives two ways to measure it. `length` counts code points, which are close to what people call characters. `bytes` counts the space that the string takes:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/text"]
grants = ["Print"]
```

```values
text.length("Zoé") == 3
text.bytes("Zoé") == 4
```

Some letters can be written with one code point or with two, and some emoji take several. `length` counts every one of them:

```values
text.length("Zoe\u{301}") == 4
```

Join strings with `<>`, and build them from other values with [a template](strings-and-templates.md). Neither needs this module.

## Functions

### bytes

Counts the bytes of the string in UTF-8.

```values
text.bytes("") == 0
text.bytes("é") == 2
```

### length

Counts the code points of the string.

```values
text.length("") == 0
text.length("é") == 1
```

### matches

Checks whether the string contains something that fits a regular expression.

The first argument is the string and the second is the expression. It looks for a match anywhere, so use `^` and `$` to compare the whole string:

```values
text.matches("B12", "[0-9]")
text.matches("B12", "^[A-Z][0-9]+$")
!text.matches("B12-3", "^[A-Z][0-9]+$")
```

`$` also accepts a line break at the end of the string. Write `\\z` if you want to exclude it:

```values
text.matches("B12\n", "^[A-Z][0-9]+$")
!text.matches("B12\n", "^[A-Z][0-9]+\\z")
```

An expression that is not valid never matches, and neither does one longer than 1,024 bytes. Each search has a limit of memory and work. A search that reaches the limit gives `False`, even if a match exists.

```values
!text.matches("B12", "[")
```

### nonblank

Checks whether the string has something besides white space.

Here the non-breaking space counts as white space too, although `trim` leaves it in place.

```values
text.nonblank(" a ")
!text.nonblank(" \n\t")
!text.nonblank("")
```

### trim

Removes spaces, tabs and line breaks from both ends.

What is inside the string stays as it was. Other kinds of space, such as the non-breaking one, stay too:

```values
text.trim("  a b \n") == "a b"
text.trim("\u{a0}a") != "a"
```

# aiv/ui

The pieces of a page.

A program does not write HTML. It builds a value of the type `Node`, and the service turns it into a page. The guide on [server-rendered pages](server-rendered-pages.md) shows a complete form.

This module has only types. They have no effects, so you can look at a page like at any other value:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/ui"]
grants = ["Print"]
```

```aiv
main!Print = "Tasks" |> page title print
page name = Box(style: "panel", children: [Text(style: "heading", value: name), Empty])
title node = case node
  Box(children: [Text(value, ..), ..], ..) -> value
  _ -> "no title"
```

```output
Tasks
```

## Types

### Document

What a page in the browser needs besides its content: a title, a language and some messages. It is for [programs that run in the browser](browser-clients.md), not for a service.

### Input

What a person wrote in a field or chose. It is for programs that run in the browser.

### Node

One piece of a page.

A page of a service can use these:

- `Box` holds other pieces.
- `Text` is a heading, a line of text or a hint, depending on its `style`.
- `Field` is a field with one line, and `Area` one with several.
- `Select` is a list of options.
- `Meter` shows how much of something is done.
- `Details` hides other pieces until somebody opens it.
- `Action` is a button. A form has exactly one, which saves it.
- `Empty` is nothing.

`Icon`, `Date` and `Picture` are for programs that run in the browser.

### Option

One option of a `Select`, with its value and the text that people see.

### Plan

Which part of the page to draw again. It is for programs that run in the browser.

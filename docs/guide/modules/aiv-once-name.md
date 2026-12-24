# aiv/once/NAME

Save each version of something once, even if the request is repeated.

A program asks to publish version 7 of a chapter, and the answer gets lost. Was it published? The program has to ask again, and the second request must not publish it twice. This module gives a repeated request the receipt of the first one.

Choose the name in the import, as in `aiv/once/chapters`. A module that imports it has to list in `calls` each operation that it uses, and Aiv refuses the others:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/once/chapters"]
calls = ["aiv/once/chapters.stage", "aiv/once/chapters.request", "aiv/once/chapters.commit"]
grants = ["Print"]
```

```aiv
main!Print,Read<chapters>,Write<chapters> =
  let _ = "42", 7, "The Threshold" |> chapters.stage staged print
  let request = chapters.request("42", 7, "publish-1")
  let first = chapters.commit(request)
  let retry = chapters.commit(request)
  first, retry |> compare print
staged result = case result
  Ok(_) -> "Ready to publish"
  Error(_) -> "Not ready"
compare first retry =
  first == retry -> "The retry got the same receipt"
  _ -> "Something changed"
```

```output
Ready to publish
The retry got the same receipt
```

The operations have effects, and yet the module has no grants for `Read` and `Write`. The list in `calls` takes their place. It lets you give one module the right to prepare a request, and another one the right to commit it.

The data lives in memory and disappears when the program ends. A service does the same with PostgreSQL.

## Types

### Failure

Why an operation did not work.

- `Invalid`: the key or the identifier of the request is empty, or the version is not positive.
- `Missing`: nobody has prepared this key.
- `Stale`: for `commit`, the version is not the one that is prepared. For `stage`, the version is older than the prepared one.
- `Duplicate`: this version is saved already, by another request.
- `Conflict`: the version already has another text, or the identifier of the request belongs to another version.
- `Mismatch`: the receipt belongs to another request.

### Receipt

Proof that a request was saved. Only `commit` returns one.

### Request

A request to save one version of one key. Build it with `request`.

## Functions

### commit

Saves the prepared version and returns a receipt.

If the same request comes again, the result is the same receipt, and nothing is saved twice. A request with another identifier for the same version gets `Error(Duplicate)`.

### confirm

Checks that a receipt belongs to a request, and returns the text that was saved.

A receipt of another request gives `Error(Mismatch)`.

### request

Builds a request from a key, a version and an identifier of your choice, which is a string.

The identifier belongs to one request. Use a new one for each new request, and the same one when you repeat it. This function has no effect, so nothing is saved yet.

### stage

Prepares the text of a version, so that a request can save it.

A version cannot get a second text. Trying it gives `Error(Conflict)`, and an older version than the prepared one gives `Error(Stale)`. Preparing the same text again changes nothing.

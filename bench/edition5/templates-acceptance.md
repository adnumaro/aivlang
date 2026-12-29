# Positional templates in Edition 5

## Independent expectations

Frozen before running the implementation. The previous console Kit has SHA-256 `093754e2bb1158bf4db7774a8f40c8c9e7f482fecb3a383cba0c4d95597e7018`. The two examples preserve the requested UTF-8 bytes and spaces. All fixtures are synthetic and local. No sockets, external services, database, identities, private applications or fresh author trials are involved. There is no model budget or comparison of token usage.

The default test manifest selects `edition = 5`, entry `main`, and a single module `main` exporting only `main`. Console fixtures import only `aiv/console` and grant only `Print`. A pure project has no imports or grants. A JSON worker imports only `aiv/json` and has no grants. Negative tests remove an import, grant or declared effect separately. Edition 4 uses the same manifest with only the edition changed. No application source or manifest may be rewritten by checking or running it.

## Console requirements

```aiv
main!Print =
  let other = "otra"
  let expresion = "expresión" |> ~p"$other forma de $0"
  ~p expresion
```

The first line must be `otra forma de expresión`. The second line must be `expresión`. The named binding retains its input value. The following program must print the exact line below it, including both double spaces.

```aiv
main!Print = "text", #("tupla", 8), 3 |> ~p"Reordenando posiciones:  posición 1 dentro de la tupla $1.1:d  | variable 3: $2:d | variable 1: $0"
```

```text
Reordenando posiciones:  posición 1 dentro de la tupla 8  | variable 3: 3 | variable 1: text
```

## Additional checks

- The corresponding `f"..."` expression returns a reusable String and requires no Print authority. A printing version must still fail when an import, grant or effect is missing. Effects of input producers remain visible through pure formatting.
- Positions start at zero on both sides of the tuple selector. Swapping and repeating references must preserve source-order evaluation of each input exactly once. Repeating a placeholder only reuses the already computed value.
- A literal dollar written as `$$` and substituted data containing dollars, quotes or expression text remain data. A JSON worker must correctly round-trip these strings through the output encoder. A placeholder cannot run code, read an arbitrary field, or format a whole aggregate through implicit inspection.
- Invalid and oversized positional indices, malformed tuple projections, missing names and unsupported types must fail before execution, with stable source-oriented diagnostics. A rejection must leave no runnable artifact.
- Existing integer remainder, concatenation, named interpolation and ordinary print bindings keep their behavior. The two positional forms must remain unavailable under Edition 4.
- Application examples include a console summary and an offline JSON response using only synthetic event labels and counts. Those examples measure language behavior, with no claim about HTML, SQL or other output contexts.

## Explicit decimal amendment

The original oracle had SHA-256 `bcb9fc1efd0a36bd5bacafaecdba41dafbf31eecd3fc631541e4e437b3bea825`. The user subsequently required explicit decimal formatting. This amendment precedes any check of a Kit implementing positional templates. The console example above now specifies `$1.1:d` and `$2:d` where the first draft used `$1.1` and `$2`. The printed bytes are unchanged.

- A positional reference without a suffix expects String. The suffix `:d` requests an Int rendered in decimal, including a minus sign when appropriate. No braces are required.
- Both `f"..."` and `~p"..."` must reject an Int without a suffix, a String with `:d` and unknown format specifiers. Literal punctuation, escaped dollars and inserted text must retain their data meaning.
- Include a boundary check for 16 nested tuple selections and a rejection at 17, along with unsigned 64-bit overflow and noncanonical indices. The reference depth limit comes from the candidate's declared implementation contract.

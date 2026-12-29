# Edition 5 print and pipeline cost

## Scope and method

This comparison uses the five small console programs in the syntax proposal. Each measurement includes the complete source file with one empty line between declarations and a final line feed. Inputs use UTF-8. The counter is `o200k_base` with ordinary encoding. Each file is encoded separately. The test stores the exact inputs, prints each source and verifies the counts.

These are source tokens only. Prompt tokens, repairs, generated output beyond the source, elapsed time and total model cost were outside the measurement. There was no model trial. Rejected candidates are measured as text and receive no credit for working behavior.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test --release --locked -p aivlang --test edition5_printpipe count_full_sources_with_a_final_lf -- --nocapture
```

[Exact sources and runtime checks](../../tools/cli/tests/edition5_printpipe.rs) · [Independent paired checks](../../tools/cli/tests/edition5_acceptance.rs)

## Observed source tokens

The table abbreviates the expression in `main`. The complete definitions of `ready`, `board`, `Seat` and `owner` are included wherever needed.

| Intent | Edition 4 expression | Tokens | Edition 5 expression | Tokens | Change |
|---|---|---:|---|---:|---:|
| Invoke a nullary | `~p(ready())` | 15 | `~p ready` | 14 | −1 |
| Concatenate, then print | `~p("Hello, " <> "Aiv!")` | 15 | `~p"Hello, " <> "Aiv!"` | 15 | 0 |
| Print after a binding | `let s = "Aiv"` then `~p(s)` | 17 | `let s = "Aiv" \|> ~p` | 16 | −1 |
| Pass two inputs to a function | `~p(board("Lima","B2"))` | 26 | `"Lima","B2" \|> board ~p` | 28 | +2 |
| Construct a variant, call, print | `~p(owner(Held("Ada")))` | 39 | `"Ada" \|> Held owner ~p` | 39 | 0 |
| Sum of five files | | **112** | | **112** | **0** |

The early candidate used a separate `~p s` line and cost 113 tokens. Printing directly from the binding reduces that total by one. On these five files, the two-input form costs two extra tokens and the nullary and binding forms each save one. The sample is too small to infer an effect on authoring or repair cost.

## Binding decision

| Candidate source after the equation header | Tokens per file | Result |
|---|---:|---|
| `let s = "Aiv"` followed by `~p"$s"` | 18 | Accepted in Edition 4. Edition 5 recommends `~p s` with P007 |
| `let s = "Aiv"` followed by `~p s` | 17 | Equivalent two-line form |
| `let s = "Aiv" \|> ~p` | 16 | Bind once, then print the bound String |
| `"Aiv" \|> ~p` | 12 | Rejected with P007 |
| `~p"Aiv"` | 9 | Direct literal print |

The first four candidates rejected the terminal binding with P007 because they treated the print as part of the bound expression. The clarified rule gives a lone print after a named binding its own evaluation order. Evaluate the producer once, bind the String, then print the bound value. A final print returns `Nil`. Later statements can still read the String. Plain terminal bindings remain invalid.

The fifth candidate covered `let name = expression |> ~p`. The sixth adds the same binding order for a direct print template with one input. When a named stage intervenes, `let result = value |> decorate ~p` still binds the entire chain result, which is `Nil`. A standalone chain requires at least two stages, counting a final print as one. A constructor also counts as a stage.

## Pipe template comparison

The sixth candidate adds two examples outside the five-file total. Measurements use the same encoder and a final LF. Each count includes `main!Print` and all producers. The percent sketches have no executable implementation. The second sketch omits the accidental comma before a concatenation. All second-program literals include two spaces after the opening colon, one before the first number and two before the first separator.

| Complete program intent | Form | Tokens | Compiler outcome |
|---|---|---:|---|
| Bind and print | Original percent sketch | 32 | Rejected |
| Bind and print | Separate binding and named interpolation | 32 | Accepted |
| Bind and print | Named print binding and numbered input | 30 | Accepted |
| Reorder inputs | Corrected percent sketch | 64 | Rejected |
| Reorder inputs | Direct print template with two `:d` suffixes | 57 | Accepted |
| Reorder inputs | Omit `:d` on Int | 55 | Rejected with T001 |
| Reorder inputs | Append a separate `~p` to a pure template | 59 | Rejected with P007 |

```aiv
main!Print =
  let other = "otra"
  let expresion = "expresión" |> ~p"$other forma de $0"
```

```aiv
main!Print = "text", #("tupla", 8), 3 |> ~p"Reordenando posiciones:  posición 1 dentro de la tupla $1.1:d  | variable 3: $2:d | variable 1: $0"
```

```text
otra forma de expresión
Reordenando posiciones:  posición 1 dentro de la tupla 8  | variable 3: 3 | variable 1: text
```

In the first program the two-token difference is between working forms. The second program is seven tokens shorter than a rejected sketch. This is a spelling comparison only. It provides no evidence of improved authoring cost against another executable implementation.

The initial implementation failed to compile when a Rust match both borrowed and moved the compiler-generated callee. The corrected build compiled. Its first independent runtime pass succeeded on nine of twelve tests. A synthetic group at the same offset as its preceding newline turned the binding into an attempted String call. Moving the group to the print sigil restored all three affected results, including the missing-effect diagnostic. The next run passed the twelve controls.

The [expanded independent audit](templates-observations.md) passed fourteen checks, including negative tuple selectors, UTF-8 diagnostic columns and retained Int and tuple bindings. These tests run offline with local OTP and temporary projects.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test --release --locked --offline -p aivlang --test edition5_printpipe template_tokens_with_final_lf -- --nocapture
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test --release --locked --offline -p aivlang --test edition5_templates_acceptance
```

## Meaning and migration

The original Edition 4 program printing `~p"$s"` and the candidate printing `~p s` both produce `Aiv` and a line feed. Only a complete, checked, single-name interpolation has this shorter spelling. The typed check leaves unknown names and non-string values to ordinary type checking. It keeps `~p"Hello $s"`, `~p"$$s"`, `~p"\u{24}s"` and `~p"$s" <> "!"` distinct. Their outputs are `Hello Aiv`, `$s`, `$s` and `Aiv!` respectively.

An immediate print after a named binding can move onto the same row. Keep intervening operations in their original order. Ordinary literals in the producer retain their dollar signs. Use `f"..."` to interpolate and `<>` to concatenate before the binding. A synthetic reference to the newly bound variable uses the original `~p` span for diagnostics. The same import, grant and effect checks run before emission.

The print prefix consumes the entire expression on the row, including concatenation. The attached string uses the existing interpolation rules. In `~p"Hello $s, $$5" <> " + $3"`, the first dollar pair prints a single dollar and the second literal is ordinary string data. When converting an old parenthesized plain string to an attached print string, escape literal dollars as `$$`. A global deletion of parentheses can change data.

The runtime checks cover the observable order of input and stage effects, conditional branches, nested case arms, error locations on CRLF and non-ASCII text, and console import, grant and effect requirements. Independent computations remain separate when making a chain would change the side arguments. Edition 5 is opt-in. Existing Edition 4 projects retain their syntax.

## Regression log

The first dedicated run passed six of seven checks. A negative fixture used `True ->` as a decision row. The existing decision grammar correctly stopped at P003 before reaching the nested call. Replacing the condition with `1 == 1` isolated the intended P007. The language rule stayed unchanged. A separate qualified constructor fixture was then added.

The corrected run passed all nine checks in `edition5_printpipe`, all eleven checks in `chains` and the behavioral counterexample in `chain_failures`. The standalone Kit with SHA-256 `e65804baf9714a372087a59808780b6395a05fffcc7f093f232f2c6cca9a9299` reported P007 at line 3, column 3 for the redundant single-name print. The missing name and integer controls still reported T001. The malformed dollar control reported P004.

After the binding clarification, the fifth standalone Kit had SHA-256 `093754e2bb1158bf4db7774a8f40c8c9e7f482fecb3a383cba0c4d95597e7018`. All 12 checks in `edition5_printpipe` passed. A producer with an observable print ran once. A later branch read the bound String and a caller matched the terminal result as `Nil`. The eight-binding limit still counts source bindings. Missing imports, grants and declared effects failed with A002, E301 and E201 respectively. An integer failed T001 and an unconsumed result elsewhere in the block failed T004. Edition 4 continued to reject the new binding syntax with P007.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test --release --locked --offline -p aivlang --test edition5_printpipe --test chains --test chain_failures
printf 'main!Print =\n  let s = "Aiv"\n  ~p"$s"\n' | bin/aivk single --edition 4
printf 'main!Print =\n  let s = "Aiv"\n  ~p s\n' | bin/aivk single --edition 5
printf 'main!Print =\n  let s = "Aiv" |> ~p\n' | bin/aivk single --edition 5
printf 'main!Print =\n  let s = "A" <> "iv" |> ~p\n  ~p s <> "!"\n' | bin/aivk single --edition 5
# The next command should fail with P007.
printf 'main!Print =\n  let s = "Aiv"\n  ~p"$s"\n' | bin/aivk single --edition 5 --check --json
```

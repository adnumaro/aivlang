# Positional template verification

The [independent requirements](templates-acceptance.md) were frozen before the candidate. Their SHA-256 after the explicit decimal amendment is `8031a7e25f11301868145b9fb3bd784522e02795f8f2712f5a9da0d198b48208`. The [offline integration suite](../../tools/cli/tests/edition5_templates_acceptance.rs) uses temporary projects, cached dependencies and local OTP.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_NET_OFFLINE=true ERL_FLAGS='+S 2:2' \
  cargo +stable test --release --locked -p aivlang --test edition5_templates_acceptance
```

## Baseline

The previous candidate Kit `093754e2bb1158bf4db7774a8f40c8c9e7f482fecb3a383cba0c4d95597e7018` rejected the original positional print with P007 under Edition 5. Under Edition 4 the binding, reordered print and pure format programs all failed P007, including the amended examples with explicit decimal markers. The remainder, concatenation and named interpolation control printed `ok Aiv $` in both editions.

## Initial failures

The first attempt to compile the amended candidate stopped at Rust E0505. The first executable test build, SHA-256 `95e9b04bdec5dbae62fa24a65750a641c44174b8c8c2a3b28442201eec6b1ae5`, passed nine of twelve tests. The named binding, its shadowing control and the corresponding effect test all failed with T001. The compiler treated the stored String as a callable before reaching the template. The same issue reproduced manually with an Int and a tuple.

A separate check exposed a spelling ambiguity. With a String input, `$0.-1` printed the value followed by literal `.-1`. The expanded suite requires a diagnostic for both signs before a numeric tuple index. It also checks the Unicode column of that diagnostic and that printed integer and tuple bindings retain their input types.

## Corrected build

The next test build, SHA-256 `df07e1afe613fe7854689f4bb7aec9c6ad5811bbbb802ce2f2234d8194660e1d`, passed the original twelve template tests. Both [requested examples](templates-acceptance.md#console-requirements) printed the exact expected bytes via the project runner and `single --edition 5`. The pure counterpart of the second example reported `"main.main":[]` in the effects map. The same positional print failed P007 with the default single-source profile.

An effectful pair of inputs printed `first`, `second` and `8 A 8 A`, in that order, even when the template referenced the second value first and repeated both. The named binding check observed one effect on the producer, then the formatted line, then the original bound value in a continuation. A scoped `fill --emit` kept the baseline source intact. Missing `:d` produced T001 at the placeholder.

### Console application example

```aiv
main!Print =
  let changes = 17 % 5
  let actor = "A" <> "da"
  actor,changes |> ~p"$0: $1:d edits"
```

Running this example with `aivk single --edition 5` printed `Ada: 2 edits`. The first colon belongs to the message. The second selects decimal formatting.

## Offline application example

Use the [worker manifest](../../examples/worker/aiv.toml) with edition 5. The module reads one JSON value at a time and builds a summary without a console import or Print grant.

```aiv
main req =
  let label = req@title("")
  let n = req@count(0)
  let summary = label,n |> f"$0 ($1:d) $$0"
  #{label:label,summary:summary}
```

The substitution step treats titles as text. JSON escaping belongs to the output encoder. These fixtures do not establish safety for an HTML, SQL or other downstream context.

For the request `{"title":"Opening scene","count":3}`, the expected response is `{"label":"Opening scene","summary":"Opening scene (3) $0"}`. The suite also compares decoded JSON values for titles containing quotes, a newline, backslashes, apparent references and Unicode characters. Exactly one response is required per request.

## Expanded acceptance result

The test binary `target/release/aivk` had SHA-256 `61b58b86eaef0ae38b604fc15f7bb7acc5e38a1b1a0dafb51fccf9fd5135da03`. All 14 template tests passed in 5.57 seconds, with zero failed, ignored or filtered. The test source had SHA-256 `1258ba7bf944ad79c88309dd1773f8e044aa2589512b9208d4a4e7d1c798f769`. The separate 14-test compatibility suite also passed. These are local results for one 64-bit build.

| Check | Observation |
|---|---|
| Examples and worker | The two requested examples retained the exact UTF-8 output. The JSON worker returned one correct response per request, including the example above. |
| Print and value forms | An Int without `:d` and a String with `:d` both failed T001. Unknown formats failed P004. Colon punctuation, negative values, zero, literal dollars and escaped colons retained their expected output. |
| Binding and order | A printed integer was available for addition. A printed tuple could be projected again. Reordering or repeating selectors caused no additional producer effects. |
| Bounds | A depth of 16 worked. Depth 17, signed indices, leading zeros and indices beyond unsigned 64-bit range failed P004. An in-range integer index past the tuple's last element failed T001. |
| Permissions | Missing console import, missing grant and omitted Print declaration failed A002, E301 and E201. Formatting a producer with a hidden print still failed E201. |
| Data handling | Apparent field access, generated binding names and expression interpolation failed P004. Inserting a complete aggregate failed T001. Data containing apparent slots stayed literal. |
| CLI | `teach --edition5`, the scoped card and `ticket` identified explicit decimal syntax. Both scoped replacement probes preserved the baseline bytes. |

## Documentation scan and replay

The documentation scanner flagged a synthetic assignment in the text substitution test. The fixture now uses `label = "hidden"` to check the same property. The scanner was unchanged. The revised test source has SHA-256 `1831b628a0d43df9aedad29e74b3102fdeb9509189cbdc292c7004e179f1fd2b`.

All 14 revised tests passed against the Cargo test binary in 5.44 seconds. The standalone Kit `bin/aivk` with SHA-256 `b89ec3d6af0e02c6403f1598f696ba5f2e7df0701d4699678eda768f4272c80a` printed `$1:d $label 8` literally. The requested examples, pure effect map, default Edition 4 rejection, worker and producer ordering checks matched their previous results.

# Edition 5 independent test log

The [frozen expectations](acceptance.md) precede the candidate checks. Their original SHA-256 was `b5235b3fab5fade92c46c7e402f05fd79957e3a301ef05d2d632e347098df1a1`. The owner subsequently clarified how a binding prints its value. See the [fifth candidate](#fifth-candidate) for the revised requirement. The [offline integration suite](../../tools/cli/tests/edition5_acceptance.rs) drives the built CLI on synthetic, temporary projects. It checks actual BEAM output, diagnostic locations, effect failures and source preservation. Separate [Edition 4 controls](observations.md) cover the previously published Kit.

Run in the candidate checkout with stable Rust, cached crates and local OTP.

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 CARGO_NET_OFFLINE=true ERL_FLAGS='+S 2:2' \
  cargo +stable test --release --locked -p aivlang --test edition5_acceptance
```

## Initial observations

The first eight tests passed. Additional manual cases exposed two defects. Both have dedicated assertions in the expanded suite. No change was made to the original expectations.

| Candidate Kit SHA-256 prefix | Observation | Follow-up |
|---|---|---|
| `a774a17222ac` | `check` passed a private nullary field projection. `run` failed B002 at Erlang compilation because `ready/0` had disappeared. | The same code with a public producer or an intermediate binding ran. Edition 4 ran the corresponding private call. |
| `a774a17222ac` | A rejected terminal binding reported P007 with a hint to keep edition 4 in an edition 5 manifest. | The fifth candidate accepts this form under the revised requirement. |
| `f0f0d104ba45` | Both private and public projections ran and printed `local`. A hidden Print in a pure caller still failed E201 at line 1. P007 now requests preserving the project edition. | Resolved in the second Kit. |

### Reproducing the missing private function

Use the following `aiv.toml`.

```toml
edition = 5
entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/console", "domain"]
grants = ["Print"]
[modules.domain]
exports = []
```

In `src/domain.aivl` place `pub type Seat { Seat(name: String) }`. Use the following `src/main.aivl`.

```aiv
main!Print = ~p ready.name
ready = domain.Seat("local")
```

Run `aivk check --json` followed by `aivk run`. The control selects edition 4 and replaces the first equation with `main!Print = ~p(ready().name)`. Both runs must print `local` without granting public access to `ready`.

### Additional checks

- Two effectful, zero-parameter inputs to `board` printed `one`, `two` and `Lima at A`, in that order. The explicit Edition 4 call and Edition 5 pipe agreed.
- The flow callback test now also covers an indirect Print through an implicitly invoked helper. Declaring the effect on the callback reports E207 at the call site. Omitting the effect reports E201 at the helper reference.
- In an Edition 5 working directory, `single --check --json` still failed P005 on `~p ready` by default. Passing `--edition 5` selected the new grammar. New projects also kept Edition 4 by default.

## Follow-up verification

All ten expanded integration tests passed in the third candidate test run, with zero skipped or ignored. Test source SHA-256 `b68a198ea1819deee1a902c45d2da9e3752e1da3b3e0bd42813d7c28b1d6a8f6`. The two additional tests compare evaluation order across editions and exercise the private producer regression. The diagnostic checks include the original Unicode column of a wrong argument and rejection of a zero-parameter declaration as a seeded pipe stage.

The third candidate Kit had SHA-256 `e65804baf9714a372087a59808780b6395a05fffcc7f093f232f2c6cca9a9299`. The private field projection remained executable and the indirect callback still failed E207. These checks cover one CLI binary in the candidate checkout. They are local regression evidence only.

The second Kit mixed incompatible examples when multiple static teaching topics were requested. Its `teach --edition5 --array` lesson failed P007 on line 5 once its prose introduction was removed. The third Kit provided `n::Int` and `raw |> json.items sum(0)`. Its combined `teach --edition5 --returns --parameter --effect` card consistently used `~p s` and `x::String`.

To reproduce the worker check, use [the worker manifest](../../examples/worker/aiv.toml) in two temporary projects. Set only the edition to 4 or 5. For Edition 4, use the code from `aivk teach --array` as `src/main.aivl`. For Edition 5, use the code from `aivk teach --edition5 --array`. In the third Kit this required removing the one-line introduction. Both programs passed `aivk check --json`. Feeding the following three lines into each `aivk run` produced matching responses.

| Request | Response from each project |
|---|---|
| `{"rows":[{"value":6},{"value":4}]}` | `{"total":10}` |
| `{"rows":[]}` | `{"error":"empty"}` |
| `{"rows":[{"value":-1}]}` | `{"error":"invalid"}` |

A later spelling decision was checked separately from the original expectations. Edition 4 ran `~p"$s"` for a bound String. The third Kit in Edition 5 rejected that isolated interpolation with P007 and suggested `~p s`, including in a binding or case arm. An unknown name and a bound Int still failed T001. With `s` bound to `"Aiv"`, `~p"$$s"` printed `$s` and `~p"$s" <> "!"` printed `Aiv!`.

## Direct lesson output

The fourth Kit, SHA-256 `82a67d46e76edb32f3ea878e194511b3914293d8a3f4120183591cb5183a5932`, removed the introduction when combining `--edition5` with a lesson. Repeating the worker check for `--array`, `--batch` and `--worker` used stdout verbatim in both editions. All six programs passed the checker and ran. The 18 responses matched within each pair of editions. The array lesson retained the outputs above. The batch lesson returned a total of 10, a total of 0 and the invalid error. The worker echoed each request unchanged.

## Fifth candidate

The expanded acceptance suite passed all 14 tests in 13.61 seconds, with zero failed, ignored or filtered tests.

The [revised binding requirement](acceptance.md#revised-binding-requirement) applies to a named binding followed directly by `|> ~p`. The earlier rejection of that spelling was retired. The check against a misleading Edition 4 hint now uses an isolated single-name interpolation, which remains invalid in Edition 5.

```aiv
main!Print =
  let s = s <> "iv" |> ~p
  ~p s <> "!"
s!Print =
  let _ = ~p"once"
  "A"
```

The output was exactly three lines, `once`, `Aiv` and `Aiv!`. This tests evaluation order and scope together. The right-hand side uses the outer producer once. The print and subsequent concatenation read the newly bound String. The matching explicit version used `let s = s <> "iv"` followed by `let _ = ~p s` and produced the same output. A second test shadowed a local binding and reused it across consecutive print bindings.

- A terminal print returned Nil to a caller that matched it. The plain terminal binding failed P003 in both editions. Edition 4 rejected the shorthand with P007 and still ran its two-row equivalent.
- A named transformation before the print retained ordinary chain semantics. Its binding matched Nil and using it as a String failed T001.
- A direct binding of an Int failed T001. Missing import, grant and effect declaration produced A002, E301 and E201 at the original `~p` on line 2, column 20.
- Manual `fill --emit` checks accepted both a terminal print binding and a continuation, preserving the original source.

| Artifact | SHA-256 |
|---|---|
| Standalone Kit for manual checks | `093754e2bb1158bf4db7774a8f40c8c9e7f482fecb3a383cba0c4d95597e7018` |
| Expectations including the appended clarification | `98b2316047346748bf1453471fea4eb1647c2e6676b3014ac09945d94dd3ecaf` |
| Integration test source | `9d4164fb50dd194f38a0c295a7bc9b81d1cce506a45fa6b96e1797fb8ec7c298` |

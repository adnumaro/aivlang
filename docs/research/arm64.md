# Freestanding Linux ARM64

This experiment adds an independent output path to `aivk build`. It compiles standalone Edition 4 programs to static little-endian Linux AArch64 ELF executables. The existing Kit commands still target OTP by default. The [independent transition compiler](native.md) is a separate tool for one integer transition.

## Build a program

Build the standalone Kit with stable Rust and the opt-in `native` feature. `just native-kit` installs `bin/native/aivk` separately from the console and server Kits. The compiler runs on the build host and supports cross-building from an Apple Silicon Mac. The resulting executable runs on Linux ARM64.

```sh
just native-kit
bin/native/aivk build examples/arm64 --target aarch64-linux --freestanding
file examples/arm64/build/main.elf
```

To install a project-specific Kit with the compiler and Unicode notices, run `just kit-for examples/arm64 /tmp/aiv-arm64-kit` with a fresh destination. Use `/tmp/aiv-arm64-kit/bin/aivk` with the same build flags. [Kit selection](workspace.md#select-a-kit) only chooses this backend for a checked standalone Machine project.

The [example](../../examples/arm64/src/main.aivl) obtains its Linux process ID and prints a greeting. Its [manifest](../../examples/arm64/aiv.toml) grants the entry module access to the machine and console. A zero-argument `main` returns either an integer exit status or `Nil` for success.

Run `bin/native/aivk prepare examples/arm64 --plan` to see `kit` set to `native`. The required component list is empty for both the standalone example and the [inference example](../../examples/qwen/README.md). Preparation does not fetch models or enable native execution. Programs declaring Machine cannot import BEAM adapters, even when unused. Services reject `aiv/machine` imports and `Machine` grants during project checking, even if the functions never call a primitive.

## Compiler boundary

The ordinary parser, type checker and [effect checker](../../tools/cli/src/effects.rs) validate the project. Analysis currently retains the core's Erlang target conventions. The [native emitter](../../tools/cli/src/arm64/emit.rs) consumes the resolved typed syntax tree directly. It emits AArch64 instructions into `build/NAME.s`. The [layout pass](../../backends/native/src/layout.rs) selects reachable functions and literal pools, resolves labels and calls the Kit’s [instruction encoder](../../backends/native/src/encode.rs). The [ELF writer](../../backends/native/src/elf.rs) creates separate segments for the header, code, literals and writable memory. No assembler or linker executable is invoked. The instruction vocabulary is private to the compiler. There is no Erlang source generation, BEAM bytecode, C or C++ translation step in this build. The output needs no dynamic loader or external libraries.

The compiler emits `_start`, records the initial stack pointer, initializes the runtime, calls the project entry, then exits through the runtime. Its private calling convention passes up to 16 single-word arguments in x0 through x15. A return value occupies x0. Tail calls release their stack frame. The internal representation and calling convention are experimental and unsuitable for foreign library calls.

## Aiv runtime

- [Memory](../../runtime/native/mem.aivl) manages a 128 MiB arena per process. Allocation rounds up to eight bytes. Mark and reset allow a long-running loop to reclaim temporary data. Persist any surviving values outside a reclaimed region. Memory after reset can contain previous bytes. The runtime has no tracing collector. When an allocation does not fit, the program writes `Out of memory. An Aiv process on ARM64 can hold 128 MiB.` to stderr and exits with status 120.
- [Values](../../runtime/native/compare.aivl) compare records and lists structurally. Strings carry a 64-bit byte count followed by UTF-8 bytes and a zero terminator. Integers and Booleans occupy one word. An empty list is zero. A cons cell holds a head and a tail pointer.
- [JSON](../../runtime/native/codec.aivl) implements integer JSON values, validation, serialization, UTF-8 handling, Unicode escapes and field access. Malformed input, duplicate object keys and unsupported decimals produce a null result from `machine.parse`. A valid JSON null is indistinguishable from this failure. The parser bounds nesting at 64.
- [Pattern matching](../../runtime/native/pattern.aivl) implements the [listed forms](#supported-patterns) and refuses every other one. A leading `(?i)` enables [simple Unicode case folding](#regression-cases). See [pattern limits](#pattern-limits) for the shared pattern size policy and native resource diagnostics. Avoid using this subset to enforce security policy.

## Machine access

The [primitive signatures](../../runtime/native/machine.gleam) supply types only. Their implementation consists of compiler instructions or calls into the embedded Aiv modules. The caller needs an explicit `Machine` effect and its module needs a matching grant when using primitives directly. The effect propagates through the checked call graph. Importing the internal runtime namespace from application code is forbidden.

`machine.sys(number,a,b,c,d,e,f)` invokes the Linux ARM64 system call with the given number and six register arguments. The raw return word includes negative kernel errors. Other operations expose the initial stack, memory arena, byte and word loads and stores, pointers, strings, copying and JSON conversion. The grant confers raw access to the process address space and every system call permitted to the process by Linux. It does not enforce memory safety, ownership, syscall filtering or privilege separation. Grant it only to trusted modules. Use ordinary typed values and limited grants elsewhere.

## Native arithmetic

### The Float of a rule

**A program without the `Machine` grant computes with the Float of OTP.** It is a binary64 number, and every result has the same bits on both targets:

| Expression | Both targets |
| --- | --- |
| `0.1 +. 0.2 == 0.3` | `False` |
| `x /. 0.0` | The divisor, so `0.0` or `-0.0`. `0.0` when the divisor is written as a literal zero |
| A result beyond the range | A stop, `badarith` on OTP and status 123 on ARM64 |
| `0.0 == -0.0` | `False`, and `!=` is `True`. The order operators call them equal |
| An error in a guard, such as `n /. b` with `b` zero | The clause does not apply |

When the divisor is zero, OTP does not evaluate a left side without effects, so an overflow there does not stop the rule. ARM64 does the same. The [frontend](../../compiler/core/src/ast/typed.rs) decides for both what has no effects.

`just targets-check` compares [4,551 rows](../../bench/arm64/targets/floats.escript): every pair of 21 awkward numbers, 250 pairs of random bit patterns and 250 pairs of one size, with four operations and six comparisons. Each row compares all bits of the result with what Erlang gives. [Written cases](../../bench/arm64/targets/floats/src/rule.aivl) cover the table above, lists and records.

This comparison found a fault on the other side. Until [N18](escapes.md#patterns-that-missed) was fixed, `0.0 != -0.0` was `False` on OTP, where `==` was `False` too.

### The Float of a Machine program

A program in which any module has the `Machine` grant cannot run on OTP and keeps binary32. The compiled [Qwen example](#local-qwen-inference) has the same bytes as before. Its Float occupies the low 32 bits of a word. Binary32 arithmetic uses the AArch64 floating-point instructions and IEEE comparisons. Division by zero can produce infinities or NaN. Finite literals outside binary32 range are rejected. Numeric intrinsics expose square roots, integer conversions, bit reinterpretation and raw reads or writes. Dot products accumulate full 128-element NEON blocks in registers before handling the [remainder in Aiv](../../runtime/native/numeric.aivl). A literal 64-element FP32 dot product is inlined. BF16 is expanded into binary32 by shifting the high bytes into place. The instructions use standard AArch64 Advanced SIMD, with no BF16 extension requirement.

`machine.weighted_sum64(dst,weights,rows,stride_bytes,count)` computes the sum of `count` weighted FP32 rows into 64 contiguous FP32 components at `dst` and returns that pointer. Each row starts `stride_bytes` after the previous row. Weights occupy contiguous FP32 words. Each column accumulates in order with separate multiply and add operations. The caller must supply valid storage. The [kernel benchmark](../../bench/arm64/README.md) checks the result bytes and measures these operations separately.

## Opt-in boundary

The [CLI adapter](../../tools/cli/src/arm64/mod.rs) checks and embeds the [Aiv runtime](../../runtime/native/mem.aivl). It passes a private instruction stream to the dependency-free [aiv-native crate](../../backends/native/src/lib.rs). Run `cargo test --locked -p aiv-native` to test instruction encoding, layout and ELF generation without the Kit or a model.

The [CLI manifest](../../tools/cli/Cargo.toml) enables `server` by default. The console profile uses `--no-default-features`. Both read the backend manifest during workspace resolution but can compile without its Rust sources, the ARM64 emitter or the native runtime. Both reject Machine declarations and requests for a freestanding target. `cargo build --locked -p aivlang --bin aivk --no-default-features --features native` selects the backend without the server dependencies. The [Kit fingerprint](../../tools/cli/build.rs) records both feature choices and tracks native sources only with `native` enabled.

Keep the target behind both explicit build flags. A compatible source-level view model can run on multiple targets without sharing raw memory layouts. [The portability check](../../bench/arm64/portable.sh) compares a typed update, Unicode labels and two error variants on OTP and ARM64. It also checks the intentional difference between arbitrary precision on OTP and a checked overflow exit on ARM64. Run `bash bench/arm64/portable.sh` after building the Kit with OTP available on the host.

Treat the `Machine` grant as full process authority. A profile relying on constrained storage or network effects must exclude it from all reachable modules and keep untrusted code outside the native process. The effect checker rejects a missing grant, an undeclared effect through an intermediate function and direct imports of private runtime modules. These checks do not constrain a module that has already received raw access. The tokenizer, model format, weights, generation policy and display application are separate consumers of the target.

## String parity

Run `just arm64-strings` with OTP 29, stable Rust and Linux ARM64 or Docker with the pinned image already cached. The first run downloads two checksummed Unicode data files for the host tests. Set `AIV_OFFLINE=1` to require the local `target/ucd16` cache or supply `UCD_FOLD_CACHE`. Building the Kit alone requires neither download.

For a quick check with an existing Kit, run [`bash bench/arm64/strings.sh`](../../bench/arm64/strings.sh). It saves outputs and diagnostics under the printed `target/string-parity.*` path. Only `Print` is granted to the [portable entry](../../bench/arm64/strings/main.aivl). The shared [cases](../../bench/arm64/strings/cases.aivl) have no grants. The two targets run identical source and must match the independent expected bytes as well as each other.

On OTP 29.0.6 and Linux ARM64 all ten rows matched byte for byte. The check verifies exact key lookup, scalar and UTF-16 counts, split behavior and a pattern containing an embedded NUL. The comparison includes one newline per row.

| String input | Ordinary UTF-8 on both targets | Explicit NFC |
| --- | --- | --- |
| Composed é | `c3 a9` | unchanged |
| Decomposed e and U+0301 | `65 cc 81` | `c3 a9` |
| Concatenation across e and U+0301 | `65 cc 81` | `c3 a9` |
| 東京 | `e6 9d b1 e4 ba ac` | unchanged |
| 😀 | `f0 9f 98 80` | unchanged |
| Emoji with joiner across a concatenation | `f0 9f 91 a9 e2 80 8d f0 9f 92 bb` | unchanged |
| Hangul jamo across a concatenation | `e1 84 80 e1 85 a1` | `ea b0 80` |
| Seven ASCII digits, NUL, globe and four letters | 16 bytes, including `00` | unchanged |
| U+FFFD | `ef bf bd` | unchanged |
| U+10FFFF | `f4 8f bf bf` | unchanged |

Both builds rejected surrogate escapes U+D800 and U+DFFF and the out-of-range U+110000 escape with `P001`. Overlong UTF-8, a truncated sequence, an encoded surrogate and an encoding above U+10FFFF failed source loading with `IO01`. These are shared front-end rejections. They say nothing about an arbitrary buffer supplied through raw memory.

### UTF-8 byte length

`text.bytes(s: String) -> Int` returns the exact byte count of the current UTF-8 representation. It counts embedded NULs and excludes the private string header and terminator. It does not normalize or copy the text. For composed é, decomposed e followed by U+0301 and the emoji 🌍 the results are 2, 3 and 4. `text.length` counts Unicode scalars and `json.utf16` counts UTF-16 code units.

This branch adds one [pure operation](../../tools/cli/src/effects.rs) to `aiv/text`. The [OTP binding](../../tools/cli/src/runtime.rs) calls `erlang:byte_size/1`. The [ARM64 emitter](../../tools/cli/src/arm64/emit.rs) loads the first word of the checked String with `ldr x0,[x0]`. No machine grant, new syntax or JSON alias is involved. Run `bin/native/aivk discover gate.main bench/arm64/pattern/recovery --from String --to Int` to inspect the available measurements.

The [differential check](../../bench/arm64/bytes/check.sh) compares 27 byte and scalar counts against independent expected values on both targets. ASCII, Latin, CJK, emoji and decomposed accents each cross 4,095, 4,096 and 4,097 bytes. Additional cases include an empty string, NUL, a combining mark across a concatenation boundary, a joiner and U+10FFFF.

### Erlang string literals

At `6ac2646`, `main!Print = ~p"\u{ffff}"` failed with `B002` on OTP 28.4.1 and 29.0.6. The failure preceded any call to `text.bytes`. The Erlang scanner rejected U+FFFE and U+FFFF in both raw and escaped strings. A worker could already read both from JSON.

The [source emitter](../../backends/beam/src/lib.rs) writes `<<65534/utf8>>` and `<<65535/utf8>>` for the two scalars. Each yields three bytes, `ef bf be` and `ef bf bf` respectively. Surrounding text keeps its original encoding. A doubled backslash before `u{ffff}` still denotes literal text. Neither the grammar nor the JSON decoder changed.

Run `cargo test --locked --offline --test worker erlang_literals_preserve` for the [worker regression](../../tools/cli/tests/worker.rs). It compares literals with JSON values, checks a prefix, a guard and concatenation, and distinguishes decomposed and composed accents. Run `bash bench/arm64/bytes/check.sh` after `just native-kit` for the separate byte and scalar counts on both targets.

### Regression cases

Replaying `b88734f` reproduced three differences. The portable check now fails on any of them.

| Operation | Previous ARM64 result | Required result on both targets |
| --- | --- | --- |
| `json.trim` on space, U+0301, e, space | Removed both spaces | Keep the space carrying the mark and remove the final space |
| `json.matches` on Ω with `(?i)^ω$` | Miss | Match |
| [String prefix pattern](../../bench/arm64/strings/prefix.aivl) `"é" <> rest` | Build error `N003` | Bind the suffix of `é💻` to `💻` and reject the decomposed prefix |

The [trim generator](../../bench/arm64/unicode/trim/generate.escript) derives the separators from OTP 29 and checks all Unicode scalar values next to a space using binary `string:trim`. With Unicode 17 it finds 2,619 scalars in 334 ranges that keep a leading space. The native scanner uses one scalar of lookahead and scans backward over trailing separators. The [trim suite](../../bench/arm64/unicode/trim/check.aivl) compares 3,217 scalars including adjacent gaps at three boundaries, plus 12 controls covering CRLF, joiners, spacing marks, interior bytes and runs of 65,536 spaces. This table is specific to trimming.

The [fold generator](../../bench/arm64/unicode/fold/data.rs) packs the 1,484 common and simple mappings from [Unicode 16](https://www.unicode.org/Public/16.0.0/ucd/CaseFolding.txt) into 210 ranges. On this host OTP uses PCRE2 10.47. Its Unicode regex mode matched all those pairs in both directions and excluded all 28 additional simple pairs in [Unicode 17](https://www.unicode.org/Public/17.0.0/ucd/CaseFolding.txt). The [same Aiv checks](../../bench/arm64/unicode/fold/check.aivl) cover positive and negative brackets, case-sensitive literals, final sigma, sharp S, Turkish I and ASCII word boundaries. Word boundaries use the original scalars. No multi-scalar expansion or locale tailoring occurs. Both data tables ship under the [Unicode license](../../runtime/native/UNICODE-LICENSE.txt).

The 19 prefix cases include empty and discarded suffixes, multibyte strings, interior NULs, aliases, failed guards, alternatives, lists and tuples. At `6ac2646`, the guard in `"Ω" as first <> rest if first <> rest == text` failed on BEAM for `Ωx`. ARM64 matched. The [Erlang generator](../../compiler/core/src/erlang.rs) substitutes literal aliases inside guards and now uses `/utf8` for those segments. The [regression](../../tools/cli/tests/string_syntax.rs) exercises an alias on either side of concatenation.

The guard and JSON regressions passed on macOS with OTP 28.4.1 and 29.0.6. A separate mixed input with a decomposed prefix ending in U+FFFF gave the same bytes on both versions, on Linux ARM64 with OTP 29.2 running the packaged script, and in the native ARM64 ELF.

The [native comparison](../../runtime/native/compare.aivl) checks length before reading any prefix bytes. A match with a nonempty prefix and a bound nonempty suffix copies the suffix into the arena. A later guard failure leaves that allocation in place until reset. `just arm64-check` also exercises [unaligned storage and allocation sizes](../../tools/cli/tests/fixtures/arm64/prefix_bounds.aivl) and [arena exhaustion](../../tools/cli/tests/fixtures/arm64/prefix_exhaust.aivl), which exits with status 120 before output.

### Explicit NFC control

Run [`bash bench/arm64/strings-nfc.sh`](../../bench/arm64/strings-nfc.sh) separately. It calls OTP's Unicode normalizer on the ordinary output and the existing [native NFC lab](../../bench/arm64/strings/lab.aivl) on the same strings. All ten rows matched after normalization. Only the lab needs machine access. No public normalization operation is introduced. Composed and decomposed keys remain distinct. Preserve original bytes for receipts, authenticated inputs and vocabularies.

## Supported patterns

This is the only list. The [matcher](../../runtime/native/pattern.aivl) and the [check of literals](../../tools/cli/src/arm64/emit.rs) both follow it.

| Form | What ARM64 reads |
| --- | --- |
| Character | Any character for itself, except `\ ^ $ . [ ] ( ) ? * + { }` and the vertical bar, which need a backslash |
| Escape | `\n`, `\r`, `\t`, `\d`, and a backslash before a space or ASCII punctuation other than `_` |
| Any character | `.`, except a line feed |
| Anchor | `^` or `\A` at the start, `\z` at the end, `$` at the end or before a last line feed, `\b` at the edge of an ASCII word |
| Quantifier | `?`, `*` or `+` after a character, an escape, `.`, a class or a group. `{n}` or `{n,m}` up to 128 after the same, except a group |
| Alternatives | Separated by the vertical bar, also empty ones |
| Group | `(...)` and `(?:...)`, up to 32 deep |
| Class | `[...]` and `[^...]` with characters, `\d`, the other escapes above and ascending ranges that end in ASCII. `[` and `]` need a backslash. A dash at the start, at the end or after a range stands for itself. A class that begins and ends with the same `:`, `.` or `=`, as in `[:a:]`, is refused, because OTP rejects it |
| Flag | One `(?i)` at the very start |
| Size | 2,048 states and an input of 4,096 bytes |

**A pattern outside this list never answers.** A direct literal is refused at build time with `N005`. A computed pattern, or one that a helper receives, stops the program with `R118`. This includes a pattern that is malformed on OTP, where it answers `False` for every text, because the matcher cannot tell a malformed pattern from one it does not know. A pattern on the list gives the answer of OTP, with [one exception that lies on OTP](#where-otp-gives-up).

A pattern of more than 1,024 bytes is not read at all. [Aiv's own limit](../../packages/json/aiv_json.erl) answers `False` for it on both targets.

Common forms outside the list, with a spelling inside it where there is one:

| Refused | Write |
| --- | --- |
| `a+?`, `a*?`, `a??`, a lazy quantifier | `a+`, `a*`, `a?`. Laziness cannot change a Bool |
| `a{2,}` and `a{,2}` | `aaa*` and `a{0,2}` |
| `(ab){2}` | `(ab)(ab)` |
| `[[:digit:]]`, `\w`, `\s`, `\D` | `[0-9]`, `[A-Za-z0-9_]`, the characters, `[^0-9]` |
| `[]a]`, `a]`, `a}` | `[\]a]`, `a\]`, `a\}` |
| `a++` and other possessive quantifiers, lookaround, backreferences, `\x41`, `\p{L}`, flags inside a pattern | Nothing on ARM64. Use OTP |

`\A` joined the list because it costs one line and opens 86 of the 95 pattern literals that a search found in this repository outside the ARM64 tests. They are eight different patterns. No recorded rule uses any form of the second table except `\x`, in two service examples, so these are refused and not built.

### How the list is checked

`just targets-check` runs both checks. The first version of the matcher answered `False` whenever its parser gave up. No path of the parser does that now.

- **[The matrix](../../bench/arm64/targets/patterns.json)** holds 48 supported and 87 refused forms, each with a text that it matches and one that it does not. [patterns.sh](../../bench/arm64/targets/patterns.sh) asks each one computed, through a helper and as a literal. `check-rule` confirms the stated answers on OTP. `check-targets` must agree on every supported row and find status 118 on every other one. Each refused literal must fail its build with `N005`.
- **[The sweep](../../bench/arm64/pattern/sweep.escript)** writes every pattern of up to three of 46 tokens and asks both targets about 51 texts, two of them of 4 KB. It adds each group of two tokens that repeats from the start to the end. A refusal passes and a different answer fails. There are 102,889 patterns. In its first form, without the groups and the long texts, it found 3,552 wrong patterns on the matcher of `7b4d1867`. Now it finds none.

The matrix can only hold forms that somebody thought of. The sweep found [one that nobody had](escapes.md#patterns-that-missed). Once, outside the gate, longer patterns were tried the same way: 617,644 made of classes, quantifiers and random parts, with no wrong answer. The check of literals refused exactly those that stopped the program.

### Where OTP gives up

The OTP binding gives each match [two limits](../../packages/json/aiv_json.erl): [1,000,000 reductions](#time-of-one-match) of work and 16 MB of memory. Past either one, `matches` answers `False`, as if the text did not fit. That is the convention of `re:run/3`, which reports a limit as `nomatch` unless it is asked for errors, and Aiv keeps it. The numbers are Aiv's own. OTP allows 10,000,000 steps for each position of the text and any memory.

The engine counts memory in levels. A level takes 144 bytes and 16 for each group, and three times that while its block doubles. So the binding allows `16777216 div (3 * (144 + 16 * groups))` levels, where `groups` counts the groups that capture. `(?:...)` and a literal `(` take no memory and do not count. Aiv counts them with documented calls. It compiles the pattern once more as `(?:…){0}()`, which skips it, matches the empty text and counts the captures in the answer. The compiled pattern has the number in a field too, but OTP says that its fields can change, so Aiv does not read it. An item that has to come first, such as `(*UTF)`, does not compile inside the brackets. Then each `(` counts, which is never too low. The second compilation adds 1.7 to 2.9 µs to a match. A pattern of 1,024 bytes holds at most 512 groups:

| Groups | 0 | 1 | 5 | 30 | 150 | 512 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Levels | 38,836 | 34,952 | 24,966 | 8,962 | 2,198 | 670 |

One number for every pattern would have to be the one for 512 groups. Until 23 December 2026 Aiv had such a number, 1,000, and refused ordinary long texts with it, such as 499 copies of `ab` for `^(ab)+$`. With 4,000 generated patterns full of repeated groups and 63 texts of up to 4,000 bytes, 96,877 pairs fit:

| Limits | Largest peak measured | `False` for a text that fits | Patterns affected |
| --- | ---: | ---: | ---: |
| 1,000 levels and 100,000 steps for each position | 17 MB | 8,955 | 1,085 |
| 100,000 steps for each position | 641 MB | 422 | 63 |
| The same and 16 MB, in 0.3.0-dev.5 | 16 MB | 422 | 63 |
| **1,000,000 reductions and 16 MB, the current limits** | The same limit | 409 | 72 |

The 422 pairs are the same in two rows, and all of them reach the step limit. The budget changes 63 of all 252,000 pairs: 38 that fit are now `True`, and 25 that fit are now `False`. `((aa)*)*$` on 30 letters a and an exclamation mark is new. `(a*)a*\z` on 500 letters a and an exclamation mark is lost. The two targets agreed on every other pair. A match on 4 KB that needed more than 1,000 levels took between 0.05 and 1.4 ms in nine measured patterns. With the old limit it was refused after 0.03 ms.

#### Time of one match

**A search may use 1,000,000 reductions**, the unit in which OTP counts the work of a process. Until 0.3.0-dev.5 the limit was 100,000 steps. OTP counts the steps again at each position of the text and leaves out the letters that a repetition scans, so no number of steps bounded the time. That was [N20](escapes.md#patterns-that-missed). CPU time of one call through the Kit on one busy Mac:

| Pattern | Text | 0.3.0-dev.5 | Now |
| --- | ---: | ---: | ---: |
| `\d+[-,]\d+` | 64 KB of `1` | 2.7 to 2.9 s | 34 to 43 ms |
| Fourteen `(?:a\|a)`, then `[bc]` | 64 KB of `a` | 51 s | 81 to 100 ms |
| `^(?:\d+a\|\d+b\|…\|\d+z\|\d)*$` | 64 KB of `1` | 8.1 to 8.9 s | up to 35 ms |
| `^(?:\d+x\|\d)*$` | 64 KB of `1` | 2.0 to 2.4 s | 40 ms |
| `[\p{L}\p{M}]+?[^\x{0}-\x{ffff}]` | 200,000 bytes of `a` | not measured | 0.34 s |
| `(?i)([^b]{99})*+[^\x{0}-\x{ffff}]` | 64 KB of `a` | not measured | 0.72 s |

The last row is the slowest pattern known. The slowest of 9,646 calls with random patterns of the whole syntax, on texts from 1 KB to 1 MiB, took 0.34 s. [The check](../../bench/match/check.sh) replays the table with `just match-check time`.

**The answer does not depend on the load of the machine.** The search runs in a process of its own and reports its own reductions at the end. That number decides. A second process looks from time to time and ends a search that is past the budget. Each look adds a few reductions to the count, up to 20 in the measurements, so a search that ends just above the budget after a look runs once more and nobody looks. `\d+-|!$` on 5,651 digits and an exclamation mark uses 999,877 reductions and fits. With one digit more it uses 1,000,230 and does not. The two answers were the same 100 of 100 times, alone and beside eight busy processes, on OTP 29.0.6 and 28.4.1. A [test](../../tools/cli/tests/text_bytes.rs) holds this pair, so a version of OTP that counts in another way fails it.

**The search ends with its caller and prints nothing.** A request that a service ends takes its search along. The caller gets one message and keeps no link, also when it traps exits.

**OTP does not count all the work.** The first design was the budget alone, and an attack on it before the commit showed three gaps:

| Pattern | What happens | What Aiv does |
| --- | --- | --- |
| A wide class that gives nothing back, such as `[\p{L}\p{M}]*+` | OTP charges one time slice for the whole scan. On 1 MiB a million reductions took 1.5 s, on 64 KB 0.1 s | A text over 200,000 bytes gets fewer reductions, 190,734 at 1 MiB. One pass over the text takes 131,078 |
| A back reference, `\X`, a script run `(*sr:…)`, and `[^b]{100}` or more after `(?i)` | One step can read the whole text. 64 KB took 1 to 2 s for 10,000 to 20,000 reductions | They have 10,000 reductions, fewer above 1,000 bytes, and at most 2,048 bytes of text |
| A recursion such as `(?R)`, `(?1)`, `(?&name)` or `\g<1>`, and a memory limit of the pattern's own, `(*LIMIT_HEAP=…)` | The engine can end the process, past any `catch`, and the report prints the text | `False` for every text |

**An author does not learn that a pattern is in the last two rows.** `matches` answers `False`, as OTP does for a malformed pattern. ARM64 refuses these forms at build time, except the count after `(?i)`. The same for OTP is [a later step](roadmap.md#existing-evidence-and-open-experiments).

A list of known gaps can miss one. OTP 29.0.6 and 28.4.1 showed the same ones. The random search found some of the forms, and reading the syntax found the others. So the advice stays:

- **Bound the text first.** This is the one that always helps. Write `text.bytes(x) <= 200 && text.matches(x, …)` with the length that the field needs.
- **Anchor the pattern**, each alternative of it, with `\A` or `^`. A rule about a whole field needs that anyway.
- **Never take a pattern from a caller**, a row or a reply. Write it as a literal of the project.

The process costs about 5 µs. A short match takes 8 to 9 µs of CPU instead of 3 to 4, and 21 µs with `(?i)`. A row with ten short matches took 0.29 ms through the Kit instead of 0.18.

Only `matches` takes a pattern from a program. The host has 22 other expressions, all fixed. Each one took at most 67 ms on 1 MiB of its worst letters, so none has the budget.

The work limits of `check-rule` and `check-targets` count the process of the rule, and a search is no longer part of it. A rule that calls `matches` without end is ended by their limit of time. One with a heavy match on 4 KB took `check-rule` 65 s instead of 33, with the same `K006`.

ARM64 goes through the text once, with at most 4,096 bytes and 2,048 states. No pattern makes it start again. Six of seven patterns took 0.3 to 9 ms of CPU on 4 KB. The seventh, `b` and seven `a{0,128}`, was written to fill the states and took 0.27 s.

#### Memory of one match

**OTP does not document the size of a level.** The 144 and 16 bytes are measured, on OTP 29.0.6 and 28.4.1, and another OTP can differ. On 29.0.6 the heap limit of the engine itself gave 160, 304, 800, 2,560 and 8,160 bytes for 1, 10, 41, 151 and 501 groups. So the levels take at most a third of 16 MB for every pattern: 5,462 KiB held them with one group and with 240 `(?:)` beside it, and 5,463 KiB with 151 groups. On both versions the levels for 0, 1, 10 and 100 groups fit in 5,463 KiB and one percent more do not, and a review measured the same highest peak, 15.53 MiB for one match. The [test](../../tools/cli/tests/text_bytes.rs) of those four fails on a version of OTP where a level is larger.

The table shows the peak resident memory of one match in a fresh VM, above the same VM without it. The last column is the highest of three runs through the shipped binding. Two runs of one case differ by up to 3 MB:

| Pattern | Text | 1,000 levels | Steps only | Current limits |
| --- | ---: | ---: | ---: | ---: |
| `^(ab)+$` | 4 KB | up to 2 MB, refused | up to 2 MB | 2 MB |
| `^(ab)+$` | 32 KB | under 1 MB, refused | 9 MB | 16 MB |
| `^([a-z]+ ?)+$` | 90 KB | 1 MB, refused | 36 MB, refused | 16 MB, refused |
| `^(((((a)))))+$` | 4 KB | 1 MB, refused | 15 MB | 15 MB |
| 30 nested groups | 60 KB | 1 MB, refused | 139 MB, refused | 16 MB, refused |
| `^(a)+$` beside 150 unused groups | 4 KB | 5 MB, refused | 44 MB | 11 MB, refused |
| The same | 60 KB | 5 MB, refused | **641 MB**, refused | 11 MB, refused |
| `^(a)+$` beside 500 empty groups | 20 KB | 17 MB, refused | 629 MB | 15 MB, refused |

The limit holds for each match. A service that runs a hundred at once can still need a hundred times 16 MB.

**ARM64 has no levels, so it cannot take the same number.** Its matcher holds at most 2,048 states and never more than one entry for each, whatever the text. The largest of five patterns written to fill it used 0.54 MB. The budget therefore cuts some matches on OTP that ARM64 finishes. In a text of 4 KB that begins at 6 nested groups, or at 33 groups beside `^(a)+$`. None of the 4,000 patterns has more than 7 groups, so the table above does not show it. `^(ab)+$` fits up to 34,948 bytes on OTP, and ARM64 stops at 4,096.

#### What still differs

This is open as [N19](escapes.md#patterns-that-missed). **72 of the 4,000 generated patterns differ and none of the 95 recorded literals does.** The second number says little: the 95 are only eight different patterns, all anchored and none with a group. They repeat a group whose content can itself match in more than one way, because it holds a repetition or an alternative, or two repetitions that share the same letters. One text can then be split in a great many ways. OTP tries them one after the other and uses up the budget before it comes to the one that fits. ARM64 follows all of them at once and finds it. An example is `((a+))*$` on 30 letters a and an exclamation mark. It fits, because the group may occur zero times at the end. OTP answers `False` and ARM64 `True`.

ARM64 cannot count the reductions of OTP without a copy of its engine. The count depends on the order in which the engine tries and on what its compiler optimizes away. Refusing the form would also refuse patterns on which both targets agree, such as `^([a-z]+ ?)+$`. `^.*a.*b.*$` on `ab` and 450 letters a differed until 0.3.0-dev.5 and now fits on both.

Two differences are not about explosions. With `(?i)` a count of 100 or more after a negated letter, such as `[^b]{100}`, is `False` on OTP for a text of more than 2,048 bytes. ARM64 answers up to a count of 128. And ARM64 stops above 4,096 bytes, where OTP goes on.

On both targets, check `text.bytes` before `matches` in a rule that forbids a pattern. A `False` from a limit would let the text through.

## Pattern limits

Run [`bash bench/arm64/pattern/check.sh`](../../bench/arm64/pattern/check.sh) after `just native-kit`, or run `just arm64-strings` for the full suite. Each [probe](../../bench/arm64/pattern/probe.aivl) runs as a separate process with only the `Print` grant. The test compares normal output with OTP and checks the native exit status and exact standard error separately. It saves the source and captures under `target/pattern-limit.*`.

The input limit probes construct strings at run time. `json.matches` uses ASCII input. `text.matches` uses 2,047 copies of é plus one, two or three ASCII letters. Both inputs end in `a`. The two patterns are `a$` and `b$`. The table shows both answers in that order.

| Input bytes | OTP 29.0.6 | ARM64 at `5ae6ec0` | ARM64 now |
| --- | --- | --- | --- |
| 4,095 | True / False | True / False | True / False |
| 4,096 | True / False | True / False | True / False |
| 4,097 | True / False | False / False | R118 for both |

The [OTP implementation](../../packages/json/aiv_json.erl) returns `False` when the **pattern** exceeds 1,024 bytes. ARM64 preserves that check first, even if the input is also too long. Otherwise the native engine checks the **input** before allocating matcher state. When an evaluated call exceeds a native resource limit, the runtime writes a fixed line to standard error and terminates the process with status 118. It returns no Boolean and includes neither argument in the diagnostic.

```text
ARM64 R118 · matches() supports at most 4096 input bytes.
```

The same diagnostic code names the other native limits when reached. The tests exercise 32 and 33 nested groups, 128 and 129 counted repetitions on one atom, and 2,048 and 2,049 pattern states including the accepting state. A literal beyond the last three limits is refused at build time. The tests also check short-circuit evaluation, malformed patterns and the shared pattern size policy at 1,023, 1,024 and 1,025 bytes.

`R118` is a terminal runtime error. A supervisor must check process status. Keep calls on unbounded input and unreviewed patterns out of long-lived critical processes such as PID 1.

### Pattern escapes

At `a623f25`, `json.matches("1","^\\d$")` returned `True` on OTP and `False` on ARM64. Both `json.matches` and `text.matches` now interpret the pattern escape `\d` as `[0-9]` on ARM64, including inside character classes. This matches the [OTP options](../../packages/json/aiv_json.erl) used by Aiv. Arabic-Indic ١ and fullwidth １ fall outside this set.

| Aiv expression | Result on both targets |
| --- | --- |
| `json.matches("1","^\\d$")` | `True` |
| `text.matches("d","^\\d$")` | `False` |
| `json.matches("\\d","^\\\\d$")` | `True` for a literal backslash followed by d |

The [ARM64 emitter](../../tools/cli/src/arm64/emit.rs) checks the decoded second argument when it is a direct string literal. For example, `"^\\w$"` produces `N005` at that argument without printing the source line. Run `bin/native/aivk teach --error N005` for repair guidance. The [runtime](../../runtime/native/pattern.aivl) reports `R118` for a computed one. It leaves standard output empty for that call and excludes both arguments from the error. The 1,024-byte pattern policy still takes precedence.

The [probes](../../bench/arm64/pattern/check.sh) also caught a range parser error. The first implementation read the backslash as the upper bound in `[A-\n]` and matched `A`. The runtime now consumes a complete escaped character at either end of a range. A descending range or a range with `\d` as an endpoint is malformed on OTP and is refused.

A second probe, `json.matches("1","^[é-\\d]$")`, initially matched because the parser treated the dash after é as a literal. The parser now recognizes a range after any scalar and rejects that invalid endpoint. Valid ranges must use ASCII endpoints on ARM64. For example, `[é-ë]` triggers the unsupported range diagnostic. Use `[éêë]` for those three characters. Individual Unicode characters can share a class with ASCII ranges, as in `[éA-C]`.

### Byte patterns

The bytes of a text can be matched on all targets with `case <<text:utf8>>`. ARM64 takes up to 64 literals from 0 to 255 or `_`, then an optional `_:bytes` for the rest. For example, `<<243, 160, _, _, _:bytes>>` matches a text that begins with a character from U+E0000 to U+E0FFF. A byte bound to a name, a named rest and other sizes stop the build with N003. [Twelve texts](../../bench/arm64/strings/bytes.aivl) gave the same answers on OTP and ARM64. [Aiv UI](ui.md#limits-of-the-rule) uses it for characters that draw nothing.

### Group prefixes

On `371abc3`, `json.matches("ab","^a(?=b)")` and a computed `text.matches("ac","^a(?!b)")` both returned `True` on OTP and `False` on ARM64. The native parser treated the question mark as an invalid first term. Lookahead checks the following text without consuming it. Replacing it with an ordinary group can change the answer.

ARM64 refuses every `(?` and `(*` prefix that is not [on the list](#supported-patterns). Escaped opening parentheses and parentheses inside character classes remain literal. The [probes](../../bench/arm64/pattern/check.sh) cover both outcomes on OTP for positive and negative lookahead, plus supported groups, quoted text and resource limits.

Use OTP for lookaround. A recoverable result for dynamic patterns remains open.

### Recoverable input check

An Edition 4 [JSON worker](../../bench/arm64/pattern/recovery/src/gate.aivl) checks `text.bytes(s) > 4096` on the decoded value before calling `json.matches`. The [manifest](../../bench/arm64/pattern/recovery/aiv.toml) has no grants. The rule ignores client length claims and tests the same immutable field it validated. It returns the request ID with `too_long` or `invalid` on rejection and `hit` or `miss` after evaluating a fixed, supported `a$` pattern. A different pattern needs its own review. Bounding the text alone cannot protect against pattern complexity.

| Decoded text | UTF-8 bytes | Worker response |
| --- | --- | --- |
| 4,096 copies of a | 4,096 | `hit` |
| 4,097 copies of a | 4,097 | `too_long` |
| 2,048 copies of é | 4,096 | `miss` |
| 2,047 copies of é followed by 中 | 4,097 | `too_long` |
| Next request containing a | 1 | `hit` |

The last two long strings have identical scalar and UTF-16 counts. Their UTF-8 lengths differ by one byte.

- [Worker test](../../tools/cli/tests/arm64_recovery.rs) · `cargo test --locked --no-default-features --features native --test arm64_recovery` sends 21 requests to one OTP worker over a private pipe, reading each reply before sending the next. Cases include escaped JSON, false length claims, embedded NUL, all one- and two-byte scalars, and a wrong field type. The existing [worker frame limit](../../runtime/beam/worker.erl) still applies before this rule runs.
- [Native replay](../../bench/arm64/pattern/recovery/check.sh) · `bash bench/arm64/pattern/recovery/check.sh` compares 39 ordered calls to the same rule on OTP and in one ARM64 ELF. Twenty consecutive oversize rejections are followed by a hit and a miss. The freestanding target only supports a console entry. The replay supplies decoded values in memory and grants `Print` only to its test harness.

### Memory comparison

Run [`bash bench/arm64/pattern/recovery/memory.sh`](../../bench/arm64/pattern/recovery/memory.sh) with the pinned Linux ARM64 image cached and commit `00098a3` available locally. It builds both gates using one Kit. The old gate computed bounds from scalar and UTF-16 counts and could scan the text 2,048 times with `json.split`. The current gate checks `text.bytes(s) > 4096` directly. The old lookup tables are only needed for the comparison and come from that commit.

Each fresh process reuses the same 4,098-byte string (1,366 copies of 中) and checks every reply, then verifies a short hit and a miss. The [harness](../../bench/arm64/pattern/recovery/pressure.aivl) prints a marker and writes a fixed literal until the output pipe fills. The parent samples the guest process's `/proc/PID/smaps_rollup` before draining the pipe and checking clean exit. The table shows resident memory at that point across two runs, in KiB.

| Rejections before the two valid requests | Previous RSS | Current RSS | Previous anonymous | Current anonymous |
| --- | ---: | ---: | ---: | ---: |
| 1 | 220 | 76 | 164 | 36 |
| 20 | 2,668–2,684 | 92–96 | 2,612–2,628 | 52–56 |
| 64 | 8,316–8,320 | 108–112 | 8,260–8,264 | 68–72 |

At 64 rejections the anonymous footprint fell by 8 MiB in both runs. These are endpoint measurements of the guest process. They exclude the container supervisor and do not measure peak usage. The 128 MiB arena reservation remains unchanged. Building requests and replies still allocates memory. Critical processes need per-request reclamation even with the constant-time size check.

An earlier pre-optimization run at `289cc61` exhausted the arena after 15 complete rejections. [Native split](../../runtime/native/codec.aivl) began reusing the original string for absent separators in `00098a3`, before the measurements above.

## Compare a rule on both targets

[`aivk check-rule`](records.md#check-the-rule-with-independent-cases) runs independent cases on OTP only. A rule that passes there can answer differently on ARM64 and nothing reports it. This experiment adds `aivk check-targets PROJECT --cases FILE` to the native Kit. It reads the same case file, runs every case on OTP and on Linux ARM64 and reports each case where they do not both give the same answer. The console and server Kits do not have the command.

```sh
just native-kit
bin/native/aivk check-targets examples/records --cases tools/cli/tests/fixtures/rule_records.json
just targets examples/records tools/cli/tests/fixtures/rule_records.json
```

The [command](../../tools/cli/src/check_rule/targets.rs) copies the modules that the operation's module imports and writes a program for each case beside them. The program calls the operation with the case values as Aiv literals and prints the answer. Both targets compile that same source. The project stays untouched and its `[web]`, `[postgres]` and `[access]` settings are left out.

A generated module imports at most one module of the project, and every name it adds starts with a prefix that no project module has. So a rule in `shop/project` can take its types from `lib/project`, and the check never puts two names of the project into a scope where the project did not.

**A verdict depends on its own case only.** Each case is generated, checked, built and run by itself. One container runs the ARM64 programs and one Erlang VM runs the OTP modules, with a process for each case and four at once. These share the memory of the machine, the disk and the area that the programs write to. So a case keeps its first result only if it answered, or if what ended it counts that program alone: a stop of the rule, or its own limit of CPU, work or memory. After anything else, such as a kill or a failed write, it runs again alone, and that run gives its row. A runner that does not start is tried twice. If it fails both times the report says that no program ran. A case that could not run again keeps the reason of its first run.

**Two runs of a case must fit.** A pure rule has one answer, so a target that prints two is wrong. The report names every case that ran twice in `ran_twice`, with its target and the end of its first run. When neither output is the beginning of the other, the case is a difference, whatever the other target did, and `two_runs` shows both.

**The programs of a check run for at most 610 seconds.** Each target has five minutes, and a runner that does not let go has ten seconds more. Building the programs comes first. It counts toward the five minutes of ARM64 and is not cut short. Cases that had not ended by then are unfinished, and the others keep their verdicts.

**The runners end with the Kit.** The Kit holds the standard input of each runner open and sends a line every second. The container ends itself when that input closes, and also when no line came for ten seconds, because Docker can lose the close of a container that is just starting. The VM ends when the input closes. This holds at the bound and after any signal, `SIGKILL` included. Ctrl-C reaches every process in the group of the Kit, so Docker's client has a group of its own. If it died between creating a container and starting it, that container would stay for ever. A Kit that is paused for longer than ten seconds loses its container, and its open cases run again.

Every container has the label `aiv.check-targets` with the directory of its run. When the ARM64 cases have ended, a run removes any container that it left, and those of dead runs that are not running. A live run holds a lock in its directory. These can still remain:

- **A container that never started**, if something kills Docker's client in that instant and then the Kit, or if Docker does not reply within ten seconds. The next check on the machine removes it. `docker ps -a --filter label=aiv.check-targets` lists it until then.
- **Docker's client**, after its Kit was killed, for as long as Docker does not reply.
- **The directory of a run** whose Kit was killed, with its programs, in the temporary directory of the system. It took about 1 MB for four cases.

The container uses the pinned image of [check.sh](../../bench/arm64/check.sh) with `--pull=never`, no network and a read-only filesystem. On Linux ARM64 the programs run directly.

Agreement means that both targets printed the same bytes for a case. Two different values of one type never print alike. A String is written as its UTF-8 byte count, a colon and its bytes, so `["a", "b"]` prints `[1:a,1:b,]` and the single text `a","b` prints `[5:a","b,]`. The answer is written piece by piece and never built as one text. Texts cost the ARM64 program no memory, and one case with 150,000 of them agrees. A number is built digit by digit and nothing is freed. An answer with 900,000 numbers of seven digits agrees. One with 300,000 numbers of nineteen digits fills the arena while it is printed, with status 120, and is unfinished.

The program prints one fixed line when it starts and another when the rule has answered. They separate the rule from what runs it:

| What ended the program | Reported as |
| --- | --- |
| Nothing before its whole answer | An answer |
| An Erlang exception, or a halt or fault of the ARM64 code, before the rule answered | A stop of the rule on that target |
| Anything else before the rule answered, such as a kill or a limit | Unfinished, without a verdict |
| Anything at all after the rule answered | Unfinished, with what is missing: the end of the answer, or only a clean exit |
| The program never started, or could not be built | Unfinished, with the diagnostic of that case |

**A rule that is meant to stop on both targets always fails this check.** A stop is no answer, so there is nothing to compare. Leave such a case out of the file and test the stop on each target by itself.

The JSON report has a row for every case in `results`, with `agree`, `differ` or `unfinished`. A difference exits 1 with `N006` and shows in `details.differences` what each target did. Cases without a verdict are in `details.unfinished` and never hide a difference. When there is no difference beside them the code is `N008`. When every case fails for one reason, that reason is the code: `N001`, `N003` or `N005` for a construct that the native emitter refuses, `N007` without a Linux ARM64 to run on. The emitter and the native subset are unchanged.

An input has no size limit of its own. A case file can hold 256 KiB, and a list of 128,000 numbers fills it and agrees.

### What it costs

Seconds on one Mac with other work, at a load between 50 and 90 on ten cores. The runs followed each other, old and new in turn.

| Run | `c8bda64` | Now |
| --- | ---: | ---: |
| 32 small cases | 33.4 and 52.7 | 2.4 and 1.4 |
| 80 cases with 1,001 texts each | 49.5 | 1.8 and 1.9 |
| [check.sh](../../bench/arm64/targets/check.sh) as it was in `c8bda64` | 28.8 | 6.4 |
| [count.sh](../../bench/arm64/targets/count.sh) | 72.2 | 17.7 |

A build for ARM64 takes about 20 milliseconds, so each case can have its own. The time went into starting a container and three Erlang VMs for each case. `docker exec` was no way out. Ten of them took 2.6 seconds against 2.9 for ten `docker run`.

### Projects the backend accepts

Run `bash bench/arm64/targets/count.sh` to repeat the [count](../../bench/arm64/targets/count.sh). It builds each project as written with `--target aarch64-linux --freestanding`, then runs `check-targets` with the case file that the [escape replay](../../bench/escapes/replay.sh) or the [rule tests](../../tools/cli/tests/check_rule.rs) pair with it. The [rows of this run](../../bench/arm64/targets/count.txt) are kept.

| Projects | Compile as written | Rule under `check-targets` | Cases run | Differences |
| --- | --- | --- | ---: | ---: |
| 18 under `bench/escapes/rule` | 3 · the other 15 give `N001` | 16 compile · 2 give `N003` | 79 | 0 |
| 2 expense decisions from `bench/readings` | 2 | 2 | 10 | 0 |
| `examples/records` | `N001` | compiles | 8 | 0 |
| `examples/tasks` | `N001` | no case file | 0 | |
| **22** | **5** | **19 of 21** | **97** | **0** |

`N001` rejects a record service. Its entry takes the parent record and the manifest declares storage. The three projects that compile as written are the Boolean decisions `d_grant`, `d_let` and `d_noown`. Under `check-targets` the same rules compile once they sit under a console entry.

`N003` rejects `wanted_listed` and `wanted_pair`. Both compare with `==` inside a helper without type annotations, `member name names` and `listed pair pairs`. The emitter has no equality for a value whose type is still a variable. `check-rule` refuses both operations of `examples/tasks` with `K002`, so no case file exists for it.

The 97 cases are not 97 independent trials. Most of the escape projects are one rule with a small change, checked with one of six case files.

### Planted differences

The [edge rule](../../bench/arm64/targets/edges/src/rule.aivl) and its [18 cases](../../bench/arm64/targets/edges.json) sit on the differences this chapter documents. `check-rule` passes all 18 on OTP 29.0.6. `check-targets` reports eight. `just targets-check` replays this against the [expected rows](../../bench/arm64/targets/edges.txt).

| Rule | Input | OTP | ARM64 |
| --- | --- | --- | --- |
| `units * cents <= 100000000` | 4294967296 and 4294967296 | `false` | stopped, status 123 |
| `json.matches(code, shape(2))` | computed `^[[:digit:]]+$` on `123` and on `abc` | `true` and `false` | stopped, status 118 with `R118` |
| `json.matches(code, shape(1))` | computed `^\\w+$` on `AB` | `true` | stopped, status 118 |
| `json.matches(code, quantifier(1))` | computed `^a+?b$` on `aab` | `true` | stopped, status 118 |
| `json.matches(code, quantifier(2))` | computed `^a*+b$` on `ab` | `true` | stopped, status 118 |
| `json.matches(code, quantifier(3))` | computed `^a{,2}$` on `aa` | `true` | stopped, status 118 |
| `depth(units) > 5` | 400,000 nested calls | `true` | stopped, status 139 |

The other ten cases agree. Three of them compute with Float and were silent differences until [both targets got one Float](#the-float-of-a-rule). A [direct literal](../../bench/arm64/targets/refused/src/rule.aivl) `"^\\w+$"` is refused with `N005` at its line, while `check-rule` accepts the same rule on OTP.

A [record rule](../../bench/arm64/targets/shapes/src/project.aivl) returns every shape the check can print: both 64-bit limits, lists, an enum, a nested record and text with quotes and a line break. A match that [OTP gives up](#where-otp-gives-up) makes its answers differ, so the replay compares [both printed texts](../../bench/arm64/targets/shapes.txt) in full. The inputs of N1, N2 and N11 differ for the same reason. If N19 is ever closed they need another one.

All eight stop on ARM64. None is silent any more: seven were in the first version, four about patterns and three about Float.

### What the check cannot see

- **Only the supplied cases.** A difference that does not change the decision on a case stays unseen.
- **No Float in a case or an answer.** The case format has no Float, so `check-rule` and `check-targets` both refuse it with `D004`. A rule can still compute with constants.
- **A failed `machine.parse`.** It needs the `Machine` grant and `check-rule` accepts pure operations only. A rule that tries is refused with `E301`. This difference was not tried.
- **The record host.** The rule runs under a generated console entry on both targets. Decoding, actor binding and time stay with OTP and are not compared.
- **A rule that never ends, or is only slow.** An ARM64 program has 60 seconds of CPU. On OTP a case has 4,000 million reductions and 512 MiB. These count work, so the load of the machine does not change them. The case is unfinished. `c8bda64` gave OTP 120 seconds by the clock, and at a load near 80 a case with 150,000 texts reached them once.
- **More than fits in five minutes.** Four rules that never end take one minute of the five that ARM64 has. With more than twenty of them, or on a very busy machine, other cases can be left unfinished.
- **The packaged program.** OTP runs the compiled modules in one VM and not the escript that `aivk build` writes.
- **The arena of the target.** A freestanding program has 128 MiB and never frees. A rule that needs more stops on ARM64 with status 120 and is reported as a difference, because the same rule stops in any freestanding program.
- **A fault that looks like the program's own.** A runner can die before the rule has answered and leave a status that the ARM64 runtime also uses. That is taken for a stop of the rule. It is reported as a difference and never as agreement.
- **A fault shared by both targets.** Both answers are written by the same Aiv source. An error in the rule that both targets repeat agrees. `check-rule` compares with the expected answer and this command does not.

The first version, `3c9445d`, printed text without its length and separated cases with a mark. It accepted two targets that disagreed in two ways and blamed the rule for a container that never started. A reviewer found this, not its author. The second, `c6eecb1`, still ran every case in one process and built each answer in memory. It blamed the rule when its own writer filled the arena: with 80 cases that each return 1,001 short texts it reported two stops, and one case with 5,778 texts was enough for one. The third, `c8bda64`, let one case erase the others and refused a valid project. The fourth, `9b00640`, let cases take room from each other. The fifth, `ba9c198`, could leave a container after Ctrl-C and dropped the first of two different answers. The inputs are kept as [N1 to N12](escapes.md#comparing-two-targets). The count above was run again after each fix and every row is the same.

The first harness called every case from one body. Edition 4 refused it with `P003` at nine bindings, so each case called the next until each became its own program. The first long input built the list in one function and passed the 4,080 bytes of an ARM64 frame. Split into parts, 32,000 items gave `N004`, because the code that builds them put the rule more than 1 MiB away from its overflow handler. That code now comes first in the program. Everything ran on one Mac with OTP 29.0.6 and Docker. Nothing ran on a Linux ARM64 host directly.

## Local Qwen inference

The [worked example](../../examples/qwen/README.md) implements a restricted Qwen2.5-0.5B-Instruct engine in Edition 4. It loads the pinned BF16 tensors through a read-only Linux mapping, reads the byte-pair vocabulary and merge ranks, and runs all 24 layers. It normalizes input to NFC, reserves 48 MiB for a 2,048-position key/value cache and returns incremental UTF-8 output on a pipe. Generation can select the maximum or sample with a seed, temperature, top-k and top-p. The compiler supplies machine operations and has no model-specific path.

Run `just arm64-check` for arithmetic and model-independent layer tests. Run `just qwen-check` with Docker for the full check, including the tokenizer and checkpoint. The latter downloads about one gigabyte on the first run. Set `QWEN_CACHE` to an existing directory and `AIV_OFFLINE=1` for a cached run. The test needs the pinned ARM64 container image in the local Docker cache for offline use.

Use [`just qwen-nfc-check`](../../bench/qwen/nfc/README.md) for the Unicode suites. [`just qwen-parity`](../../bench/qwen/parity/README.md) compares both the unmodified stream and a temporary instrumented build with a separate Candle CPU reference. It checks generated IDs and logits at equal prefixes. The special-marker case preserves two distinct policies for user input, with an additional literal control. Use `just qwen-bench SAVED_ELF` to time the original executable and a fresh build on identical prompts. Reference tools stay on the host.

## Scope and verification

The subset covers integer and Boolean expressions, strings, records, direct calls, cases, list patterns, selected guards and selected library operations. Only concrete representable types support structural equality. Decimal JSON, general floating-point library functions, callbacks, OTP services, transitions, external adapters and arbitrary library calls are outside the target. Native integers are signed 64-bit. Arithmetic overflow exits with status 123. A bad arena reset exits with 119, exhaustion with 120, console write failure with 121 and a failed pattern with 122. Deep non-tail recursion can exhaust the process stack.

Run `just arm64-check` to check grants, rejected constructs, static ELF headers, reproducible compilation and execution. [Compiler tests](../../tools/cli/tests/arm64.rs) run without sockets. The [execution tests](../../bench/arm64/check.sh) use the local Linux ARM64 kernel or a read-only ARM64 container with networking disabled. The latter requires Docker and a pinned image. These tests cover the example, JSON and Unicode, overlapping memory copies, 200,000 recursive steps, patterns and signed overflow. They do not prove equivalence for all Aiv programs.

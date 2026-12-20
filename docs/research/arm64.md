# Freestanding Linux ARM64

This unreleased experiment adds an independent output path to `aivk build`. It compiles standalone Edition 4 programs to static little-endian Linux AArch64 ELF executables. The existing Kit commands still target OTP by default.

## Build a program

Use a Rust build of this Kit, an assembler supplied by Clang with AArch64 support, and LLD. The driver accepts `AIV_CLANG` and `AIV_LD_LLD` for explicit tool paths. Otherwise it uses `clang`, looks for the Rust distribution's `rust-lld` and falls back to `ld.lld`. The compiler runs on the build host. It supports cross-building from an Apple Silicon Mac. The resulting executable runs on Linux ARM64.

```sh
just build
bin/aivk build examples/arm64 --target aarch64-linux --freestanding
file examples/arm64/build/main.elf
```

The [example](../../examples/arm64/src/main.aivl) obtains its Linux process ID and prints a greeting. Its [manifest](../../examples/arm64/aiv.toml) grants the entry module access to the machine and console. A zero-argument `main` returns either an integer exit status or `Nil` for success.

## Compiler boundary

The ordinary parser, type checker and [effect checker](../../src/effects.rs) validate the project. Analysis currently retains the core's Erlang target conventions. The [native emitter](../../src/arm64/emit.rs) consumes the resolved typed syntax tree directly. It emits AArch64 instructions into `build/NAME.s`. The [driver](../../src/arm64/mod.rs) invokes the assembler and links only the resulting object. A linker removes unreachable sections. There is no Erlang source generation, BEAM bytecode, C or C++ translation step in this build. The output needs no dynamic loader or external libraries.

The compiler emits `_start`, records the initial stack pointer, initializes the runtime, calls the project entry, then exits through the runtime. Its private calling convention passes up to 16 single-word arguments in x0 through x15. A return value occupies x0. Tail calls release their stack frame. The internal representation and calling convention are experimental and unsuitable for foreign library calls.

## Aiv runtime

- [Memory](../../runtime/arm64/mem.aivl) manages a 128 MiB arena per process. Allocation rounds up to eight bytes. Mark and reset allow a long-running loop to reclaim temporary data. Persist any surviving values outside a reclaimed region. Memory after reset can contain previous bytes. The runtime has no tracing collector.
- [Values](../../runtime/arm64/compare.aivl) compare records and lists structurally. Strings carry a 64-bit byte count followed by UTF-8 bytes and a zero terminator. Integers and Booleans occupy one word. An empty list is zero. A cons cell holds a head and a tail pointer.
- [JSON](../../runtime/arm64/codec.aivl) implements integer JSON values, validation, serialization, UTF-8 handling, Unicode escapes and field access. Malformed input, duplicate object keys and unsupported decimals produce a null result from `machine.parse`. A valid JSON null is indistinguishable from this failure. The parser bounds nesting at 64.
- [Pattern matching](../../runtime/arm64/pattern.aivl) implements a bounded subset including alternatives, groups, ASCII ranges, character sets, anchors, word boundaries and common quantifiers. Case folding covers ASCII and Latin-1. The limits are 1,024 pattern bytes, 4,096 input bytes, depth 32, 2,048 states and counted repetitions up to 128 on individual atoms. Match failure can indicate an unsupported pattern. Avoid using this subset to enforce security policy.

## Machine access

The [primitive signatures](../../runtime/arm64/machine.gleam) supply types only. Their implementation consists of compiler instructions or calls into the embedded Aiv modules. The caller needs an explicit `Machine` effect and its module needs a matching grant when using primitives directly. The effect propagates through the checked call graph. Importing the internal runtime namespace from application code is forbidden.

`machine.sys(number,a,b,c,d,e,f)` invokes the Linux ARM64 system call with the given number and six register arguments. The raw return word includes negative kernel errors. Other operations expose the initial stack, memory arena, byte and word loads and stores, pointers, strings, copying and JSON conversion. The grant confers raw access to the process address space and every system call permitted to the process by Linux. It does not enforce memory safety, ownership, syscall filtering or privilege separation. Grant it only to trusted modules. Use ordinary typed values and limited grants elsewhere.

## Scope and verification

The subset covers integer and Boolean expressions, strings, records, direct calls, cases, list patterns, selected guards and selected library operations. Only concrete representable types support structural equality. General floating point, callbacks, OTP services, transitions, external adapters and arbitrary library calls are outside the target. Native integers are signed 64-bit. Arithmetic overflow exits with status 123. A bad arena reset exits with 119, exhaustion with 120, console write failure with 121 and a failed pattern with 122. Deep non-tail recursion can exhaust the process stack.

Run `just arm64-check` to check grants, rejected constructs, static ELF headers, reproducible compilation and execution. [Compiler tests](../../tests/arm64.rs) run without sockets. The [execution tests](../../bench/arm64/check.sh) use the local Linux ARM64 kernel or a read-only ARM64 container with networking disabled. The latter requires Docker and a pinned image. These tests cover the example, JSON and Unicode, overlapping memory copies, 200,000 recursive steps, patterns and signed overflow. They do not prove equivalence for all Aiv programs.

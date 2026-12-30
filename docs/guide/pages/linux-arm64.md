# Linux ARM64

@kit native

In this guide we compile a program to a file that runs on Linux ARM64 without Erlang or any other library.

> **Experiment.** This target accepts a part of the language. Its details can change, and it is not for services.

## Another Kit

From the repository of Aiv, this command builds a Kit that writes these files. It runs on a Mac too:

```sh
just native-kit
```

The result is `bin/native/aivk`, and in this guide `aivk` stands for it.

## Building and running

```forms
aivk form modules/main exports=main imports=aiv/console grants=Print
```

```aiv main
main!Print = "Ada" |> greeting print
greeting name = f"Hello, $name!"
```

```run
aivk build shop --target aarch64-linux --freestanding
```

```output
Built Linux ARM64 · shop/build/main.elf
```

`--target` names the system. `--freestanding` says that the file has to run without Erlang or any other library. Both options are required for this target.

The Kit writes the instructions and the file by itself. It does not use an assembler, a linker or a C compiler.

On Linux ARM64 you can run `shop/build/main.elf` directly. On another computer, Docker can do it. Any image for ARM64 is good, because the file needs nothing from it. We take the one that `aivk dev` uses:

```run
docker run --rm --platform linux/arm64 -v "$PWD/shop/build:/app" postgres:19-alpine /app/main.elf
```

```output
Hello, Ada!
```

## What is different

- An integer has 64 bits. A result that does not fit stops the program, while on Erlang it can grow without limit. A longer number that `json.int` finds in a string stops it too.
- A `Float` that grows too large outside a guard stops the program with status 123, even if the next step would divide it by zero. The message mentions `Int` for both kinds of number.
- A program has 128 MiB of memory and does not give any of it back while it runs, unless it has the grant `Machine` and [resets the memory itself](aiv-machine.md#reset). A long loop that makes strings uses it up, and the program stops with a message. A definition without parameters and without effects takes its memory once, because the program [computes it once](what-is-computed-and-when.md#on-the-other-targets). With the grant `Machine` it is computed at each use.
- `text.matches` knows only some regular expressions. The Kit refuses the others if they are in the source, and the program stops if they appear while it runs.
- Calls that wait for the result of another call need the stack of the system. With the usual 8 MiB of Linux, a function that waits for itself 100,000 times ends, and one that does it 400,000 times stops the program with the status 139 and no message. On Erlang both end. A call that is the last step of a function takes no room, and neither do the functions that [go through a list](going-through-a-list.md).
- The Kit refuses a single function that is too large, with more than 1 MiB of code, and names it.
- The Kit also refuses a function whose own values need more than 4,080 bytes of stack: `N003 · Stack frame too large in main.f`, where `main.f` is the function `f` of the module `main`. A decision with 510 rows that each compare a number got this answer, and one with 509 rows was built.
- There are no services and no Gleam or Elixir packages.

Here a sum passes the limit:

```aiv main
main!Print = 9_223_372_036_854_775_807 |> next show print
next n = n + 1
show n = f"$n:d"
```

```run
aivk build shop --target aarch64-linux --freestanding
docker run --rm --platform linux/arm64 -v "$PWD/shop/build:/app" postgres:19-alpine /app/main.elf || echo "status $?"
```

```output
Built Linux ARM64 · shop/build/main.elf
A number got too large. An Int on ARM64 has 64 bits.
status 123
```

## The same answer on both

A rule should answer the same on Erlang and on ARM64. `aivk check-targets` runs a list of cases on both and reports each difference. It reads the same file of cases as [check-rule](decisions.md#cases-that-somebody-else-writes):

```forms
aivk form modules/main exports=main,may_approve imports=aiv/console,team grants=Print
aivk form modules/team exports=none
```

```aiv team
Person(name String, manager Bool)
Expense(author String, amount Int)
```

```aiv main
main!Print = print("Ready")
may_approve who Person expense Expense =
  who.name == expense.author -> False
  expense.amount >= 500 -> who.manager
  _ -> True
```

```json cases.json
[{"operation": "main.may_approve", "actor": "who.name", "author": "expense.author", "cases": [
  {"name": "a teammate approves a small expense", "actor": "bo", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20}}, "expect": true},
  {"name": "nobody approves their own expense", "actor": "ana", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20}}, "expect": false}
]}]
```

```run
aivk check-targets shop --cases cases.json | jq -c '[.results[] | {case, verdict}]'
```

```output
[{"case":"a teammate approves a small expense","verdict":"agree"},{"case":"nobody approves their own expense","verdict":"agree"}]
```

It says that the answers agree for these cases, and nothing about others.

## Talking to the machine

The module [aiv/machine](aiv-machine.md) gives a program direct access to memory and to the calls of the Linux kernel. With its grant, `Machine`, a program can do everything that its user can do, and Aiv does not protect it from its own mistakes. Give it only to code that you trust.

@checks just arm64-check, just arm64-strings, just targets-check, tools/cli/tests/arm64.rs

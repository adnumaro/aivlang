# Effects

In this guide we look at functions that do something besides computing a value, such as printing, reading the clock or storing data.

## What an effect is

In [our first program](introduction.md#your-first-program), `greeting` only computes a string. If we call it twice with the same name, we get the same string, and nothing else happens. We call such a function *pure*.

Printing is different, because it changes something outside the function. In Aiv that is an *effect*, and a function has to name its effects after a `!`:

```aiv
main!Print =
  _ = announce("Board now")
  announce("Doors closing")
announce text!Print = print(text)
```

```output
Board now
Doors closing
```

`announce` prints, so it names `Print`. `main` calls `announce`, so it names `Print` as well. The line with `_ =` calls the function and ignores the string that it gives back.

Look at `main` again. Its first line tells us everything that this program can do to the outside world. We do not have to read the rest to be sure that it stores nothing.

## Two permissions

Naming the effect is not enough. The module also needs a grant in `aiv.toml`. Here is a project that may import the clock but has no grant for it:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/clock"]
grants = ["Print"]
```

```aiv
main!Clock,Print = clock.now() |> late print
late now =
  now > 1_700_000_000 -> "It is later than 2023"
  _ -> "It is 2023 or before"
```

```output
E301 · main needs the Clock capability to use aiv/clock.now in main.main.
```

The two permissions do different jobs. The one after `!` says what one function does. The grant says what a whole module is allowed to do, and it lives outside the code. An agent can write any function it wants, and the grant still decides.

With `Clock` in the grants, the same program runs:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/clock"]
grants = ["Clock", "Print"]
```

```aiv
main!Clock,Print = clock.now() |> late print
late now =
  now > 1_700_000_000 -> "It is later than 2023"
  _ -> "It is 2023 or before"
```

```output
It is later than 2023
```

Two or more effects go in alphabetical order, with a comma between them. `clock.now()` keeps its parentheses although it takes no values. A name with an effect acts each time we use it, and the parentheses remind us of that.

Notice that `late` is pure. It receives the time instead of asking for it, so we can test it with any time we like. Keep the effects in a few functions near `main`, and let the others compute.

## Following the calls

Aiv follows a call through as many functions as it takes. In this project `main` may read and write a small store:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/store"]
grants = ["Print", "Read", "Write"]
```

`main` says that it prints and reads. It also calls a function that writes:

```aiv
main!Print,Read =
  _ = remember("Map")
  "title" |> store.get show print
remember text!Write = store.put("title", text)
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
E201 · Write exceeds the contract of main.main (main.main → main.remember → aiv/store.put).
```

The message shows the way from `main` to the write. If `main` is meant to write, we add `Write` to its list:

```aiv
main!Print,Read,Write =
  _ = remember("Map")
  "title" |> store.get show print
remember text!Write = store.put("title", text)
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
Map
```

This store lives in memory and is empty again the next time the program runs. A service keeps its data in PostgreSQL.

## Naming more than a function does

Here `label` names `Read`, but it reads nothing:

```aiv
main!Print = "Lima" |> label print
label town!Read = "To " <> town
```

```output
To Lima
```

```built
main!Print = "Lima" |> label print
label town = "To " <> town
```

The program runs, and the second program is what `aivk build` leaves in the file. `label` is not in the `exports` of `aiv.toml`, so only its own module can call it. The Kit knows which effects such a function has, and its first line names exactly those.

The first line of an exported function is a promise to the other modules, so the Kit does not shorten it. `main` is exported, and a build leaves this program as it is:

```aiv
main!Print,Read = print("Lima")
```

```output
Lima
```

A function that calls an exported one needs every effect that the exported one names, also one that it does not use yet.

## One store for each kind of data

With the grants `Read` and `Write`, a module can touch everything in the store. A name after `aiv/store/` creates a separate one, with grants of its own:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/store/pages", "aiv/store/users"]
grants = ["Print", "Read<pages>", "Write<pages>"]
```

```aiv
main!Print,Read<pages>,Write<pages> =
  key = pages.key("7")
  _ = pages.put(key, "Map")
  key |> pages.get show print
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
Map
```

Each store has its own type of key. If we use the key of a user to write a page, Aiv notices:

```aiv
main!Print,Read<pages>,Write<pages> =
  _ = pages.put(users.key("7"), "Map")
  "7" |> pages.key pages.get show print
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
T001 · Expected pages.Key and found users.Key.
```

## Watching a program

[trace](aiv-observe.md) helps to see where a program goes. It gives back the value that it receives, so it fits in the middle of a chain:

```toml
entry = "main"

[modules.main]
exports = ["main"]
imports = ["aiv/console", "aiv/observe"]
grants = ["Print", "Trace"]
```

```aiv
main!Print,Trace = "Lima" |> label trace print
label town = "To " <> town
```

```output
To Lima
```

Nothing more appears by default. If you run the program with the variable `AIV_TRACE=1`, it also logs the place of each `trace` and whether the value was `Ok`, `Error` or something else. It never logs the value itself, because it may be private.

These are the effects of this guide and the last one:

| Effect | A function with it can |
|---|---|
| `Print` | write a line to the console |
| `Trace` | log that the program went through a place |
| `Clock` | read the current time |
| `Read`, `Write` | read and write the whole store |
| `Read<pages>`, `Write<pages>` | read and write the store called `pages` |
| `Abort` | stop the program with `panic` |

The grants belong to a module, and a program can have many modules. The next guide is about dividing a program among them.

# Effects

In this guide we look at functions that do something besides computing a value, such as printing, reading the clock or storing data.

## What an effect is

In [our first program](introduction.md#your-first-program), `greeting` only computes a string. If we call it twice with the same name, we get the same string, and nothing else happens. We call such a function *pure*.

Printing is different, because it changes something outside the function. In Aiv that is an *effect*, and a function names its effects after a `!`:

```aiv
main!Print =
  _ = announce("Board now")
  announce("Doors closing")
announce!Print text = print(text)
```

```output
Board now
Doors closing
```

In the definition, `!Print` goes right after `announce`, before its parameter `text`. The call uses just the name and the argument, as in `announce("Board now")`. The line with `_ =` ignores the string that the call gives back.

Since `main` calls `announce`, it names `Print` too. The first line of `main` tells us everything that this program can do to the outside world. We do not have to read the rest to be sure that it stores nothing.

Both `Ticket` and `Seat` have an `id`, so we give the parameter a [type](functions.md#types). The effect goes next to `announce` and the type next to `ticket`.

```aiv
Ticket(id String, gate String)
Seat(id String, row Int)
main!Print = announce(next)
next = Ticket(id: "A7", gate: "B2")
announce!Print ticket Ticket = print(ticket.id)
```

```output
A7
```

The effect belongs to the name and stands there only. If we write it behind a parameter, or repeat it in a call, the Kit still knows what we mean. `aivk build` moves it or takes it out, and [says so](repairing-a-project.md#what-the-kit-corrects-itself):

```aiv
main!Print = announce!Print("Board now")
announce text!Print = print(text)
```

```output
Board now
```

```built
main!Print = announce("Board now")
announce!Print text = print(text)
```

## Two permissions

Naming the effect is not enough. The module also needs a grant in its [form](modules-and-permissions.md). Here is a project that may import the clock but has no grant for it:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/clock grants=Print
```

```aiv
main!Clock,Print = clock.now() |> late print
late now =
  now > 1_700_000_000 -> "It is later than 2023"
  _ -> "It is 2023 or before"
```

```output
E301 · main.main uses aiv/clock.now, and the contract of main does not grant Clock.
  src/main.aivl:1:20
  | main!Clock,Print = clock.now() |> late print
  |                    ^
  If the contract should allow it: aivk form modules/main grants+=Clock
```

The two permissions do different jobs. The one after `!` says what one function does. The grant says what a whole module is allowed to do, and it lives outside the code. An agent can write any function it wants, and the grant still decides. The last line of the message is the command that would give it.

With `Clock` in the grants, the same program runs:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/clock grants=Clock,Print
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

In `f _who!Print Person`, is `Person` the type of `_who` or a second effect? The Kit asks with `P003`, even when the function never reads the parameter. Write `f!Print _who Person` for the type or `f!Person,Print _who` for the two effects.

Notice that `late` is pure. It receives the time instead of asking for it, so we can test it with any time we like. Keep the effects in a few functions near `main`, and let the others compute.

## Following the calls

Aiv follows a call through as many functions as it takes. In this project `main` may read and write a small store:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/store grants=Print,Read,Write
```

`main` says that it prints and reads. It also calls a function that writes:

```aiv
main!Print,Read =
  _ = remember("Map")
  "title" |> store.get show print
remember!Write text = store.put("title", text)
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
remember!Write text = store.put("title", text)
show result = case result
  Ok(text) -> text
  Error(Nil) -> "nothing"
```

```output
Map
```

This store lives in memory and is empty again the next time the program runs. A service keeps its data in PostgreSQL.

## When a private function does not say it

The list `exports` in the form of a module names the functions that other modules can call. All the others are *private*. An exported function has to name every effect, as `main` did above. The Kit can work out the effects of a private one, so it accepts a program in which they are missing.

It does ask you about an effect that you may not have expected. In this program `board` and `label` only build a string:

```aiv main
main!Print,Write =
  _ = store.put("title", "Map")
  "Map" |> board print
board title = "[" <> label(title) <> "]"
label title = "To " <> title
```

```run
aivk check shop
```

```output
OK · 1 module · 3 functions · types, architecture, and effects
```

Later somebody changes `label`, so that it also stores the title:

```aiv main
main!Print,Write =
  _ = store.put("title", "Map")
  "Map" |> board print
board title = "[" <> label(title) <> "]"
label title =
  _ = store.put("label", title)
  "To " <> title
```

```run exit=0
aivk check shop
```

```output
E208 · main.label has the effect Write (main.label → aiv/store.put), and at the last check it did not. So main.board has it too, and the exported main.main performs it. Is this intended? If it is, do nothing: aivk build writes it in the headers. You can also write it there yourself. If it is not intended, remove the call main.label → aiv/store.put.
OK · 1 module · 3 functions · types, architecture, and effects
```

The first line of the output is a question and not an error. It tells us what the program does because of that one call: `label` writes now, and so does `board`. A change in a small function can reach further than we think. If we did not want `label` to write, this is the moment to remove the call. If we did, there is nothing to do, and `aivk build` completes the first lines of `board` and `label`. The Kit calls such a line a *header*:

```run
aivk build shop
cat shop/src/main.aivl
```

```output
Corrected src/main.aivl · 2 lines · headers of board, label
The files on disk have the new lines. A copy from before this build is out of date.
Built · …
main!Print,Write =
  _ = store.put("title", "Map")
  "Map" |> board print
board!Write title = "[" <> label(title) <> "]"
label!Write title =
  _ = store.put("label", title)
  "To " <> title
```

The build did not ask again. The Kit asks once, in the first `aivk check`, `aivk run`, `aivk build` or `aivk bundle` that accepts the program after the change. So read what that command prints. If a script or an editor runs `aivk check --json` for you and does not show `notices`, you never see the question.

The Kit asks only about a function that was there at the last check that it accepted, and only if the header does not name the effect. It does not ask in these cases:

- The function is new or has a new name.
- The function already had the effect when the Kit accepted the project for the first time. The Kit had nothing to compare it with then.
- Somebody deleted the `build` folder of the project.
- Another version of the Kit made the last check.
- You run the program with `aivk single`, which has no project.

The question is a help for the author and protects nothing. What a program may do is decided by the headers of the exported functions and by the forms of the modules.

A name without parameters needs `()` once it has an effect, and the build adds it to each use. It cannot do so inside a string such as `f"at $stamp"`, where `stamp` is such a name, or in the condition of a `case` row. There the Kit refuses the program, and you have to give the result a name first.

## Naming more than a function does

A first line can also name too much. Here `label` names `Read`, but it reads nothing:

```aiv
main!Print = "Lima" |> label print
label!Read town = "To " <> town
```

```output
To Lima
```

```built
main!Print = "Lima" |> label print
label town = "To " <> town
```

The program runs without a question, and `aivk build` takes the effect out. So after a build, the first line of a private function names exactly its effects. The one exception is a program that somebody [signed for](contracts.md): a build does not change its files.

The first line of an exported function is a promise to the other modules, so the Kit never changes it. A build leaves this program as it is:

```aiv
main!Print,Read = print("Lima")
```

```output
Lima
```

A function that calls an exported function gets every effect that the exported function names, even one that the exported function does not have.

## One store for each kind of data

With the grants `Read` and `Write`, a module can touch everything in the store. A name after `aiv/store/` creates a separate one, with grants of its own:

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/store/pages,aiv/store/users 'grants=Print,Read<pages>,Write<pages>'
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

```forms
aivk form modules/main exports=main imports=aiv/console,aiv/observe grants=Print,Trace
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

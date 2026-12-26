# Introduction to the Kit

In this guide we create a project and meet the commands that we use every day. The *Kit* is the program `aivk`. It checks, runs and builds programs. It also teaches the language, repairs mistakes and generates code, and the other guides of this group are about that.

The examples write `aivk` as if it were on your path. If you built Aiv as the [Introduction](introduction.md#installation) explains, it is in the folder `bin` of the repository.

## Creating a project

`aivk new` creates a project that already runs:

```run
aivk new shop
aivk run shop
```

```output
Created project in shop. aivk teach names the lessons for each kind of program.
Hello, Aiv!
```

The folder `src` holds the program, `contracts` what [each module may do](modules-and-permissions.md), and `aiv.toml` the [settings](aiv-toml.md). There are also a few lines for agents, in `AGENTS.md`:

```run
cat shop/AGENTS.md
```

```output
Learn Aiv from `aivk teach` before you open its documentation. It names the lessons for each kind of program. Do not change contracts/ or the tests. Use `aivk teach MODULE.FUNCTION` for rules and `aivk discover MODULE.FUNCTION --from arg` for calls. Pipe the body to `aivk fill MODULE.FUNCTION` before editing. Use `aivk teach --error CODE` for failures. Test with `aivk check`, `aivk run` and, for a rule about who may act, `aivk check-rule --cases FILE`.
```

`CLAUDE.md` and `GEMINI.md` point to that file, for the agents that look there first.

## Checking

`aivk check` reads the whole program without running it:

```run
aivk check shop
```

```output
OK · 1 module · 2 functions · types, architecture, and effects
```

It looks at the types, at the modules and what each one may call, and at the effects. Let's change `src/main.aivl` and make two mistakes:

```aiv main
main!Print = "Aiv" |> greeting print
greeting name = "Hello, " <> nme
next type = type + 1
```

```run
aivk check shop
```

```output
P003 · type is a reserved word and cannot be used as a name. Choose another name, such as type_.
  Also T001 on line 2: nme does not exist. If it is a missing equation, aivk skeleton main.nme writes it.
  Run aivk teach --error P003 for equation syntax.
  src/main.aivl:3:6
  | next type = type + 1
  |      ^
```

The first line has a code, what is wrong and what you can do about it. The other mistake is there too, so you do not have to correct one to see the next. The place and an arrow come last. A mistake that [the Kit corrects itself](repairing-a-project.md#what-the-kit-corrects-itself) is not in the message.

The code leads to an explanation, with `aivk teach --error P003`. The page [Diagnostics](diagnostics.md) has them all.

## Running and building

`aivk run` checks the program first, so a program with a mistake never starts. If the program is a [worker](json-and-workers.md), give it its input with `aivk run shop < orders.jsonl`.

`aivk build` writes a file that runs on any machine with Erlang. If the Kit corrected something in the program, it writes that into your files too:

```aiv main
main!Print = "Aiv" |> greeting print
greeting name = "Hello, " <> name
```

```run
aivk build shop
escript shop/build/main.escript
```

```output
Built · shop/build/main.escript
Hello, Aiv
```

## Answers for programs

People read messages, and agents read JSON more easily. Many commands take `--json`, and some always answer that way:

```run
aivk check shop --json
```

```output
{"entry":"main","modules":1,"ok":true}
```

The Kit prints JSON on a single line. In these guides we break it into several, and three dots stand for a part that we left out. Words in capitals, such as `BASE` or `ID`, stand for a value of the answer before.

When a command fails it ends with a status other than zero, so a script notices too.

You can pass the output to a tool that reads only a part of it, as in `aivk build shop | head -1`. If that tool closes the output before the command has printed everything, the command still finishes its work, so your files are whole. It then ends with the status 141, as other command-line tools do. A command that refuses the program still ends with 1. There is one exception to the finished work. If the Kit has a [question about a new effect](effects.md#when-a-private-function-does-not-say-it) and cannot print it, `aivk build`, `aivk bundle` and `aivk run` stop before they change a file or start the program, and the next command asks the question.

A program of yours that nobody reads any more also ends with 141, but it does not finish its work. It ends at the first print that fails, also under `aivk run`. Otherwise a program that prints without an end would go on for ever. So if some work must always happen, do it before the program prints. A service with a fixed port is different, because it goes on without a reader.

## In the other guides

- [Learning the language on demand](learning-on-demand.md): ask for one topic, one function or the meaning of a message.
- [Repairing a project](repairing-a-project.md): see what the Kit corrects itself, choose among its proposals and leave holes for the rest.
- [Editing one operation](editing-one-operation.md): try a new body for one function without touching the project.
- [Generating and comparing decisions](decisions.md): get a function from a table, and compare two versions on every input.
- [Reviewing a requirement](reviewing-a-requirement.md): find risks and open questions before there is any code.
- [Contracts](contracts.md): describe an outside service, and have somebody else approve it.

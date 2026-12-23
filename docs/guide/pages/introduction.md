# Introduction

In this guide we start with the beliefs behind Aiv. Then we install it, run a first program and look at one that Aiv refuses.

Aiv is an experimental programming language for software that an AI agent writes from the requirements of a person. It has static types and runs on the Erlang virtual machine. Its compiler checks which modules may call each other, and what each function may do besides computing a value, such as printing or writing to a database.

> Aiv is a research preview. It changes often, and a new version can refuse a program that an older one accepted. Nobody has audited its security. Use it only with data that you can afford to lose.

## What Aiv believes

Aiv starts from a few beliefs about how software will be written. They explain choices that would look strange in a language for people. They are positions, not results.

### An agent writes all the code, and no person has to review it

A person decides what the software must do. Aiv does not need to be easy for a person to write. It has no classes and no inheritance, and it leaves out constructs whose main purpose is to help a person organize a large program.

### People approve the contract

The contract says what each part of a program may read, write and call. The compiler holds the code to it.

### Choosing how is not permission to do more

The agent picks the implementation. It does not get to give itself new rights. Aiv refuses a function that [starts to print](#a-program-that-aiv-refuses) without saying so.

### There should be one way to write each thing

A choice between two spellings costs the author something and gives nothing back. Of the 172 operations we have compared, 142 have a single spelling today.

### Nobody should write what the contract already settles

Aiv generates it, and shows it when somebody asks.

### An agent should read only what its change touches

An application can grow without limit. What the agent has to understand to change one operation should not grow with it.

### Say what is not known

A call to an outside service can end without a clear answer, and a program has to handle that case by name. We do the same here: what we think but have not checked has [its own place](what-counts-as-an-assumption.md) in the menu.

## How to read these pages

The menu has two tabs. **Pages** holds the guides, in the order in which we suggest you read them. **Modules** describes everything that a program can call, starting with [Kernel](kernel.md).

Under each program you see what it really prints. We run them all with Aiv {{version}} every time we build these pages. When Aiv refuses a program, you see the first lines of its message.

These pages say what Aiv does. How we found out, with every trial and its failures, is in the [research archive](../research.html).

## Installation

There is no installer. You build Aiv from its source, and for that you need:

- Git and [just](https://just.systems/man/en/installation.html), which runs the tasks of the project
- the stable version of [Rust](https://rustup.rs/)
- [Erlang/OTP](https://www.erlang.org/downloads) 28.4 or newer, with `erlc` and `escript` on your path
- a C compiler, which on macOS comes with the Apple Command Line Tools

Then get the version that these pages describe and build it:

```sh
git clone --branch v{{version}} https://github.com/adnumaro/aivlang.git
cd aivlang
just build
```

The result is a single command, `bin/aivk`. We call it the Kit. It checks and runs programs, and it also explains the language to the agent that writes them.

## Your first program

Every program starts at `main`. Save this line as `hello.aivl`:

```aiv
main!Print = print("Hello, Aiv!")
```

```output
Hello, Aiv!
```

Run it with `bin/aivk single < hello.aivl`. The command `single` takes a program of one file and lets it print, and nothing else.

The line has three parts. `main` is the name of the function. `!Print` says that this function prints. What follows `=` is its result.

Let's add a second function:

```aiv
main!Print = "Ada" |> greeting print
greeting name = f"Hello, $name!"
```

```output
Hello, Ada!
```

`greeting` takes a name and returns a text. The `|>` in the first line hands `"Ada"` to `greeting`, and then hands the result to `print`. We did not write a type anywhere. Aiv works out that `name` is a `String`, because the text needs one.

## A program that Aiv refuses

`greeting` returns a text and leaves the printing to `main`. What happens if it starts to print by itself?

```aiv
main!Print = greeting("Ada")
greeting name = print(f"Hello, $name!")
```

```output
E201 · Print exceeds the contract of main.greeting (main.greeting → print).
  <stdin>:2:17
  | greeting name = print(f"Hello, $name!")
  |                 ^
```

This program never runs. Printing is an *effect*: something that a function does besides returning a value. A function has to name its effects after a `!`, and `greeting` names none. The message begins with a code, and `bin/aivk teach --error E201` explains it.

If the function is meant to print, it has to say so:

```aiv
main!Print = greeting("Ada")
greeting name!Print = print(f"Hello, $name!")
```

```output
Hello, Ada!
```

The same rule covers reading and writing data. It also follows the calls: `main` calls `greeting`, so `main` has to name `Print` too.

We have used texts so far. The next guide goes through the other basic types.

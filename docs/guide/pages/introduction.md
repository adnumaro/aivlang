# Introduction

In this guide we start with the ideas behind Aiv. Then we install it, run a first program and look at one that Aiv refuses.

Aiv is an experimental programming language for software that an AI agent writes from the requirements of a person. It has static types and runs on the Erlang virtual machine. Its compiler checks which modules may call each other, and what each function may do besides computing a value, such as printing or writing to a database.

> **Research preview.** Aiv changes often, and a new version can refuse a program that an older one accepted. Nobody has audited its security. Use it only with data that you can afford to lose.

## What Aiv believes

Aiv exists for one way of making software:

> The person responsible for the product describes **what should happen** in natural language. The AI writes all the software, tests it, delivers it within its granted permissions and maintains it.

We want one person to be able to direct a whole product like this, without writing or reviewing code. Whether that works is still [an assumption](what-counts-as-an-assumption.md).

Five principles follow from that goal and guide the design of the language. They are positions, not results.

### Bound what the AI needs to understand

> The total complexity of an application can grow indefinitely, but the complexity the AI needs to understand to implement an operation should remain bounded whenever its contracts allow.

When an application gains features that have nothing to do with an operation, changing that operation should not take more reading than before. There is a limit. If a new rule does affect the operation, the agent has to see it, even if it makes the context longer.

In this sentence, and in the messages of Aiv, a *contract* is what the program declares about an operation: its types, its effects and what it may call.

### Derive what the contract already determines

> Every decision the compiler can resolve correctly and deterministically should disappear from the code the AI needs to write.

The author of a service does not write the access policies of its database, for example. Aiv generates them from the file that says who may see what. Permissions are the exception: an agent does not gain a right by using it in the code. Somebody has to grant it.

### Separate implementation freedom from authority

> The AI should be able to decide how to solve a problem within its domain, while the language determines which resources it may use, which boundaries it must respect and which guarantees it must satisfy.

A person decides the behavior and the limits. The agent decides how to get there, and Aiv checks what it can prove. That is why it refuses a function that [prints without saying so](#a-program-that-aiv-refuses).

### Prefer one concise spelling

> For the same operation with the same guarantees, minimize the number of valid spellings and the tokens required to produce a correct change.

When two spellings mean the same thing, we choose one. The Kit [corrects the other one itself](repairing-a-project.md#what-the-kit-corrects-itself) in many cases where nothing else can be meant, and refuses it where only the author knows. This is not finished: of the 172 operations we have compared, 142 have a single spelling. And shorter is not always better. A short form loses if it can hide a missing check or two swapped values.

### Generate information on demand

> Any information that can be reconstructed deterministically should be generated on demand and kept out of the agent’s context until it is needed.

An agent that changes who may edit a document needs the rule about its owner. It does not need the generated SQL, but it can ask for it when the database rejects a write. If something cannot be reconstructed, Aiv has to say that it is unknown.

## How to read these pages

The menu has two tabs. **Pages** holds the guides, in the order in which we suggest you read them. **Modules** describes everything that a program can call, starting with [Kernel](kernel.md).

Under each program you see what it really prints. We ran them all with Aiv {{version}}. When Aiv refuses a program, you see the first lines of its message.

These pages say what Aiv does. How we found out, with every trial and its failures, is in the [version notes](../version-notes.html).

## Installation

There is no installer. You build Aiv from its source, and for that you need:

- Git and [just](https://just.systems/man/en/installation.html), which runs the tasks of the project
- the stable version of [Rust](https://rustup.rs/)
- [Erlang/OTP](https://www.erlang.org/downloads) 28.4 or newer, with `escript` on your path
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

`greeting` takes a name and returns a string. The `|>` in the first line hands `"Ada"` to `greeting`, and then hands the result to `print`. We did not write a type anywhere. Aiv works out that `name` is a `String`, because that is what `$name` inserts.

## A program that Aiv refuses

`greeting` returns a string and leaves the printing to `main`. What happens if it starts to print by itself, and `main` does not say so?

```aiv
main = greeting("Ada")
greeting name = print(f"Hello, $name!")
```

```output
E201 · Print exceeds the contract of main.main (main.main → main.greeting → print).
  <stdin>:1:8
  | main = greeting("Ada")
  |        ^
```

This program never runs. Printing is an *effect*: something that a function does besides returning a value. A function names its effects after a `!`, and `main` names none, although the function that it calls prints. The message begins with a code, and `bin/aivk teach --error E201` explains it.

If the program is meant to print, `main` has to say so. Here `greeting` says it too. We write `!Print` right after `greeting` in the definition and leave the call as it was.

```aiv
main!Print = greeting("Ada")
greeting!Print name = print(f"Hello, $name!")
```

```output
Hello, Ada!
```

The same rule covers reading and writing data. It follows the calls through as many functions as there are, and the message shows the way.

We have used strings so far. The next guide introduces the other [basic types](basic-types.md).

# Private terms

A name can be private although it is no secret: a client, an unannounced product, another project. No pattern finds such a name, because only its owner knows that it is private. So the owner writes the list, and the Kit refuses to publish what the list names.

## Declare the terms

`AIV_PRIVATE_TERMS` names a UTF-8 text file, or holds the word `none`.

```text
# One term on each line. A blank line and a line with # in front are ignored.
Invented Client
invented-product
```

- A term has at least 4 characters. A shorter one is refused, because it is found by chance.
- A list without a term is refused. `none` is the way to say that there are none.
- The list lies outside the tree that is searched, and outside the repository that holds that tree. The Kit refuses a list inside either.
- Nothing about the terms belongs in a repository, not even a digest. Somebody who guesses a name can check the guess against it.

**The operator owns the list.** An author agent that can write the list, or set the variable, can pass. Keep the file where that agent cannot write, and set the variable in the environment that publishes.

## What is searched

The [search](../../tools/cli/src/terms.rs) reads each path, part by part, and the bytes of each file. It ignores the case of ASCII letters and finds a term inside a longer word.

| Command | Without the variable | What it searches with a list |
|---|---|---|
| `aivk check` | Says nothing | `aiv.toml`, `src/`, `infra/`, `samples/`, `product.toml`, `decision.json` |
| `aivk build` | Says nothing | The same, and what it is about to write to `build/` |
| `aivk bundle` | Refuses with P429 | The same, and what goes into the archive |
| `aivk deploy`, also with `--dry-run` | Refuses with P429 | The same inputs as `check` |
| `aivk evidence` | Refuses with P429 | The same inputs as `check` |
| `aivk check-private PATH...` | Refuses with P429 | Every file and directory that you name |
| `just docs` | Refuses with P429 | Each source of the book with its path, then both pages |
| `node pages/build.mjs`, also with `--check` | Refuses with P429 | The sources of the site, then each file of the site |

`aivk evidence --verify` only reads a retained file and needs no declaration. `just docs-check` needs none either. It compares digests and writes nothing, and the book that it compares was searched when it was built.

The search runs before anything else, because a later diagnostic can print a name or a line of source. The Kit packs a program as compressed BEAM files, where a search finds nothing. So it searches the generated Erlang beside them before it moves the program to its place. No flag skips the search.

## Read a refusal

```text
P428 · Private terms found in 2 places. Remove each one, or ask the operator about the list.
  src/main.aivl:4 · line 2 of the list
  src/[hidden] · part 2 of the path itself · line 2 of the list
```

A refusal can end in a public log. It names the file, the line and the line of the list. It never prints the term or the text around it, and it hides each part of a path that holds a term. P428 means that a term was found. P429 means that the search did not run: no declaration, a wrong list, a file that cannot be read or a symbolic link.

## Publish this repository

Both generators call `aivk check-private` of this checkout. The rule lives once, in Rust. Neither has a variable for another Kit, since that would be a way around it. Without `bin/aivk` they refuse.

```sh
just build
AIV_PRIVATE_TERMS=/path/outside/list.txt just docs
AIV_PRIVATE_TERMS=/path/outside/list.txt node pages/build.mjs
git ls-files -z | AIV_PRIVATE_TERMS=/path/outside/list.txt xargs -0 bin/aivk check-private
```

The last line searches every tracked file before a push. The book leaves some out, and nothing runs this line for you. On 23 December 2026 it read 4,975 files in about one second.

## What is not found

Each encoding was tried once with an invented term, and the search answered `OK`. A [test](../../tools/cli/tests/terms.rs) repeats the encodings of text. The PDF, the image, the compressed file and the Git history were tried by hand.

- **Base64, percent escapes, HTML entities and source escapes.** A term written as `%7A…`, `&#122;…` or `\u{7a}…` is published, and every reader's program turns it back into the name.
- **A line break or markup inside the term.** A name that wraps to the next line, or has a tag in the middle, is published and a person reads it as one word.
- **Look-alike letters.** A name with one Cyrillic letter is published and looks the same.
- **UTF-16 text.** A file in that encoding is published with the name in it.
- **Accents and the case of other letters.** `É` in the text is not `é` in the list, and an accent stored as its own character is another text. Put each form in the list.
- **An image or a PDF.** A one-line PDF and a picture of the same line were both accepted, with the name legible in them. Look at them yourself.
- **A compressed file.** `aivk check-private` accepted a built `main.escript` that prints the name. `aivk build` refuses that program, because it searches the sources and the generated Erlang.
- **Git history and tags.** A name that was removed from the current files is still in the repository. With Git's normal compression the search of a whole checkout, `.git` included, said `OK` while an old tag still held the name. A push publishes it.
- **The list itself.** With `none`, or with another list, the same tree passes. The Kit cannot know who set the variable.
- **Arguments.** A namespace after `--postgres` or a directory after `--out` is not searched, so a private name there reaches the database or the disk.

A generated file also holds text of the Kit. A term that is an ordinary word can be found there, for instance in `build/aiv_rt.erl`, and then no project builds. Only the operator can correct that list.

## Values at run time

This version reads text that exists before a program runs. It does not follow a value. A private field can still reach `print`, a log or an outbound call, and nothing here was built for that. This is what a later version needs.

**What Aiv already knows.** [`[access]`](access.md#group-approved-reads-by-role) names the least privileged reader of each field, and an unlisted field stays with the owner. The host filters each reply by it. [`Exp`](access.md#two-different-disclosure-decisions) is a second, separate approval for a plaintext copy in SQL. `PII` on an [entity field](storage.md#entity-projections) keeps the value out of SQL. The access checker requires pure application modules, so a guarded service cannot print at all. An [outbound call](outbound.md) states its request type and each place where a value goes.

**What is missing.** These approvals belong to a field of a stored record and end when the rule reads it. After `let t = next.title` the value is a `String` like any other. A console program, a worker and the operation that prepares an outbound request have no rule about where it may go. The declaration of a destination names the fields of a request and not where their values came from.

**A smallest version.**

1. A destination is a reader. `print`, a trace and each `[outbound.name]` get a role, as a member or an editor has one.
2. A field without an approval for that role has a type of its own and not `String`. The type checker then refuses it at the call, with the path of the field and the missing approval. The type must survive tuples, lists, interpolation and helpers. Following the value by hand lost it three times before, in [K1, O2 and T1](escapes.md#a-value-that-must-be-decided-cannot-be-put-inside-anything).
3. The way out is an approval in the manifest, which is the operator's. A function that makes a value public would be the flag that this version refuses to have.

**Which recorded errors it would remove.** None for certain. No [recorded case](escapes.md) is an application that sent a private field to the wrong reader. S11 and S12 are the nearest: a refusal repeated a value of a recorded reply. The Kit printed it, in Rust, so a rule about Aiv values would not have seen it. O4 is about credentials, which the program never receives as values. A version for run time therefore needs a trial first: plant a disclosed field, as the [roadmap](roadmap.md) already proposes for the host, and count how often a fresh author sends one to a log or a provider.

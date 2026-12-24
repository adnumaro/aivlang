# Private terms

A name can be private although it is no secret: a client, an unannounced product, another project. No pattern finds such a name, because only its owner knows that it is private. So the operator writes the list, and the Kit refuses to publish what the list names.

## Declare the terms

The operator sets `AIV_PRIVATE_TERMS` to the path of a UTF-8 text file.

```text
# One term on each line. A blank line and a line with # in front are ignored.
Invented Client
invented-product
```

- **A term has at least 4 characters.** A shorter one is refused, because it is found by chance.
- **Each line is one term, with all that stands on it.** `name # comment` and `one, two` are terms that no text holds, and the Kit accepts them.
- **A list that cannot protect is refused:** no term, bytes that are not UTF-8, a carriage return inside a line, or a path that is not a regular file.
- **The list lies outside every checkout.** The Kit refuses a list in the searched tree, in a repository around it, in its Git directory, in its main checkout or in any linked worktree. It does not know another clone of the same repository.
- **Nothing about the terms belongs in a repository,** not even a digest. Somebody who guesses a name can check the guess against it.

**`none` is a declaration and not a search.** Only an operator who has nothing private uses the word. The Kit then answers `NOT SEARCHED`, and the site of this repository refuses it. Put the variable on the command that needs it. An exported `none` also covers the next command in that shell.

**The operator owns the list.** An author agent that can write the list, or set the variable, can pass. Keep the file where that agent cannot write, and set the variable in the environment that publishes. On P429 an agent stops and asks.

## Every way out

The [search](../../tools/cli/src/terms.rs) reads each path, part by part, and the bytes of each file. It ignores the case of ASCII letters and finds a term inside a longer word. It also finds `&`, `<`, `>` and quotes in the form that a page gives them.

"Project" below means `aiv.toml`, `src/`, `infra/`, `contracts/`, `samples/`, `product.toml` and `decision.json`.

| Way out | Refuses without a declaration | What it searches with a list |
|---|---|---|
| `aivk check` | No | The project |
| `aivk build` for OTP, JavaScript and Linux ARM64 | No | The project, and what it writes to `build/` |
| `aivk generate` | No | The project, and `build/aiv_infra/` |
| `aivk serve` | No | Only what it writes to `build/` |
| `aivk bundle` | **Yes** | The project, and what goes into the archive |
| `aivk deploy`, also with `--dry-run` | **Yes** | The project |
| `aivk evidence` | **Yes** | The project. `--verify` only reads a retained file and needs nothing |
| `aivk migrate`, `grants`, `rebalance`, `repartition`, `provision`, `dispatch` | No | Nothing |
| `aivk inspect`, `context`, `describe`, `focus` and the other commands that print | No | Nothing. They print names and source |
| `aivk check-private PATH...` | **Yes** | Every file and directory that you name |
| `aivc` | No | Nothing |
| `just docs` | **Yes** | Each source of the book with its path, then both pages |
| `node pages/build.mjs`, also with `--check` | **Yes, and refuses `none`** | The sources of the site, then each file of the site |
| `just savia`, `just ui` | No | The Aiv project and `build/js`, through `aivk build`. Not the page that the bundler writes |
| `just build`, the other Kits and the [Linux images](linux.md) | No | Nothing. The images carry examples |
| The recordings of the [language tour](tour.md) | No | Nothing when they are recorded. `just docs` reads them later as sources |
| A file of a release, the text of a release or of a pull request | No | Nothing. Name the file in `aivk check-private -- FILE` before you send it |
| `just push-check UPSTREAM` | **Yes, and refuses `none`** | [What a push sends](#before-a-push) |
| `git push` with the hook of `just push-hook` | **Yes, and refuses `none`** | The same, for each branch and tag of the push |
| `git push` without the hook, or with `--no-verify` | No | Nothing |

In a command of the Kit the search runs before the others, because a later diagnostic can print a name or a line of source. The Kit packs a program as compressed BEAM files, where a search finds nothing. So it searches the generated Erlang beside them before it moves the program to its place. No flag skips the search.

## Read a refusal

```text
P428 · Private terms found in 2 places. Remove each one, or ask the operator about the list.
  src/main.aivl:4 · line 2 of the list
  src/[hidden] · part 2 of the path itself · line 2 of the list
```

A refusal can end in a public log. It names the file, the line and the line of the list. It never prints the term or the text around it, and it hides each part of a path that holds a term. P428 means that a term was found. P429 means that the search did not run: no declaration, a wrong list, a file that cannot be read or a symbolic link.

## Publish this repository

Both generators call `aivk check-private` of this checkout. The rule lives once, in Rust. Without `bin/aivk` they refuse.

```sh
just build
AIV_PRIVATE_TERMS=/path/outside/list.txt just docs
AIV_PRIVATE_TERMS=/path/outside/list.txt node pages/build.mjs
```

With `none`, `just docs` writes the book and says `NOT SEARCHED`. The book says it too. `Aiv.html` holds `<meta name="aiv-private-terms" content="searched">` or `not searched`, and the site refuses the second. `just docs-check` needs no declaration. It compares digests, writes nothing and says which of the two books it found.

The book leaves out some tracked files. This line searches the tracked files of the checkout as they are on disk now:

```sh
git ls-files -z | AIV_PRIVATE_TERMS=/path/outside/list.txt xargs -0 bin/aivk check-private --
```

It does not read what a push sends. The next section does.

## Before a push

A push sends commits and names, and not the working tree. The [push check](../../tools/pre-push.sh) unpacks what it sends into a temporary folder and runs `aivk check-private` on it.

```sh
AIV_PRIVATE_TERMS=/path/outside/list.txt just push-check origin/main
```

`UPSTREAM` is a commit that the remote already has. The check reads:

- every file of `HEAD` as committed;
- for each commit of `UPSTREAM..HEAD`, its message, author, committer and other headers, and each file that it adds or changes, whole and with its path. Binary files and the targets of links are included;
- the name of the branch, and the name and message of each tag on those commits.

A file that a commit deletes is not in that commit, so the commit that removes a private name can be pushed. The commit that added the name is refused as long as the remote does not have it.

`just push-hook` copies the same script to the `pre-push` hook of the repository, for all its worktrees. Git then runs it before each push and names the branches and tags itself. For a new branch it reads every commit that no known branch of that remote holds. **The operator decides whether to install it.** Run the recipe again after the script changes, because the hook is a copy. A checkout without `bin/aivk` uses the Kit of the main checkout. `git push --no-verify` skips every hook.

In a refusal, `commits/ID/files/` holds the files of a commit, `commits/ID/commit` its message and author, `files/ID/` the files of the pushed commit, `refs` the names and `tags` the messages of tags.

## What is not found

A [test](../../tools/cli/tests/terms.rs) holds an example of each kind of text and of each list below that the search accepts. The PDF, the image, the compressed file and the Git history have no test. They were accepted when tried by hand.

- **An encoded name.** Base64, percent escapes, numeric HTML entities and source escapes such as `\u{7a}` pass, and a reader's program turns them back into the name. So does UTF-16.
- **A name that a program joins.** Two halves in the source give the whole name at run time.
- **A name that is broken up.** A line break, a tag, a soft hyphen or a zero-width space in the middle passes, and a person reads one word.
- **Another blank between two words.** For `Invented Client` a no-break space, two spaces or a hyphen passes. Put each form in the list.
- **Look-alike letters.** One Cyrillic letter is enough.
- **Accents and the case of other letters.** `É` in the text is not `é` in the list, and an accent stored as its own character is another text.
- **An image, a PDF or a compressed file.** Look at them yourself. `aivk check-private` accepts a built `main.escript` that prints the name. `aivk build` refuses that program, because it searches the sources and the generated Erlang.
- **Git history that the remote already has.** The [push check](#before-a-push) reads new commits only. `aivk check-private .` does not unpack the compressed objects in `.git`. A name that was removed from the files stays in the commits and tags that had it.
- **The name of the project's own directory,** a namespace after `--postgres` and a directory after `--out`.

A generated file also holds text of the Kit. A term that is an ordinary word can be found there, for instance in `build/aiv_rt.erl`, and then no project builds. Only the operator can correct that list.

## How it can be passed

The search stops a mistake. It does not stop somebody who controls the machine that publishes.

- **Another declaration.** `none`, or another list. The Kit cannot know who set the variable. The site refuses `none`.
- **No hook.** `git push --no-verify`, a clone without the hook, or another program that uploads.
- **Another Kit.** Git ignores `bin/`, so a program put at `bin/aivk` appears in no diff. Run `just build` before you publish.
- **Code in Node.** `NODE_OPTIONS=--require FILE` runs a file inside both generators and can replace the search.

## Values at run time

The search reads text that exists before a program runs. It does not follow a value. A private field can still reach `print`, a log or an outbound call.

The form [`access/RECORD`](../guide/pages/access-and-roles.md) names the least privileged reader of each field, and the host filters each reply by it. `sql.plaintext` in the same form is a [separate approval](access.md#two-different-disclosure-decisions) for a plaintext copy in SQL, and `PII` on an [entity field](storage.md#entity-projections) keeps the value out of SQL. These approvals belong to a field of a stored record and end when a rule reads it. After `let t = next.title` the value is a `String` like any other. The roadmap holds a [proposal for a destination as a reader](roadmap.md#a-destination-is-a-reader).

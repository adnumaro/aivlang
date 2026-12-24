# Generating and comparing decisions

In this guide we work with functions that answer yes or no. If there are few possible inputs, the Kit can try all of them. So it can write such a function from a table, and it can tell exactly what a change does.

## A function from a table

Who may see a document? It depends on the role, on whether the person owns it and on whether the account is paused. We write down when the answer is yes, and what to say otherwise:

```toml visible.toml
operation = "visible"
inputs = ["role:Role", "owner:Bool", "paused:Bool"]
allow = [{owner = true, paused = false}, {role = ["Member", "Editor"], paused = false}]
default = false

[types]
Role = ["Guest", "Member", "Editor"]
```

An input that a row does not mention can have any value.

`aivk decide` generates the function, compiles it and runs it with every input:

```run
aivk decide visible.toml --brief
```

```output
{"allowed":5,"cases":12,"changed":null,"ok":true,"phase":"preview","protected_cases":0}
```

There are twelve possible inputs, and the answer is yes for five of them. With `--output` the Kit writes a project with the function. First it wants to know that somebody has looked at the result, so it asks for the `revision` that it prints without `--brief`:

```run
aivk decide visible.toml
```

```output
{"allowed":5,…,"cases":12,…,"ok":true,
 "operation":"main.visible","phase":"preview",…,
 "revision":"…",…}
```

```run
aivk decide visible.toml --revision REVISION --output documents
cat documents/src/main.aivl
```

```output
{"allowed":5,…,"phase":"generated",…}
main = Nil

visible role owner paused = case role
  Guest -> !paused && owner
  Member | Editor -> !paused
```

Nobody wrote that function, and it has been tested with all its inputs.

## Rules that must hold

A second file can say what must never happen. Keep it apart from the first one, and have somebody else write it:

```toml rules.toml
must_deny = [{paused = true}, {role = "Guest"}]
```

```run
aivk decide visible.toml --invariants rules.toml
```

```output
{"code":"G908",…,
 "message":"must_deny rule 2 expected false, got true · {\"owner\":true,\"paused\":false,\"role\":\"Guest\"}",
 "ok":false}
```

The two files disagree about a guest who owns a document, and the Kit shows that case. It does not choose. Somebody has to decide what the product should do.

## Cases without an answer

If the table contradicts itself, or leaves a case open, there is no function either:

```toml open.toml
operation = "visible"
inputs = ["role:Role", "paused:Bool"]
allow = [{role = "Editor", paused = false}]
deny = [{paused = true}]

[types]
Role = ["Guest", "Editor"]
```

```run
aivk decide open.toml
```

```output
{"code":"G907",…,
 "message":"Missing decision · {\"paused\":false,\"role\":\"Guest\"}",
 "ok":false}
```

## Comparing two versions

`aivk witness` runs two versions of a function with every input. Here is a project with a rule, and we keep a copy of it:

```toml
entry = "main"

[modules.main]
exports = ["main", "may_edit"]
imports = ["aiv/console", "team"]
grants = ["Print"]

[modules.team]
exports = []
```

```aiv team
Role = Guest | Member | Admin
```

```aiv main
main!Print = Member, True |> may_edit label print
may_edit role owner = role == Admin || role == Member && owner
label ok =
  ok -> "yes"
  _ -> "no"
```

```run
cp -R shop before
```

Then somebody makes the rule shorter:

```aiv main
main!Print = Member, True |> may_edit label print
may_edit role owner = role == Admin || owner
label ok =
  ok -> "yes"
  _ -> "no"
```

```run
aivk witness main.may_edit shop --against before
```

```output
{…,"cases":6,"changed":1,…,
 "first_newly_allowed":{"after":true,"before":false,"inputs":["Guest",true]},
 "first_newly_denied":null,"newly_allowed":1,"newly_denied":0,
 "ok":true,"operation":"main.may_edit",…}
```

The program compiles and prints the same as before. And yet one of the six cases has changed: a guest who owns the document may now edit it.

The command works with functions that return a `Bool`, have at most eight parameters and at most 256 possible inputs. The parameters are of the type `Bool` or of a shared type whose alternatives hold no values.

## Cases that somebody else writes

A rule that depends on names or amounts has too many inputs to try them all. For those, `aivk check-rule` runs a list of cases:

```toml
entry = "main"

[modules.main]
exports = ["main", "may_approve"]
imports = ["aiv/console", "team"]
grants = ["Print"]

[modules.team]
exports = []
```

```aiv team
Person(name String, manager Bool)
Expense(author String, amount Int)
```

```aiv main
main!Print = Person(name: "Ana", manager: True), Expense(author: "Bo", amount: 900) |> may_approve label print
may_approve who Person expense Expense =
  who.name == expense.author -> False
  expense.amount >= 500 -> who.manager
  _ -> True
label ok =
  ok -> "yes"
  _ -> "no"
```

Each case says who acts, who wrote the expense, the other values and the right answer:

```json cases.json
[{"operation": "main.may_approve", "actor": "who.name", "author": "expense.author", "cases": [
  {"name": "a teammate approves a small expense", "actor": "bo", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20}}, "expect": true}
]}]
```

```run
aivk check-rule shop --cases cases.json
```

```output
{"code":"K007",…,
 "message":"No case of main.may_approve notices when who.name == expense.author never holds. Add the action of \"a teammate approves a small expense\" under actor \"ana\" and decide its outcome from the request.",
 "ok":false}
```

The case passes, and the command fails all the same. The Kit also runs the rule without the comparison between the actor and the author, and no case noticed the difference. It tells us which case is missing: the same action, by the author. We add it:

```json cases.json
[{"operation": "main.may_approve", "actor": "who.name", "author": "expense.author", "cases": [
  {"name": "a teammate approves a small expense", "actor": "bo", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20}}, "expect": true},
  {"name": "nobody approves their own expense", "actor": "ana", "author": "ana",
   "given": {"who": {"manager": false}, "expense": {"amount": 20}}, "expect": false}
]}]
```

```run
aivk check-rule shop --cases cases.json
```

```output
{…,
 "limit":"The cases check the rule against whoever wrote the cases. They cannot show that the cases match what the operator meant.",
 "ok":true,…}
```

The cases should come from somebody who has read the request and not the rule. Whoever wrote the rule would repeat the same misunderstanding.

This check looks at comparisons of the person who acts. It would not notice that the limit is 500 and should be 1000, unless a case is about that amount.

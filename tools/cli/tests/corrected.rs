//! A program whose correction the Kit knows is accepted. `check` and `run` say nothing about
//! it, and `build` leaves the corrected text in the files.
mod projects;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;

/// A module as its author wrote it, the text that `build` leaves and what it prints.
const ACCEPTED: &[(&str, &str, &str)] = &[
    // A name in a body has no word before it.
    (
        "shown =\n  let a = \"x\"\n  let b = a <> \"y\"\n  b <> a\n",
        "shown =\n  a = \"x\"\n  b = a <> \"y\"\n  b <> a\n",
        "xyx",
    ),
    (
        "shown = pick(1)\npick n = case n\n  1 ->\n    let a = \"x\"\n    a <> a\n  _ -> \"\"\n",
        "shown = pick(1)\npick n = case n\n  1 ->\n    a = \"x\"\n    a <> a\n  _ -> \"\"\n",
        "xx",
    ),
    // A recursion that only calls a function for each element.
    (
        "shown = [\"a\", \"b\"], \"!\" |> rows join(\"\")\nrows xs end = case xs\n  [] -> []\n  [x, ..rest] -> [add(x, end), ..rows(rest, end)]\njoin xs acc = case xs\n  [] -> acc\n  [x, ..rest] -> join(rest, add(acc, x))\nadd a b = a <> b\n",
        "shown = [\"a\", \"b\"], \"!\" |> rows join(\"\")\nrows xs end = map(xs, add(end))\njoin xs acc = fold(xs, acc, add)\nadd a b = a <> b\n",
        "a!b!",
    ),
    (
        "shown = say(every([2, 3], 1), some([2, 3], 2))\nevery xs n = case xs\n  [] -> True\n  [x, ..rest] -> over(x, n) && every(rest, n)\nsome xs n = case xs\n  [x, ..rest] -> over(x, n) || some(rest, n)\n  [] -> False\nover x n = x > n\nsay a b =\n  a && b -> \"y\"\n  _ -> \"n\"\n",
        "shown = say(every([2, 3], 1), some([2, 3], 2))\nevery xs n = all(xs, over(n))\nsome xs n = any(xs, over(n))\nover x n = x > n\nsay a b =\n  a && b -> \"y\"\n  _ -> \"n\"\n",
        "y",
    ),
    // Three dots before a list, as in other languages, and no comma before two.
    (
        "shown = one(\"Eve\") <> both([\"a\", \"b\"], [\"c\"]) <> tail([\"x\", \"y\", \"z\"])\none name = join([\"Ada\", ...queue(name)], \"\")\nqueue name = [name]\nboth xs ys = join([...xs, \"-\", ...ys ..xs], \"\")\ntail all = case all\n  [_, ...more] -> join([\"+\" ..more], \"\")\n  [] -> \"\"\njoin all start = fold(all, start, add)\nadd a b = a <> b\n",
        "shown = one(\"Eve\") <> both([\"a\", \"b\"], [\"c\"]) <> tail([\"x\", \"y\", \"z\"])\none name = join([\"Ada\", ..queue(name)], \"\")\nqueue name = [name]\nboth xs ys = join([..xs, \"-\", ..ys, ..xs], \"\")\ntail all = case all\n  [_, ..more] -> join([\"+\", ..more], \"\")\n  [] -> \"\"\njoin all start = fold(all, start, add)\nadd a b = a <> b\n",
        "AdaEveab-cab+yz",
    ),
    // A function without a name that only calls another one.
    (
        "shown = [\"a\", \"b\"] |> map(fn(x) { add(x, \"!\") }) fold(\"\", (sum, x) => add(sum, x))\nadd a b = a <> b\n",
        "shown = [\"a\", \"b\"] |> map(add(\"!\")) fold(\"\", add)\nadd a b = a <> b\n",
        "a!b!",
    ),
    (
        "shown = map([\"a\", \"b\"], (x, i) => line(x, i)) |> fold(\"\", add)\nline x at = f\"$at:d$x\"\nadd a b = a <> b\n",
        "shown = [\"a\", \"b\"] |> map(line(#)) fold(\"\", add)\nline x at = f\"$at:d$x\"\nadd a b = a <> b\n",
        "0a1b",
    ),
    // A recursion that puts one list before another.
    (
        "shown = join([\"a\", \"b\"], [\"c\"]) |> end marks(\"?\") fold(\"\", add)\njoin xs ys = case xs\n  [] -> ys\n  [x, ..rest] -> [x, ..join(rest, ys)]\nend xs = case xs\n  [] -> [\"!\"]\n  [x, ..rest] -> [x, ..end(rest)]\nmarks xs m = case xs\n  [] -> [m]\n  [x, ..rest] -> [add(x, m), ..marks(rest, m)]\nadd a b = a <> b\n",
        "shown = [\"a\", \"b\"], [\"c\"] |> join end marks(\"?\") fold(\"\", add)\njoin xs ys = [..xs, ..ys]\nend xs = [..xs, \"!\"]\nmarks xs m = [..map(xs, add(m)), m]\nadd a b = a <> b\n",
        "a?b?c?!??",
    ),
    // The sign and the function of another language that join two lists.
    (
        "shown = more([\"a\"], [\"b\"]) |> fold(\"\", add)\nmore xs ys = list.append(xs ++ [\"-\"], [\"+\"] ++ ys)\nadd a b = a <> b\n",
        "shown = [\"a\"], [\"b\"] |> more fold(\"\", add)\nmore xs ys = [..xs, \"-\", \"+\", ..ys]\nadd a b = a <> b\n",
        "a-+b",
    ),
    // A list inside a list that says nothing.
    (
        "shown = fold([..one, ..[\"b\", ..[]], ..[]], \"\", add) <> fold([..one], \"\", add)\none = [\"a\"]\nadd a b = a <> b\n",
        "shown = fold([..one, \"b\"], \"\", add) <> fold(one, \"\", add)\none = [\"a\"]\nadd a b = a <> b\n",
        "aba",
    ),
    // The spellings of a method, of a module and of a place that is marked.
    (
        "Box(xs List(String))\nshown = Box([\"a\"]) |> texts fold(\"\", add(_, _))\ntexts b Box = b.xs.map(twice(_))\ntwice x = x <> x\nadd a b = a <> b\n",
        "Box(xs List(String))\nshown = [\"a\"] |> Box texts fold(\"\", add)\ntexts b Box = map(b.xs, twice)\ntwice x = x <> x\nadd a b = a <> b\n",
        "aa",
    ),
    (
        "shown = list.fold([\"a\", \"b\"], \"\", add)\nadd a b = a <> b\n",
        "shown = fold([\"a\", \"b\"], \"\", add)\nadd a b = a <> b\n",
        "ab",
    ),
    // One call and calls inside each other.
    (
        "shown = [\"a\"] |> join\njoin xs = add(fold(map(xs, twice), \"\", add), \"!\")\ntwice x = x <> x\nadd a b = a <> b\n",
        "shown = join([\"a\"])\njoin xs = xs |> map(twice) fold(\"\", add) add(\"!\")\ntwice x = x <> x\nadd a b = a <> b\n",
        "aa!",
    ),
    // Declarations of types.
    (
        "pub type Stage { Paid Held }\nshown = name(Paid)\nname s = case s\n  Paid -> \"p\"\n  Held -> \"h\"\n",
        "Stage = Paid | Held\nshown = name(Paid)\nname s = case s\n  Paid -> \"p\"\n  Held -> \"h\"\n",
        "p",
    ),
    (
        "Stage = | Paid(), Held\nshown = name(Held)\nname s = case s\n  Paid -> \"p\"\n  Held -> \"h\"\n",
        "Stage = Paid | Held\nshown = name(Held)\nname s = case s\n  Paid -> \"p\"\n  Held -> \"h\"\n",
        "h",
    ),
    (
        "Item = Item(id: String size Int,)\nshown = id(Item(id: \"a\", size: 1))\nid i Item = i.id\n",
        "Item(id String, size Int)\nshown = id(Item(id: \"a\", size: 1))\nid i Item = i.id\n",
        "a",
    ),
    (
        "Box = Box(a)\nshown = \"a\" |> Box open\nopen b = case b\n  Box(x) -> x\n",
        "Box(a) = Box(a)\nshown = \"a\" |> Box open\nopen b = case b\n  Box(x) -> x\n",
        "a",
    ),
    // Headers of equations.
    (
        "shown = add(\"a\", \"b\")\nfn add(a: String, b) -> String { a <> b }\n",
        "shown = add(\"a\", \"b\")\nadd a b = a <> b\n",
        "ab",
    ),
    (
        "shown!Print,Print = print(\"x\")\n",
        "shown!Print = print(\"x\")\n",
        "x",
    ),
    (
        "shown = sign(\"a\")\nsign name String = name <> \"!\"\n",
        "shown = sign(\"a\")\nsign name = name <> \"!\"\n",
        "a!",
    ),
    (
        "Item(id String, size Int)\nshown = label(Item(id: \"a\", size: 1))\nlabel item = \"Item \" <> item.id\n",
        "Item(id String, size Int)\nshown = label(Item(id: \"a\", size: 1))\nlabel item Item = \"Item \" <> item.id\n",
        "Item a",
    ),
    (
        "Item(id String, size Int)\nshown = ids([Item(id: \"a\", size: 1)])\nids xs = case xs\n  [] -> \"\"\n  [x, ..rest] -> x.id <> ids(rest)\n",
        "Item(id String, size Int)\nshown = ids([Item(id: \"a\", size: 1)])\nids xs List(Item) = case xs\n  [] -> \"\"\n  [x, ..rest] -> x.id <> ids(rest)\n",
        "a",
    ),
    // An effect between two parameters, after the last one or behind a space.
    (
        "shown !Print = both(\"a\", \"b\")\nboth x!Print y = print(x <> y)\n",
        "shown!Print = both(\"a\", \"b\")\nboth!Print x y = print(x <> y)\n",
        "ab",
    ),
    (
        "Item(id String, size Int)\nshown!Print = say(Item(id: \"a\", size: 1))\nsay item Item!Print = print(\"Item \" <> item.id)\n",
        "Item(id String, size Int)\nshown!Print = say(Item(id: \"a\", size: 1))\nsay!Print item Item = print(\"Item \" <> item.id)\n",
        "Item a",
    ),
    (
        "shown!Print = tell(1, 2, False)\ntell a b shut !{Print} =\n  a != b && !shut -> print(\"open\")\n  _ -> print(\"shut\")\n",
        "shown!Print = tell(1, 2, False)\ntell!Print a b shut =\n  a != b && !shut -> print(\"open\")\n  _ -> print(\"shut\")\n",
        "open",
    ),
    (
        "shown!Print = tell(1, 2)\ntell a b!Print= a != b |> word print\nword x = case !x\n  True -> \"same\"\n  False -> \"other\"\n",
        "shown!Print = tell(1, 2)\ntell!Print a b= a != b |> word print\nword x = case !x\n  True -> \"same\"\n  False -> \"other\"\n",
        "other",
    ),
    // The signature that `describe` prints, and a header of another language.
    (
        "shown!Print = say(\"a\")\nsay(name String)->String!Print = print(name)\n",
        "shown!Print = say(\"a\")\nsay!Print name = print(name)\n",
        "a",
    ),
    (
        "shown!Print = say(\"a\")\nfn say(name: String) -> String !{Print} { print(name) }\n",
        "shown!Print = say(\"a\")\nsay!Print name = print(name)\n",
        "a",
    ),
    // A call that repeats the effect of the header.
    (
        "shown!Print =\n  one!Print = \"a\"\n  _ = say!Print(one)\n  _ = map([\"b\"], say!Print)\n  \"c\" |> twice say!Print\ntwice x = x <> x\nsay!Print name = print(name)\n",
        "shown!Print =\n  one = \"a\"\n  _ = say(one)\n  _ = map([\"b\"], say)\n  \"c\" |> twice say\ntwice x = x <> x\nsay!Print name = print(name)\n",
        "a\nb\ncc",
    ),
    // Effects that a private function names and does not have.
    (
        "shown = label(\"Lima\")\nlabel!Clock town = \"To \" <> town\n",
        "shown = label(\"Lima\")\nlabel town = \"To \" <> town\n",
        "To Lima",
    ),
    (
        "shown!Print = say(\"x\")\nsay!Clock,Print text = print(text)\n",
        "shown!Print = say(\"x\")\nsay!Print text = print(text)\n",
        "x",
    ),
    (
        "shown = ready()\nready!Clock = \"yes\"\n",
        "shown = ready\nready = \"yes\"\n",
        "yes",
    ),
    (
        "shown!Print = greet\ngreet!Clock,Print = print(\"hi\")\n",
        "shown!Print = greet()\ngreet!Print = print(\"hi\")\n",
        "hi",
    ),
    (
        "shown = sign(label(\"a\"))\nsign!Clock text String = text <> \"!\"\nlabel!Trace text = text\n",
        "shown = \"a\" |> label sign\nsign text = text <> \"!\"\nlabel text = text\n",
        "a!",
    ),
    (
        "shown!Print = ping(1)\nping!Clock,Print n =\n  n == 0 -> print(\"even\")\n  _ -> pong(n - 1)\npong!Print,Trace n =\n  n == 0 -> print(\"odd\")\n  _ -> ping(n - 1)\n",
        "shown!Print = ping(1)\nping!Print n =\n  n == 0 -> print(\"even\")\n  _ -> pong(n - 1)\npong!Print n =\n  n == 0 -> print(\"odd\")\n  _ -> ping(n - 1)\n",
        "odd",
    ),
    // Rows.
    (
        "shown = size(3)\nsize n =\n  n > 9 => \"big\"\n  otherwise => \"small\"\n",
        "shown = size(3)\nsize n =\n  n > 9 -> \"big\"\n  _ -> \"small\"\n",
        "small",
    ),
    (
        "shown = size(3)\nsize n = if n > 9 then \"big\" else if n > 2 then \"some\" else \"few\"\n",
        "shown = size(3)\nsize n =\n  n > 9 -> \"big\"\n  n > 2 -> \"some\"\n  _ -> \"few\"\n",
        "some",
    ),
    (
        "shown = size(3)\nsize n = n > 9 -> \"big\"\n  _ -> \"small\"\n",
        "shown = size(3)\nsize n =\n  n > 9 -> \"big\"\n  _ -> \"small\"\n",
        "small",
    ),
    (
        "shown = size(3)\nsize n = case n\n    3 ->\n        \"three\"\n    _ -> \"other\"\n",
        "shown = size(3)\nsize n = case n\n  3 -> \"three\"\n  _ -> \"other\"\n",
        "three",
    ),
    (
        "shown =\n  \"a\"\n  |> twice()\n  |> twice()\ntwice s = s <> s\n",
        "shown = \"a\" |> twice twice\ntwice s = s <> s\n",
        "aaaa",
    ),
    (
        "shown = join(\n  \"a\",\n  \"b\",\n)\njoin a b = a <> b\n",
        "shown = join(\"a\", \"b\")\njoin a b = a <> b\n",
        "ab",
    ),
    // Calls.
    (
        "shown = ready()\nready = \"yes\"\n",
        "shown = ready\nready = \"yes\"\n",
        "yes",
    ),
    (
        "shown!Print = greet\ngreet!Print = print(\"hi\")\n",
        "shown!Print = greet()\ngreet!Print = print(\"hi\")\n",
        "hi",
    ),
    (
        "shown = join (\"a\", \"b\") <> \"c\"\njoin a b = a <> b\n",
        "shown = join(\"a\", \"b\") <> \"c\"\njoin a b = a <> b\n",
        "abc",
    ),
    (
        "shown!Print = print \"a\" <> \"b\"\n",
        "shown!Print = print(\"a\" <> \"b\")\n",
        "ab",
    ),
    (
        "shown!Print = console.print(\"a\")\n",
        "shown!Print = print(\"a\")\n",
        "a",
    ),
    (
        "shown!Print = println(\"a\")\n",
        "shown!Print = print(\"a\")\n",
        "a",
    ),
    (
        "shown!Print = ~p \"a\"\n",
        "shown!Print = print(\"a\")\n",
        "a",
    ),
    (
        "shown = say(False)\nsay b =\n  not (b) -> \"no\"\n  _ -> \"yes\"\n",
        "shown = say(False)\nsay b =\n  !(b) -> \"no\"\n  _ -> \"yes\"\n",
        "no",
    ),
    // Chains.
    (
        "shown = twice(twice(\"a\"))\ntwice s = s <> s\n",
        "shown = \"a\" |> twice twice\ntwice s = s <> s\n",
        "aaaa",
    ),
    (
        "shown = twice(\"a\") |> twice twice\ntwice s = s <> s\n",
        "shown = \"a\" |> twice twice twice\ntwice s = s <> s\n",
        "aaaaaaaa",
    ),
    (
        "shown = \"a\" |> join (\"b\") |> twice\ntwice s = s <> s\njoin a b = a <> b\n",
        "shown = \"a\", \"b\" |> join twice\ntwice s = s <> s\njoin a b = a <> b\n",
        "abab",
    ),
    (
        "shown = \"a\" |> twice\ntwice s = s <> s\n",
        "shown = twice(\"a\")\ntwice s = s <> s\n",
        "aa",
    ),
    (
        "shown = say(some)\nsome = \"a\" |> Ok Some\nsay o = case o\n  Some(Ok(s)) -> s\n  _ -> \"\"\nOption(a) = Some(a) | None\n",
        "shown = say(some)\nsome = Some(Ok(\"a\"))\nsay o = case o\n  Some(Ok(s)) -> s\n  _ -> \"\"\nOption(a) = Some(a) | None\n",
        "a",
    ),
    // Strings.
    ("shown = 'a' ;\n", "shown = \"a\"\n", "a"),
    ("shown = \"a\" ++ \"b\"\n", "shown = \"a\" <> \"b\"\n", "ab"),
    (
        "shown = join(\"a\")\njoin s = \"b\" + s\n",
        "shown = join(\"a\")\njoin s = \"b\" <> s\n",
        "ba",
    ),
    (
        "shown = say(\"a\")\nsay s = f\"<${s}>\"\n",
        "shown = say(\"a\")\nsay s = f\"<$s>\"\n",
        "<a>",
    ),
    (
        "shown = say(1)\nsay n =\n  m = n + 1\n  f\"<$m>\"\n",
        "shown = say(1)\nsay n =\n  m = n + 1\n  f\"<$m:d>\"\n",
        "<2>",
    ),
    (
        "shown = say(1)\nsay n = n + 1 |> f\"<$0>\"\n",
        "shown = say(1)\nsay n = n + 1 |> f\"<$0:d>\"\n",
        "<2>",
    ),
    (
        "Item(id String, size Int)\nshown = say(Item(id: \"a\", size: 1))\nsay i Item = f\"<$i.id>\"\n",
        "Item(id String, size Int)\nshown = say(Item(id: \"a\", size: 1))\nsay i Item = i.id |> f\"<$0>\"\n",
        "<a>",
    ),
    // An Int where a String is expected.
    (
        "shown!Print = print(-7)\n",
        "shown!Print = print(\"-7\")\n",
        "-7",
    ),
    (
        "shown!Print = println(7)\n",
        "shown!Print = print(\"7\")\n",
        "7",
    ),
    (
        "shown = \"a\" ++ 0x10\n",
        "shown = \"a\" <> \"16\"\n",
        "a16",
    ),
    (
        "shown = board(\"Lima\", 1_000)\nboard town gate = town <> \" at \" <> gate\n",
        "shown = board(\"Lima\", \"1000\")\nboard town gate = town <> \" at \" <> gate\n",
        "Lima at 1000",
    ),
    (
        "shown = board(\"Lima\", gate)\nboard town gate = town <> \" at \" <> gate\ngate = 2 + 1\n",
        "shown = board(\"Lima\", f\"$gate:d\")\nboard town gate = town <> \" at \" <> gate\ngate = 2 + 1\n",
        "Lima at 3",
    ),
    (
        "shown = say(2)\nsay n =\n  n > 1 -> \"many\"\n  _ -> n\n",
        "shown = say(2)\nsay n =\n  n > 1 -> \"many\"\n  _ -> f\"$n:d\"\n",
        "many",
    ),
    (
        "Item(id String, size Int)\nshown = say(Item(id: \"a\", size: 1))\nsay i Item = twice(i.size)\ntwice s = s <> s\n",
        "Item(id String, size Int)\nshown = say(Item(id: \"a\", size: 1))\nsay i Item = i.size |> f\"$0:d\" twice\ntwice s = s <> s\n",
        "11",
    ),
    (
        "shown!Print = 3 |> next print\nnext n = n + 1\n",
        "shown!Print = next(3) |> f\"$0:d\" print\nnext n = n + 1\n",
        "4",
    ),
    (
        "shown = say(\"2\")\nsay s String = case s\n  1 -> \"one\"\n  _ -> say_if(s == 2)\nsay_if b =\n  b -> \"two\"\n  _ -> \"\"\n",
        "shown = say(\"2\")\nsay s = case s\n  \"1\" -> \"one\"\n  _ -> say_if(s == \"2\")\nsay_if b =\n  b -> \"two\"\n  _ -> \"\"\n",
        "two",
    ),
    // An Int where a Float is expected.
    (
        "shown =\n  2 * 1.5 == 3.0 -> \"yes\"\n  _ -> \"no\"\n",
        "shown =\n  2.0 *. 1.5 == 3.0 -> \"yes\"\n  _ -> \"no\"\n",
        "yes",
    ),
    (
        "shown =\n  1 + 2 * 1.5 >= 4 && 0x10 != 1.5 -> \"yes\"\n  _ -> \"no\"\n",
        "shown =\n  1.0 +. 2.0 *. 1.5 >=. 4.0 && 16.0 != 1.5 -> \"yes\"\n  _ -> \"no\"\n",
        "yes",
    ),
    (
        "Point(x Float, y Float)\nshown = far(Point(x: 2, y: -1_000))\nfar p Point = case p.y * 1.5\n  -1500 -> \"far\"\n  _ -> \"near\"\n",
        "Point(x Float, y Float)\nshown = far(Point(x: 2.0, y: -1_000.0))\nfar p Point = case p.y *. 1.5\n  -1500.0 -> \"far\"\n  _ -> \"near\"\n",
        "far",
    ),
    (
        "shown =\n  half(4) == 2 -> \"yes\"\n  _ -> \"no\"\nhalf x = x * 0.5\n",
        "shown =\n  half(4.0) == 2.0 -> \"yes\"\n  _ -> \"no\"\nhalf x = x *. 0.5\n",
        "yes",
    ),
    // Words and signs of other languages.
    (
        "shown = say(True, false)\nsay a b =\n  a and not b or b = TRUE -> \"x\"\n  _ -> \"y\"\n",
        "shown = say(True, False)\nsay a b =\n  a && !b || b == True -> \"x\"\n  _ -> \"y\"\n",
        "x",
    ),
    (
        "shown = say(2)\nsay n =\n  not n === 1 && n !== 3 -> \"x\"\n  True -> \"y\"\n",
        "shown = say(2)\nsay n =\n  !(n == 1) && n != 3 -> \"x\"\n  _ -> \"y\"\n",
        "x",
    ),
    (
        "shown = say(7)\nsay n =\n  m = n rem +4\n  return f\"$m:d\"\n",
        "shown = say(7)\nsay n =\n  m = n % 4\n  f\"$m:d\"\n",
        "3",
    ),
    (
        "shown =\n  25e-1 == +2.5 -> f\"yes\"\n  _ -> \"no\"\n",
        "shown =\n  25.0e-1 == 2.5 -> \"yes\"\n  _ -> \"no\"\n",
        "yes",
    ),
    (
        "// What it shows.\nimport aiv/console\n\nshown = \"// a\" // one\n\n/// Two\n// rows.\n\nother = 1\n",
        "shown = \"// a\"\n\nother = 1\n",
        "// a",
    ),
    (
        "shown = say(2)\nsay n =\n  if n > 3 {\n    m = n + 1\n    f\"$m:d\"\n  } else if n > 1 {\n    \"some\"\n  } else {\n    \"few\"\n  }\n",
        "shown = say(2)\nsay n =\n  n > 3 ->\n    m = n + 1\n    f\"$m:d\"\n  n > 1 -> \"some\"\n  _ -> \"few\"\n",
        "some",
    ),
    (
        "shown = say(2)\nsay n =\n  m = if n > 1 then \"a\" else \"b\"\n  if n > 3 then m\n  else\n    if n > 2 then \"c\" else \"d\"\n",
        "shown = say(2)\nsay n =\n  m = case n > 1\n    True -> \"a\"\n    False -> \"b\"\n  n > 3 -> m\n  n > 2 -> \"c\"\n  _ -> \"d\"\n",
        "d",
    ),
    (
        "shown = say(2)\nsay n = n > 3 ? \"a\" : n > 1 ? \"b\" : \"c\"\n",
        "shown = say(2)\nsay n =\n  n > 3 -> \"a\"\n  n > 1 -> \"b\"\n  _ -> \"c\"\n",
        "b",
    ),
    (
        "shown = say(2)\nsay n =\n  if n > 3 -> \"a\"\n  _ -> \"b\"\n",
        "shown = say(2)\nsay n =\n  n > 3 -> \"a\"\n  _ -> \"b\"\n",
        "b",
    ),
    (
        "shown = say(2)\nsay n = match n {\n  1 || 2 => \"a\",\n  m when m > 4 => \"b\",\n  _ => \"c\",\n}\n",
        "shown = say(2)\nsay n = case n\n  1 | 2 -> \"a\"\n  m if m > 4 -> \"b\"\n  _ -> \"c\"\n",
        "a",
    ),
    (
        "shown = say(1, 2)\nsay a b = switch a {\n  1 -> switch b {\n    1 -> \"x\"\n    _ -> \"y\"\n  }\n  _ -> \"z\"\n}\n",
        "shown = say(1, 2)\nsay a b = case a\n  1 -> case b\n    1 -> \"x\"\n    _ -> \"y\"\n  _ -> \"z\"\n",
        "y",
    ),
    (
        "people = [..[\"Ada\", \"Bo\"], \"Cy\"]\nshown = last([\"Di\"] ++ people)\nlast xs = case xs\n  [] -> \"\"\n  [x] -> x\n  [_ | rest] -> last(rest)\n",
        "people = [\"Ada\", \"Bo\", \"Cy\"]\nshown = last([\"Di\", ..people])\nlast xs = case xs\n  [] -> \"\"\n  [x] -> x\n  [_, ..rest] -> last(rest)\n",
        "Cy",
    ),
    (
        "Item(id String, size Int)\nshown = id(Item { id: \"a\", size: 1 })\nid i Item = i.id\n",
        "Item(id String, size Int)\nshown = id(Item(id: \"a\", size: 1))\nid i Item = i.id\n",
        "a",
    ),
    (
        "shown = {\"a\": {b: \"x\"}} |> read json.kind\nread r = json.get(json.get(r,\"a\"),\"b\")\n",
        "shown = #{a: #{b: \"x\"}} |> read json.kind\nread r = r@a@b\n",
        "string",
    ),
    (
        "shown = say(seek(\"b\"))\nseek s =\n  s == \"a\" -> Ok s\n  _ -> Err(\"none\")\nsay r = case r\n  Ok(s) -> s\n  Error code -> code\n",
        "shown = \"b\" |> seek say\nseek s =\n  s == \"a\" -> Ok(s)\n  _ -> Error(\"none\")\nsay r = case r\n  Ok(s) -> s\n  Error(code) -> code\n",
        "none",
    ),
    (
        "Stage = Paid | Held\nshown = say(stage: Paid(), pair: (\"a\", 1))\nsay stage pair (String, Int) =\n  stage == Held -> \"held\"\n  _ -> pair.0\n",
        "Stage = Paid | Held\nshown = say(Paid, #(\"a\", 1))\nsay stage pair #(String, Int) =\n  stage == Held -> \"held\"\n  _ -> pair.0\n",
        "a",
    ),
    (
        "shown = say([\"a\"], [[\"b\"]])\nsay xs [a] ys List<List<String>> = case ys\n  [[y]] -> y\n  _ -> \"none\"\n",
        "shown = say([\"a\"], [[\"b\"]])\nsay xs List(a) ys = case ys\n  [[y]] -> y\n  _ -> \"none\"\n",
        "b",
    ),
    (
        "shown = (\"a\" |> twice wrap(_,\"<\") wrap (\"[\"))\ntwice s = s <> s\nwrap s a = a <> s\n",
        "shown = \"a\" |> twice wrap(\"<\") wrap(\"[\")\ntwice s = s <> s\nwrap s a = a <> s\n",
        "[<aa",
    ),
    (
        "shown = say(5)\nsay s = other(s) <> f\"<$s>\"\nother s String = s\n",
        "shown = say(\"5\")\nsay s = other(s) <> f\"<$s>\"\nother s String = s\n",
        "5<5>",
    ),
    // An `if` that returns.
    (
        "shown = say(7)\nsay n =\n  if n > 5 {\n    return \"Wait\"\n  } else {\n    return \"Go\"\n  }\n",
        "shown = say(7)\nsay n =\n  n > 5 -> \"Wait\"\n  _ -> \"Go\"\n",
        "Wait",
    ),
    (
        "shown = say(2)\nsay n =\n  if (n > 5) return \"Wait\"\n  if n > 3 then\n    return \"Soon\"\n  return \"Go\"\n",
        "shown = say(2)\nsay n =\n  (n > 5) -> \"Wait\"\n  n > 3 -> \"Soon\"\n  _ -> \"Go\"\n",
        "Go",
    ),
    (
        "shown = say(4)\nsay n =\n  if n > 5\n    return \"Wait\"\n  else if n > 3\n    \"Soon\"\n  else\n    return \"Go\"\n",
        "shown = say(4)\nsay n =\n  n > 5 -> \"Wait\"\n  n > 3 -> \"Soon\"\n  _ -> \"Go\"\n",
        "Soon",
    ),
    (
        "shown = say(3)\nsay n =\n  if n > 5 { return \"Wait\" } else if n < 0 { return \"None\" }\n  m = n + 1\n  if m > 3 {\n    s = f\"$m:d\"\n    return s <> \"!\"\n  }\n  case m\n    1 -> return \"One\"\n    _ -> \"Go\"\n",
        "shown = say(3)\nsay n =\n  n > 5 -> \"Wait\"\n  n < 0 -> \"None\"\n  _ ->\n    m = n + 1\n    case m > 3\n      True ->\n        s = f\"$m:d\"\n        s <> \"!\"\n      False -> case m\n        1 -> \"One\"\n        _ -> \"Go\"\n",
        "4!",
    ),
    (
        "shown = say(Ok(7))\nsay r = case r\n  Ok(n) ->\n    if n > 9 { return \"Wait\" }\n    \"Go\"\n  Error(_) -> \"\"\n",
        "shown = 7 |> Ok say\nsay r = case r\n  Ok(n) -> case n > 9\n    True -> \"Wait\"\n    False -> \"Go\"\n  Error(_) -> \"\"\n",
        "Go",
    ),
    // Rows that lack a word, or stand in another layout.
    (
        "shown = say([\"a\", \"b\"])\nsay xs =\n  [] -> \"none\"\n  [x, ..rest] -> x\n",
        "shown = say([\"a\", \"b\"])\nsay xs = case xs\n  [] -> \"none\"\n  [x, ..rest] -> x\n",
        "a",
    ),
    (
        "shown = say([\"a\"])\nsay xs =\n  match xs with\n  | [] -> \"none\"\n  | [x, ..rest] -> x\n",
        "shown = say([\"a\"])\nsay xs = case xs\n  [] -> \"none\"\n  [x, ..rest] -> x\n",
        "a",
    ),
    (
        "shown = say(1)\nsay n =\n  n > 1 -> \"a\"\n  n < 0 -> \"b\"\n  \"c\"\n",
        "shown = say(1)\nsay n =\n  n > 1 -> \"a\"\n  n < 0 -> \"b\"\n  _ -> \"c\"\n",
        "c",
    ),
    (
        "shown = say(3)\nsay n =\n  n > 1 ->\n    m = n + 1\n    m > 5 -> \"a\"\n    _ -> \"b\"\n  _ -> \"c\"\n",
        "shown = say(3)\nsay n =\n  n > 1 ->\n    m = n + 1\n    case m > 5\n      True -> \"a\"\n      False -> \"b\"\n  _ -> \"c\"\n",
        "b",
    ),
    (
        "shown = say(1, 3)\nsay a b = case a\n    1 -> case b\n        2 -> \"x\"\n        _ -> \"y\"\n    _ -> \"z\"\n",
        "shown = say(1, 3)\nsay a b = case a\n  1 -> case b\n    2 -> \"x\"\n    _ -> \"y\"\n  _ -> \"z\"\n",
        "y",
    ),
    (
        "shown = say(\"x\")\nadd a b = a <> b\nsay s = s == \"x\" -> s,\"y\" |> add add(\"z\") _ -> s\n",
        "shown = say(\"x\")\nadd a b = a <> b\nsay s =\n  s == \"x\" -> s,\"y\" |> add add(\"z\")\n  _ -> s\n",
        "xyz",
    ),
    (
        "shown = say(1)\nsay n = match n {\n  1 => {\n    let m = n + 1;\n    f\"$m:d\"\n  },\n  _ => \"\",\n}\n",
        "shown = say(1)\nsay n = case n\n  1 ->\n    m = n + 1\n    f\"$m:d\"\n  _ -> \"\"\n",
        "2",
    ),
    (
        "Stage = Paid | Held\nshown = say(Stage::Paid)\nsay s = case s\n  Stage::Paid -> \"p\"\n  Stage::Held -> \"h\"\n",
        "Stage = Paid | Held\nshown = say(Paid)\nsay s = case s\n  Paid -> \"p\"\n  Held -> \"h\"\n",
        "p",
    ),
    (
        "import aiv/json.{type Value, kind}\nshown = #{a: json.array([json.num(1)])} |> rows json.kind\nrows r = json.array(r@a([]))\n",
        "shown = #{a: json.array([json.num(1)])} |> rows json.kind\nrows r = r@a |> json.items json.array\n",
        "array",
    ),
    (
        "shown = \"a\" |> f\"<$0:d>\"\n",
        "shown = \"a\" |> f\"<$0>\"\n",
        "<a>",
    ),
    // Fields.
    (
        "Item(id String, size Int)\nBox(item Item)\nshown = say(\"a\")\nsay id = open(Box(item: Item(id: id, size: 1)))\nopen b = case b\n  Box(item: Item(id, _)) -> id\n",
        "Item(id String, size Int)\nBox(item Item)\nshown = say(\"a\")\nsay id = Item(id, size: 1) |> Box open\nopen b = case b\n  Box(Item(id, ..)) -> id\n",
        "a",
    ),
    (
        "shown = #{a: \"x\"} |> read json.kind\nread r = r@a(null)\n",
        "shown = #{a: \"x\"} |> read json.kind\nread r = r@a\n",
        "string",
    ),
];

fn kit(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    command.current_dir(root).args(args).output().unwrap()
}

/// A project of these modules, each with what it exports.
fn project(modules: &[(&str, &str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<_> = modules.iter().map(|(name, ..)| *name).collect();
    let mut manifest = "entry = \"main\"\n".to_owned();
    for (name, exports, text) in modules {
        let own = names
            .iter()
            .filter(|other| *other != name && *name == "main");
        let imports = ["aiv/console", "aiv/json"].iter().chain(own);
        let imports: Vec<_> = imports.map(|name| format!("{name:?}")).collect();
        manifest += &format!(
            "[modules.{name}]\nexports = [{exports}]\nimports = [{}]\ncalls = [\"any\"]\ngrants = [\"Print\"]\n",
            imports.join(", ")
        );
        write(&dir, &format!("src/{name}.aivl"), text);
    }
    write(&dir, "aiv.toml", &manifest);
    dir
}

fn alone(main: &str) -> TempDir {
    project(&[("main", "\"main\"", main)])
}

fn write(dir: &TempDir, file: &str, text: &str) {
    projects::write(dir.path(), file, text);
}

fn text(dir: &TempDir, file: &str) -> String {
    fs::read_to_string(dir.path().join(file)).unwrap()
}

/// What a command prints. It has to pass and to say nothing beside it.
fn prints(dir: &TempDir, args: &[&str]) -> String {
    let out = kit(dir.path(), args);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?} {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn refusal(dir: &TempDir, command: &str) -> String {
    let out = kit(dir.path(), &[command]);
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

fn changed(before: &str, after: &str) -> usize {
    let old: Vec<_> = before.lines().collect();
    let new: Vec<_> = after.lines().collect();
    if old.len() == new.len() {
        return old.iter().zip(&new).filter(|(a, b)| a != b).count();
    }
    let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let rest = old[same..].iter().rev().zip(new[same..].iter().rev());
    let same = same + rest.take_while(|(a, b)| a == b).count();
    old.len().max(new.len()) - same
}

/// `main` prints what each module shows.
fn all(pick: fn(&(&'static str, &'static str, &'static str)) -> &'static str) -> TempDir {
    let names: Vec<_> = (0..ACCEPTED.len()).map(|i| format!("m{i:03}")).collect();
    let row = |(name, (_, right, _)): (&String, &(&str, &str, &str))| match right
        .contains("shown!Print")
    {
        true => format!("  _ = {name}.shown()\n"),
        false => format!("  _ = print({name}.shown)\n"),
    };
    let rows: String = names.iter().zip(ACCEPTED).map(row).collect();
    let main = format!("main!Print =\n{rows}  print(\"end\")\n");
    let own = names.iter().zip(ACCEPTED);
    let own = own.map(|(name, case)| (name.as_str(), "\"shown\"", pick(case)));
    let modules: Vec<_> = own.chain([("main", "\"main\"", main.as_str())]).collect();
    project(&modules)
}

#[test]
fn check_and_run_go_on_with_the_corrected_program_and_build_leaves_it() {
    let (dir, plain) = (all(|case| case.0), all(|case| case.1));
    assert_eq!(prints(&dir, &["check"]), prints(&plain, &["check"]));
    let shown: String = ACCEPTED
        .iter()
        .map(|case| format!("{}\n", case.2))
        .collect();
    assert_eq!(prints(&dir, &["run"]), format!("{shown}end\n"));
    let file = |i: usize| format!("src/m{i:03}.aivl");
    for (i, (wrong, ..)) in ACCEPTED.iter().enumerate() {
        assert_eq!(text(&dir, &file(i)), *wrong, "only build writes");
    }

    let built = prints(&dir, &["build"]);
    let mut lines = built.lines();
    for (i, (wrong, right, _)) in ACCEPTED.iter().enumerate() {
        assert_eq!(text(&dir, &file(i)), *right);
        let line = lines.next().unwrap();
        let said = line.strip_prefix(&format!("Corrected {} · ", file(i)));
        let (count, unit) = said.and_then(|said| said.split_once(' ')).unwrap();
        let count: usize = count.parse().unwrap();
        // The names of the headers can follow.
        let unit = unit.split(" · ").next().unwrap();
        assert_eq!(unit, if count == 1 { "line" } else { "lines" });
        // A row in the middle that stays does not count, and this only sees both ends.
        let most = changed(wrong, right);
        let exact = wrong.lines().count() == right.lines().count();
        assert!(
            count == most || !exact && (1..most).contains(&count),
            "{line}\n{wrong}"
        );
    }
    // Each kind has one line, with one example under it that has both texts.
    let kinds: Vec<_> = lines.by_ref().take_while(|line| line.starts_with("  ")).collect();
    let said = |line: &&&str| !line.starts_with("    ");
    let all: BTreeSet<_> = kinds.iter().filter(said).map(|line| line.split_once(" · ").unwrap().1).collect();
    assert_eq!(all.len(), kinds.iter().filter(said).count(), "{built}");
    assert!(kinds.iter().any(|line| line.starts_with("    - ")) && kinds.iter().any(|line| line.starts_with("    + ")), "{built}");
    assert!(lines.next().unwrap().starts_with("Built · "), "{built}");
    assert_eq!(lines.next(), None);

    // The corrected text needs no other correction.
    let again = prints(&dir, &["build"]);
    assert!(again.starts_with("Built · "), "{again}");
    for (i, (_, right, _)) in ACCEPTED.iter().enumerate() {
        assert_eq!(text(&dir, &file(i)), *right);
    }
}

#[test]
fn each_correction_is_accepted_alone() {
    for (wrong, right, _) in ACCEPTED {
        let main = match right.contains("shown!Print") {
            true => "main!Print = one.shown()\n",
            false => "main!Print = print(one.shown)\n",
        };
        let one = |text| project(&[("one", "\"shown\"", text), ("main", "\"main\"", main)]);
        assert_eq!(
            prints(&one(wrong), &["check"]),
            prints(&one(right), &["check"]),
            "{wrong}"
        );
    }
}

#[test]
fn the_number_of_places_is_no_limit() {
    let rows =
        |row: &str| -> String { (0..300).map(|i| row.replace('#', &i.to_string())).collect() };
    let head = "O(id Int, by String)\nmain!Print = print(\"a\")\n";
    let wrong = "a# n =\n  let m = n + #\n  m * 2\nb# o = o.id\nc#!Print s = print s <> 'x'\nd# n = d(d(n))\ne# n =\n  n + 1\n";
    let right = "a# n =\n  m = n + #\n  m * 2\nb# o O = o.id\nc#!Print s = print(s <> \"x\")\nd# n = n |> d d\ne# n = n + 1\n";
    let program = |row: &str| format!("{head}{}d n = n + 1\n", rows(row));
    let dir = alone(&program(wrong));
    assert_eq!(
        prints(&dir, &["check"]),
        prints(&alone(&program(right)), &["check"])
    );
    let built = prints(&dir, &["build"]);
    assert!(built.starts_with("Corrected src/main.aivl · "), "{built}");
    assert_eq!(text(&dir, "src/main.aivl"), program(right));
}

#[test]
fn a_name_needs_no_module_that_only_one_declares() {
    let main = "main!Print =\n  said = name(shop.Paid)\n  print(said)\nname s = case s\n  shop.Paid -> \"p\"\n  Held -> \"h\"\n";
    let dir = project(&[
        ("shop", "", "pub type Stage { Paid Held }\n"),
        ("main", "\"main\"", main),
    ]);
    let built = prints(&dir, &["build"]);
    assert!(
        built.contains("Corrected src/main.aivl · 2 lines\n"),
        "{built}"
    );
    assert!(
        built.contains("Corrected src/shop.aivl · 1 line\n"),
        "{built}"
    );
    assert_eq!(text(&dir, "src/main.aivl"), main.replace("shop.", ""));

    // Another module declares the same name in another spelling. That one is corrected first,
    // so the module in front of the name stays.
    let dir = project(&[
        ("shop", "", "pub type Stage { Paid Held }\n"),
        ("work", "", "pub type Step { Paid Done }\n"),
        ("main", "\"main\"", main),
    ]);
    let built = prints(&dir, &["build"]);
    assert!(!built.contains("src/main.aivl"), "{built}");
    assert_eq!(text(&dir, "src/main.aivl"), main);
}

/// A message prints a line only if the Kit accepts it in the place of the refused one.
fn prints_a_line_that_fits(main: &str) {
    let refused = |text: &str| -> Option<(u64, String)> {
        let out = kit(alone(text).path(), &["check", "--json"]);
        if out.status.success() {
            return None;
        }
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        let first = d["message"].as_str().unwrap().lines().next();
        Some((d["line"].as_u64().unwrap(), first.unwrap().to_owned()))
    };
    let (at, message) = refused(main).unwrap();
    // The words before it can say what to write too, and those name no line.
    let Some((_, line)) = message.rsplit_once(". Write ") else {
        return;
    };
    // A sentence is no line, and a hole waits for its author.
    if line.ends_with('.') || line.contains('?') {
        return;
    }
    let own = |(i, row): (usize, &str)| match i as u64 + 1 == at {
        true => format!("{}{line}\n", &row[..row.len() - row.trim_start().len()]),
        false => format!("{row}\n"),
    };
    let next: String = main.lines().enumerate().map(own).collect();
    let again = refused(&next).filter(|(row, _)| *row == at);
    assert!(again.is_none(), "{main}\n{message}\n{again:?}");
}

#[test]
fn a_correction_that_leaves_its_row_wrong_is_refused_as_before() {
    for (main, first) in [
        // Both sides have to be Strings, and `print` takes one.
        (
            "main!Print = print(add(1))\nadd n = \"a\" + n\n",
            "T001 · + adds numbers. <> joins text.\n  Also T001 on line 1: Expected String and found Int. A template writes an Int, as in f\"$n:d\".",
        ),
        (
            "main!Print = print(\"a\" + 1)\n",
            "T001 · + adds numbers. <> joins text.\n  With that corrected, this row still has T001:\n    Expected String and found Int. A template writes an Int",
        ),
        (
            "main!Print = print(add(1))\nadd s = s + \"a\"\n",
            "T001 · + adds numbers. <> joins text.\n  Also T001 on line 1: Expected String and found Int.",
        ),
        // Only a literal can become a Float, and no Float can be printed.
        (
            "main!Print = print(f(1))\nf n Int =\n  n * 1.5 > 2.0 -> \"a\"\n  _ -> \"b\"\n",
            "T001 · * takes two Int values, and *. two Float values.\n  With that corrected, this row still has T001:\n    Expected Float and found Int. Only a number in the source becomes a Float.",
        ),
        (
            "main!Print = print(2 * 1.5)\n",
            "T001 · * takes two Int values, and *. two Float values.\n  With that corrected, this row still has T001:\n    Expected String and found Float.",
        ),
        // The name is an Int only because of the row above.
        (
            "main!Print = print(f(\"1\"))\nf s = case s\n  1 -> \"a\"\n  _ -> s\n",
            "T001 · Expected String and found Int. A template writes an Int, as in f\"$n:d\".",
        ),
        (
            "main!Print = print(\"a\" ++ f(1))\nf n = n + 1\n",
            "P001 · <> joins two Strings, and [..xs, ..ys] two lists.\n  With that corrected, this row still has T001:\n    Expected String and found Int.",
        ),
        (
            "main!Print = println(1.5)\n",
            "T001 · print writes a String.\n  With that corrected, this row still has T001:\n    Expected String and found Float.",
        ),
        // The row is no Aiv after it.
        (
            "main!Print = print \"a\" \"b\"\n",
            "P007 · print is called like every function.",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  n => 3 -> 1\n  _ -> 2\n",
            "P003 · A row has -> before its result.\n  With that corrected, this row still has T001:\n",
        ),
        // The call has an Int that is no number in the source, so no line helps.
        (
            "main!Print = print(\"a\")\nf n = n * 1.5\ng k Int = f(k)\n",
            "T001 · * takes two Int values, and *. two Float values.\n  Also T001 on line 3: Expected Float and found Int.",
        ),
        // The header says another type than the body gives.
        (
            "main!Print = print(\"a\")\nf n Int -> String = n + 1\n",
            "P007 · The type of the result is inferred.\n  f gives Int, and its header says String.",
        ),
    ] {
        let dir = alone(main);
        let said = refusal(&dir, "build");
        assert!(said.starts_with(first), "{main}\n{said}");
        assert_eq!(text(&dir, "src/main.aivl"), main);
        prints_a_line_that_fits(main);
    }
}

#[test]
fn what_the_author_has_to_settle_stays_a_refusal() {
    for (main, first) in [
        (
            "main!Print = print(\"a\")\nf type = type + 1\n",
            "P003 · type is a reserved word and cannot be used as a name. Choose another name, such as type_.\n",
        ),
        (
            "main!Print = print(\"a\")\nf n = todo\n",
            "P003 · A missing expression is a hole. Write f n = ?",
        ),
        (
            "main!Print = print(\"a\")\nf n = f\"to {n}\"\n",
            "P003 · A template names a value as $n. A String without f keeps {n} as text.\n",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  n > 1 -> 2\n",
            "P003 · Finish the decision with '_ -> result'.",
        ),
        (
            "main!Print = print(\"a\"); print(\"b\")\n",
            "P001 · A row ends without a sign.\n",
        ),
        (
            "main!Print = print(\"a\")\nf x x' = x + x'\n",
            "P001 · A String stands in double quotes.\n",
        ),
        // Something would get lost, or another type would do.
        (
            "main!Print = print(1.5)\n",
            "T001 · Expected String and found Float.",
        ),
        (
            "main!Print = print(True)\n",
            "T001 · Expected String and found Bool.",
        ),
        (
            "main!Print = print(\"a\")\nf = g(1.5)\ng n Int = n\n",
            "T001 · Expected Int and found Float.",
        ),
        (
            "main!Print = print(\"a\")\nf = g(\"1\")\ng n Int = n\n",
            "T001 · Expected Int and found String.",
        ),
        (
            "main!Print = print(\"a\")\nf = 1.0 +. 9007199254740993\n",
            "T001 · Expected Float and found Int. No Float holds this number.",
        ),
        // The numbers can be wrong, or the sign.
        (
            "main!Print = print(\"a\")\nf = 2 *. 3\n",
            "T001 · Type mismatch\n  Use * instead",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  n + 1 <> 2 -> 1\n  _ -> 2\n",
            "T001 · <> joins two Strings, and these are two Int values. Compare them with !=,",
        ),
        // A guard has no templates.
        (
            "main!Print = print(\"a\")\nf s String n Int = case s\n  \"1\" if s == n -> 1\n  _ -> 2\n",
            "T001 · Expected String and found Int. A template writes an Int",
        ),
        // A name of the equation is a condition like any other.
        (
            "main!Print = print(\"a\")\nf n default =\n  n > 1 -> 1\n  default -> 2\n",
            "P003 · Finish the decision with '_ -> result'.",
        ),
        // A choice without its other branch.
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 then\n    2\n",
            "P007 · This if has no else. Write one row for each condition, as in x > 1 -> \"a\", and end with _ -> for the rest.\n",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 then\n    if n > 2 then 3\n  else\n    2\n",
            "P007 · \"if n > 2\" has no else, so nothing says what the result is if it is false. Write one row for each condition, as in x > 1 -> \"a\", and end with _ -> for the rest.\n",
        ),
        // The value of the first branch would get lost.
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 { 2 }\n  3\n",
            "P007 · This if has no else.",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 5 { 1 } else if n > 3 { return 2 }\n  3\n",
            "P007 · Lines follow this if, so each of its branches has to end with a return and a value. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 5 {\n    if n > 7 { return 1 }\n  }\n  3\n",
            "P007 · Lines follow this if, so each of its branches has to end with a return and a value. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 { return }\n  3\n",
            "P007 · A return in this if has no value. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 { return 2 } else { }\n",
            "P007 · A branch of this if is empty, so it has no value. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  if { 2 } else { 3 }\n",
            "P007 · An if here has no condition. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf s =\n  if s == \"a\" { 1 } else if s == \"b\" { 2 }\n",
            "P007 · An if here has no else, so nothing says what the result is if it is false. Write",
        ),
        // Nothing that the Kit knows is missing, so it says what it can rewrite.
        (
            "main!Print = print(\"a\")\nf n =\n  if n > 1 { while n > 2 { n } } else { 3 }\n",
            "P007 · The Kit rewrites an if that has an else or whose branches all return, and each branch has to end with a value. Write one row",
        ),
        (
            "main!Print = print(\"a\")\nf n = n > 1 ? 2 :\n",
            "P003 · The Kit rewrites a ? b : c only if all three parts are there and it is the whole result. Write one row",
        ),
        (
            "main!Print = print(if True then \"a\" else \"b\")\n",
            "P003 · An if cannot stand inside another expression.",
        ),
        // A `return` that would leave out the rest of the body.
        (
            "main!Print = print(\"a\")\nf n =\n  x = case n\n    1 -> return 2\n    _ -> 3\n  x + 1\n",
            "P003 · 2 cannot stand here.\n",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  return n\n  n + 1\n",
            "P007 · Put the expression or case header on the same line as '='.\n",
        ),
        // The value of a name can have another type than the one beside it.
        (
            "main!Print = print(\"a\")\nf =\n  n: String = 1\n  n\n",
            "P003 · n has the type of its value. Leave String out if that is the type.\n",
        ),
        // Nobody wrote what happens if the second condition does not hold.
        (
            "main!Print = print(\"a\")\nf x =\n  x > 1 -> x < 9 -> \"a\"\n  _ -> \"c\"\n",
            "P003 · Write one condition -> result per line. Write\n    x > 1 -> case x < 9\n      True -> \"a\"\n      False -> ?\n  instead of 3\n",
        ),
        (
            "main!Print = print(\"a\")\nf x =\n  x > 1 -> \"a\"\n  x < 0\n",
            "P003 · Write one condition -> result per line.\n",
        ),
        // Only the indentation says which decision a row belongs to, and here it says nothing.
        (
            "main!Print = print(\"a\")\nf a b =\n  a > 1 ->\n      b > 1 -> 1\n    _ -> 2\n  _ -> 4\n",
            "P007 · Write the result after its arrow, on the same row.\n",
        ),
        (
            "main!Print = print(\"a\")\nf a b =\n  if a > 9 { return 0 }\n  a > 1 ->\n      b > 1 -> 1\n    _ -> 2\n  _ -> 4\n",
            "P007 · ",
        ),
        (
            "main!Print = print(\"a\")\nf n =\n  n > 1 -> 3 -> 1\n  _ -> 2\n",
            "P003 · Write one condition -> result per line.\n  With that corrected, this row still has T001:\n    Expected Int and found Bool.\n",
        ),
        // Patterns below two parameters, and a constructor of another type.
        (
            "main!Print = print(\"a\")\nf xs ys =\n  [] -> 0\n  [x, ..rest] -> x\n",
            "P003 · Finish the decision with '_ -> result'.\n",
        ),
        (
            "Stage = Paid | Held\nLate = Yes | No\nmain!Print = print(\"a\")\nf = Stage::Yes\n",
            "P003 · There is no ::.",
        ),
        // A new name is for its author, as every other name.
        (
            "main!Print = print(\"a\")\nf r = case r\n  Ok(r) -> case r\n    \"x\" -> r <> \"y\"\n    _ -> r\n  Error(Nil) -> \"\"\n",
            "P012 · r already has a value here. Choose another name for the new one.\n",
        ),
        // Person is an effect, and a record can have that name too.
        (
            "main!Print = print(\"a\")\nf who!Print Person = print(who)\n",
            "P003 · Person can be an effect or the type of who. Separate effects with commas, as in f!Person,Print, or write the type after its parameter, as in who Person.\n",
        ),
        // A parameter that nobody reads can have a type as well.
        (
            "main!Print = print(\"a\")\nf _who!Print Person = print(\"b\")\n",
            "P003 · Person can be an effect or the type of _who. Separate effects with commas, as in f!Person,Print, or write the type after its parameter, as in _who Person.\n",
        ),
        (
            "main!Print = print(\"a\")\nf xs List!Print(String) = print(\"b\")\n",
            "P003 · An effect cannot stand inside a type. Write it after the name, as in f!Print.\n",
        ),
        (
            "main!Print = print(\"a\")\nf x!y = print(x)\n",
            "P003 · Expected an effect name after !.\n",
        ),
        (
            "main!Print = print(\"a\")\nf x!Prnt = print(x)\n",
            "P002 · Unknown effect Prnt.",
        ),
        // After the comma stands another effect or another value.
        (
            "main!Print = f!Clock,Print(\"a\")\nf!Print x = print(x)\n",
            "P003 · Only the header of a function names its effects. Write f without them.\n",
        ),
        // These words have the name of an equation or of a parameter.
        (
            "main!Print = print(\"a\")\nreturn n = n + 1\nf n = return 2\n",
            "P003 · Expected exactly one expression",
        ),
        (
            "main!Print = print(\"a\")\nf a and b =\n  a and b -> 1\n  _ -> 2\n",
            "P003 · and cannot stand here.",
        ),
        // In Python this divides.
        (
            "main!Print = print(\"a\")\nf n = n // 2\n",
            "P007 · // starts a comment, and Aiv has none. / divides two Int values.",
        ),
        (
            "main!Print = print(\"a\")\nf a b =\n  m = a // (b + 1)\n  m\n",
            "P007 · // starts a comment, and Aiv has none.",
        ),
        // `div` and `mod` round a negative number in two ways, and `&` can join bits.
        ("main!Print = print(\"a\")\nf n = n mod 3\n", "P003 · "),
        (
            "main!Print = print(\"a\")\nf a b = a & b\n",
            "P001 · & means nothing in an equation.",
        ),
        // The list is no Value, which this function takes.
        (
            "main!Print = print(\"a\")\nf r = json.items(r@rows([]))\n",
            "P004 · A field without a fallback gives its value, or null if it is absent.\n",
        ),
        // Two inputs or one tuple, a pattern for the end of a list, and a sign that does not say
        // whether it joins lists.
        (
            "main!Print = (\"a\", \"b\") |> f print\nf a b = a <> b\n",
            "P003 · ",
        ),
        (
            "main!Print = print(\"a\")\nf xs = case xs\n  [.._, x] -> x\n  _ -> 1\n",
            "P003 · A pattern for a list ends with ..rest. It reads the start of the list, as in [x, ..rest]. For the last element write a row for [x] and one for [_, ..rest].\n",
        ),
        (
            "main!Print = print(\"a\")\nf xs ys = case xs\n  a if a == [..ys, 1] -> 1\n  _ -> 2\n",
            "P003 · The condition of a row joins no lists. Give the list a name before the case, and compare with that name.\n",
        ),
        (
            "main!Print = print(\"a\")\nf xs = (xs |> g) ++ [1]\ng xs = xs\n",
            "P001 · Two lists join as [..xs, ..ys], and one more element goes in as [..xs, x].\n",
        ),
        (
            "Order(id String, total Int)\nmain!Print = print(\"a\")\nf o = case o\n  Order(..o) -> 1\n",
            "P003 · ",
        ),
        (
            "main!Print = print(\"a\")\nf name = f\"{name}\"\n",
            "P003 · A template names a value as $name.",
        ),
        (
            "import aiv/console as out\nmain!Print = print(\"a\")\n",
            "P007 · Omit import lines. Each name selects its authorised module.\n",
        ),
        // The names are not in their places.
        (
            "main!Print = print(f(b: \"a\", a: \"b\"))\nf a b = a <> b\n",
            "T001 · ",
        ),
        // Only the indentation says which case the last row belongs to.
        (
            "main!Print = print(\"a\")\nf a b = case a\n  1 -> case b\n    2 -> 3\n   _ -> 4\n",
            "P007 · Start declarations at column one.",
        ),
        // Two rows that stand apart are no chain.
        (
            "main!Print =\n  \"a\" |> print\n  end()\nend!Print = print(\"b\")\n",
            "P007 · Put the expression or case header on the same line",
        ),
        (
            "A(id Int, a Int)\nB(id Int, b Int)\nmain!Print = print(\"a\")\nf x = x.id\n",
            "T001 · Reading x.id needs the type of x. A and B have id.",
        ),
    ] {
        let dir = alone(main);
        let said = refusal(&dir, "build");
        assert!(said.starts_with(first), "{main}\n{said}");
        assert_eq!(text(&dir, "src/main.aivl"), main);
        prints_a_line_that_fits(main);
    }
}

#[test]
fn a_refusal_that_stays_has_its_place_in_the_file() {
    // The corrections take rows away above it and change the length of its own row.
    let source = "pub type Item {\n  Item(\n    title: String,\n    size: Int\n  )\n}\nmain!Print =\n  let shown = title(Item(title: \"a\", size: 1))\n  shown |> print\ntitle item Item = ready() <> item.titel\nready = \"yes\"\n";
    let dir = alone(source);
    let said = refusal(&dir, "check");
    assert!(said.starts_with("T001 · "), "{said}");
    assert!(said.contains("src/main.aivl:10:35\n"), "{said}");
    let row = "| title item Item = ready() <> item.titel\n";
    assert!(said.contains(row), "{said}");
    for silent in [
        "needs no let",
        "One stage",
        "without effects",
        "Also replace",
    ] {
        assert!(!said.contains(silent), "{said}");
    }
    // A build that ends in a refusal writes no source.
    assert_eq!(refusal(&dir, "build"), said);
    assert_eq!(text(&dir, "src/main.aivl"), source);

    // The repair of the name is an edit of the file as it is, and of nothing else.
    let repair = |args: &[&str]| -> Value {
        let out = kit(dir.path(), args);
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let report = repair(&["repair"]);
    let found = report["diagnostics"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{report}");
    let action = &found[0]["actions"][0];
    let at = source.find("titel").unwrap();
    let edit = json!([{"file":"src/main.aivl", "start":at, "from":"titel", "to":"title"}]);
    assert_eq!(action["edits"], edit, "{report}");
    let (base, id) = (report["base"].as_str(), action["id"].as_str());
    let applied = repair(&["repair", "--base", base.unwrap(), "--apply", id.unwrap()]);
    assert_eq!(applied["ok"], true, "{applied}");
    assert_eq!(
        text(&dir, "src/main.aivl"),
        source.replace("titel", "title")
    );
}

#[test]
fn every_message_counts_the_rows_of_the_file() {
    // Three rows become one above each of these.
    let head = "pub type Stage {\n  Paid Held\n}\nmain!Print = print(\"a\")\n";
    let holes = alone(&format!("{head}f n Int = ?\ng n Int = n + ?\n"));
    let said = refusal(&holes, "check");
    assert!(said.contains("  5: ? "), "{said}");
    assert!(said.contains("  6: ? "), "{said}");
    let json = kit(holes.path(), &["check", "--json"]);
    let json: Value = serde_json::from_slice(&json.stderr).unwrap();
    assert_eq!((&json["line"], &json["column"]), (&json!(5), &json!(11)));
    assert_eq!(json["details"]["holes"][1]["line"], 6, "{json}");

    // A second fault, and a row that only its author can correct.
    let both = alone(&format!("{head}f n = zz\ng type = 1\nh n = yy\n"));
    let said = refusal(&both, "check");
    assert!(said.starts_with("P003 · type is a reserved word"), "{said}");
    assert!(said.contains("src/main.aivl:6:3\n"), "{said}");
    assert!(said.contains("Also T001 on line 5: zz"), "{said}");
    assert!(said.contains("Also T001 on line 7: yy"), "{said}");
}

/// A repair of a row that the Kit corrects too writes that row and no other one.
#[test]
fn a_repair_in_a_corrected_row_takes_the_correction_along() {
    let source = "main!Print = print(\"a\")\nf r n =\n  let v = n + 1\n  case r\n    Ok(v) => v <> \"a\"\n    Error(_) => f\"$v:d\"\n";
    let dir = alone(source);
    let repair =
        |args: &[&str]| -> Value { serde_json::from_slice(&kit(dir.path(), args).stdout).unwrap() };
    let report = repair(&["repair"]);
    let found = &report["diagnostics"][0];
    assert_eq!(
        (&found["code"], &found["line"]),
        (&json!("P012"), &json!(5)),
        "{report}"
    );
    let (base, id) = (report["base"].as_str(), found["actions"][0]["id"].as_str());
    let applied = repair(&["repair", "--base", base.unwrap(), "--apply", id.unwrap()]);
    assert_eq!(applied["ok"], true, "{applied}");
    let row = "    Ok(value) -> value <> \"a\"\n";
    let left = source.replace("    Ok(v) => v <> \"a\"\n", row);
    assert_eq!(text(&dir, "src/main.aivl"), left);
    prints(&dir, &["build"]);
    let left = left.replace("let ", "").replace("=>", "->");
    assert_eq!(text(&dir, "src/main.aivl"), left);
}

/// An exported header is an upper bound that its callers rely on, and a hole can still get
/// any effect of its header.
#[test]
fn only_a_finished_private_header_loses_an_effect() {
    let signs = "board!Clock town = label(town)\nlabel!Trace town = \"To \" <> town\n";
    let main =
        "main!Clock,Print = \"Lima\" |> both print\nboth!Clock,Print town = signs.board(town)\n";
    let dir = project(&[("main", "\"main\"", main), ("signs", "\"board\"", signs)]);
    assert_eq!(prints(&dir, &["run"]), "To Lima\n");
    assert_eq!(text(&dir, "src/main.aivl"), main);
    // Nothing is missing, so `prints` finds no notice.
    let built = prints(&dir, &["build"]);
    for (file, name) in [("src/main.aivl", "both"), ("src/signs.aivl", "label")] {
        let line = format!("Corrected {file} · 1 line · header of {name}\n");
        assert!(built.contains(&line), "{built}");
    }
    let left = main.replace("both!Clock,Print town", "both!Clock town");
    assert_eq!(text(&dir, "src/main.aivl"), left);
    let left = signs.replace("label!Trace town", "label town");
    assert_eq!(text(&dir, "src/signs.aivl"), left);
    assert!(!prints(&dir, &["build"]).contains("Corrected"));

    // A store has its own name in an effect.
    let source = "main!Read<pages> = \"7\" |> pages.key seek show\nseek!Read<pages>,Write<pages> key = pages.get(key)\nshow!Read<pages> found = case found\n  Ok(text) -> text\n  Error(Nil) -> \"nothing\"\n";
    let dir = alone(source);
    grant(&dir, "\"aiv/store/pages\"", "\"Read<pages>\"");
    let built = prints(&dir, &["build"]);
    assert!(
        built.contains("· 2 lines · headers of seek, show\n"),
        "{built}"
    );
    let left = source
        .replace("seek!Read<pages>,Write<pages> key", "seek!Read<pages> key")
        .replace("show!Read<pages> found", "show found");
    assert_eq!(text(&dir, "src/main.aivl"), left);

    let source = "main!Print = \"Lima\" |> label print\nlabel!Trace town = ?\n";
    let dir = alone(source);
    for command in ["check", "build"] {
        assert!(refusal(&dir, command).starts_with("P011 · One hole is left."));
    }
    assert_eq!(text(&dir, "src/main.aivl"), source);
}

/// The build writes one place for the effects, and every tool that reads a header finds the
/// parameters behind them, whatever place the author chose.
#[test]
fn every_tool_reads_the_same_header_wherever_its_effects_stand() {
    const TYPES: &str = "Item(id String, size Int)\nStage = Open | Shut\n";
    const RIGHT: &str = "main!Print,Trace = say(Item(id: \"a\", size: 1))\nsay!Print,Trace item = item, \"To \", Open |> label print\nlabel!Trace item Item start stage = case stage\n  Open -> trace(start <> item.id)\n  Shut -> start\n";
    let with = |say: &str, label: &str| {
        let main = RIGHT.replace("say!Print,Trace item", say);
        let main = main.replace("label!Trace item Item start stage", label);
        let dir = project(&[("main", "\"main\", \"say\"", &main), ("domain", "", TYPES)]);
        let manifest = "entry = \"main\"\n[modules.main]\nexports = [\"main\", \"say\"]\nimports = [\"aiv/console\", \"aiv/observe\", \"domain\"]\ncalls = [\"any\"]\ngrants = [\"Print\", \"Trace\"]\n[modules.domain]\nexports = []\n";
        write(&dir, "aiv.toml", manifest);
        dir
    };
    let right = with("say!Print,Trace item", "label!Trace item Item start stage");
    let label = "main.label(item Item,start String,stage Stage)->String!Trace\n";
    let shown = [
        (vec!["describe", "--signature", "main.label"], label),
        (
            vec!["describe", "--signature", "main.say"],
            "main.say(item Item)->String!Print,Trace\n",
        ),
        (
            vec!["discover", "main.say", "--name", "label"],
            "label(Item,String,Stage)->String!Trace\n",
        ),
        (
            vec!["teach", "main.say"],
            "say item Item->String!Print,Trace\n",
        ),
        (
            vec!["context", "main"],
            "main.label  fn(Item, String, Stage) -> String ! {Trace}\n",
        ),
        (vec!["describe", "main.label"], "Calls trace\n"),
        (
            vec!["skeleton", "main.label", "--case", "stage"],
            "label!Trace item Item start stage = case stage\n  Open -> ?\n  Shut -> ?\n",
        ),
        (vec!["focus", "main.say"], "say!Print,Trace item"),
        (vec!["inspect"], "label ! {Trace}\n"),
    ];
    for (say, label) in [
        ("say item!Print,Trace", "label item Item start stage!Trace"),
        (
            "say item !Trace,Print,Print",
            "label item Item!Trace start stage",
        ),
        (
            "say !Trace, Print item",
            "label item!Trace Item start stage",
        ),
        ("say!Trace item!Print", "label !Trace item Item start stage"),
    ] {
        let dir = with(say, label);
        let source = text(&dir, "src/main.aivl");
        for (args, wanted) in &shown {
            let read = prints(&right, args);
            assert!(read.contains(wanted), "{args:?} {read}");
            assert_eq!(prints(&dir, args), read, "{say}");
        }
        assert_eq!(noticed(&dir, &["run"]), noticed(&right, &["run"]));
        // The record of this check has the same functions as the one of the next.
        prints(&dir, &["check"]);
        assert_eq!(text(&dir, "src/main.aivl"), source, "only build writes");
        let built = prints(&dir, &["build"]);
        assert!(
            built.starts_with("Corrected src/main.aivl · 2 lines\n  2 lines in src/main.aivl · Effects stand right after the name, as in say!Print text.\n"),
            "{built}"
        );
        assert_eq!(text(&dir, "src/main.aivl"), RIGHT);
        prints(&dir, &["check"]);
        assert!(!prints(&dir, &["build"]).contains("Corrected"));
    }

    // A header that names a new effect answers the question of the Kit before it is asked.
    let [before, after] = chain();
    for (one, other) in [(" t!Trace = ", "!Trace t = "), (" t = ", " t = ")] {
        let answer = |header: &str| {
            let main = after.replace(" t = ", header);
            asks(&edited(&[before.clone(), main]))
        };
        assert_eq!(answer(one), answer(other));
        assert_eq!(answer(one).is_empty(), one.contains('!'));
    }
}

/// Each reason has its own line, also if one module has several.
#[test]
fn the_build_says_why_it_rewrote_each_header_and_each_call() {
    let source = "Item(id String, size: Int)\nmain!Print = say!Print(\"a\")\nsay name!Print = Item(id: name, size: 1) |> line print\nline(item: Item) = item.id\n";
    let dir = alone(source);
    let built = prints(&dir, &["build"]);
    for line in [
        "  1 line in src/main.aivl · A type follows its name after a space.\n    - Item(id String, size: Int)\n",
        "  1 line in src/main.aivl · Only the header of a function names its effects.\n    - main!Print = say!Print(\"a\")\n    + main!Print = say(\"a\")\n",
        "  1 line in src/main.aivl · Effects stand right after the name, as in say!Print text.\n    - say name!Print = ",
        "  1 line in src/main.aivl · Parameters follow the name, separated by spaces.\n    - line(item: Item) = item.id\n    + line item Item = item.id\n",
    ] {
        assert!(built.contains(line), "{line}\n{built}");
    }
}

/// Other imports and grants for the module main.
fn grant(dir: &TempDir, imports: &str, grants: &str) {
    let manifest = format!(
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\", {imports}]\ngrants = [\"Print\", {grants}]\n"
    );
    write(dir, "aiv.toml", &manifest);
}

fn traced(main: &str) -> TempDir {
    let dir = alone(main);
    grant(&dir, "\"aiv/observe\"", "\"Trace\"");
    dir
}

/// What an accepted program prints on each output.
fn noticed(dir: &TempDir, args: &[&str]) -> [String; 2] {
    let out = kit(dir.path(), args);
    assert!(out.status.success(), "{args:?} {out:?}");
    [out.stdout, out.stderr].map(|text| String::from_utf8(text).unwrap())
}

const CHAIN: &str = "a t = b(t)\nb t = c(t)\nc t = d(t)\nd t = trace(t)\n";
const ASKED: &str = "E208 · main.d has the effect Trace (main.d → trace), and at the last check it did not. So main.c, main.b, main.a have it too, and the exported main.main performs it. Is this intended? If it is, do nothing: aivk build writes it in the headers. You can also write it there yourself. If it is not intended, remove the call main.d → trace.\n";

/// The project with the chain, before and after the edit of its last function.
fn chain() -> [String; 2] {
    let after = format!("main!Print,Trace = \"x\" |> a print\n{CHAIN}");
    [after.replace("trace(t)", "t <> \"\""), after]
}

/// A project that the Kit accepted and that its author then edited.
fn edited([before, after]: &[String; 2]) -> TempDir {
    let dir = traced(before);
    prints(&dir, &["check"]);
    write(&dir, "src/main.aivl", after);
    dir
}

/// What the next check asks.
fn asks(dir: &TempDir) -> String {
    noticed(dir, &["check"])[1].clone()
}

#[test]
fn the_kit_asks_once_about_an_effect_that_an_edit_gave_to_a_function() {
    let versions = chain();
    for command in ["check", "run", "build"] {
        let dir = edited(&versions);
        assert_eq!(noticed(&dir, &[command])[1], ASKED, "{command}");
        for next in ["check", "run", "build"] {
            prints(&dir, &[next]);
        }
    }
    let dir = edited(&versions);
    let [out, err] = noticed(&dir, &["check", "--json"]);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((&report["ok"], err.as_str()), (&json!(true), ""));
    let message = ASKED.trim_end().trim_start_matches("E208 · ");
    assert_eq!(
        report["notices"],
        json!([{"code":"E208","function":"main.d",
            "effects":[{"effect":"Trace","path":["main.d","trace"]}],
            "inherited_by":["main.c","main.b","main.a"],"exported":["main.main"],"message":message}])
    );
    let report: Value = serde_json::from_str(&prints(&dir, &["check", "--json"])).unwrap();
    assert_eq!(report.get("notices"), None);
    assert_eq!(text(&dir, "src/main.aivl"), versions[1]);

    // The question is over, and the build still writes what the headers lack.
    let built = prints(&dir, &["build"]);
    assert!(
        built.starts_with("Corrected src/main.aivl · 4 lines · headers of a, b, c, d\n"),
        "{built}"
    );
    let exact = versions[1].replace(" t = ", "!Trace t = ");
    assert_eq!(text(&dir, "src/main.aivl"), exact);
    assert!(!prints(&dir, &["build"]).contains("Corrected"));
    assert_eq!(prints(&dir, &["run"]), "x\n");
}

#[test]
fn a_function_that_the_record_does_not_have_gets_no_question() {
    let [before, after] = chain();
    // No record, so nobody knows what is new.
    assert_eq!(asks(&traced(&after)), "");
    // A new function, and one with a new name.
    let main = "main!Print,Trace = print(\"x\")\n".to_owned();
    let new = "main!Print,Trace = print(d(\"x\"))\nd t = trace(t)\n".to_owned();
    assert_eq!(asks(&edited(&[main, new.clone()])), "");
    let old = new
        .replace("trace(t)", "t")
        .replace("d(", "e(")
        .replace("\nd ", "\ne ");
    assert_eq!(asks(&edited(&[old, new])), "");
    // An old function that calls a new one gained the effect. The new one is on the path.
    let through = after.replace("trace(t)", "n(t)") + "n t = trace(t)\n";
    let err = asks(&edited(&[before, through]));
    assert!(
        err.starts_with("E208 · main.d has the effect Trace (main.d → main.n → trace), and at the last check it did not. So main.c, main.b, main.a have it too,"),
        "{err}"
    );
    assert!(err.ends_with("remove the call main.d → main.n.\n"), "{err}");
}

#[test]
fn a_record_that_the_kit_cannot_use_costs_a_question_and_nothing_else() {
    let versions = chain();
    let record = "build/.checked";
    let good = {
        let dir = edited(&versions);
        fs::read(dir.path().join(record)).unwrap()
    };
    let mut flipped = good.clone();
    flipped[40] ^= 1;
    for bytes in [&flipped[..], &good[..50], b"", b"text"] {
        let dir = edited(&versions);
        fs::write(dir.path().join(record), bytes).unwrap();
        assert_eq!(asks(&dir), "");
        // The next record is a good one again.
        write(&dir, "src/main.aivl", &versions[0]);
        assert_eq!(asks(&dir), "");
        write(&dir, "src/main.aivl", &versions[1]);
        assert_eq!(asks(&dir), ASKED);
    }
    let dir = edited(&versions);
    fs::remove_dir_all(dir.path().join("build")).unwrap();
    assert_eq!(asks(&dir), "");
    // A directory in its place, and a file in the place of the folder.
    let dir = traced(&versions[1]);
    fs::create_dir_all(dir.path().join(record).join("x")).unwrap();
    assert_eq!(asks(&dir), "");
    let dir = traced(&versions[1]);
    write(&dir, "build", "");
    assert_eq!(asks(&dir), "");
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_stops_no_command() {
    use std::os::unix::fs::PermissionsExt;
    let versions = chain();
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let dir = traced(&versions[1]);
    mode(dir.path(), 0o555);
    let said = asks(&dir);
    mode(dir.path(), 0o755);
    assert_eq!(said, "");
    // The old record stays, so the question comes back.
    let dir = edited(&versions);
    let build = dir.path().join("build");
    mode(&build, 0o555);
    let said = [asks(&dir), asks(&dir)];
    mode(&build, 0o755);
    assert_eq!(said, [ASKED, ASKED]);
    // Nothing goes through a link.
    let (dir, other) = (traced(&versions[1]), tempfile::tempdir().unwrap());
    std::os::unix::fs::symlink(other.path(), dir.path().join("build")).unwrap();
    assert_eq!(asks(&dir), "");
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
}

#[test]
fn a_refused_check_keeps_the_record() {
    let [before, after] = chain().map(|text| text.replace("main!Print,Trace", "main!Print"));
    let dir = edited(&[before, after]);
    assert!(refusal(&dir, "check").starts_with("E201 · Trace exceeds the contract of main.main"));
    write(&dir, "src/main.aivl", "main = ");
    refusal(&dir, "check");
    write(&dir, "src/main.aivl", &chain()[1]);
    assert_eq!(asks(&dir), ASKED);
}

#[test]
fn an_inherited_effect_stops_once_at_the_exported_function_that_does_not_name_it() {
    let dir = traced(&format!("main!Print = \"x\" |> a print\n{CHAIN}"));
    for command in ["check", "run", "build"] {
        let refused = refusal(&dir, command);
        let whole = "E201 · Trace exceeds the contract of main.main (main.main → main.a → main.b → main.c → main.d → trace).\n";
        assert!(refused.starts_with(whole), "{refused}");
        assert_eq!(refused.matches("E2").count(), 1, "{refused}");
    }
    // A module without the grant, and an exported name without parameters.
    let source = format!("main!Print,Trace = \"x\" |> a print\n{CHAIN}");
    let dir = traced(&source);
    projects::fill(dir.path(), "modules/main", &["grants-=Trace"]);
    let refused = refusal(&dir, "check");
    let start = "E301 · main.d uses trace, and the contract of main does not grant Trace.";
    assert!(refused.starts_with(start), "{refused}");
    let sign = |title: &str| {
        let main = "main!Print = print(sign.title)\n";
        project(&[("main", "\"main\"", main), ("sign", "\"title\"", title)])
    };
    assert_eq!(prints(&sign("title = \"Board\"\n"), &["run"]), "Board\n");
    let refused = refusal(&sign("title = say(\"Board\")\nsay t = print(t)\n"), "check");
    let path = "E201 · Print exceeds the contract of sign.title (sign.title → sign.say → print).";
    assert!(refused.starts_with(path), "{refused}");
    let dir = sign("title!Print = \"Board\"\n");
    assert!(prints(&dir, &["build"]).starts_with("Corrected src/main.aivl · 1 line\n"));
    assert_eq!(
        text(&dir, "src/main.aivl"),
        "main!Print = print(sign.title())\n"
    );
}

#[test]
fn a_question_stands_at_the_function_nearest_to_the_operation() {
    let says = |before: &str, after: &str| {
        let main = "main!Print,Trace = \"x\" |> b print\n";
        asks(&edited(
            &[before, after].map(|rows| format!("{main}{rows}")),
        ))
    };
    // The author named the effect in d, so the question is about c.
    let err = says(
        "b t = c(t)\nc t = d(t)\nd t = t\n",
        "b t = c(t)\nc t = d(t)\nd!Trace t = trace(t)\n",
    );
    assert!(
        err.starts_with("E208 · main.c has the effect Trace (main.c → main.d → trace), and at the last check it did not. So main.b has it too, and the exported main.main performs it."),
        "{err}"
    );
    assert!(err.ends_with("remove the call main.c → main.d.\n"), "{err}");
    // Around a cycle, one edit is one question.
    let cycle = "b t =\n  t == \"\" -> c(t)\n  _ -> d(t)\nc t = b(t)\nd t = t\n";
    let err = says(cycle, &cycle.replace("d t = t", "d t = trace(t)"));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(
        err.contains(" So main.b, main.c have it too, and the exported"),
        "{err}"
    );
    // A function that had the effect before is not in the list.
    let some = "b t = trace(t) |> c d\nc t = d(t)\nd t = t\n".replace("trace(t) |> c d", "e(c(t))");
    let some = some + "e t = trace(t)\n";
    let err = says(&some, &some.replace("d t = t", "d t = trace(t)"));
    assert!(
        err.contains(" So main.c has it too, and the exported"),
        "{err}"
    );
    // More functions than a line should name, and one that nothing calls.
    let callers = "bcefgh".chars().map(|name| format!("{name} t = d(t)\n"));
    let rows = callers.collect::<String>() + "d t = t\n";
    let err = says(&rows, &rows.replace("d t = t", "d t = trace(t)"));
    assert!(
        err.contains(" and 2 more have it too, and the exported"),
        "{err}"
    );
    let err = says("b t = t\nd t = t\n", "b t = t\nd t = trace(t)\n");
    assert!(
        err.contains("at the last check it did not. Is this intended?"),
        "{err}"
    );
}

#[test]
fn two_effects_of_one_function_are_one_question() {
    let main = "main!Print,Read,Write = \"7\" |> arrive show print\nshow found = case found\n  Ok(text) -> text\n  Error(Nil) -> \"nothing\"\n";
    let says = |rows: &str| {
        let dir = alone(&format!("{main}arrive id = Ok(id)\n"));
        grant(&dir, "\"aiv/store\"", "\"Read\", \"Write\"");
        prints(&dir, &["check"]);
        write(&dir, "src/main.aivl", &format!("{main}{rows}"));
        asks(&dir)
    };
    let body = "id =\n  _ = store.put(id, \"Map\")\n  store.get(id)\n";
    assert_eq!(
        says(&format!("arrive {body}")),
        "E208 · main.arrive has the effects Read (main.arrive → aiv/store.get) and Write (main.arrive → aiv/store.put), and at the last check it had none of them. So the exported main.main performs them. Is this intended? If it is, do nothing: aivk build writes them in the headers. You can also write them there yourself. If it is not intended, remove the calls main.arrive → aiv/store.get and main.arrive → aiv/store.put.\n"
    );
    let err = says(&format!("arrive id = visit(id)\nvisit {body}"));
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(
        err.ends_with("remove the call main.arrive → main.visit.\n"),
        "{err}"
    );
}

#[test]
fn a_name_without_parameters_that_gets_an_effect_gets_parentheses_too() {
    let mark = "mark = trace(\"x\")\n";
    let dir = traced(&format!("main!Print,Trace = print(mark)\n{mark}"));
    let out = prints(&dir, &["build"]);
    assert!(
        out.starts_with("Corrected src/main.aivl · 2 lines · header of mark\n"),
        "{out}"
    );
    assert_eq!(
        text(&dir, "src/main.aivl"),
        "main!Print,Trace = print(mark())\nmark!Trace = trace(\"x\")\n"
    );
    assert_eq!(prints(&dir, &["run"]), "x\n");
    // No call fits in a template or in a guard, so the author names the result.
    let guard = "main!Print,Trace = pick(\"x\")\npick!Print,Trace s = case s\n  y if y == mark -> print(\"same\")\n  _ -> print(\"other\")\n";
    let template = "main!Print,Trace = print(f\"at $mark\")\n";
    for mark in [mark, "mark!Trace = trace(\"x\")\n"] {
        let refused = refusal(&traced(&format!("{template}{mark}")), "check");
        let why = "P007 · mark has effects, so each use needs (), and a template holds only names. Name the result in a row above, as in value = mark(), and write $value here.\n";
        assert!(refused.starts_with(why), "{refused}");
        assert!(refused.contains("src/main.aivl:1:32\n"), "{refused}");
        let refused = refusal(&traced(&format!("{guard}{mark}")), "check");
        let why = "Bind its result to a name above the case.";
        assert!(refused.starts_with("T001 · A guard compares"), "{refused}");
        assert!(refused.contains(why), "{refused}");
        assert!(refused.contains("src/main.aivl:3:13\n"), "{refused}");
    }
}

/// These two work on a program that does not check yet. The lexer cannot read its files as
/// they are.
#[test]
fn the_commands_for_an_unfinished_program_read_the_corrected_one() {
    let source = "main!Print = 'a' |> shown print;\nshown(s: String) = frame(s);\n";
    let dir = alone(source);
    assert_eq!(prints(&dir, &["skeleton", "main"]), "frame s = ?\n");
    let out = kit(dir.path(), &["repair"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let found = &report["diagnostics"][0];
    let place = (&found["code"], &found["line"], &found["column"]);
    assert_eq!(place, (&json!("T001"), &json!(2), &json!(20)), "{report}");
    assert_eq!(text(&dir, "src/main.aivl"), source);
}

#[test]
fn a_program_from_stdin_is_corrected_too() {
    let single = |args: &[&str], source: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(source.as_bytes()).unwrap();
        drop(input);
        let out = child.wait_with_output().unwrap();
        [out.stdout, out.stderr].map(|text| String::from_utf8(text).unwrap())
    };
    let source = "main!Print =\n  let a = \"x\"\n  print a\n";
    let [out, err] = single(&["single"], source);
    assert_eq!((out.as_str(), err.as_str()), ("x\n", ""));
    // The other refusals keep their order and their place.
    let [_, err] = single(
        &["single", "--check"],
        &source.replace("print a", "print zz"),
    );
    assert!(err.starts_with("T001 · zz does not exist."), "{err}");
    assert!(err.contains("<stdin>:3:9"), "{err}");
    // Without a folder there is no record, so there is no question.
    let helper = "main!Print = say(\"x\")\nsay t = print(t)\n";
    assert_eq!(single(&["single"], helper), ["x\n", ""]);
    let traced = source.replace("!Print", "!Trace,Print");
    let [_, err] = single(&["single", "--check"], &traced);
    assert!(
        err.starts_with("E301 · Single input allows only Print."),
        "{err}"
    );
}

/// What a program prints before and after the build that writes its corrections.
#[track_caller]
fn both(dir: &TempDir, expected: &str) {
    assert_eq!(noticed(dir, &["run"])[0], expected);
    noticed(dir, &["build"]);
    assert_eq!(noticed(dir, &["run"])[0], expected);
}

#[test]
fn a_correction_keeps_the_branch_and_the_order_of_the_author() {
    let cases = [
        // The else belongs to the nearest if.
        (
            "main!Print = print(f(7, 1))\nf n m = if n > 5 then if m > 2 then \"a\" else \"b\" else \"c\"\n",
            "b\n",
        ),
        (
            "main!Print = print(f(4))\nf n =\n  if n > 5 { return \"big\" } else if n > 3 { return \"mid\" }\n  return \"small\"\n",
            "mid\n",
        ),
        // not denies the whole comparison and only one side of and.
        (
            "main!Print = print(f(False, False))\nf a b =\n  not a and b -> \"T\"\n  _ -> \"F\"\n",
            "F\n",
        ),
        // Inputs run from left to right.
        (
            "main!Print = print(pair(a(), wrap(b())))\npair x y = x <> y\nwrap x = \"(\" <> x <> \")\"\na!Print = print(\"a\")\nb!Print = print(\"b\")\n",
            "a\nb\na(b)\n",
        ),
        ("main!Print = print(0xff)\n", "255\n"),
    ];
    for (source, expected) in cases {
        both(&alone(source), expected);
    }
}

/// `${seat}s` is the value of seat and an s, and never the value of seats.
#[test]
fn a_template_with_braces_never_shows_another_name() {
    let line = |header: &str, text: &str, rest: &str| {
        format!("main!Print = \"seat\", \"all\" |> line print\nline {header} = {text}\n{rest}")
    };
    for (header, before, after, rest, printed) in [
        (
            "seat seats",
            r#"f"${seat}s: ${seats}""#,
            r#"f"$seat" <> f"s: $seats""#,
            "",
            "seats: all\n",
        ),
        (
            "seat _",
            r#"f"${seat}s left""#,
            r#"f"$seat" <> "s left""#,
            "seats = \"other\"\n",
            "seats left\n",
        ),
        (
            "n n0",
            r#"f"${n}0${n0}""#,
            r#"f"$n" <> f"0$n0""#,
            "",
            "seat0all\n",
        ),
        ("n _", r#"f"${n}:d""#, r#"f"$n" <> ":d""#, "", "seat:d\n"),
        (
            "n _",
            r#"f"${n}.txt""#,
            r#"f"$n" <> ".txt""#,
            "",
            "seat.txt\n",
        ),
        (
            "n m",
            r#"f"${n}: ${m}!""#,
            r#"f"$n: $m!""#,
            "",
            "seat: all!\n",
        ),
        // A value of the module is a name too, and \u{a} is a character.
        (
            "n _",
            r#"f"\u{a}${a}s $n""#,
            r#"f"\u{a}$a" <> f"s $n""#,
            "a = \"x\"\n",
            "\nxs seat\n",
        ),
    ] {
        let dir = alone(&line(header, before, rest));
        both(&dir, printed);
        assert_eq!(text(&dir, "src/main.aivl"), line(header, after, rest));
    }
    // No operator can stand in a stage or in the guard of a pattern.
    let place = r#"P003 · What follows ${seat} would belong to that name here. Join them in a row above, as in text = f"$seat" <> "s", and use text here."#;
    let dollar = "P003 · A template names a value as $seat. Two dollars write one";
    for (text, says) in [
        (r#""a" |> f"$0 ${seat}s""#, place),
        (
            "case seat\n  a if a == f\"${seat}s\" -> a\n  _ -> \"\"",
            place,
        ),
        (r#"f"$${seat}""#, dollar),
    ] {
        let said = refusal(&alone(&line("seat _", text, "")), "check");
        assert!(said.starts_with(says), "{text}\n{said}");
    }
}

/// In Python these divide, whatever the names after the sign are.
#[test]
fn a_division_of_another_language_is_no_comment() {
    let source = "main!Print = 24 |> share show print\nshare total = total // price.each\nshow n = f\"$n:d\"\n";
    let dir = project(&[
        ("main", "\"main\"", source),
        ("price", "\"each\"", "each = 8\n"),
    ]);
    let said = "P007 · // starts a comment, and Aiv has none.";
    assert!(refusal(&dir, "run").starts_with(said));
    refusal(&dir, "build");
    assert_eq!(text(&dir, "src/main.aivl"), source);
    let share = |rest: &str| {
        format!(
            "main!Print = 24 |> share show print\nshare n =\n  m = n {rest}\n  m\nshow n = f\"$n:d\"\n"
        )
    };
    for division in [
        "// cuont",
        "// list.length(xs)",
        "// (a + b)",
        "// 2 if n > 0 else 1",
        "// size and ready",
        "// -2",
    ] {
        let said_here = refusal(&alone(&share(division)), "check");
        assert!(said_here.starts_with(said), "{division}\n{said_here}");
    }
    for comment in ["// half of it", "// half.", "// price: each", "// ---"] {
        let dir = alone(&share(comment));
        both(&dir, "24\n");
        assert_eq!(
            text(&dir, "src/main.aivl"),
            share("").replace("n \n", "n\n")
        );
    }
}

/// Each value has the name of its field, so the order says nothing.
#[test]
fn fields_with_their_names_can_stand_in_any_order() {
    let types = "Pair(a String, b String)\nTrio(a String, b String, c Pair)\n";
    let make = |value: &str| {
        format!(
            "{types}main!Print = \"1\", \"2\" |> make show print\nmake b a = {value}\nshow x = {SHOW}\n"
        )
    };
    const SHOW: &str = "case x\n  Trio(a, b, c: Pair(a: d, b: e)) -> a <> b <> d <> e";
    for (before, after) in [
        (
            "Trio(c: Pair(b: b, a: a), b: b, a: a)",
            "Trio(a, b, c: Pair(a, b))",
        ),
        (
            "Trio(b: b, a, c: Pair(a, b: b))",
            "Trio(a, b, c: Pair(a, b))",
        ),
        (
            "Trio(b: b, c: Pair(a: b, b: a), a: a)",
            "Trio(a, b, c: Pair(a: b, b: a))",
        ),
    ] {
        let dir = alone(&make(before));
        both(
            &dir,
            if after.contains("a: b") {
                "2112\n"
            } else {
                "2121\n"
            },
        );
        assert_eq!(text(&dir, "src/main.aivl"), make(after));
    }
}

/// What a stage receives has no name, so a field of it stays a call.
#[test]
fn a_stage_can_read_a_field_of_json() {
    let nested = "main!Print = print(show(json.integer(json.get(json.obj([#(\"b\", json.num(1))]), \"b\"), 9)))\nshow n = f\"$n:d\"\n";
    let dir = alone(nested);
    both(&dir, "1\n");
    let chain = "main!Print = [#(\"b\", json.num(1))] |> json.obj json.get(\"b\") json.integer(9) show print\n";
    assert!(text(&dir, "src/main.aivl").starts_with(chain));
}

/// The braces can be text or the value of seats, also if seats is no parameter.
#[test]
fn braces_around_a_value_of_the_module_are_a_question_too() {
    let row = |name: &str| {
        format!("main!Print = \"9\" |> line print\nline n = f\"{{{name}}} of $n\"\nseats = \"3\"\n")
    };
    assert!(refusal(&alone(&row("n")), "check").starts_with("P003 · A template names a value"));
    assert!(refusal(&alone(&row("seats")), "check").starts_with("P003 · A template names a value"));
}

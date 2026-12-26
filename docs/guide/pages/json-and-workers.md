# JSON and workers

In this guide we write a program that receives data as JSON and answers with JSON.

## A worker

Until now `main` printed a string. If `main` takes one parameter and returns a JSON value, the program becomes a *worker*. It reads one JSON value from each line of its input and writes one line for each answer.

A worker does not print, so it needs no grants at all:

```forms
aivk form modules/main exports=main imports=aiv/json
```

```aiv
main order =
  seats = order@seats(0)
  seats >= 1 && seats <= 8 -> #{ok: True, seats: seats}
  _ -> #{ok: False, error: "Choose between 1 and 8 seats"}
```

```input
{"seats": 4}
{"seats": 20}
{"seats": "4"}
{}
```

```output
{"ok":true,"seats":4}
{"error":"Choose between 1 and 8 seats","ok":false}
{"error":"Choose between 1 and 8 seats","ok":false}
{"error":"Choose between 1 and 8 seats","ok":false}
```

Run it with `bin/aivk run PROJECT < orders.jsonl`. Let's look at the two new things in it.

## Reading a field

`order@seats(0)` reads the field `seats` of the JSON value `order`. The `0` is the value we want if the field is missing or is not an integer. It also tells Aiv which type the field should have.

Look at the third request. It has the string `"4"` and not the number `4`, so we get `0`. Aiv never converts one into the other.

The value in parentheses can be a number, a string, `True` or `False`. Without parentheses we get the JSON value as it is, and we can go on to a field inside it:

```aiv
main order = #{town: order@trip@town("unknown"), extras: order@extras}
```

```input
{"trip": {"town": "Lima"}, "extras": ["meal", "wifi"]}
{"trip": "Lima"}
```

```output
{"extras":["meal","wifi"],"town":"Lima"}
{"extras":null,"town":"unknown"}
```

Nothing fails when a field is missing. With a default we get the default, and without one we get `null`.

## Writing an object

`#{...}` builds an object. A field has a name, a colon and a value, and the value can be a string, a number, a `Bool` or another JSON value. If a name is not an ordinary word, put it in quotes:

```aiv
main order = #{town: order@town(""), "seat-count": 2, trip: #{open: True}}
```

```input
{"town": "Lima"}
```

```output
{"seat-count":2,"town":"Lima","trip":{"open":true}}
```

The fields of an object have no order in JSON. As you see here, the answer can list them in a different order from the one you wrote.

## Lists

`json.items` turns a JSON list into an Aiv list, and then we can go through it as we know:

```aiv
main order = order@prices |> json.items sum(0) answer
sum prices total = case prices
  [] -> total
  [price, ..rest] -> sum(rest, total + json.integer(price, 0))
answer total Int = #{total: total}
```

```input
{"prices": [12, 7, 30]}
{"prices": []}
{"prices": "free"}
```

```output
{"total":49}
{"total":0}
{"total":0}
```

The last request has a string where we expected a list. `json.items` gives an empty list for anything that is not one. That is convenient, and it can also hide a mistake. If the difference matters, ask first with `json.kind`:

```aiv
main order =
  json.kind(order@prices) == "array" -> #{ok: True, count: json.size(order@prices)}
  _ -> #{ok: False, error: "prices has to be a list"}
```

```input
{"prices": [12, 7, 30]}
{"prices": "free"}
```

```output
{"count":3,"ok":true}
{"error":"prices has to be a list","ok":false}
```

The page on [aiv/json](aiv-json.md) describes every function.

## Input that is not JSON

A line that is not valid JSON gets an empty line as its answer, and the worker goes on with the next one:

```aiv
main order = #{seats: order@seats(0)}
```

```input
{"seats": 1}
{"seats": 2
{"seats": 3}
```

```output
{"seats":1}

{"seats":3}
```

So the answers always line up with the requests. A line also gets an empty answer if it has more than 1 MiB, an object with the same field twice, or an integer of more than 8192 bits, which is about 2466 digits. A line can also be valid JSON and not be an object, and reading a field of it gives the default.

If nobody reads the answers any more, the worker ends with the status 141 at the next one.

## Where to go next

You now know the language. From here you can go in four directions:

- The group **How a program runs** in the menu says what a built program does with each definition.
- The group **The Kit** explains the tools that an agent uses to write, repair and check a program.
- **Services on PostgreSQL** shows how to build a service that people use, with data that lasts.
- The tab **Modules** describes everything a program can call.

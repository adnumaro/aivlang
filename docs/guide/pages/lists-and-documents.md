# Related lists and documents

In this guide a project holds several lists whose items refer to each other, such as the columns of a board and its cards. We see two ways to store them: as one unit, or as documents that change independently.

## Lists that refer to each other

A board has columns, and each card is in one of them. The types are ordinary lists, and every item has an `id`:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_BOARD_KEY"

[postgres]
role = "aiv_board"
```

```forms
aivk form modules/board exports=main imports=aiv/tx,domain
aivk form modules/domain exports=none
```

```aiv domain
Board(title String, columns List(Column), cards List(Card))
Column(id String, name String)
Card(id String, column String, text String)
```

```aiv board
main next Board = next.title != ""
```

Each list gets a form of its own, with the name of the list:

```run
cd shop
aivk form access/board title=member columns=member cards=member | sed -n '1p'
aivk form web/boards list=true
aivk form collections/columns limit=8 write=editor
aivk form collections/cards limit=64 write=editor refs="column columns"
cd ..
```

```output
access/board · 11 of 11 filled.
web/boards · 6 of 6 filled.
collections/columns · 6 of 6 filled.
collections/cards · 6 of 6 filled.
```

`refs` says that the field `column` of a card names an item of `columns`. The service checks that on every change. `limit` is the largest number of items, and `write` says who may change them.

## Changing several things at once

With `aivk dev shop` running, the owner creates an empty board. Then an editor adds a card and its column in a single request:

```live
curl -q --config $owner -X PUT $url --data '{"id": "init", "version": 0, "value": {"title": "Trip", "columns": [], "cards": []}}'
curl -q --config $editor $url/changes --data '{"id": "start", "version": 1, "changes": [
  {"collection": "cards", "put": {"id": "tickets", "column": "todo", "text": "Buy tickets"}},
  {"collection": "columns", "put": {"id": "todo", "name": "To do"}}]}'
```

```output
{"commit":true,"id":"init","key":"demo","version":1}
{"commit":true,"id":"start","key":"demo","version":2}
```

Either all the changes are stored or none is. The order does not matter, so the card can come before its column. What counts is the board at the end.

If we remove the column now, the card would point to nothing. The service refuses:

```live
curl -q --config $editor $url/changes --data '{"id": "clean", "version": 2, "changes": [{"collection": "columns", "remove": "todo"}]}'
```

```output
{"error":"denied"}
```

Each list has an address, which can filter by a reference. Another one tells what refers to an item:

```live
curl -q --config $member "$url/cards?column=todo"
curl -q --config $member $url/columns/todo/references
```

```output
{"items":[{"column":"todo","id":"tickets","text":"Buy tickets"}],"key":"demo","next":null,"version":2}
{"items":[{"collection":"cards","field":"column","id":"tickets"}],"key":"demo","next":null,"version":2}
```

The whole board is one record with one version. It is simple, and every change sees all of it. But two people who change different columns at the same moment get in each other's way, and each change stores the whole board again.

The number of the version goes up with every change and is the same for everybody. So somebody who reads only the title of a board notices that something in the cards has changed. In other services [each reader has a number of their own](access-and-roles.md#the-number-of-a-version).

## Documents with a version of their own

`document=true` gives each item of a list a version of its own. Here each column becomes a document, together with its cards. We also say with `rooms=true` that people work on them together. The rest of the project is as before:

```toml
[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_BOARD_KEY"

[postgres]
role = "aiv_board"
```

```forms
aivk form modules/board exports=main imports=aiv/tx,domain
aivk form modules/domain exports=none
```

```aiv domain
Board(title String, columns List(Column), cards List(Card))
Column(id String, name String)
Card(id String, column String, text String)
```

```aiv board
main next Board = next.title != ""
```

```run
cd shop
aivk form access/board title=member columns=member cards=member | sed -n '1p'
aivk form web/boards list=true
aivk form collections/columns limit=8 write=editor document=true rooms=true
aivk form collections/cards limit=64 write=editor refs="column columns"
cd ..
```

```output
access/board · 11 of 11 filled.
web/boards · 6 of 6 filled.
collections/columns · 6 of 6 filled.
collections/cards · 6 of 6 filled.
```

The program is the same. `main` now receives the title of the board and one column with its cards, instead of the whole board. So its rule has to make sense for each document alone.

The owner creates the board without any list, and an editor creates two columns:

```live
curl -q --config $owner -X PUT $url --data '{"id": "init", "version": 0, "value": {"title": "Trip"}}'
curl -q --config $editor $url/columns/todo/changes --data '{"id": "new", "version": 0, "changes": [
  {"collection": "columns", "put": {"id": "todo", "name": "To do"}},
  {"collection": "cards", "put": {"id": "tickets", "column": "todo", "text": "Buy tickets"}}]}'
curl -q --config $editor $url/columns/done/changes --data '{"id": "new", "version": 0, "changes": [
  {"collection": "columns", "put": {"id": "done", "name": "Done"}}]}'
```

```output
{"commit":true,"id":"init","key":"demo","version":1}
{"commit":true,"id":"new","key":"demo","version":1}
{"commit":true,"id":"new","key":"demo","version":1}
```

Now we change a card. Only the version of its column goes up:

```live
curl -q --config $editor $url/columns/todo/changes --data '{"id": "edit", "version": 1, "changes": [
  {"collection": "cards", "edit": "tickets", "set": {"text": "Buy three tickets"}}]}'
curl -q --config $member $url/columns
```

```output
{"commit":true,"id":"edit","key":"demo","version":2}
{"items":[{"id":"done","version":1},{"id":"todo","version":2}],"next":null}
```

## Two people in the same document

`collaborate` allows a change to name only the fields that it touches, as we did with `set`. Two people can then edit different fields of one card, even if one of them has not seen the change of the other. If both change the same field, the second one is told:

```live
curl -q --config $owner $url/columns/todo/changes --data '{"id": "rename", "version": 2, "changes": [
  {"collection": "columns", "edit": "todo", "set": {"name": "Next"}}]}'
curl -q --config $editor $url/columns/todo/changes --data '{"id": "rename", "version": 2, "changes": [
  {"collection": "columns", "edit": "todo", "set": {"name": "Later"}}]}'
```

```output
{"commit":true,"id":"rename","key":"demo","version":3}
{"error":"conflict","version":3}
```

The answer has the current version, so the program of the editor can read it and ask what to do.

Each document also has a room. A client that listens to `$url/columns/todo/events` hears about each new version, and learns who else is there and where their cursor is. One token can have eight of these connections open. If a client opens one more with it, the service closes the oldest.

## Which one to choose

| | One record | Documents |
|---|---|---|
| A change can touch | anything in the project | one document |
| The rule sees | the whole project | one document |
| Two people in different parts | the second one can be refused, and has to try again with the new version | do not affect each other |
| A reference to another part | is checked | is checked, to a whole document |

Start with one record if the project is small. `aivk repartition` can divide it later. That needs a pause of the service.

Neither way has search, or queries over all the projects.

@checks tools/cli/tests/related.rs, tools/cli/tests/documents.rs, tools/cli/tests/access_postgres/documents.rs

# Mapping JSON documents to SQLite rows

An optional `infra/maps.toml` gives Aiv Kit one ordered declaration for import and export. The same field can have different names in JSON, in storage and in a supplied read projection. `aivk check` checks the declaration against `infra/storage.toml`. A successful `aivk build` writes `build/aiv_infra/maps.py`. The host puts the Kit runtime on its Python path and chooses when to call the adapter.

## Example

A card has a title, an optional note and an ordered array of entries. The host supplies the owner from a trusted source. Declare the tables in `infra/storage.toml`.

```toml
[[table]]
name = "cards"
primary = "id"
columns = ["String id title owner", "String? note", "Int pinned"]

[[table]]
name = "entries"
primary = "id"
columns = ["Int id ordinal", "String card_id label", "Float weight"]
references.card_id = { to = "cards.id" }
```

Define the wire order and the child relationship in `infra/maps.toml`.

```toml
[cards]
args = "owner"
fields = "id text.title=title text.note?=note pinned?:Bool rows[]=entries"

[entries]
parent = "card_id"
position = "ordinal"
fields = "label weight"
```

Use a connection with the generated schema and an open transaction.

```python
from build.aiv_infra import maps

doc = {"id": "a", "text": {"title": "First"}, "rows": [{"label": "Start", "weight": 3.0}]}
maps.insert(db, "cards", doc, owner="local")
view = dict(id="a", title="First", note=None, pinned=0, rows=doc["rows"])
assert maps.project("cards", view) == doc
```

The insert binds `owner` to `local`, `note` to NULL and `pinned` to zero. The first entry gets `card_id = "a"` and `ordinal = 1`. The projection reads a supplied dictionary without querying the database. Undeclared read fields stay out of the result. Importing an extra field such as `owner` in the document fails.

## Field rules

- A section names a map. Its optional `table` selects a different storage table. The space-separated `fields` define object keys in order of first appearance. Dots create nested objects. Each scalar uses `key[:Type][=column][@read.path]`. The column defaults to the key. The read path defaults to the column. Use explicit columns for nested keys.
- `String`, `Float` and `Int` follow the column declaration. `Bool` uses an integer column with values zero and one. Binary data stays out of JSON. A nullable column still requires a key unless the key ends with `?`. A missing optional field binds NULL and a NULL value disappears on export. A required integer column mapped as `pinned?:Bool` uses false for absence and omits false on export. A group such as `point?.x=x point?.y=y` requires nullable columns. A null group binds both columns to NULL. An all-null group projects as null.
- `rows[]=entries` delegates each array element to a child map. Use `rows[]=entries@lines` when the supplied view calls the array `lines`. The child's `parent` column receives its owner's primary key. An optional `position` stores a one-based index. A scalar array uses a child with a single field such as `$=label`. Each child has one owner. A root can declare space-separated `args`. Any map may bind fixed required integer or string columns through declarations such as `set.kind = "topic"`.
- Map or bind each required column except an auto-generated integer primary key. Each column has one source. The generated insert uses SQL parameters for values. A failed child rolls back its record through a savepoint. The host owns the outer transaction, foreign key enforcement and authorization.

## Rejection and limits

Changing `text.title=title` to `text.title:Int=title` produces `I003` because `cards.title` stores a string. Removing the annotation restores type inference. Kit checks each child link against a declared foreign key in storage. A misspelled external read path or two swapped fields of the same type still require runtime checks and independent output comparisons.

The generated adapter stays in Kit. The public test in `tests/infra_maps.rs` exercises ordered projection, generated IDs, nested arrays, type errors and rollback. A change to key order, null handling or numeric representation can affect serialized bytes. Rebuild and replay historical examples before deploying a changed contract. Whether this reduces total delivery and maintenance cost remains open.

# Reading a page and its related rows

Use `infra/reads.toml` when a host needs a small vocabulary of read operations with ordered JSON output. Kit checks the names, keys, conversions and relation graph against `infra/storage.toml`. A successful `aivk build` emits `build/aiv_infra/reads.py`. The host supplies the database connection, transaction and authorized choice of view and filters.

For the notebook example in [Declaring SQLite tables](storage-contract.md), add this file.

```toml
[count]
summary = "books pages"

[read.books]
fields = "id name=title pages reminders"
filter = { id = "id", search = "like title", page = "has pages title" }
many.pages = "@pages.book position"
many.reminders = "reminders.book position :message"

[read.pages]
fields = "title body"

[read.contents]
table = "pages"
fields = "title notebook"
one.notebook = "books.id book title"
```

With the generated schema initialized and the Kit runtime on the Python import path, the host can use this code inside a read transaction.

```python
from build.aiv_infra import reads

total, rows = reads.query(db, "books", [("page", "Monday")], limit=10, count=True)
assert total == 1
assert rows == [{
    "id": "journal", "name": "Field notes",
    "pages": [{"title": "Monday", "body": ""}], "reminders": [],
}]
assert reads.counts(db, "summary") == {"books": 1, "pages": 1}
```

The first call runs four queries. It counts matching books, selects the requested page, then loads pages and reminders once each. The `page` predicate decides which books qualify. All pages of those books appear in the response. Keys travel to SQLite as one bound JSON array per relation. Empty parent sets skip the child query. A shared connection and transaction keep the reads in one snapshot.

## Declaring a view

- A view defaults to its own table name and primary key order. Override these with `table` and `order`. Choose an order that is unique within each group if consumers rely on a stable order.
- List fields in output order. Use `alias=column` to rename a field, `flag:bool` for an integer flag and `amount:number` to emit an integral numeric value as an integer. Nulls survive both conversions. A `Bytes` column needs a separate encoding policy and cannot be projected directly.
- A named `object` groups fields from the same row. For example, `object.detail = "?priority value=priority:number message"` produces null when `priority` is null. Include `detail` in the enclosing fields. One level of object grouping can include relations.
- A `fallback` selects a scalar only when all following columns are null. In a page view, `fallback.preview = "body image"` returns the body if the image is missing. Include `preview` in the fields and give it a name distinct from storage columns. SQLite evaluates the condition before passing values to the host. A partially populated set of alternatives prevents fallback, so the caller can detect incomplete data.
- A `many` joins the current primary key to the indicated child column. Supply the child order column next. A `one` joins a local column to a unique remote column. Supply the local column next. A missing match gives an empty list or null respectively. Both forms require matching scalar types and a declared reference in either direction or a pair of primary keys.
- After the join and order or local column, give inline fields for records or `:column` for a scalar. Use `@view.column` to reuse a named projection including its child relations. The referenced view supplies the projection, so omit the inline fields. Cycles fail checking.
- A `count` lists whole tables to count in one statement. The result uses those table names as keys. A query with `count=True` counts matching rows before applying the limit and offset.

## Binding filters

The application chooses a list of name and value pairs. The runtime combines the named predicates with AND. Query values, limits and offsets are bound parameters. The declaration accepts no SQL or Python expressions.

| Declaration | Test |
| --- | --- |
| `id = "id"` | Column equals the supplied value |
| `visible = "zero hidden"` | Integer column equals zero, ignoring the supplied value |
| `keys = "in id"` | Column equals a member of a supplied list of matching scalar values. An empty list selects no rows |
| `available = "present body"` | Body is non-null, ignoring the supplied value |
| `ready = "present body id"` | Body is non-null and ID equals the supplied value |
| `search = "like title body"` | At least one string matches the supplied LIKE pattern after Unicode lowercasing. Backslash escapes wildcards |
| `page = "has pages title"` | At least one related row has the supplied title |
| `written = "exists pages.book"` | At least one row references the current primary key through a declared foreign key. No child records are loaded by this filter |

An integer filter also accepts a signed decimal string within SQLite's integer range. The runtime rejects unknown predicates and invalid argument types. `reads.project(db, name, rows)` applies the projection and child queries to existing mapping rows selected by trusted host code. Both `query` and `project` accept `only=["id", "name"]` to narrow the output and skip unrelated joins. This leaves the base table selection unchanged. `reads.names(name, group)` returns the ordered output keys of an object. Omit the group for the top-level keys.

## What a successful check means

Changing `@pages.book` to `@pages.id` yields `I002`. The latter key is an integer and the parent key is a string. Use the declared book reference. A same-type join to the unrelated `pages.title` also fails. With two compatible primary keys, Kit cannot infer whether a shared identity makes product sense. Likewise, a caller can omit a visibility predicate or select a view exposing a sensitive field. The host must enforce authorization, validate live data and check behavior independently.

The CLI tests in `tests/infra_reads.rs` execute the generated module against an in-memory SQLite fixture. They check projection order, query count, nested relations, parameter binding and malformed contracts. This optional Kit adapter derives SQL from explicit decisions. The cost of maintaining it versus an ordinary query library across independent projects remains open.

When the same project declares a versioned document, its draft column is private to the editor. Kit rejects references to it in this read vocabulary with I002, including aliases, filters, joins and ordering. The role assignment is trusted. The rule cannot classify unrelated private data.

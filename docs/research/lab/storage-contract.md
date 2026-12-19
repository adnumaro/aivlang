# Declaring SQLite tables

Aiv Kit reads the optional `infra/storage.toml` file during `aivk check`. A successful `aivk build` writes `build/aiv_infra/schema.sql` for a **fresh** SQLite database. Other infrastructure contracts can use the same table and column declarations. The schema grants no operation permission to read or write a row.

This example gives each notebook an ordered list of pages and an ordered list of reminders. Both lists share the same ownership and position rules.

```toml
[shape.ordered]
primary = "id"
columns = ["Int id", "String book", "Int position"]
references.book = { to = "books.id", delete = "cascade", update = "cascade" }
unique = [["book", "position"]]

[[table]]
name = "books"
primary = "id"
columns = ["String id title"]
seed = [{ id = "journal", title = "Field notes" }]

[[table]]
name = "pages"
shape = "ordered"
columns = ["String title body", "Bytes? image"]
defaults.body = ""
indexes.pages_by_title = ["title", "book"]
seed = [{ id = 1, book = "journal", position = 1, title = "Monday" }]

[[table]]
name = "reminders"
shape = "ordered"
columns = ["String message", "Float? priority"]
```

With this contract, `SELECT * FROM pages` on a freshly initialized database yields `(1, 'journal', 1, 'Monday', '', NULL)`. Changing the notebook ID updates both lists. Deleting a notebook removes its pages and reminders. Each SQLite connection must enable foreign keys before opening a transaction. The schema enables them on the initializing connection.

## What Kit checks

- Declare one `[[table]]` per table, in creation order. Names use lowercase ASCII letters, digits and underscores and start with a letter. Table and index names share a namespace. SQLite reserves the prefix `sqlite_`.
- Each entry in `columns` gives a type and one or more names. Column order follows the list and the names within each group. `Int`, `String`, `Float` and `Bytes` produce SQLite `INTEGER`, `TEXT`, `REAL` and `BLOB`. Append `?` to allow NULL.
- The single `primary` column must be required. SQLite supplies a row ID when an ordinary insert omits an integer primary key. Kit rejects a default on that key and requires its value in seeds. Declare composite uniqueness in `unique` and named lookup indexes in `indexes`. Each key lists distinct existing columns in order.
- A `shape` contributes the primary key, leading columns, references and unique constraints. Each table adds its own columns, constraints, indexes, defaults and seeds. Use `columns = []` if the shape supplies every column. Kit rejects unused shapes and conflicting declarations.
- Each `references` entry targets the primary key of an earlier table or the same table and must match its type. Omitting `delete` or `update` uses SQLite's `NO ACTION`. Explicit choices are `restrict`, `cascade` and `set_null`. Only optional columns can use `set_null`.
- Defaults and seed values are TOML literals. Use integers for `Int`, finite floats such as `1.0` for `Float`, strings without NUL for `String` and byte arrays such as `[0, 255]` for `Bytes`. Omit an optional value to use its default or NULL. Supply each required seed value, including its key, directly or through a default. Referenced seeds must be present when inserted. Duplicate primary keys and duplicate complete unique keys fail checking.

## A rejection and its limit

Changing the example to `delete = "set_null"` produces `I001` at the table's `book` reference because the column is required. Keep `cascade` to remove pages with their notebook. If the product requires orphaned pages, explicitly change the column to `String? book` and decide how to display those pages. Kit cannot infer the intended deletion policy.

Kit generates the schema without opening a database. The host owns migrations, connection settings, authorization and validation of later writes. SQLite's ordinary type affinities still apply. The test in `tests/infra_storage.rs` builds twice and checks the resulting constraints, seeds, updates and deletes in memory. Keep this optional Kit feature separate from the language core while its effect on delivery cost and schema evolution remains unmeasured.

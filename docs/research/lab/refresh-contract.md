# Refreshing source-owned tables

A refresh replaces rows in an explicit list of tables from a read-only SQLite snapshot. An installation can also preserve local integer IDs across imports when incoming records have a stable identity. The host chooses the source, authorizes the operation and owns the transaction.

## Example

A library imports assets and their links. Readers keep their own notes. Declare all three tables in `infra/storage.toml`.

```toml
[[table]]
name = "assets"
primary = "id"
columns = ["Int id", "String token title"]
unique = [["token"]]

[[table]]
name = "links"
primary = "id"
columns = ["String id", "Int start", "Int? finish"]
references.start = { to = "assets.id" }
references.finish = { to = "assets.id", delete = "set_null" }

[[table]]
name = "notes"
primary = "id"
columns = ["String id body"]
```

Declare the tables that the import owns in `infra/refresh.toml`.

```toml
source = "links assets"
stable = "assets.token"
cursor = "asset_sequence"
```

After `aivk build`, use the generated adapter inside a transaction with foreign keys enabled.

```python
from build.aiv_infra import refresh

db.execute("BEGIN IMMEDIATE")
try:
    with refresh.replace(db, source_path) as incoming:
        # The host can inspect other incoming rows before accepting the change.
        check_release(db, incoming)
    db.commit()
finally:
    if db.in_transaction:
        db.rollback()
```

The example host supplies `check_release`. An exception there rolls back the copy, the identity cursor and any changes made by the check in the same savepoint. The host must keep the transaction open throughout the block. The incoming connection closes on exit.

## Identity and ownership

- The compiler derives insertion order from the storage declarations and deletes in reverse order. A retained table cannot reference a table being replaced. The adapter rejects destination triggers on refresh targets and checks for foreign keys from extra retained tables. Ordinary extra tables stay untouched.
- Omit both `stable` and `cursor` to copy keys as supplied. Otherwise choose a required unique value distinct from the independent integer primary key and a separate cursor table name. The adapter assigns each new identity the next local integer above the highest allocated value. A retained identity keeps its integer. The adapter remaps references, including nullable columns and multiple references in one row. An identity that disappears and later returns receives a new ID.
- With asset 2 retained, asset 4 retired and a previous high-water mark of 8, incoming IDs 100 and 2 for the retained and new assets become 2 and 9. A link from 100 to 2 becomes a link from 2 to 9. Notes remain unchanged.

## Rejection and limits

Changing `source` to `"assets"` produces `I006` because `links` still references `assets`. Include both tables when the source owns both. If the application owns those links, use an explicit reconciliation policy. The compiler cannot infer ownership from a database listing.

Both databases must have the declared tables with compatible ordered columns, foreign keys and unique keys. A swapped column fails before replacement, even when both columns hold strings. The check uses SQLite schema metadata including `pragma_table_list`. It does not compare arbitrary SQL expressions or verify the origin of the source file. Trust the selected snapshots and the host code. External effects and commits inside the host callback are outside the savepoint guarantee.

This optional Kit adapter leaves application policy in the caller. The test in `tests/infra_refresh.rs` exercises retirement, remapped links, late rejection, schema drift and side effects through triggers or cascading references. Recheck these cases before changing a stable key or migrating a cursor. End-to-end delivery and maintenance cost remain open.

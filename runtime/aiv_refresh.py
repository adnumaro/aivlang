"""Refresh a fixed set of tables in a caller-owned SQLite transaction."""
from contextlib import closing, contextmanager
from pathlib import Path
import sqlite3


def _shape(db, table):
    """Include ordinals, generated columns, foreign keys and uniqueness."""
    row = db.execute("SELECT type, wr, strict FROM pragma_table_list WHERE schema='main' AND name=?",
                     (table,)).fetchone()
    if not row or row[0] != "table":
        raise ValueError(f"Expected ordinary table {table}")
    columns = tuple(map(tuple, db.execute("SELECT * FROM pragma_table_xinfo(?, 'main') ORDER BY cid", (table,))))
    refs = sorted(map(tuple, db.execute(
        'SELECT seq,"table","from","to",on_update,on_delete,match FROM pragma_foreign_key_list(?, \'main\')',
        (table,))))
    unique = []
    for name, partial in db.execute("""SELECT name,partial FROM pragma_index_list(?, 'main') WHERE "unique" """, (table,)):
        fields = db.execute("SELECT cid,coll FROM pragma_index_xinfo(?, 'main') WHERE key ORDER BY seqno", (name,))
        unique.append((partial, tuple(map(tuple, fields))))
    return tuple(row), columns, refs, sorted(unique)


def _guard(db, owned):
    # A cascade or trigger could otherwise write outside the declared list.
    for table, in db.execute("SELECT tbl_name FROM main.sqlite_master WHERE type='trigger' UNION "
                             "SELECT tbl_name FROM temp.sqlite_master WHERE type='trigger'"):
        if table.lower() in owned:
            raise ValueError(f"Unexpected refresh trigger on {table}")
    for child, parent in db.execute(
        """SELECT t.name, f."table" FROM main.sqlite_master t, pragma_foreign_key_list(t.name, 'main') f
           WHERE t.type='table'"""
    ):
        if parent.lower() in owned and child.lower() not in owned:
            raise ValueError(f"Retained table {child} depends on {parent}")


def _identities(db, fresh, plan):
    # The cursor name is a checked identifier in the generated plan.
    cursor = plan["cursor"]
    name = f'main."{cursor}"'
    existing = {identity: key for key, identity in db.execute(plan["read"])}
    high = max(0, max(existing.values(), default=0))
    if db.execute("SELECT 1 FROM main.sqlite_master WHERE name=? COLLATE NOCASE", (cursor,)).fetchone():
        fields = db.execute("""SELECT name,type,pk,"notnull" FROM pragma_table_xinfo(?, 'main') ORDER BY cid""",
                            (cursor,))
        if list(map(tuple, fields)) != [("slot", "INTEGER", 1, 0), ("high", "INTEGER", 0, 1)]:
            raise ValueError(f"Invalid cursor schema for {cursor}")
        rows = db.execute(f"SELECT slot, high FROM {name}").fetchall()
        if len(rows) != 1 or rows[0][0] != 1 or type(rows[0][1]) is not int or rows[0][1] < 0:
            raise ValueError(f"Invalid high-water mark in {cursor}")
        high = max(high, rows[0][1])
    else:
        db.execute(f"CREATE TABLE {name}(slot INTEGER PRIMARY KEY CHECK(slot=1),high INTEGER NOT NULL)")
    mapping = {}
    for key, identity in fresh.execute(plan["read"]):
        if identity not in existing:
            if high == 2**63 - 1:
                raise ValueError(f"Exhausted identity cursor {cursor}")
            high += 1
        mapping[key] = existing.get(identity, high)
    db.execute(f"INSERT OR REPLACE INTO {name} VALUES(1,?)", (high,))
    return mapping


def _rows(fresh, step, mapping):
    for row in fresh.execute(step["read"]):
        if not step["positions"]:
            yield row
            continue
        values = list(row)
        for index in step["positions"]:
            key = values[index]
            if key is not None:
                if key not in mapping:
                    raise ValueError(f"Unknown incoming identity in {step['table']}")
                values[index] = mapping[key]
        yield values


class Refresh:
    def __init__(self, plan, schema):
        self.steps = plan["steps"]
        self.identity = plan["identity"]
        self.owned = {step["table"] for step in self.steps}
        if self.identity:
            self.owned.add(self.identity["cursor"])
        with closing(sqlite3.connect(":memory:")) as model:
            model.executescript(schema.read_text(encoding="utf-8"))
            self.shapes = {name: _shape(model, name) for name in plan["tables"]}

    @contextmanager
    def replace(self, db, source):
        """Keep the incoming snapshot open for the host's reconciliation."""
        if not db.in_transaction or not db.execute("PRAGMA foreign_keys").fetchone()[0]:
            raise ValueError("A refresh requires a transaction with foreign keys enabled")
        uri = Path(source).resolve(strict=True).as_uri() + "?mode=ro"
        with closing(sqlite3.connect(uri, uri=True)) as fresh:
            fresh.execute("PRAGMA trusted_schema=OFF")
            fresh.execute("PRAGMA query_only=ON")
            fresh.execute("BEGIN")
            for table, expected in self.shapes.items():
                if _shape(db, table) != expected or _shape(fresh, table) != expected:
                    raise ValueError(f"Incompatible refresh schema for {table}")
            _guard(db, self.owned)
            db.execute("SAVEPOINT aiv_refresh")
            try:
                mapping = _identities(db, fresh, self.identity) if self.identity else {}
                for step in reversed(self.steps):
                    db.execute(step["clear"])
                for step in self.steps:
                    db.executemany(step["write"], _rows(fresh, step, mapping))
                fresh.row_factory = sqlite3.Row
                yield fresh
            except BaseException:
                if db.in_transaction:
                    db.execute("ROLLBACK TO aiv_refresh")
                raise
            finally:
                if db.in_transaction:
                    db.execute("RELEASE aiv_refresh")

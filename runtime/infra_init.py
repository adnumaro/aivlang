"""Reject a stale or partially copied local bundle. The build host is trusted."""
import hashlib
import json
from pathlib import Path


def _check():
    folder = Path(__file__).parent
    spec = json.loads((folder / "manifest.json").read_bytes())
    inputs = folder.parents[1] / "infra"
    for base, field in ((inputs, "contracts"), (folder, "outputs")):
        expected = spec[field]
        if base.is_symlink() or base == inputs and set(expected) != {
            path.name for path in base.iterdir() if path.name != ".DS_Store"
        }:
            raise RuntimeError("Infrastructure changed. Rebuild with aivk.")
        for name, digest in expected.items():
            path = base / name
            if (path.parent != base or path.is_symlink() or not path.is_file()
                    or hashlib.sha256(path.read_bytes()).hexdigest() != digest):
                raise RuntimeError(f"Stale {name}. Rebuild with aivk.")


_check()


def initialize(path):
    """Apply a new schema under a write lock. Existing columns must agree."""
    from contextlib import closing
    import sqlite3
    import time

    ddl = Path(__file__).with_name("schema.sql").read_text(encoding="utf-8")
    with closing(sqlite3.connect(":memory:")) as model, closing(
            sqlite3.connect(path, isolation_level=None, timeout=10)) as db:
        model.executescript(ddl)
        db.execute("PRAGMA foreign_keys=ON")
        # Establish WAL before the schema transaction. Concurrent openers can
        # race this mode change even when sqlite3 has a busy timeout.
        until = time.monotonic() + 10
        delay = 0.002
        while True:
            try:
                mode = db.execute("PRAGMA journal_mode=WAL").fetchone()[0]
                if mode != "wal":
                    raise ValueError("A local WAL database is required")
                break
            except sqlite3.OperationalError as error:
                code = getattr(error, "sqlite_errorcode", None)
                busy = code & 255 == 5 if code is not None else str(error) == "database is locked"
                if not busy or time.monotonic() >= until:
                    raise
                time.sleep(delay)
                delay = min(delay * 2, 0.05)
        db.execute("BEGIN IMMEDIATE")
        tables = "SELECT name FROM sqlite_master WHERE type='table' AND name NOT GLOB 'sqlite_*'"
        if not db.execute(tables).fetchone():
            # executescript on the live database would release this lock.
            statement = ""
            for line in ddl.splitlines(keepends=True):
                statement += line
                if sqlite3.complete_statement(statement):
                    db.execute(statement)
                    statement = ""
            if statement.strip():
                raise ValueError("Incomplete generated schema")
        for (table,) in model.execute(tables):
            info = "SELECT name,type,\"notnull\",pk FROM pragma_table_info(?) ORDER BY cid"
            if db.execute(info, (table,)).fetchall() != model.execute(info, (table,)).fetchall():
                raise ValueError(f"Incompatible columns in {table} — migrate before serving")
        db.commit()

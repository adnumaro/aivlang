"""Compare Aiv observations with a local commit protocol.
The SQLite portion is a standalone Python model outside the compiler.
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import os
import sqlite3
import subprocess
import threading

CLI = Path(os.environ.get("AIVK", Path(__file__).resolve().parents[3] / "bin/aivk"))
POLICY = '''entry = "main"
[modules.main]
imports = ["aiv/console", "aiv/store"]
exports = ["main", "publish"]
grants = ["Print", "Write"]
'''
SOURCE = '''import aiv/console
import aiv/store
pub command publish(approved: Bool) -> Bool ! {Write} {
  case approved {
    True -> {
      store.put("chapter:42", "published")
      True
    }
    False -> REJECTED
  }
}
pub command main() -> Nil ! {Write, Print} {
  case publish(False) {
    True -> console.println("published")
    False -> console.println("denied")
  }
}
'''


def current_compiler():
    with TemporaryDirectory() as work:
        root = Path(work)
        (root / "src").mkdir()
        (root / "aiv.toml").write_text(POLICY)
        programs = []
        for result in ("False", "True"):
            (root / "src/main.aivl").write_text(SOURCE.replace("REJECTED", result))
            info = json.loads(subprocess.check_output([CLI, "inspect", root, "--json"]))
            output = subprocess.check_output([CLI, "run", root], text=True).strip()
            programs.append((info, output))
        clean, faulty = programs
        assert clean[0] == faulty[0]
        assert [clean[1], faulty[1]] == ["denied", "published"]
        return {"same_inspect": True, "effects": clean[0]["effects"],
                "approved": False, "correct_output": clean[1], "faulty_output": faulty[1]}


class InjectedCrash(Exception):
    """Controlled exception for rollback testing. Does not simulate power loss."""


def database(path):
    with closing(sqlite3.connect(path)) as db:
        db.executescript("""
        CREATE TABLE chapters (id INTEGER PRIMARY KEY, rev INTEGER, state TEXT);
        INSERT INTO chapters VALUES(42, 7, 'reviewed');
        CREATE TABLE permissions (actor TEXT, chapter INTEGER, PRIMARY KEY(actor, chapter));
        INSERT INTO permissions VALUES('ana', 42);
        CREATE TABLE requests (actor TEXT, req TEXT, chapter INTEGER, expected INTEGER,
                               receipt INTEGER, PRIMARY KEY(actor, req));
        CREATE TABLE outbox (chapter INTEGER, rev INTEGER, event TEXT, PRIMARY KEY(chapter, rev));
        """)


def publish(path, req, rev=7, chapter=42, fault="", barrier=None):
    # Assume the host authenticated the same person. This model fixes
    # the operation identity. Requests cannot choose the actor.
    actor = "ana"
    with closing(sqlite3.connect(path, isolation_level=None, timeout=5)) as db:
        if barrier is not None:
            barrier.wait(timeout=5)
        db.execute("BEGIN IMMEDIATE")
        try:
            if not db.execute("SELECT 1 FROM permissions WHERE actor=? AND chapter=?",
                              (actor, chapter)).fetchone():
                return "denied"
            old = db.execute("SELECT chapter,expected,receipt FROM requests WHERE actor=? AND req=?",
                             (actor, req)).fetchone()
            if old:
                return f"receipt:{old[2]}" if old[:2] == (chapter, rev) else "key-mismatch"
            updated = db.execute("""UPDATE chapters SET state='published', rev=rev+1
                                    WHERE id=? AND rev=? AND state='reviewed'""",
                                 (chapter, rev)).rowcount
            if updated != 1:
                return "conflict"
            if fault == "after-state":
                raise InjectedCrash()
            db.execute("INSERT INTO outbox VALUES(?,?,'published')", (chapter, rev + 1))
            if fault == "after-event":
                raise InjectedCrash()
            db.execute("INSERT INTO requests VALUES(?,?,?,?,?)", (actor, req, chapter, rev, rev + 1))
            db.commit()
            if fault == "after-commit":
                raise InjectedCrash()
            return f"receipt:{rev + 1}"
        except InjectedCrash:
            return "interrupted"
        finally:
            if db.in_transaction:
                db.rollback()


def state(path):
    with closing(sqlite3.connect(path)) as db:
        return db.execute("""SELECT rev, state, (SELECT count(*) FROM outbox),
                              (SELECT count(*) FROM requests) FROM chapters""").fetchone()


def race(path, same):
    gate = threading.Barrier(2)
    with ThreadPoolExecutor(2) as pool:
        futures = [pool.submit(publish, path, key, barrier=gate)
                   for key in ("first", "first" if same else "second")]
        return sorted(f.result() for f in futures)


def validate():
    results = {}
    before = (7, "reviewed", 0, 0)
    after = (8, "published", 1, 1)
    with TemporaryDirectory() as work:
        for i, same in enumerate((True, False)):
            for n in range(10):
                db = Path(work) / f"race-{i}-{n}.db"
                database(db)
                outcomes = race(db, same)
                assert outcomes == (["receipt:8"] * 2 if same else ["conflict", "receipt:8"])
                assert state(db) == after
            results["same_request" if same else "different_requests"] = {"races": 10, "outcomes": outcomes}
        for fault in ("after-state", "after-event", "after-commit"):
            db = Path(work) / (fault + ".db")
            database(db)
            assert publish(db, "r", fault=fault) == "interrupted"
            intermediate = state(db)
            assert intermediate == (after if fault == "after-commit" else before)
            assert publish(db, "r") == "receipt:8" and state(db) == after
            assert publish(db, "r", rev=8) == "key-mismatch"
            results[fault] = {"after_interruption": intermediate, "after_retry": state(db)}
        db = Path(work) / "revoked.db"
        database(db)
        assert publish(db, "s", rev=6) == "conflict" and state(db) == before
        with closing(sqlite3.connect(db)) as conn:
            conn.execute("DELETE FROM permissions")
            conn.commit()
        assert publish(db, "t") == "denied" and state(db) == before
        results.update(stale="conflict", revoked_before_commit="denied", reused_key_changed_input="key-mismatch")
    return results


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O")
    print(json.dumps({"aiv": current_compiler(), "sqlite": sqlite3.sqlite_version,
                      "reference": validate()}, indent=2))

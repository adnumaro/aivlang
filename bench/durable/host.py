"""Shared host for the local reservation trial. Only run reviewed artifacts."""
from contextlib import closing
import hashlib
import os
from pathlib import Path
import re
import select
import sqlite3
import subprocess
import tempfile
import time
import zipfile


HERE = Path(__file__).resolve().parent
SCHEMA = """
CREATE TABLE IF NOT EXISTS accounts (
    account INTEGER PRIMARY KEY,
    version INTEGER NOT NULL,
    stock INTEGER NOT NULL CHECK(stock BETWEEN 0 AND 100)
);
CREATE TABLE IF NOT EXISTS receipts (
    account INTEGER NOT NULL REFERENCES accounts(account),
    actor INTEGER NOT NULL,
    id INTEGER NOT NULL,
    expected INTEGER NOT NULL,
    amount INTEGER NOT NULL CHECK(amount BETWEEN 1 AND 20),
    version INTEGER NOT NULL CHECK(version = expected + 1),
    stock INTEGER NOT NULL CHECK(stock BETWEEN 0 AND 100),
    PRIMARY KEY (account, actor, id),
    UNIQUE (account, version)
);
"""
CRASHES = ("before_write", "between_writes", "before_commit", "after_commit")


class DecisionError(RuntimeError):
    """The candidate failed to supply a usable decision. No success is recorded."""


def _state(db, account):
    return db.execute("SELECT version, stock FROM accounts WHERE account=?", (account,)).fetchone() or (0, 100)


def _origin(path, lang):
    if lang == "aiv":
        with zipfile.ZipFile(path) as archive:
            artifact = archive.read("allocation.beam")
    elif lang == "gleam":
        artifact = (path / "allocation.beam").read_bytes()
    else:
        raise ValueError("Expected aiv or gleam")
    return hashlib.sha256(artifact).hexdigest()


def _interrupt(selected, point):
    if selected == point:
        os._exit(91 + CRASHES.index(point))


class Host:
    """One trusted SQLite client and one decision worker. Use one client per thread."""

    _decision_seconds = 5

    def __init__(self, db_path, program_path, lang):
        if str(db_path) in ("", ":memory:"):
            raise ValueError("Expected a persistent SQLite path")
        self.path = Path(db_path).resolve()
        program = Path(program_path).resolve()
        self.origin = _origin(program, lang)
        self.trace = []
        self._sequence = 0
        self._db = sqlite3.connect(str(self.path), isolation_level=None, timeout=15)
        self._worker = None
        try:
            self._db.execute("PRAGMA foreign_keys=ON")
            self._db.execute("PRAGMA synchronous=FULL")
            self._db.executescript(SCHEMA)
            # Do not pass environment credentials, request identifiers or a database handle.
            self._worker = subprocess.Popen(
                ["escript", str(HERE / "driver.escript"), lang, str(program)],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0,
                env={"PATH": os.environ["PATH"], "ERL_CRASH_DUMP": os.devnull}, cwd=tempfile.gettempdir())
            if self._line(15) != b"ready " + self.origin.encode():
                raise DecisionError("Worker loaded a different module")
        except BaseException:
            self.close()
            raise

    def _line(self, timeout):
        fd = self._worker.stdout.fileno()
        deadline = time.monotonic() + timeout
        line = b""
        while b"\n" not in line:
            if not select.select([fd], [], [], max(0, deadline - time.monotonic()))[0]:
                raise DecisionError("No timely worker response")
            chunk = os.read(fd, 128)
            if not chunk or len(line) + len(chunk) > 96:
                raise DecisionError("Missing or oversized response")
            line += chunk
        if not line.endswith(b"\n") or line.count(b"\n") != 1:
            raise DecisionError("Multiple worker responses")
        return line[:-1]

    def _decide(self, stock, amount):
        self._sequence += 1
        data = f"{self._sequence} {stock} {amount}\n".encode()
        try:
            if self._worker.stdin.write(data) != len(data):
                raise DecisionError("Partial request")
            row = self._line(self._decision_seconds)
        except OSError as err:
            raise DecisionError("Worker I/O failed") from err
        result = re.fullmatch(rb"([0-9]+) (ok|error) ([0-9]+)", row)
        if not result or int(result[1]) != self._sequence:
            raise DecisionError("Malformed or out-of-order decision")
        value = int(result[3])
        if result[2] == b"error" and value in (13, 14):
            # The external reference judges whether this rejection is warranted.
            return value, stock
        if result[2] != b"ok" or not 1 <= amount <= min(20, stock) or value != stock - amount:
            raise DecisionError("Decision disagrees with the issued quantity or stock")
        return 0, value

    def read(self, account):
        """Observe committed state using an independent SQLite connection."""
        with closing(sqlite3.connect(str(self.path), timeout=15)) as db:
            return _state(db, account)

    def apply(self, request, authorized, crash=None):
        """Apply one externally issued request. Crash injection is only for isolated child tests."""
        if self._worker is None:
            raise DecisionError("Host is closed")
        if type(authorized) is not bool or crash not in (None, *CRASHES):
            raise ValueError("Invalid host controls")
        request = tuple(request)
        if (len(request) != 5 or any(type(x) is not int or not -(2**63) <= x < 2**63 for x in request)
                or min(request[:3]) <= 0):
            raise ValueError("Expected five signed integers with positive identifiers")
        try:
            with self._db:
                self._db.execute("BEGIN IMMEDIATE")
                event, status, version, stock = self._transition(request, authorized, crash)
        except DecisionError:
            self._record("fault", None)
            self.close()
            raise
        if event == "applied":
            _interrupt(crash, "after_commit")
        self._record(event, status)
        return status, version, stock

    def _record(self, event, status):
        self.trace.append(dict(event=event, status=status, write=event == "applied", origin=self.origin))

    def _transition(self, request, authorized, crash):
        account, actor, identity, expected, amount = request
        version, stock = _state(self._db, account)
        if not authorized:
            return "forbidden", 10, version, stock
        prior = self._db.execute(
            "SELECT expected, amount, version, stock FROM receipts WHERE account=? AND actor=? AND id=?",
            (account, actor, identity)).fetchone()
        if prior:
            if prior[:2] == (expected, amount):
                return "replayed", 0, prior[2], prior[3]
            return "conflict", 11, version, stock
        if expected != version:
            return "stale", 12, version, stock
        status, next_stock = self._decide(stock, amount)
        if status:
            return "rejected", status, version, stock

        _interrupt(crash, "before_write")
        self._db.execute("""
            INSERT INTO accounts VALUES (?,?,?)
            ON CONFLICT(account) DO UPDATE SET version=excluded.version, stock=excluded.stock
        """, (account, version + 1, next_stock))
        _interrupt(crash, "between_writes")
        self._db.execute("INSERT INTO receipts VALUES (?,?,?,?,?,?,?)", (*request, version + 1, next_stock))
        _interrupt(crash, "before_commit")
        return "applied", 0, version + 1, next_stock

    def close(self):
        if self._worker is not None:
            worker, self._worker = self._worker, None
            worker.stdin.close()
            try:
                worker.wait(timeout=1)
            except subprocess.TimeoutExpired:
                worker.kill()
                worker.wait()
            worker.stdout.close()
        self._db.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

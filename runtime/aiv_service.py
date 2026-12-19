"""POSIX host for private Aiv worker pipes and transactional SQLite adapters.

Only trusted host code opens files or registers named actions. A decision is
evaluated on a snapshot. All writes and the successful receipt share one
SQLite transaction. Never perform network or file effects in an apply hook.
"""
from __future__ import annotations

from collections import deque
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
from queue import Empty, Queue
import selectors
import sqlite3
import subprocess
import time
import threading

MAX_LINE = 1 << 20


class Unavailable(RuntimeError):
    """The host cannot establish a decision. A write must not proceed."""


class Refused(ValueError):
    """Invalid or stale intent. No write committed."""


def encode(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False, sort_keys=True,
                      separators=(",", ":")).encode()


def decode(data):
    """Reject ambiguous intent before converting the wire object to a mapping."""
    def object_fields(pairs):
        fields = dict(pairs)
        if len(fields) != len(pairs):
            raise Refused("duplicate_field")
        return fields

    def invalid_number(_):
        raise Refused("invalid_number")

    try:
        value = json.loads(data, object_pairs_hook=object_fields, parse_constant=invalid_number)
        # Includes nonfinite exponent overflow and unpaired Unicode surrogates.
        encode(value)
        return value
    except Refused:
        raise
    except (ValueError, RecursionError, OverflowError) as exc:
        raise Refused("invalid_json") from exc


class Worker:
    """One bounded, sequential pipe. Use a Pool for overlapping requests."""
    def __init__(self, path, *, transaction=False, timeout=5.0):
        self.command = ["escript", str(Path(path).resolve())]
        if transaction:
            self.command.append("--transaction")
        self.transaction = transaction
        self.timeout = timeout
        self.process = None

    def close(self):
        p, self.process = self.process, None
        if p is not None:
            if p.poll() is None:
                p.kill()
            p.wait()
            p.stdin.close()
            p.stdout.close()

    def _exchange(self, message):
        if self.process is None or self.process.poll() is not None:
            self.close()
            self.process = subprocess.Popen(
                self.command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL, bufsize=0,
                env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1 +SDcpu 1 +SDio 1",
                     "ERL_CRASH_DUMP": os.devnull})
        p = self.process
        deadline = time.monotonic() + self.timeout
        with selectors.DefaultSelector() as selector:
            def ready():
                if not selector.select(max(0, deadline - time.monotonic())):
                    raise Unavailable("Worker deadline exceeded")

            os.set_blocking(p.stdin.fileno(), False)
            selector.register(p.stdin, selectors.EVENT_WRITE)
            view = memoryview(message)
            while view:
                ready()
                count = os.write(p.stdin.fileno(), view)
                if not count:
                    raise Unavailable("Worker stopped reading")
                view = view[count:]
            selector.unregister(p.stdin)
            selector.register(p.stdout, selectors.EVENT_READ)
            result = bytearray()
            while len(result) <= MAX_LINE:
                ready()
                data = os.read(p.stdout.fileno(), 65536)
                if not data:
                    raise Unavailable("Worker closed its pipe")
                result.extend(data)
                if b"\n" in data:
                    if len(result) > MAX_LINE + 1 or result.count(b"\n") != 1 or not result.endswith(b"\n"):
                        break
                    return json.loads(result)
            raise Unavailable("Invalid worker frame")

    def __call__(self, request):
        line = encode(request) + b"\n"
        if len(line) > MAX_LINE:
            raise Refused("oversize")
        try:
            result = self._exchange(line)
            return result
        except (OSError, ValueError, RecursionError, Unavailable) as exc:
            self.close()
            raise Unavailable("Decision failed") from exc
        except BaseException:
            # Cancellation after sending can leave a valid but unrelated vote
            # in the pipe. Never let a subsequent caller consume that frame.
            self.close()
            raise


class Pool:
    def __init__(self, program, count, **kwargs):
        if not 1 <= count <= 64:
            raise ValueError("Choose 1 to 64 workers")
        self.slots = Queue(count)
        self.workers = [Worker(program, **kwargs) for _ in range(count)]
        for worker in self.workers:
            self.slots.put(worker)

    @contextmanager
    def lease(self, timeout=5):
        try:
            worker = self.slots.get(timeout=timeout)
        except Empty:
            raise Unavailable("No worker available") from None
        try:
            yield worker
        finally:
            self.slots.put(worker)

    def close(self):
        for worker in self.workers:
            worker.close()


def connect(path, *, read_only=False):
    mode = "ro" if read_only else "rw"
    # SQL authorization is checked at prepare time. Never reuse a prepared
    # write after a constraint has rolled the entire transaction back.
    db = sqlite3.connect(Path(path).resolve().as_uri() + "?mode=" + mode,
                         uri=True, timeout=10, isolation_level=None,
                         cached_statements=128 if read_only else 0)
    db.row_factory = sqlite3.Row
    db.execute("PRAGMA foreign_keys=ON")
    db.execute("PRAGMA trusted_schema=OFF")
    if read_only:
        db.execute("PRAGMA query_only=ON")
    else:
        db.execute("PRAGMA synchronous=FULL")
    return db


def install(path):
    with closing(connect(path)) as db:
        if db.execute("PRAGMA journal_mode=WAL").fetchone()[0] != "wal":
            raise Unavailable("WAL required")
        db.execute("""CREATE TABLE IF NOT EXISTS aiv_receipts(
            scope TEXT NOT NULL, request_id TEXT NOT NULL,
            fingerprint BLOB NOT NULL, response BLOB NOT NULL,
            PRIMARY KEY(scope, request_id)) WITHOUT ROWID""")


@contextmanager
def snapshot(path):
    with closing(connect(path, read_only=True)) as db:
        db.execute("BEGIN")
        try:
            yield db
        finally:
            db.rollback()


@contextmanager
def _adapter(db, *, writing):
    # Guard accidental transaction control in SQL hooks. The host implementation
    # itself is trusted code, not a sandbox for third-party Python.
    def authorize(op, table, column, database, trigger):
        blocked = not db.in_transaction or op in (sqlite3.SQLITE_TRANSACTION, sqlite3.SQLITE_ATTACH,
                         sqlite3.SQLITE_DETACH, sqlite3.SQLITE_PRAGMA)
        if op in (sqlite3.SQLITE_INSERT, sqlite3.SQLITE_DELETE, sqlite3.SQLITE_UPDATE):
            blocked |= table == "aiv_receipts"
        return sqlite3.SQLITE_DENY if blocked else sqlite3.SQLITE_OK

    if not writing:
        db.execute("PRAGMA query_only=ON")
    db.set_authorizer(authorize)
    try:
        yield
    finally:
        db.set_authorizer(lambda *_: sqlite3.SQLITE_OK)
        if not writing:
            db.execute("PRAGMA query_only=OFF")


def _receipt(db, scope, request_id, digest):
    row = db.execute("SELECT fingerprint,response FROM aiv_receipts "
                     "WHERE scope=? AND request_id=?", (scope, request_id)).fetchone()
    if row is None:
        return None
    if row[0] != digest:
        raise Refused("conflict")
    return {"replay": True, "result": json.loads(row[1])}


class Ledger:
    """Bind a unique request to a canonical JSON intent and a closed action table.

    The host authenticates the scope and chooses the action table before calling
    submit. Each load returns (revision, facts). Each apply receives only the
    original intent. The sole atomic resource is this SQLite database.
    """
    def __init__(self, path, program, actions, *, workers=1, observe=None):
        self.observe = observe
        self._turns = deque()
        self._lock = threading.Lock()
        self.path = path
        self.votes = Pool(program, workers, transaction=True)
        self.actions = dict(actions)
        install(path)

    def close(self):
        self.votes.close()

    @contextmanager
    def _writer(self):
        # SQLite has one writer. Avoid having every local thread race on its
        # busy timeout, while keeping independent processes correct via SQL.
        turn = threading.Event()
        with self._lock:
            if not self._turns:
                turn.set()
            self._turns.append(turn)
        try:
            if not turn.wait(10):
                raise Unavailable("Writer queue deadline exceeded")
            yield
        finally:
            with self._lock:
                self._turns.remove(turn)
                if self._turns:
                    self._turns[0].set()

    def submit(self, scope, request_id, intent):
        if self.observe is None:
            return self._submit(scope, request_id, intent)
        start = time.monotonic_ns()
        outcome = "unknown"
        try:
            result = self._submit(scope, request_id, intent)
            outcome = "replayed" if result["replay"] else "committed"
            return result
        except Refused:
            outcome = "refused"
            raise
        except Unavailable:
            outcome = "unavailable"
            raise
        finally:
            # Deliver only after releasing the connection and writer turn.
            # No request identifiers, rejection strings or raw payloads.
            try:
                self.observe({"event": "aiv_transaction", "outcome": outcome,
                              "elapsed_ns": time.monotonic_ns() - start})
            except Exception:
                pass

    def _submit(self, scope, request_id, intent):
        if any(not isinstance(s, str) or not s.strip() or len(s) > 160 for s in (scope, request_id)):
            raise Refused("invalid_identity")
        try:
            raw = encode(intent)
            frozen = json.loads(raw)
            if frozen != intent:
                raise Refused("invalid_intent")
        except (ValueError, TypeError, RecursionError, OverflowError) as exc:
            raise Refused("invalid_intent") from exc
        if len(raw) >= MAX_LINE:
            raise Refused("oversize")
        if (not isinstance(frozen, dict) or type(frozen.get("action")) is not str
                or frozen["action"] not in self.actions or "expected" not in frozen):
            raise Refused("invalid_intent")
        load, apply = self.actions[frozen["action"]]
        digest = hashlib.sha256(raw).digest()
        with closing(connect(self.path)) as db:
            # Immutable receipts can be replayed concurrently with new writes.
            prior = _receipt(db, scope, request_id, digest)
            if prior is not None:
                return prior
            with self._writer():
                return self._commit(db, scope, request_id, raw, frozen, digest, load, apply)

    def _commit(self, db, scope, request_id, raw, frozen, digest, load, apply):
        db.execute("BEGIN IMMEDIATE")
        try:
            prior = _receipt(db, scope, request_id, digest)
            if prior is not None:
                return prior
            with _adapter(db, writing=False):
                version, state = load(db, json.loads(raw))
            if encode(version) != encode(frozen["expected"]):
                raise Refused("stale")
            with self.votes.lease() as worker:
                vote = worker({"intent": frozen, "state": state})
            if isinstance(vote, dict) and isinstance(vote.get("reject"), str):
                raise Refused(vote["reject"])
            if not isinstance(vote, dict) or set(vote) != {"commit"} or vote["commit"] is not True:
                raise Unavailable("Invalid transaction vote")
            with _adapter(db, writing=True):
                response = encode(apply(db, frozen))
            if not db.in_transaction:
                raise RuntimeError("The adapter ended the host transaction")
            db.execute("INSERT INTO aiv_receipts VALUES(?, ?, ?, ?)",
                       (scope, request_id, digest, response))
            db.commit()
            return {"replay": False, "result": json.loads(response)}
        finally:
            if db.in_transaction:
                db.rollback()

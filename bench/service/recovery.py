"""Exercise the packaged reservation service on fresh SQLite files (POSIX).

Run after just build. Use --check for the same invariants with shorter loads.
Timing starts at Ledger.submit, including local IPC, SQLite and lock waits.
"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, ExitStack
from functools import partial
import hashlib
import json
import multiprocessing
import os
from pathlib import Path
import platform
import shutil
import signal
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Barrier
from time import perf_counter_ns
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
CLI = ROOT / "bin/aivk"
EXAMPLE = ROOT / "examples/reservation"
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "runtime"))
import aiv_service as service

OPENING = 150
CLIENTS = 8


def require(condition, detail):
    if not condition:
        raise AssertionError(detail)


def build(root):
    shutil.copyfile(EXAMPLE / "aiv.toml", root / "aiv.toml")
    shutil.copytree(EXAMPLE / "src", root / "src")
    subprocess.run([CLI, "build", "."], cwd=root, stdout=subprocess.PIPE, check=True, timeout=60)
    return root / "build/main.escript"


def prepare(path, rooms=1):
    with closing(sqlite3.connect(path)) as db, db:
        db.execute("CREATE TABLE stock(room INTEGER PRIMARY KEY, rev INTEGER, available INTEGER)")
        db.execute("CREATE TABLE bookings(room INTEGER, rev INTEGER, qty INTEGER, PRIMARY KEY(room,rev))")
        db.executemany("INSERT INTO stock VALUES(?,0,?)", [(i, OPENING) for i in range(rooms + 1)])


def load(db, intent):
    room = intent.get("room")
    if type(room) is not int or not 0 <= room <= CLIENTS:
        raise service.Refused("invalid_room")
    row = db.execute("SELECT rev,available FROM stock WHERE room=?", (room,)).fetchone()
    if row is None:
        raise service.Refused("invalid_room")
    rev, available = row
    return rev, dict(enabled=room != 0, available=available)


def apply(db, intent):
    room, qty = intent["room"], intent["quantity"]
    db.execute("UPDATE stock SET rev=rev+1,available=available-? WHERE room=?", (qty, room))
    rev, available = db.execute("SELECT rev,available FROM stock WHERE room=?", (room,)).fetchone()
    db.execute("INSERT INTO bookings VALUES(?,?,?)", (room, rev, qty))
    return dict(revision=rev, available=available)


def ledger(path, program, hooks=(load, apply)):
    return closing(service.Ledger(path, program, {"reserve": hooks}))


def request(key="one", expected=0, quantity=3, room=1, scope="member"):
    return scope, key, dict(action="reserve", expected=expected, quantity=quantity, room=room)


def response(revision, available, replay=False):
    return dict(replay=replay, result=dict(revision=revision, available=available))


def canonical(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()


def check_tables(path, accepted, rooms=1):
    """Reconstruct every expected row from accepted inputs, independent of host replies."""
    stocks = {i: (0, OPENING) for i in range(rooms + 1)}
    bookings, receipts = [], []
    for scope, key, intent in accepted:
        room, qty = intent["room"], intent["quantity"]
        rev, available = stocks[room]
        require(rev == intent["expected"] and room > 0 and 1 <= qty <= available, intent)
        stocks[room] = rev + 1, available - qty
        bookings.append((room, rev + 1, qty))
        digest = hashlib.sha256(canonical(intent)).digest()
        receipts.append((scope, key, digest, canonical(response(*stocks[room])["result"])))
    with closing(sqlite3.connect(path)) as db:
        require(db.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "Database corruption")
        require(db.execute("SELECT * FROM stock ORDER BY room").fetchall() ==
                [(i, *row) for i, row in stocks.items()], "Unexpected stock or revision")
        require(db.execute("SELECT * FROM bookings ORDER BY room,rev").fetchall() ==
                sorted(bookings), "Unexpected booking")
        rows = db.execute("SELECT scope,request_id,fingerprint,response "
                          "FROM aiv_receipts ORDER BY scope,request_id")
        require(rows.fetchall() == sorted(receipts),
                "Unexpected receipt, identity, fingerprint or result")


def submit(host, req):
    try:
        return host.submit(*req)
    except service.Refused as exc:
        return str(exc)


def check_hooks(path, program):
    def write_in_load(db, intent):
        db.execute("UPDATE stock SET available=0")
        return load(db, intent)

    def premature_commit(db, intent):
        result = apply(db, intent)
        db.commit()
        return result

    def remove_receipts(db, intent):
        result = apply(db, intent)
        db.execute("DELETE FROM aiv_receipts")
        return result

    def write_after_rollback(db, intent):
        result = apply(db, intent)
        try:
            db.execute("INSERT OR ROLLBACK INTO bookings VALUES(1,1,3)")
        except sqlite3.IntegrityError:
            require(not db.in_transaction, "Constraint did not roll back")
            # Same statements as the first application, now outside the host transaction.
            apply(db, intent)
        return result

    checks = {"write_in_load": (write_in_load, apply), "commit_in_apply": (load, premature_commit),
              "write_after_rollback": (load, write_after_rollback),
              "delete_receipts": (load, remove_receipts)}
    for name, hooks in checks.items():
        with ledger(path, program, hooks) as host:
            try:
                host.submit(*request())
            except sqlite3.DatabaseError:
                check_tables(path, [])
            else:
                raise AssertionError(f"Unprotected hook: {name}")
    return list(checks)


def failures(path, program):
    prepare(path)
    blocked = check_hooks(path, program)
    rejected = Counter()
    events = []
    def observer(event):
        events.append(event)
        raise RuntimeError("Telemetry offline")

    with ledger(path, program) as host:
        host.observe = observer
        invalid = [request(quantity=q) for q in (True, 1.0, "1", None, 0, -1, 201)]
        invalid.append(("member", "one", dict(action="reserve", expected=0, room=1)))
        for reason, requests in (
            ("invalid_identity", [request(" "), request(scope=""), request("x" * 161)]),
            ("invalid_intent", [("member", "one", {"action": "transfer", "expected": 0}),
                                request(quantity=float("nan")), request(quantity=(1,))]),
            ("invalid_room", [request(room="0"), request(room=2)]),
            ("stale", [request(expected=1), request(expected=False)]),
            ("invalid", invalid + [request(room=0, quantity=0)]),
            ("closed", [request(room=0)]),
            ("short", [request(quantity=OPENING + 1)]),
        ):
            for req in requests:
                require(submit(host, req) == reason, (reason, req))
                check_tables(path, [])
                rejected[reason] += 1

        # Fail the second statement of a real approved write. The first must roll back.
        with closing(sqlite3.connect(path)) as db:
            db.execute("""CREATE TRIGGER deny BEFORE INSERT ON bookings WHEN NEW.qty = 4
                          BEGIN SELECT RAISE(ABORT, 'booking denied'); END""")
        try:
            host.submit(*request(quantity=4))
        except sqlite3.IntegrityError as exc:
            require(str(exc) == "booking denied", str(exc))
        else:
            raise AssertionError("Expected the booking to fail")
        check_tables(path, [])

        # Interrupt a warm pipe after sending an approval, before reading its vote.
        # A shortage on the next call must never consume the abandoned approval.
        with patch.object(os, "read", side_effect=KeyboardInterrupt):
            try:
                host.submit(*request())
            except KeyboardInterrupt:
                pass
            else:
                raise AssertionError("Cancellation was swallowed")
        require(submit(host, request(quantity=OPENING + 1)) == "short", "Stale vote after cancellation")
        check_tables(path, [])

        # Stop the real warm VM so the next request must time out and lose its worker.
        worker = host.votes.workers[0]
        process, timeout = worker.process, worker.timeout
        os.kill(process.pid, signal.SIGSTOP)
        require(os.WIFSTOPPED(os.waitpid(process.pid, os.WUNTRACED)[1]), "VM did not stop")
        worker.timeout = 0.1
        try:
            host.submit(*request())
        except service.Unavailable:
            require(process.returncode == -signal.SIGKILL, "Stopped VM was not killed")
        else:
            raise AssertionError("No decision arrived but the request succeeded")
        finally:
            worker.timeout = timeout
        check_tables(path, [])
        start = perf_counter_ns()
        require(host.submit(*request()) == response(1, OPENING - 3), "Worker restart")
        restart = perf_counter_ns() - start
        check_tables(path, [request()])
        require(host.submit(*request()) == response(1, OPENING - 3, True), "Lost reply")
        check_tables(path, [request()])
        require(all(set(e) == {"event", "outcome", "elapsed_ns"} and e["elapsed_ns"] > 0
                    and e["event"] == "aiv_transaction" for e in events), "Telemetry shape")
        require([e["outcome"] for e in events] == ["refused"] * sum(rejected.values()) +
                ["unknown", "unknown", "refused", "unavailable", "committed", "replayed"], "Telemetry drift")
    return dict(refused=dict(rejected), blocked_hooks=blocked, booking_error_rolled_back=True,
                cancelled_vote_discarded=True, observed=dict(Counter(e["outcome"] for e in events)),
                worker_timeout_ms=100, replacement_and_commit_ns=restart)


def crash(path, program, after):
    # Only the spawned host gets this hook. Keep its actual commit and transaction intact.
    class Connection(sqlite3.Connection):
        def commit(self):
            require(self.in_transaction, "No open transaction")
            require(self.execute("PRAGMA journal_mode").fetchone()[0] == "wal", "Expected WAL")
            require(self.execute("PRAGMA synchronous").fetchone()[0] == 2, "Expected FULL")
            for table in ("bookings", "aiv_receipts"):
                require(self.execute(f"SELECT count(*) FROM {table}").fetchone()[0] == 1, table)
            if after:
                super().commit()
            os.kill(os.getpid(), signal.SIGKILL)

    with ledger(path, program) as host:
        with patch.object(sqlite3, "connect", partial(sqlite3.connect, factory=Connection)):
            host.submit(*request())
    raise AssertionError("Commit hook missed")


def recovery(path, program, after):
    prepare(path)
    child = multiprocessing.get_context("spawn").Process(target=crash, args=(path, program, after))
    child.start()
    child.join(20)
    if child.is_alive():
        child.kill()
        child.join()
        raise TimeoutError("Host did not reach commit")
    require(child.exitcode == -signal.SIGKILL, ("Unexpected host exit", child.exitcode))
    start = perf_counter_ns()
    check_tables(path, [request()] if after else [])
    with ledger(path, program) as host:
        require(host.submit(*request()) == response(1, OPENING - 3, after), "First retry")
        recovered = perf_counter_ns() - start
        check_tables(path, [request()])
        second = request(expected=1, quantity=5, scope="another")
        require(host.submit(*second) == response(2, OPENING - 8), "Scope collision")
    with ledger(path, program) as host:
        scope, key, intent = request()
        reordered = dict(reversed(list(intent.items())))
        require(host.submit(scope, key, reordered) == response(1, OPENING - 3, True), "Lost history")
        require(submit(host, request(quantity=4)) == "conflict", "Conflicting retry")
        require(submit(host, request("two")) == "stale", "Old revision")
        check_tables(path, [request(), second])
    return recovered


def races(path, program):
    prepare(path, rooms=3)
    outcomes, accepted = {}, []
    with ExitStack() as stack, ThreadPoolExecutor(CLIENTS) as callers:
        # Independent writer queues force the database itself to arbitrate these races.
        hosts = [stack.enter_context(ledger(path, program)) for _ in range(CLIENTS)]
        for room, loser in enumerate(("replay", "stale", "conflict"), 1):
            gate = Barrier(CLIENTS, timeout=10)

            def race(index):
                key = f"{room}-{index}" if loser == "stale" else str(room)
                qty = index + 1 if loser == "conflict" else 3
                req = request(key, quantity=qty, room=room)
                gate.wait()
                reply = submit(hosts[index], req)
                if isinstance(reply, dict):
                    require(type(reply["replay"]) is bool and
                            reply == response(1, OPENING - qty, reply["replay"]), reply)
                    reply = "replay" if reply["replay"] else "commit"
                return req, reply

            results = list(callers.map(race, range(CLIENTS)))
            counts = Counter(reply for _, reply in results)
            require(counts == {"commit": 1, loser: CLIENTS - 1}, results)
            outcomes[loser] = dict(counts)
            accepted.extend(req for req, reply in results if reply == "commit")
            check_tables(path, accepted, rooms=3)
    return outcomes


def latency(values):
    ordered = sorted(values)
    return dict(n=len(values), max_ns=ordered[-1], **{
        f"p{p}_ns": ordered[(len(values) * p - 1) // 100] for p in (50, 95, 99)})


def measure(path, program, clients, rounds):
    prepare(path, rooms=clients)
    gate = Barrier(clients, timeout=10)
    with ledger(path, program) as host, ThreadPoolExecutor(clients) as callers:
        require(submit(host, request(quantity=0)) == "invalid", "Warm-up failed")

        def stream(room):
            calls, requests = [], []
            gate.wait()
            for rev in range(rounds):
                req = request(f"{room}-{rev}", rev, 1, room)
                requests.append(req)
                for replay in (False, True):
                    start = perf_counter_ns()
                    result = host.submit(*req)
                    calls.append((start, perf_counter_ns(), replay))
                    require(result == response(rev + 1, OPENING - rev - 1, replay), result)
            return calls, requests

        streams = list(callers.map(stream, range(1, clients + 1)))
    check_tables(path, [r for _, requests in streams for r in requests], rooms=clients)
    calls = [call for timings, _ in streams for call in timings]
    elapsed = max(end for _, end, _ in calls) - min(start for start, _, _ in calls)
    events = [(t, change) for a, b, _ in calls for t, change in ((a, 1), (b, -1))]
    active = peak = 0
    for _, change in sorted(events):
        active += change
        peak = max(active, peak)
    return dict(clients=clients, peak_in_flight=peak, elapsed_ns=elapsed,
                calls_per_second=round(len(calls) * 1e9 / elapsed, 2),
                commit=latency([b - a for a, b, replay in calls if not replay]),
                replay=latency([b - a for a, b, replay in calls if replay]))


def run(root, check):
    program = build(root)
    samples, rounds = (1, 4) if check else (3, 128)
    failures_report = failures(root / "faults.sqlite", program)
    outcomes = races(root / "races.sqlite", program)
    times = {point: [recovery(root / f"{point}-{i}.sqlite", program, after) for i in range(samples)]
             for point, after in (("before_commit", False), ("after_commit", True))}
    profiles = [measure(root / f"load-{i}-{n}.sqlite", program, n, rounds)
                for i in range(samples) for n in (1, CLIENTS)]
    inputs = [Path(__file__).resolve(), EXAMPLE / "aiv.toml", EXAMPLE / "src/main.aivl",
              ROOT / "runtime/aiv_service.py", ROOT / "runtime/worker.erl",
              ROOT / "runtime/transaction.hrl", ROOT / "runtime/aiv_json.erl"]
    otp = subprocess.check_output(["erl", "-noshell", "-eval",
                                   'io:put_chars(erlang:system_info(otp_release)), halt().'],
                                  cwd=root, text=True, timeout=20)
    return dict(
        compiler=subprocess.check_output([CLI, "--version"], text=True).strip(),
        otp=otp, python=platform.python_version(), sqlite=sqlite3.sqlite_version,
        system=platform.system(), machine=platform.machine(),
        sha256={str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest() for p in inputs},
        failures=failures_report, races=outcomes, sigkill_recovery_ns=times,
        recovery="Observed host exit to first retry reply, including independent table checks and reopen.",
        workload="Races use independent ledgers. Load profiles share one warm worker, one stockroom "
                 "per client, one SQLite WAL database with FULL sync. "
                 "Each write is followed by a retry. Timings cover submit. Elapsed spans first call to "
                 "last reply. Nearest-rank percentiles. Table checks outside load timings.",
        rounds_per_client=rounds, samples_per_profile=samples, profiles=profiles)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        report = run(Path(work), args.check)
    if args.check:
        print("Verified reservations, refusals, worker loss, both sides of commit and concurrent retries.")
    else:
        print(json.dumps(report, indent=2, sort_keys=True))

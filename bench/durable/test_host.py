"""External tests for the disposable SQLite host used by both compilers."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import argparse
import io
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
from threading import Barrier
import zipfile

if __package__:
    from .host import CRASHES, DecisionError, Host
else:
    from host import CRASHES, DecisionError, Host


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def snapshot(path):
    # Observe the real tables independently, including the absence of partial writes.
    with closing(sqlite3.connect(str(path))) as db:
        require(db.execute("PRAGMA integrity_check").fetchall() == [("ok",)], "Database corruption")
        require(not db.execute("PRAGMA foreign_key_check").fetchall(), "Orphan receipt")
        return (db.execute("SELECT * FROM accounts ORDER BY account").fetchall(),
                db.execute("SELECT * FROM receipts ORDER BY account, actor, id").fetchall())


INTERRUPTED = (7, 2, 1, 0, 9)


def recovery(root, program, lang):
    report = {}
    for point in CRASHES:
        db = root / (point + ".sqlite")
        child = subprocess.run([sys.executable, "-B", str(Path(__file__).resolve()), lang,
                                str(program), "--interrupt", point, "--db", str(db)], timeout=30)
        require(child.returncode == 91 + CRASHES.index(point), "Host did not exit at " + point)
        committed = point == "after_commit"
        stored = ([(7, 1, 91)], [(*INTERRUPTED, 1, 91)])
        require(snapshot(db) == (stored if committed else ([], [])), "Partial operation at " + point)
        with Host(db, program, lang) as retry:
            require(retry.apply(INTERRUPTED, True) == (0, 1, 91), "First retry lost a receipt")
            require(retry.trace[-1]["event"] == ("replayed" if committed else "applied"),
                    "Wrong retry trace")
            require(retry.apply(INTERRUPTED, True) == (0, 1, 91), "Second retry changed receipt")
            require(snapshot(db) == stored, "Duplicate or missing operation")
            require(retry.apply((7, 5, 1, 1, 4), True) == (0, 2, 87), "Actor collision")
        with Host(db, program, lang) as restart:
            require(restart.apply(INTERRUPTED, False) == (10, 2, 87), "Revoked replay leaked history")
            require(restart.apply(INTERRUPTED, True) == (0, 1, 91), "Historical retry lost receipt")
            require(restart.apply((7, 2, 1, 0, 3), True) == (11, 2, 87), "Conflicting retry")
            require(restart.read(7) == (2, 87), "Historical retry rewrote current stock")
        require(snapshot(db) == ([(7, 2, 87)], [(*INTERRUPTED, 1, 91), (7, 5, 1, 1, 4, 2, 87)]),
                "Restart diverged from committed state")
        report[point] = dict(committed_at_restart=committed, receipts_after_two_retries=1)
    return report


def contend(root, program, lang, clients=8):
    db = root / "contention.sqlite"
    barrier = Barrier(clients, timeout=40)

    def compete(index):
        try:
            with Host(db, program, lang) as client:
                # One VM and one SQLite connection per thread. Each barrier releases
                # all callers onto a fresh account with its initial revision.
                requests = ((1, 1, 1, 0, 7), (2, 1, index, 0, 7),
                            (3, 1, 1, 0, index), (10 + index, 1, 1, 0, 7))
                replies = []
                for request in requests:
                    barrier.wait()
                    replies.append(client.apply(request, True))
                for event in client.trace:
                    require(set(event) == {"event", "status", "write", "origin"}, "Unexpected trace fields")
                    require(event["origin"] == client.origin, "Worker identity changed")
                return replies, client.trace
        except BaseException:
            barrier.abort()
            raise

    with ThreadPoolExecutor(max_workers=clients) as workers:
        sessions = list(workers.map(compete, range(1, clients + 1)))
    accounts, receipts = snapshot(db)
    require(len(accounts) == len(receipts) == clients + 3, "Duplicate or missing transaction")
    balances = {account: stock for account, _, stock in accounts}
    for account, actor, _, expected, amount, version, stock in receipts:
        require((actor, expected, version, stock) == (1, 0, 1, 100 - amount), "Incorrect receipt")
        require((account, 1, stock) in accounts, "Unpaired balance")
    result = {}
    for i, (name, loser) in enumerate((("same_request", 0), ("different_ids", 12),
                                       ("different_amounts", 11), ("different_accounts", 0))):
        statuses = []
        writes = 0
        for index, (replies, trace) in enumerate(sessions, 1):
            account = 10 + index if i == 3 else 1 + i
            status, version, stock = replies[i]
            require((version, stock) == (1, balances[account]), "Incorrect result after race")
            require(status == trace[i]["status"], "Response and trace disagree")
            if i == 2:
                require((status == 0) == (stock == 100 - index), "Conflicting caller won")
            if i == 1:
                require((status == 0) == ((2, 1, index, 0, 7, 1, 93) in receipts),
                        "Different caller received winner's receipt")
            statuses.append(status)
            writes += int(trace[i]["write"])
        require(sorted(statuses) == [0] + [loser] * (clients - 1), "Wrong outcomes for " + name)
        require(writes == (clients if i == 3 else 1), "Wrong write count for " + name)
        result[name] = dict(statuses=sorted(statuses), writes=writes)
    return result


def faults(root, lang):
    # Use a test double at the BEAM boundary. These malformed responses are
    # separate from the real, type-checked candidate in the other experiments.
    module = root / "allocation.erl"
    module.write_text("""-module(allocation).
-export([decide/2]).
decide(S, 1) -> {ok, S};
decide(_, 2) -> {error, 10};
decide(_, 3) -> throw({ok, 97});
decide(_, 4) -> io:put_chars("unexpected\\n"), {ok, 96};
decide(_, 5) -> timer:sleep(60000);
decide(S, N) -> {ok, S-N}.
""")
    subprocess.run(["erlc", module.name], cwd=root, check=True, timeout=20)
    program = root
    if lang == "aiv":
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as out:
            out.write(root / "allocation.beam", "allocation.beam")
        program = root / "stub.escript"
        program.write_bytes(b"#!/usr/bin/env escript\n" + archive.getvalue())
    db = root / "faults.sqlite"
    bad = ("unchanged_stock", "invalid_code", "exception", "extra_output", "timeout", "oversize_order")
    for name, amount in zip(bad, [1, 2, 3, 4, 5, 21]):
        with Host(db, program, lang) as host:
            if name == "timeout":
                host._decision_seconds = 0.1
            try:
                host.apply((1, 1, 1, 0, amount), True)
            except DecisionError:
                require(host.trace[-1]["event"] == "fault", "Missing fault signal")
            else:
                raise AssertionError("Untrusted decision accepted for " + name)
        require(snapshot(db) == ([], []), "A fault leaked a write")
    return list(bad)


def run(db_dir, program_path, lang):
    """Run isolated tests. Return deterministic evidence, never keep the test databases."""
    folder = Path(db_dir)
    folder.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder) as work:
        root = Path(work).resolve()
        program = Path(program_path).resolve()
        return dict(recovery=recovery(root, program, lang), races=contend(root, program, lang),
                    fail_closed=faults(root, lang))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lang", choices=["aiv", "gleam"])
    parser.add_argument("program", type=Path)
    parser.add_argument("--db", type=Path)
    parser.add_argument("--interrupt", choices=CRASHES)
    args = parser.parse_args()
    if args.interrupt:
        if not args.db:
            parser.error("--interrupt requires --db")
        with Host(args.db, args.program, args.lang) as worker:
            worker.apply(INTERRUPTED, True, crash=args.interrupt)
        raise AssertionError("The host should have terminated")
    print(json.dumps(run(args.db or tempfile.gettempdir(), args.program, args.lang), indent=2))

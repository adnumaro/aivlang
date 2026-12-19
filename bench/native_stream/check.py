"""Verify ordered account histories and demonstrate a controlled lost update."""

from collections import Counter
from itertools import zip_longest
from pathlib import Path
from random import Random
import runpy
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
STEP = runpy.run_path(str(BENCH / "oracle.py"))["step"]
COUNT = 32768
WORKERS = (1, 4, 8)


def build(root):
    source = BENCH / "transfers"
    (root / "src").mkdir()
    (root / "src/ledger.aivl").write_bytes((source / "rules/1/changed.aivl").read_bytes())
    (root / "aiv.toml").write_text(
        'edition=2\nentry="main"\n[modules.main]\nexports=["main"]\n'
        '[modules.ledger]\nexports=["step"]\n' + (source / "contract.toml").read_text()
    )
    header = subprocess.check_output(
        [BENCH.parent / "bin/aivc", "cpp", "ledger.step", root], timeout=30
    )
    (root / "ledger.hpp").write_bytes(header)
    binaries = []
    for arm, implementation in (
        ("rules", BENCH / "native/adapter.cpp"),
        ("cpp", BENCH / "submissions/cpp/change/ledger.cpp"),
    ):
        binary = root / arm
        subprocess.run(
            ["clang++", "-std=c++23", "-O2", "-pthread", "-Wall", "-Wextra", "-Werror",
             "-fsanitize=undefined", "-fno-sanitize-recover=all", "-I", root,
             HERE / "stream.cpp", implementation, "-o", binary],
            check=True, timeout=60,
        )
        binaries.append(binary)
    return binaries


def request(rng, state):
    version, last, op, qty = state[4:]
    fresh = last + rng.randint(2, 7)
    kind = rng.randrange(12) if version else 11
    if kind == 0:
        return last, version - 1, op, qty  # exact retry
    if kind == 1:
        return last, version, op, qty  # same ID with a different expectation
    if kind == 2:
        return last - 1, version, op, qty
    if kind == 3:
        return fresh, version - 1, op, qty
    if kind == 4:
        return fresh, version, op, 0
    if kind == 5:
        return fresh, version, 1, 1000  # more than the entire account holds
    if kind == 6:
        return fresh, version, 6, 2  # bundles must be multiples of three
    choices = [(op, state[src], 3 if op == 6 else 1)
               for op, src in enumerate((0, 1, 1, 2, 3, 0), 1)]
    op, stock, unit = rng.choice([item for item in choices if item[1] >= item[2]])
    return fresh, version, op, unit * rng.randint(1, stock // unit)


def stream(accounts):
    rng = Random(6901 + accounts)
    initial = [(301 + i % 137,) + (0,) * 7 for i in range(accounts)]
    states = initial.copy()
    commands, replies = [], []
    for i in range(COUNT):
        account = i if i < accounts else rng.randrange(accounts)
        before = states[account]
        event = request(rng, before)
        result = STEP(before, *event, extended=True)
        commands.append((account, *event))
        replies.append(result)
        states[account] = result[:8]
    statuses = Counter(row[-1] for row in replies)
    routes = {row[6] for row in replies if row[-1] == 0}
    if set(statuses) != {0, 1, 10, 11, 12, 13, 14, 15} or routes != set(range(1, 7)):
        raise ValueError(f"Incomplete workload coverage: {statuses}, {routes}")
    return initial, commands, replies, states, statuses


def lines(rows):
    return "".join(" ".join(map(str, row)) + "\n" for row in rows)


def expected(replies, states):
    return lines(("R", i, *row) for i, row in enumerate(replies)) + lines(
        ("F", i, *row) for i, row in enumerate(states)
    )


def verify(binary, workers, initial, commands, wanted, snapshot=False):
    data = f"{workers} {len(initial)} {len(commands)}\n" + lines(initial) + lines(commands)
    args = [binary, "--snapshot"] if snapshot else [binary]
    observed = subprocess.check_output(args, input=data, text=True, timeout=60)
    if observed != wanted:
        for i, (actual, reference) in enumerate(zip_longest(observed.splitlines(), wanted.splitlines())):
            if actual != reference:
                context = commands[i] if i < len(commands) else "final state"
                raise ValueError(
                    f"{binary.name}, {workers} workers, {len(initial)} accounts, {context}: "
                    f"expected {reference!r}, got {actual!r}"
                )
        raise ValueError("Unexpected output formatting")


def lost_update(binaries):
    # Both requests expect version zero. Only one may succeed in a serial history.
    initial = (100,) + (0,) * 7
    commands = [(0, 2, 0, 1, 10), (0, 4, 0, 6, 9)]
    first = STEP(initial, *commands[0][1:], extended=True)
    ordered = STEP(first[:8], *commands[1][1:], extended=True)
    stale = STEP(initial, *commands[1][1:], extended=True)
    if (first[-1], ordered[-1], stale[-1]) != (0, 13, 0) or ordered[:8] == stale[:8]:
        raise ValueError("Lost-update control no longer distinguishes the two histories")
    for binary in binaries:
        verify(binary, 1, [initial], commands, expected([first, ordered], [ordered[:8]]))
        verify(binary, 2, [initial], commands, expected([first, stale], [stale[:8]]), snapshot=True)
    print("Both ledgers reproduced the lost update: statuses 0/0 instead of 0/13 and a different final state.")


def main():
    with tempfile.TemporaryDirectory() as work:
        binaries = build(Path(work))
        for accounts in (1, 257):
            initial, commands, replies, states, statuses = stream(accounts)
            wanted = expected(replies, states)
            for workers in WORKERS:
                for binary in binaries:
                    verify(binary, workers, initial, commands, wanted)
            print(f"Accounts={accounts}, commands={COUNT}, workers={WORKERS}. "
                  f"Both ledgers matched every reply and final state. "
                  f"Status counts {dict(sorted(statuses.items()))}")
        lost_update(binaries)


if __name__ == "__main__":
    main()

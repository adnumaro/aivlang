"""Run prebuilt, reviewed onboarding candidates against independent task oracles."""
import hashlib
import os
from pathlib import Path
import runpy
import subprocess


HERE = Path(__file__).resolve().parent
ROUNDS = 40
SAMPLES = 7


def _encode(rows):
    return "".join(" ".join(map(str, row)) + "\n" for row in rows).encode("ascii")


def evaluate(directory: Path, lang: str, task: str, timed: bool = False):
    """Report exact observations, optionally timing complete warmed batches."""
    if lang not in ("aiv", "gleam") or task not in ("pool", "power", "signal"):
        raise ValueError("Unknown language or task")
    oracle = runpy.run_path(str(HERE / "tasks" / task / "oracle.py"))
    cases = list(oracle["cases"]())
    samples = SAMPLES if timed else 0
    run = subprocess.run(
        ["escript", str(HERE / "driver.escript"), lang, task, str(ROUNDS), str(samples)],
        cwd=directory, input=_encode(row for row, _ in cases), capture_output=True,
        env={"PATH": os.environ["PATH"], "ERL_CRASH_DUMP": os.devnull}, timeout=30,
    )
    if run.returncode or run.stderr:
        raise RuntimeError((run.stderr + run.stdout)[:800].decode(errors="replace"))

    lines = run.stdout.splitlines()
    if len(cases) != 3000 or len(lines) != len(cases) + samples:
        raise ValueError("Unexpected number of inputs or observations")
    outputs = [tuple(map(int, line.split())) for line in lines[:len(cases)]]
    first, wrong, checksum = None, 0, 0
    for i, ((row, expected), actual) in enumerate(zip(cases, outputs), 1):
        if len(actual) != len(expected):
            raise ValueError(f"Incorrect result arity at case {i}")
        if actual != expected:
            wrong += 1
            if first is None:
                first = dict(case=i, input=list(row), expected=list(expected), got=list(actual))
        checksum += i * sum(k * v for k, v in enumerate(expected, 1))

    report = dict(cases=len(cases), wrong=wrong, first=first,
                  sha256=hashlib.sha256(_encode(outputs)).hexdigest())
    if timed:
        # Never count timings for an incorrect program.
        report["raw_ns"] = []
        if not wrong:
            for line in lines[len(cases):]:
                ns, observed = map(int, line.split())
                if ns <= 0 or observed != checksum * ROUNDS:
                    raise ValueError("Invalid duration or checksum in timed batch")
                report["raw_ns"].append(ns)
    return report

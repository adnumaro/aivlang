# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay agent artifacts or run a fresh local timing trial without contacting a model."""
import argparse
import collections
import difflib
import hashlib
import json
import os
import platform
import random
import statistics
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

import tiktoken

import harness as h
import oracle

HERE = h.HERE
PLAN = json.loads((HERE / "plan.json").read_text())
SAVED = HERE / "results.json"
ENC = tiktoken.get_encoding("o200k_base")


def tokens(path):
    return len(ENC.encode_ordinary(path.read_text()))


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def metadata():
    cmds = {
        "aiv": [h.CLI, "--version"], "gleam": ["gleam", "--version"],
        "go": ["go", "version"], "rust": ["rustc", "--version"],
        "cpp": ["clang++", "--version"], "elixir": ["elixir", "--version"],
        "otp": ["erl", "-noshell", "-eval", 'io:format("~s", [erlang:system_info(system_version)]),halt().']
    }
    meta = {"os": platform.platform(), "arch": platform.machine(), "logical_cpus": os.cpu_count(),
            "python": platform.python_version(), "tiktoken": tiktoken.__version__}
    if sys.platform == "darwin":
        meta["cpu"] = h.execute(HERE, "sysctl", "-n", "machdep.cpu.brand_string").decode().strip()
    for name, cmd in cmds.items():
        lines = h.execute(HERE, *cmd).decode().strip().splitlines()
        meta[name] = lines[-1] if name == "elixir" else lines[0]
    return meta


def signatures():
    files = [HERE / name for name in ("plan.json", "oracle.py", "run.py", "harness.py")]
    for name in ("prompts", "submissions", "drivers"):
        files.extend(p for p in (HERE/name).rglob("*") if p.is_file() and not p.name.startswith("."))
    return {str(p.relative_to(HERE)): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(files)}


def agent_result(temp, lang):
    first = {task: h.source(lang, "first", task) for task in h.TASKS}
    last = {task: h.source(lang, "repair3", task) for task in h.TASKS}
    change = h.source(lang, "change", "ledger")
    require(change.parent.name == "change", "Missing change submission")
    repairs = lang in PLAN["repair"]
    if repairs:
        # The first failing file blocks the combined package. Only fee changed.
        require(first["ledger"] == last["ledger"] and first["fee"] != last["fee"], "Repair drift")
        attempt = temp / "failed"
        h.setup(attempt, lang, {task: path.read_text() for task, path in first.items()})
        try:
            h.compile_app(attempt, lang)
        except RuntimeError as err:
            require("parenthesis" in str(err) and "fee." in str(err), err)
        else:
            raise ValueError("First submission now compiles. Re-evaluate the diagnostic.")
    base, _ = h.attempt(temp / "base", lang, "repair3")
    extended, _ = h.attempt(temp / "extended", lang, "change")
    for result in (base, extended):
        require(not any(item["errors"] for item in result.values()), (lang, result))
    diff = list(difflib.ndiff(first["ledger"].read_text().splitlines(), change.read_text().splitlines()))
    sizes = {task: tokens(path) for task, path in last.items()}
    files = (HERE / "submissions" / lang).rglob("*." + h.LANG[lang])
    return {
        "base": base, "extended": extended, "fee_attempts": 1 + int(repairs),
        "ledger_attempts": 1, "change_attempts": 1,
        "change_lines": {"added": sum(x.startswith("+ ") for x in diff),
                         "removed": sum(x.startswith("- ") for x in diff)},
        "tokens": {**sizes, "first_fee": tokens(first["fee"]), "change": tokens(change),
                   "all_submitted": sum(map(tokens, files)),
                   "abi": tokens(HERE / "prompts" / (lang+".txt")),
                   "feedback": len(ENC.encode_ordinary(PLAN["repair"].get(lang, "")))},
    }


def dataset(task):
    count = PLAN["inputs"]
    require(count > 0 and not count & (count - 1), "Use a power of two for masking")
    data = random.Random(PLAN["seed"]).sample(oracle.cases(True)[task], count)
    outputs = [h.answer(task, row, True) for row in data]
    checksum = sum(sum(i*v for i,v in enumerate(row,1)) for row in outputs)
    return data, outputs, checksum


def performance(temp, order):
    entries = {lang: {"build_ns": [], "startup_ns": [], "samples": {}} for lang in order}
    tasks = {task: dataset(task) for task in h.TASKS}
    rng = random.Random(PLAN["seed"])
    for r in range(PLAN["build_rounds"]):
        rng.shuffle(order)
        for lang in order:
            d = temp / lang / str(r)
            h.setup(d, lang, {task: h.source(lang, "change", task).read_text() for task in h.TASKS})
            row = entries[lang]
            row["build_ns"].append(h.compile_app(d, lang))
            data = h.encode([(1, 1, 0)])
            start = time.monotonic_ns()
            output = h.run(d, lang, "fee", data)
            row["startup_ns"].append(time.monotonic_ns() - start)
            require(output == [(275,)], (lang, output))
    jobs = [(lang, task, workers) for lang in order for task in h.TASKS for workers in PLAN["workers"]]
    rng.shuffle(jobs)
    calls = PLAN["calls"]
    for lang, task, workers in jobs:
        data, _, checksum = tasks[task]
        require(calls % len(data) == 0 and calls % workers == 0, "Inexact work partition")
        expected = calls // len(data) * checksum
        rows = h.run(temp / lang / str(r), lang, task, h.encode(data), calls, workers, PLAN["samples"])
        require(len(rows) == PLAN["samples"] + 1 and
                all(ns > 0 and result == expected for ns, result in rows), (lang, task, expected, rows))
        ns = [row[0] for row in rows[1:]]
        med = statistics.median(ns)
        entries[lang]["samples"][f"{task}_{workers}"] = {
            "checksum": expected, "warmup_ns": rows[0][0], "ns": ns,
            "median_ns": med, "mad_ns": statistics.median(abs(t-med) for t in ns),
            "million_per_second": round(calls * 1000 / med, 3)
        }
        print(lang, task, workers, round(calls * 1000 / med, 3), file=sys.stderr, flush=True)
    return entries


def evidence(temp):
    oracle._self_test()
    result = {}
    for lang in PLAN["languages"]:
        result[lang] = agent_result(temp / lang, lang)
        print(lang, "accepted", file=sys.stderr, flush=True)
    rows = oracle.cases(True)
    return {"signatures": signatures(), "agents": result,
            "prompts": {k: tokens(HERE/"prompts"/(k+".md")) for k in ("base", "change")},
            "cases": {task: dict(collections.Counter(
                str(h.answer(task, row, True)[-1]) if task == "ledger" else
                "invalid" if oracle.fee(*row) == -1 else "valid" for row in inputs
            )) for task, inputs in rows.items()}}


def audit_timings(entries):
    for lang in PLAN["languages"]:
        row = entries[lang]
        for metric in ("build_ns", "startup_ns"):
            require(len(row[metric]) == PLAN["build_rounds"] and min(row[metric]) > 0, metric)
        for task in h.TASKS:
            data, _, checksum = dataset(task)
            for w in PLAN["workers"]:
                m = row["samples"][f"{task}_{w}"]
                med = statistics.median(m["ns"])
                require(len(m["ns"]) == PLAN["samples"] and min(m["ns"]) > 0 and m["warmup_ns"] > 0
                        and m["checksum"] == PLAN["calls"] // len(data) * checksum
                        and med == m["median_ns"] and statistics.median(abs(t-med) for t in m["ns"]) == m["mad_ns"]
                        and round(PLAN["calls"]*1000/med,3) == m["million_per_second"], (lang, task, w))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Replay correctness and audit the recorded timings")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        root = Path(work)
        stable = evidence(root / "checks")
        if args.check:
            saved = json.loads(SAVED.read_text())
            require(stable == saved["evidence"], "Source, tests or results changed")
            audit_timings(saved["timings"])
            print("Replayed accepted submissions, controls and changes. Audited recorded timing statistics.")
        else:
            results = {"machine": metadata(), "evidence": stable,
                       "timings": performance(root / "speed", list(PLAN["languages"]))}
            audit_timings(results["timings"])
            print(json.dumps(results, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

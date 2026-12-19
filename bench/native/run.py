# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay the extended ledger across six submissions and two transition targets."""
import argparse
import hashlib
import json
from pathlib import Path
import random
from statistics import median
import sys
from tempfile import TemporaryDirectory
import time

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path.insert(0, str(BENCH))
import harness as h
import oracle
from run import PLAN, dataset, metadata, require
from transfers.replay import FEE, prepare

AIVC = h.PROJECT / "bin/aivc"
SAVED = HERE / "results.json"
RULES = BENCH / "transfers/rules/1/changed.aivl"
SOURCES = {lang: {task: h.source(lang, "change", task) for task in h.TASKS}
           for lang in PLAN["languages"]}
DRIVERS = {lang: lang for lang in SOURCES} | {"rules_beam": "aiv", "rules_i64": "cpp", "compact": "cpp"}
WORKERS = PLAN["workers"]
CALLS = PLAN["calls"]
BUILDS = 7
BLOCKS = 3
SAMPLES = PLAN["samples"]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def signatures():
    files = [HERE / "run.py", HERE / "adapter.cpp", RULES, FEE]
    files += [file for pair in SOURCES.values() for file in pair.values()]
    files += [BENCH / name for name in ("plan.json", "run.py", "harness.py", "oracle.py",
              "transfers/replay.py", "transfers/contract.toml", "drivers/beam.escript",
              "drivers/native.cpp", "drivers/native.go", "drivers/native.rs")]
    return {str(file.relative_to(BENCH)): digest(file.read_bytes()) for file in files}


def compile_all(root, check):
    builds = {arm: [] for arm in [*DRIVERS, "frontend", "clang"]}
    headers = {"rules_i64": set(), "compact": set()}
    rng = random.Random(PLAN["seed"])
    for r in range(1 if check else BUILDS):
        project = root / str(r)
        order = list(DRIVERS)
        rng.shuffle(order)
        for arm in order:
            d, lang = project / arm, DRIVERS[arm]
            generation = 0
            if arm in headers:
                prepare(d / "input", "rules", RULES.read_text())
                h.setup(d, lang, {"fee": SOURCES["cpp"]["fee"].read_text(),
                                  "ledger": (HERE / "adapter.cpp").read_text()})
                start = time.monotonic_ns()
                flags = ["--compact"] if arm == "compact" else []
                header = h.execute(d, AIVC, "cpp", "ledger.step", "input", *flags)
                (d / "ledger.hpp").write_bytes(header)
                generation = time.monotonic_ns() - start
                headers[arm].add(digest(header))
            elif arm == "rules_beam":
                prepare(d, "rules", RULES.read_text())
            else:
                h.setup(d, lang, {task: p.read_text() for task, p in SOURCES[arm].items()})
            compile_ns = h.compile_app(d, lang)
            builds[arm].append(generation + compile_ns)
            if arm == "rules_i64":
                builds["frontend"].append(generation)
                builds["clang"].append(compile_ns)
        print(f"Finished build round {r + 1}", file=sys.stderr, flush=True)
    require(all(len(hashes) == 1 for hashes in headers.values()), "Identical rules produced different C++ headers")
    return project, builds, {k: v.pop() for k, v in headers.items()}


def validate(project, header):
    oracle._self_test()
    rows = oracle.cases(True)["ledger"]
    require(len(rows) == len(set(rows)) == 9900, "Extended ledger coverage changed")
    expected = [h.answer("ledger", row, True) for row in rows]
    data = h.encode(rows)
    outputs = {}
    for arm, lang in DRIVERS.items():
        actual = h.run(project / arm, lang, "ledger", data)
        require(len(actual) == len(rows), (arm, "Wrong observation count", len(actual)))
        for i, (got, want) in enumerate(zip(actual, expected)):
            require(got == want, (arm, i, rows[i], got, want))
        outputs[arm] = digest(h.encode(actual))
    require(len(set(outputs.values())) == 1, "Implementations disagree")

    sample, _, checksum = dataset("ledger")
    require(CALLS % len(sample) == 0 and all(CALLS % n == 0 for n in WORKERS)
            and SAMPLES % BLOCKS == 0, "Incomplete workload")
    timed = h.encode(sample)
    stable = dict(files=signatures(), header_sha256=header, cases=len(rows),
                  inputs_sha256=digest(data), outputs_sha256=outputs, timed_inputs=len(sample),
                  timed_sha256=digest(timed), checksum=checksum * (CALLS // len(sample)),
                  calls=CALLS, workers=WORKERS, samples=SAMPLES, blocks=BLOCKS, builds=BUILDS)
    print("All implementations passed every case.", file=sys.stderr, flush=True)
    # Preserve the first result and confirm its target, workload, and reference outputs
    # remain unchanged after introducing a second strategy.
    prior = json.loads((HERE / "initial.json").read_text())["evidence"]
    baseline = dict(stable, header_sha256=header["compact"], files=dict(stable["files"]),
                    outputs_sha256={k:v for k,v in outputs.items() if k != "compact"})
    baseline["files"]["native/run.py"] = digest((HERE / "initial.txt").read_bytes())
    require(prior == baseline, "Original native workload or checked arithmetic changed")
    return stable, timed


def measure(project, data, checksum, check):
    series = {arm: {str(w): dict(warmups=[], samples=[]) for w in WORKERS} for arm in DRIVERS}
    rng = random.Random(PLAN["seed"])
    n = 1 if check else SAMPLES // BLOCKS
    for block in range(1 if check else BLOCKS):
        jobs = [(arm, w) for arm in DRIVERS for w in WORKERS]
        rng.shuffle(jobs)
        for arm, w in jobs:
            rows = h.run(project / arm, DRIVERS[arm], "ledger", data, CALLS, w, n)
            require(len(rows) == n + 1 and all(ns > 0 and value == checksum for ns, value in rows),
                    (arm, w, "Wrong sample count, time or checksum", rows))
            result = series[arm][str(w)]
            result["warmups"].append(rows[0][0])
            result["samples"].extend(ns for ns, _ in rows[1:])
        print(f"Finished throughput block {block + 1}", file=sys.stderr, flush=True)
    return series


def stats(ns, count):
    require(len(ns) == count and all(type(t) is int and t > 0 for t in ns), "Invalid series")
    center = median(ns)
    return dict(median_ns=center, mad_ns=median(abs(t - center) for t in ns))


def summarize(raw):
    builds, timings = raw["build_ns"], raw["throughput_ns"]
    require(set(builds) == set(DRIVERS) | {"frontend", "clang"}, "Build coverage")
    require(builds["rules_i64"] == [a + b for a, b in zip(builds["frontend"], builds["clang"])],
            "Unpaired generation and compilation times")
    require(set(timings) == set(DRIVERS), "Throughput coverage")
    speed = {}
    for arm, workers in timings.items():
        require(set(workers) == set(map(str, WORKERS)), "Worker coverage")
        speed[arm] = {}
        for w, batch in workers.items():
            stats(batch["warmups"], BLOCKS)
            row = stats(batch["samples"], SAMPLES)
            row["million_per_second"] = round(1000 * CALLS / row["median_ns"], 3)
            speed[arm][w] = row
    return dict(build={key: stats(ns, BUILDS) for key, ns in builds.items()}, throughput=speed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Replay and audit archived measurements")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        project, builds, header = compile_all(Path(work), args.check)
        stable, inputs = validate(project, header)
        if args.check:
            saved = json.loads(SAVED.read_bytes())
            require(stable == saved["evidence"], "Changed sources, header or observations")
            require(saved["summary"] == summarize(saved["raw"]), "Invalid timing summary")
            measure(project, inputs, stable["checksum"], True)
            print("Matched all extended ledger outputs, checksums and saved timing statistics.")
            return
        series = measure(project, inputs, stable["checksum"], False)
    raw = dict(build_ns=builds, throughput_ns=series)
    machine = metadata()
    machine["aivc"] = h.execute(HERE, AIVC, "--version").decode().strip()
    print(json.dumps(dict(machine=machine, evidence=stable, raw=raw, summary=summarize(raw)),
                     indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

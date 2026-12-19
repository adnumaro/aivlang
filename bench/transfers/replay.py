# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay the three archived transfer variants with the installed compiler."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path.insert(0, str(BENCH))
import harness as h
from run import ENC, dataset, require, tokens

ARMS = ("plain", "helpers", "rules")
ATTEMPTS = (1, 2, 3)
CALLS = 2 ** 21
ROUNDS = (3, 2, 2)
FEE = h.source("aiv", "repair1", "fee")
SAVED = HERE / "results.json"


def prepare(directory, arm, body):
    # The archived answers contain only the body. The caller owns the signature.
    if arm == "rules":
        module = body
        contract = (HERE / "contract.toml").read_text()
    else:
        library = (HERE / "api.aivl").read_text() if arm == "helpers" else ""
        module = library + "\n" + (HERE / "signature.aivl").read_text() + body + "}\n"
        contract = ""
    h.setup(directory, "aiv", {"fee": FEE.read_text(), "ledger": module})
    policy = directory / "aiv.toml"
    policy.write_text("edition = 2\n" + policy.read_text() + contract)


def validate(root, arm, attempt, stage):
    folder = Path(arm) / str(attempt)
    answer = HERE / folder / (stage + ".aivl")
    project = root / folder / stage
    prepare(project, arm, answer.read_text())
    h.compile_app(project, "aiv")
    result = h.validate(project, "aiv", "ledger", stage == "changed")
    require(result["cases"] == (9900 if stage == "changed" else 9000), result)
    require(result["errors"] == 0, (answer, result))
    return dict(tokens=tokens(answer), **result)


def controls(root):
    body = (HERE / "rules/1/base.aivl").read_text()
    checks = {}
    for key, clause, expected in (
        ("duplicate", "1: reserved -> shipped", "R007"),
        ("self_transfer", "9: available -> available", "R006"),
        ("direct_assignment", "set reserved = qty", "R008"),
    ):
        d = root / key
        prepare(d, "rules", body.replace("set version", clause + "\nset version", 1))
        run = subprocess.run([h.CLI, "check", "--json", "."], cwd=d, capture_output=True, timeout=30)
        require(run.returncode == 1, (key, run.stderr))
        diagnostic = json.loads(run.stderr)
        require(diagnostic["code"] == expected and diagnostic["line"] == 12, diagnostic)
        checks[key] = dict(code=diagnostic["code"], line=diagnostic["line"])

    d = root / "wrong_target"
    prepare(d, "rules", body.replace("available -> reserved", "available -> shipped", 1))
    h.compile_app(d, "aiv")
    checks["wrong_target"] = h.validate(d, "aiv", "ledger", False)
    require(checks["wrong_target"]["errors"] > 0, "Oracle missed the wrong target")
    return checks


def evidence(root, data, checksum):
    brief = (BENCH / "prompts/base.md").read_text()
    ledger = brief[brief.index("## Complex"):]
    shared = len(ENC.encode_ordinary(ledger)) + tokens(HERE / "schema.txt")
    change = tokens(BENCH / "prompts/change.md")
    arms = {}
    for arm in ARMS:
        card = tokens(HERE / (arm + ".txt"))
        attempts = []
        for attempt in ATTEMPTS:
            base = validate(root, arm, attempt, "base")
            changed = validate(root, arm, attempt, "changed")
            bodies = base["tokens"] + changed["tokens"]
            attempts.append(dict(base=base, changed=changed, bodies=bodies,
                                 visible=shared + change + card + bodies))
        arms[arm] = dict(card=card, attempts=attempts,
                         median_bodies=median(row["bodies"] for row in attempts),
                         median_visible=median(row["visible"] for row in attempts))
        print(arm, "passed", file=sys.stderr)

    inputs = [p for p in HERE.rglob("*") if p.suffix in {".txt", ".aivl", ".toml", ".py"}]
    inputs += [BENCH / name for name in ("plan.json", "oracle.py", "run.py", "harness.py",
                                         "drivers/beam.escript", "prompts/base.md", "prompts/change.md")]
    hashes = {str(f.relative_to(BENCH)): hashlib.sha256(f.read_bytes()).hexdigest()
              for f in [*inputs, FEE]}
    return dict(shared=shared, change=change, arms=arms, controls=controls(root),
                hashes=hashes, tokenizer=ENC.name, input_sha256=hashlib.sha256(data).hexdigest(),
                calls=CALLS, checksum=checksum, rounds=list(ROUNDS), workers=1)


def summarize(series):
    require(set(series) == set(ARMS), "Missing timing arm")
    by_arm = {}
    for arm, attempts in series.items():
        require(len(attempts) == len(ATTEMPTS), "Missing submission")
        durations = []
        for samples in attempts:
            require(len(samples) == sum(ROUNDS) and
                    all(type(ns) is int and ns > 0 for ns in samples), "Invalid timing")
            durations.append(median(samples))
        ns = median(durations)
        by_arm[arm] = dict(medians_ns=durations, median_ns=ns, million_per_second=round(1000 * CALLS / ns, 3))
    return by_arm


def measure(root, data, checksum, check):
    series = {arm: [[] for _ in ATTEMPTS] for arm in ARMS}
    # Rotate arms and attempt order. Each call starts a fresh VM and warms up once.
    for index, n in enumerate((1,) if check else ROUNDS):
        for attempt in ATTEMPTS[index:] + ATTEMPTS[:index]:
            for arm in ARMS[index:] + ARMS[:index]:
                d = root / arm / str(attempt) / "changed"
                samples = h.run(d, "aiv", "ledger", data, CALLS, 1, n)
                require(len(samples) == n + 1 and
                        all(ns > 0 and result == checksum for ns, result in samples),
                        (arm, attempt, "Timing checksum or sample count mismatch"))
                series[arm][attempt - 1].extend(ns for ns, _ in samples[1:])
    return series


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rows, _, checksum = dataset("ledger")
    require(CALLS % len(rows) == 0, "Incomplete benchmark pass")
    checksum *= CALLS // len(rows)
    data = h.encode(rows)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        stable = evidence(root, data, checksum)
        if args.check:
            saved = json.loads(SAVED.read_bytes())
            require(saved["evidence"] == stable, "Archived transfer observations changed")
            require(saved["summary"] == summarize(saved["raw_ns"]), "Inconsistent timing summary")
            measure(root, data, checksum, True)
            print("Matched nine transfer submissions before and after the change, controls and timed inputs.")
            return
        series = measure(root, data, checksum, False)
    version = h.execute(HERE, h.CLI, "--version").decode().strip()
    otp = h.execute(HERE, "erl", "-noshell", "-eval",
                    'io:format("~s", [erlang:system_info(system_version)]),halt().').decode().strip()
    machine = dict(aiv=version, otp=otp, os=platform.platform(), arch=platform.machine(),
                   python=platform.python_version(), tiktoken=tiktoken.__version__)
    print(json.dumps(dict(machine=machine, evidence=stable, raw_ns=series,
                          summary=summarize(series)), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

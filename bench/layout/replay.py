# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Run the two original equations and six saved edits. No model calls."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
from statistics import median
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
from briefs import ARMS, HERE, brief
from oracle import PREDICTION, cases, expected

KIT = HERE.parents[1] / "bin/aivk"
WORKER = (HERE / "worker.aivl").read_text()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def capture(directory):
    copies = {}
    for arm in ARMS:
        for i in "123":
            src = directory / (arm + i)
            if (src / "brief").read_bytes() != brief(arm).encode():
                raise ValueError(f"Different brief for {src.name}")
            for name in ("answer", "predictions"):
                data = (src / name).read_bytes()
                dest = HERE / src.name / f"{name}.txt"
                if dest.exists() and dest.read_bytes() != data:
                    raise ValueError(f"Refusing to overwrite {src.name}/{dest.name}")
                copies[dest] = data
    for dest, data in copies.items():
        dest.parent.mkdir(exist_ok=True)
        dest.write_bytes(data)


def invoke(root, *args, data=b""):
    return subprocess.run([KIT, *args], input=data, capture_output=True, timeout=60, cwd=root,
                          env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1", "ERL_CRASH_DUMP": os.devnull})


def evaluate(arm, source, wire, answers):
    # Descriptive style check for this small corpus, separate from type and behavior checks.
    heads = [line for line in source.splitlines() if re.search(r"\bcase\s", line)]
    style = (source.partition("\n")[0] == "scan items depth =" and len(heads) >= 2
             and all(("{" in line) == (arm == "braced") for line in heads))
    row = dict(style=style, delivered=False, correct=0)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        (root / "src").mkdir()
        (root / "aiv.toml").write_bytes((HERE / "aiv.toml").read_bytes())
        (root / "src/main.aivl").write_text(WORKER + source)
        check = invoke(root, "inspect", "--json")
        if check.returncode:
            return dict(row, diagnostic=json.loads(check.stderr)["code"])
        if json.loads(check.stdout)["effects"] != {"main.main": [], "main.scan": []}:
            return dict(row, diagnostic="scope")
        signature = json.loads(invoke(root, "describe", "main.scan", "--json").stdout)["inferred"]
        if (signature["params"] != ["items:List(json.Value)", "depth:Int"]
                or signature["returns"] != "Int" or "main.scan" not in signature["calls"]):
            return dict(row, diagnostic="signature_or_recursion")
        try:
            run = invoke(root, "run", data=wire)
        except subprocess.TimeoutExpired:
            return dict(row, diagnostic="timeout")
        lines = run.stdout.splitlines()
        for line, want in zip(lines, answers):
            try:
                reply = json.loads(line)
            except ValueError:
                continue
            row["correct"] += reply == {"result": want} and type(reply["result"]) is int
        row.update(frames=len(lines), exit=run.returncode)
        row["delivered"] = style and run.returncode == 0 and len(lines) == len(answers) == row["correct"]
        return row


def replay():
    import tiktoken
    enc = tiktoken.get_encoding("o200k_base")

    def tokens(text):
        return len(enc.encode_ordinary(text))

    corpus = list(cases())
    wire = "".join(json.dumps({"items": items}, separators=(",", ":")) + "\n" for items in corpus).encode()
    original = [expected(items, original=True) for items in corpus]
    answers = [expected(items) for items in corpus]
    prediction = expected(PREDICTION, original=True)
    probe = json.dumps({"items": PREDICTION}).encode() + b"\n"
    report = dict(model="GPT-5.6 Luna", effort="xhigh", attempts=1, lesson=False, encoding="o200k_base",
                  cases=len(corpus), frames_sha256=digest(wire), expected_sha256=digest(json.dumps(answers).encode()),
                  outcomes=dict(sorted(Counter(answers).items())), groups={})
    for arm in ARMS:
        baseline = (HERE / f"{arm}.aivl").read_text()
        control = evaluate(arm, baseline, probe + wire, [prediction, *original])
        if not control["delivered"]:
            raise ValueError(f"Original {arm} failed: {control}")
        prompt = brief(arm)
        trials = []
        for i in "123":
            folder = HERE / (arm + i)
            source = (folder / "answer.txt").read_bytes()
            guess = (folder / "predictions.txt").read_bytes()
            row = evaluate(arm, source.decode(), wire, answers)
            row.update(predicted=guess.decode().strip() == str(prediction), answer=tokens(source.decode()),
                       visible=tokens(prompt) + tokens(guess.decode()) + tokens(source.decode()),
                       answer_sha256=digest(source), prediction_sha256=digest(guess))
            trials.append(row)
        report["groups"][arm] = dict(
            prompt=tokens(prompt), prompt_sha256=digest(prompt.encode()), original=tokens(baseline),
            control=control, trials=trials, passed=sum(t["delivered"] for t in trials),
            predicted=sum(t["predicted"] for t in trials),
            median={k: median(t[k] for t in trials) for k in ("answer", "visible")})
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--import-answers", type=Path)
    args = parser.parse_args()
    for line in (HERE / "frozen.txt").read_text().splitlines():
        sha, name = line.split("  ")
        if digest((HERE / name).read_bytes()) != sha:
            raise ValueError(f"Trial input changed: {name}")
    if args.import_answers:
        capture(args.import_answers)
        print("Copied six predictions and edits after comparing the briefs.")
    else:
        text = json.dumps(replay(), indent=2) + "\n"
        if args.check:
            if text != (HERE / "results.json").read_text():
                raise SystemExit("Layout trial changed")
            print("Checked two original traversals and six saved predictions and edits.")
        else:
            print(text, end="")

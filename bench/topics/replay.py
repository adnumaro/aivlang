# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay author outputs against both existing evaluators. Never calls a model."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

import tiktoken

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path[:0] = [str(BENCH), str(BENCH / "luna")]
from drafts import replay as console
from luna import replay as worker

KIT = BENCH.parent / "bin/aivk"
ENC = tiktoken.get_encoding("o200k_base")


def model(arm):
    if arm in ("astra", "pro"):
        return "GPT-6.3 Astra Ultra"
    if arm in ("deep", "clear"):
        return "GPT-5.6 Luna xhigh"
    return "GPT-5.6 Luna low"


def tokens(text):
    return len(ENC.encode(text))


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def teach(flags):
    return subprocess.check_output([KIT, "teach", *flags.split()], text=True, timeout=10)


def lesson(name, live=True):
    text = (HERE / f"{name}.txt").read_text()
    flags = (HERE / f"{name}.args").read_text().strip()
    if live and text != teach(flags):
        raise ValueError(f"{name} changed")
    return text, tokens("aivk teach " + flags + "\n")


def small(arm, card, selector):
    prompt = (BENCH / "drafts/rows.txt").read_text()
    if card is not None:
        prompt = prompt.rsplit("\n\n", 1)[0] + "\n\n" + card
    trials = []
    for i in range(1, 4):
        source = (HERE / f"bands/{arm}{i}.txt").read_text()
        result = dict(sha256=digest(source), source=tokens(source), total=tokens(source) + tokens(prompt))
        check = subprocess.run([KIT, "single", "--check", "--json"], input=source, text=True,
                               capture_output=True, timeout=20)
        if check.returncode:
            result.update(rejected=json.loads(check.stderr)["code"], passed=False)
        else:
            result.update(cases=console.execute(source.encode()), passed=True)
        trials.append(result)
    return dict(model=model(arm), prompt=tokens(prompt), prompt_sha256=digest(prompt), selector=selector, trials=trials,
                median=statistics.median(t["total"] for t in trials),
                passed=sum(t["passed"] for t in trials))


def delivery(folder, card, selector, extra):
    phases = {f.name for f in folder.iterdir() if f.name != ".DS_Store"}
    allowed = {"draft.txt"}
    if "repair.txt" in phases:
        allowed.update(("repair.txt", "feedback.txt"))
    if "change.txt" in phases:
        allowed.add("change.txt")
        if "retry.txt" in phases:
            allowed.update(("retry.txt", "retry-feedback.txt"))
    if phases != allowed:
        raise ValueError(f"Unexpected files or missing stage in {folder.name}")
    prompt = (BENCH / "luna/spec.txt").read_text() + "\n" + card
    total = tokens(prompt)
    report = dict(brief=total, brief_sha256=digest(prompt))
    for phase in ("draft", "repair", "change", "retry"):
        source = folder / f"{phase}.txt"
        if not source.exists():
            continue
        if phase != "draft":
            if phase == "change":
                prompt = (BENCH / "luna/change.txt").read_text() + "\n" + extra[0]
                selector += extra[1]
            else:
                prompt = (folder / ("feedback.txt" if phase == "repair" else "retry-feedback.txt")).read_text()
            report[phase + "_prompt_sha256"] = digest(prompt)
            total += tokens(prompt)
        entry = worker.evaluate("aiv", source.read_bytes(), phase in ("change", "retry"))
        total += entry["source"]
        report[phase] = {**entry, "cumulative": total}
    for first, retry in [("draft", "repair"), ("change", "retry")]:
        if first in report and report[first]["passed"] == (retry in report):
            raise ValueError(f"Incorrect repair budget in {folder.name}")
    if report.get("repair", report["draft"])["passed"] != ("change" in report):
        raise ValueError(f"Change eligibility in {folder.name}")
    report.update(selector=selector, total=total,
                  passed=report.get("retry", report.get("change", {})).get("passed", False))
    return report


def group(arm, lesson_name):
    card, selector = lesson(lesson_name, live=lesson_name in ("typed", "explicit"))
    extra = lesson("change")
    trials = [delivery(HERE / f"authors/{arm}{i}", card, selector, extra) for i in range(1, 4)]
    successes = sum(t["passed"] for t in trials)
    total = sum(t["total"] for t in trials)
    plus = sum(t["selector"] for t in trials)
    return dict(model=model(arm), trials=trials,
                first=sum(t["draft"]["passed"] for t in trials),
                ready=sum("change" in t for t in trials), passed=successes, total=total,
                per_success=round(total/successes) if successes else None,
                with_selectors=round((total+plus)/successes) if successes else None)


def selectors():
    # Build the guide from public selectors, with the exact bytes seen by the agent.
    samples = {}
    for flag in teach("").split(" MODULE.FUNCTION")[0].split():
        name, _, choices = flag.partition("[=")
        keys = [name + "=" + item for item in choices[:-1].split(",")] if choices else [name]
        for key in keys:
            sample = teach(key)
            samples[key] = dict(text=sample, tokens=tokens(sample))
        if teach(name) != "".join(samples[key]["text"] for key in keys):
            raise ValueError(f"{name} default drift")
    commands = ["--function --loops --conditions", "--conditions=guard,case --loops=tail",
                "--function", "--field=int", "--conditions=guard", "--loops=tail"]
    return dict(samples=samples, commands={cmd: tokens(teach(cmd)) for cmd in commands})


def syntax():
    programs = {}
    for name in ("hello", "fields"):
        pair = {}
        for variant in ("explicit", "compact"):
            source = (HERE / f"{name}-{variant}.aivl").read_bytes()
            if name == "hello":
                output = subprocess.check_output([KIT, "single"], input=source, timeout=30)
                if output != b"Hello, Aiv!\n":
                    raise ValueError(output)
            else:
                with tempfile.TemporaryDirectory() as work:
                    args, error = worker.prepare(Path(work), "aiv", source)
                    if error:
                        raise ValueError(error)
                    requests = [{"id": k, "n": v} for k in ("hello", 3, None)
                                for v in (9, -1, "7", True, None, 1.5, {}, [])] + [{}]
                    inputs = "".join(worker.encode(r) + "\n" for r in requests).encode()
                    output = worker.run(work, args, inputs)
                    output.check_returncode()
                    want = [{"id": r.get("id"), "n": r["n"] if type(r.get("n")) is int else 0}
                            for r in requests]
                    if [worker.encode(json.loads(row)) for row in output.stdout.splitlines()] != list(map(worker.encode, want)):
                        raise ValueError(name)
            pair[variant] = {key: len(tiktoken.get_encoding(key).encode(source.decode()))
                             for key in ("o200k_base", "cl100k_base")}
        programs[name] = pair
    return programs


def paired_cost(deliveries):
    """Remove only lesson inputs and commands. Hold outputs and repairs fixed."""
    requirement = tokens((BENCH / "luna/spec.txt").read_text())
    change = (BENCH / "luna/change.txt").read_text()
    delta = tokens(change + "\n" + lesson("change")[0]) - tokens(change)
    rows = {}
    for arms in (("typed", "lookup"), ("deep", "clear"), ("astra", "pro")):
        trials = [t for arm in arms for t in deliveries[arm]["trials"]]
        recorded_text = sum(t["total"] for t in trials)
        commands = sum(t["selector"] for t in trials)
        instructions = sum(t["brief"] - requirement + ("change" in t) * delta for t in trials)
        rows[model(arms[0])] = dict(
            attempts=len(trials), complete=sum(t["passed"] for t in trials),
            first_pass=sum(t["passed"] and "repair" not in t and "retry" not in t for t in trials),
            recorded=recorded_text + commands, commands=commands, instructions=instructions,
            fixed_responses_without_lessons=recorded_text - instructions)
    return rows


def replay():
    arms = {"compact": "base", "batch": "batch", "typed": "typed", "deep": "typed", "astra": "typed",
            "lookup": "explicit", "clear": "explicit", "pro": "explicit"}
    console_cards = {"old": None, "raw": "band", "short": "short", "deep": "short", "astra": "short"}
    for subdir, keys, suffix in (("authors", arms, ""), ("bands", console_cards, ".txt")):
        expect = {f"{arm}{i}{suffix}" for arm in keys for i in range(1, 4)}
        if {f.name for f in (HERE / subdir).iterdir() if f.name != ".DS_Store"} != expect:
            raise ValueError(f"Roster changed in {subdir}")
    deliveries = {k: group(k, v) for k, v in arms.items()}
    return dict(encoding="o200k_base", selectors=selectors(), syntax=syntax(),
                console={k: small(k, *lesson(v)) if v else small(k, None, 0)
                         for k, v in console_cards.items()},
                delivery=deliveries, paired=paired_cost(deliveries))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = replay()
    if args.check:
        if result != json.loads((HERE / "results.json").read_text()):
            raise SystemExit("Author, lesson or result drift.")
        print("Replayed selected lessons, 15 console attempts and 24 warehouse sessions.")
    else:
        print(json.dumps(result, indent=2))

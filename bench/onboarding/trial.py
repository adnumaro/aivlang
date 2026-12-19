# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Verify fixed author deliveries and the exact installed lessons, including failures."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import sys
import tempfile

import tiktoken

from projects import ARMS, CLI, HERE, TARGET, card, command, packet, setup
from engine import evaluate, SAMPLES, ROUNDS

ENC = tiktoken.get_encoding("o200k_base")
SAVED = HERE / "results.json"


def archived_heading(packet):
    # The authors saw dev.5. Compare their exact prompt and charge its tokens.
    # Only the version field in a compiler heading can change during replay.
    tag = command(HERE, CLI, "--version").stdout.split()[1]
    return (packet.replace(f" · Kit {tag} · trialop.apply_event", " · Kit 0.2.0-dev.5 · trialop.apply_event")
            .replace(f"# Aiv {tag} · trialop.apply_event · transition",
                     "# Aiv 0.2.0-dev.5 · trialop.apply_event · transition"))


def tokens(s):
    return len(ENC.encode_ordinary(s))


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def attempt(root, task, arm, body, timed):
    file = setup(root, task, arm)
    stock = arm == "gleam"
    flags = ["--gleam"] if stock else []
    run = command(root, CLI, "fill", TARGET, ".", "--emit", *flags, data=body, check=False)
    if run.returncode:
        diagnostic = json.loads(run.stderr)
        require(not run.stdout and diagnostic["ok"] is False, "Unknown compiler failure")
        return {"rejected": diagnostic["code"]}, run.stderr, None
    file.write_text(run.stdout)
    if stock:
        command(root, CLI, "check-gleam", ".")
        command(root, "gleam", "build", "--target", "erlang")
    else:
        command(root, CLI, "build", ".")
    result = evaluate(root, "gleam" if stock else "aiv", task, timed)
    times = result.pop("raw_ns", None)
    if result["wrong"]:
        return result, json.dumps(result["first"]) + "\n", None
    return result, None, times


def trial(root, task, arm, timed):
    source = HERE / "submissions" / task / arm
    setup(root / "template", task, arm)
    original = archived_heading(packet(root / "template", task, arm))
    require(original == (source / "task.md").read_text(), f"{task}/{arm}: lesson drift")
    attempts, feedback, generated = [], 0, 0
    for stage in ("first", "repair"):
        text = (source / f"{stage}.txt").read_text()
        result, fault, times = attempt(root/stage, task, arm, text, timed)
        subtotal = tokens(text)
        generated += subtotal
        attempts.append({"submitted": subtotal, "result": result})
        if not fault or stage == "repair":
            break
        extra = archived_heading(card(root / "template", arm)) if arm in ("bare", "outline") else ""
        explanation = fault + extra + "Correct the original answer. Return the complete body only.\n"
        require(explanation == (source / "feedback.txt").read_text(), f"{task}/{arm}: feedback drift")
        feedback = tokens(explanation)
    for name in ("repair.txt", "feedback.txt"):
        require((source / name).exists() == (len(attempts) == 2), "Unexpected retry")
    return dict(passed=fault is None, attempts=attempts, prompt=tokens(original), feedback=feedback,
                submitted=generated, visible=tokens(original)+feedback+generated), times


def audit(timings, reports):
    require(set(timings) == {k for k,v in reports.items() if v["passed"]}, "Timing coverage")
    for run in timings.values():
        raw = run["raw_ns"]
        require(len(raw) == SAMPLES and all(type(n) is int and n>0 for n in raw), "Timing series")
        require(run["median_ns"] == statistics.median(raw), "Wrong median")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    reports, timings = {}, {}
    bootstrap = command(HERE, CLI, "teach", "--bootstrap").stdout
    inputs = {str(f.relative_to(HERE)): hashlib.sha256(f.read_bytes()).hexdigest()
              for f in sorted(HERE.rglob("*")) if f.is_file() and f != SAVED and
              f.suffix in {".txt", ".escript", ".py", ".json", ".md"} and f.name != "README.md"}
    with tempfile.TemporaryDirectory() as work:
        for task, arm in ARMS:
            key = task + "/" + arm
            report, times = trial(Path(work)/key, task, arm, True)
            reports[key] = report
            if times:
                timings[key] = dict(raw_ns=times, median_ns=statistics.median(times))
            print(key, len(report["attempts"]), report["passed"], report["submitted"],
                  report["visible"], file=sys.stderr, flush=True)
    evidence = dict(reports=reports, files=inputs, bootstrap_tokens=tokens(bootstrap),
                    batch_calls=3000*ROUNDS, tokenizer="o200k_base")
    audit(timings, reports)
    if args.check:
        saved = json.loads(SAVED.read_text())
        require(evidence == saved["evidence"], "Changed lessons, author files or results")
        audit(saved["timings"], reports)
        print(f"Matched {len(reports)} onboarding trials, feedback and all observations.")
    else:
        print(json.dumps(dict(evidence=evidence, timings=timings), indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

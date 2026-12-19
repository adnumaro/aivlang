# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Paired application deliveries using the same two libraries and external evaluator."""
import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
WF = HERE.parent / "workflow"
sys.path.insert(0, str(WF))
import speed
import trial
from trial import h, ENC
from speed import require, sha

PLAN = json.loads((HERE / "plan.json").read_text())
RUNS = {f"{arm}-{tool}-{n}": (arm, tool, str(n)) for arm in PLAN["arms"]
        for tool in PLAN["tools"] for n in range(1, PLAN["replicates"]+1)}
SAVED = HERE / "results.json"


def tokens(file):
    return len(ENC.encode_ordinary(file.read_text()))


def build(d, lang, file, driver="driver.escript"):
    modules = ["dict"] if file.relative_to(HERE).parts[0] == "dict" else ["dict", "flow"]
    (d / "src").mkdir(parents=True)
    shutil.copyfile(file, d / "src" / file.name)
    shutil.copyfile(WF / driver, d / "driver.escript")
    if lang == "aiv":
        trial.aiv_project(d)
        manifest = d / "aiv.toml"
        imports = json.dumps(["aiv/" + m for m in modules])
        manifest.write_text("edition=2\n" + manifest.read_text() + f"imports={imports}\n")
        h.execute(d, h.CLI, "build", ".")
    else:
        (d / "src/aiv").mkdir()
        for module in modules:
            shutil.copyfile(h.PROJECT / f"runtime/{module}.gleam", d / f"src/aiv/{module}.gleam")
        (d / "gleam.toml").write_text('name = "trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
        h.execute(d, "gleam", "build", "--target", "erlang")
    return ["escript", "driver.escript", lang]


def attempts(root, selected):
    batches = list(trial.cases())
    records, accepted = {}, {}
    for key in selected:
        lang, tool, n = RUNS[key]
        rows = []
        card = tokens(HERE / (lang+".txt")) + (tokens(HERE/"flow.txt") if tool == "flow" else 0)
        feedback = 0
        for stage in ("first", "repair1", "repair2"):
            file = HERE / tool / lang / n / stage / ("workflow." + h.LANG[lang])
            if not file.exists():
                break
            if stage != "first":
                feedback += tokens(file.with_name("feedback.txt"))
            try:
                with patch.object(trial, "build", build):
                    result = trial.evaluate(root / key / stage, lang, file, batches)
            except RuntimeError as err:
                text = str(err)
                if file.name not in text or not any(marker in text for marker in (
                    "error:", "T001", "P001", "E203", "E207")):
                    raise
                print(text[:900], file=sys.stderr)
                result = dict(outcome="compiler rejection", diagnostic=next(
                    (m for m in ("P001", "T001", "E203", "E207", "Syntax error", "Type mismatch")
                     if m in text), "other"), sha256=sha(file.read_bytes()), tokens=tokens(file))
            rows.append(result)
            print(key, stage, result["tokens"], result["outcome"], result.get("first") or "", file=sys.stderr)
            if result["outcome"] == "pass":
                accepted[key] = file
                break
        submitted = sum(row["tokens"] for row in rows)
        records[key] = dict(attempts=rows, submitted=submitted, card=card, feedback=feedback,
                            visible=tokens(WF/"brief.md")+card+feedback+submitted)
    return records, accepted


def measure(root, sources, records, check):
    batches = dict(speed.traces())
    stable = speed.evidence(sources, batches)
    stable["trial"] = records
    stable["cases"] = sha(json.dumps(list(trial.cases()),separators=(",",":")).encode())
    files = [WF / "brief.md", WF / "driver.escript", HERE / "plan.json", HERE / "measure.py",
             h.PROJECT/"runtime/flow.gleam", h.PROJECT/"runtime/dict.gleam",
             *HERE.rglob("*.txt")]
    stable["files"] = {str(f.relative_to(h.PROJECT)):sha(f.read_bytes()) for f in files}
    if check:
        saved = json.loads(SAVED.read_text())
        require(saved["evidence"] == stable, "recorded outputs changed")
        speed.audit(saved["timings"], batches)
    cmds = {key: build(root / key, RUNS[key][0], path, "speed/driver.escript")
            for key, path in sources.items()}
    runs = {profile: {name: [] for name in batches} for profile in sources}
    for plan in stable["rounds"][:1 if check else speed.ROUNDS]:
        for profile in plan["profiles"]:
            for name, times in speed.execute(root / profile, profile, cmds[profile], batches,
                                             plan["batches"], 1 if check else speed.WARMUP + speed.SAMPLES):
                runs[profile][name].append(times)
    if check:
        print(f"Matched {len(records)} paired deliveries and all timed inputs.")
        return
    timings = {profile: {name: speed.stats(rounds) for name, rounds in values.items()}
               for profile, values in runs.items()}
    speed.audit(timings, batches)
    print(json.dumps(dict(evidence=stable, machine=speed.metadata(), timings=timings), sort_keys=True, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--only", choices=RUNS, nargs="+")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        records, accepted = attempts(root, args.only or RUNS)
        if not args.only:
            require(all(r["attempts"] and (r["attempts"][-1]["outcome"] == "pass"
                    or len(r["attempts"]) == 3) for r in records.values()), "missing submission")
            profiles = {key: (RUNS[key][0], RUNS[key][0]) for key in accepted}
            with patch.object(speed, "PROFILES", profiles):
                measure(root / "speed", accepted, records, args.check)

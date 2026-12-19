# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Repeat the graph trial with the exact same dictionary module in both compilers."""
import argparse
import json
from pathlib import Path
import shutil
import sys
import tempfile
from unittest.mock import patch

import speed
import trial
from trial import h, ENC, HERE

LIBRARY = h.PROJECT / "runtime/dict.gleam"
SAVED = HERE / "indexed.json"
TRIALS = {f"{lang}{n}": lang for lang in ("aiv", "gleam") for n in range(1, 4)}


def build(d, lang, file, driver="driver.escript"):
    (d / "src").mkdir(parents=True)
    shutil.copyfile(file, d / "src" / file.name)
    shutil.copyfile(HERE / driver, d / "driver.escript")
    if lang == "aiv":
        trial.aiv_project(d)
        with (d / "aiv.toml").open("a") as manifest:
            manifest.write('imports=["aiv/dict"]\n')
        h.execute(d, h.CLI, "build", ".")
    else:
        (d / "src/aiv").mkdir()
        shutil.copyfile(LIBRARY, d / "src/aiv/dict.gleam")
        (d / "gleam.toml").write_text('name = "trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
        h.execute(d, "gleam", "build", "--target", "erlang")
    return ["escript", "driver.escript", lang]


def attempts(root, selected):
    batches = list(trial.cases())
    records, accepted = {}, {}
    for key in selected:
        lang = TRIALS[key]
        rows = []
        for stage in ("first", "repair1", "repair2", "repair3"):
            file = HERE / "indexed" / lang / key[-1] / stage / ("workflow." + h.LANG[lang])
            if not file.exists():
                break
            try:
                with patch.object(trial, "build", build):
                    result = trial.evaluate(root / key / stage, lang, file, batches)
            except RuntimeError as err:
                if "parenthesis cannot be understood here" not in str(err) or file.name not in str(err):
                    raise
                print(str(err)[:550], file=sys.stderr)
                result = dict(outcome="compiler rejection", diagnostic="grouping",
                              sha256=speed.sha(file.read_bytes()), tokens=len(ENC.encode_ordinary(file.read_text())))
            rows.append(result)
            print(key, stage, result["tokens"], result["outcome"], result.get("first") or "", file=sys.stderr)
            if result["outcome"] == "pass":
                accepted[key] = file
                break
        records[key] = dict(attempts=rows, total_submitted=sum(row["tokens"] for row in rows),
                            abi_tokens=len(ENC.encode_ordinary((HERE / f"{lang}-dict.txt").read_text())))
    return records, accepted


def measure(root, sources, records, check):
    batches = dict(speed.traces())
    stable = speed.evidence(sources, batches)
    stable["trial"] = records
    stable["files"] = trial.signatures()
    for path in (LIBRARY, HERE / "indexed.py"):
        stable["files"][str(path.relative_to(h.PROJECT))] = speed.sha(path.read_bytes())
    if check:
        saved = json.loads(SAVED.read_text())
        speed.require(saved["evidence"] == stable, "recorded dictionary trial changed")
        speed.audit(saved["timings"], batches)
    cmds = {key: build(root / key, TRIALS[key], path, "speed/driver.escript")
            for key, path in sources.items()}
    runs = {profile: {name: [] for name in batches} for profile in sources}
    for plan in stable["rounds"][:1 if check else speed.ROUNDS]:
        for profile in plan["profiles"]:
            for name, times in speed.execute(root / profile, profile, cmds[profile], batches,
                                             plan["batches"], 1 if check else speed.WARMUP + speed.SAMPLES):
                runs[profile][name].append(times)
    if check:
        print("Matched the saved dictionary submissions and checked all timed inputs.")
        return
    timings = {profile: {name: speed.stats(rounds) for name, rounds in values.items()}
               for profile, values in runs.items()}
    speed.audit(timings, batches)
    print(json.dumps(dict(evidence=stable, machine=speed.metadata(), timings=timings), sort_keys=True, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--only", choices=TRIALS, nargs="+")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        records, accepted = attempts(root, args.only or TRIALS)
        if not args.only:
            speed.require(set(accepted) == set(TRIALS), "missing an accepted dictionary implementation")
            profiles = {key: (lang, lang) for key, lang in TRIALS.items()}
            with patch.object(speed, "PROFILES", profiles):
                measure(root / "speed", accepted, records, args.check)

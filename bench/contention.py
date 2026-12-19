"""Exercise the packaged Aiv intent example with synchronized local BEAM clients."""
import argparse
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent
CLI = PROJECT / "bin/aivk"
ROUNDS, SAMPLES = 256, 5
PROFILES = [(shape, clients) for shape in ("shared", "distinct") for clients in (1, 4, 8)]


def execute(work, *args):
    env = os.environ.copy()
    env.pop("AIV_TRACE", None)
    result = subprocess.run(args, cwd=work, capture_output=True, timeout=30, env=env)
    if result.returncode:
        raise RuntimeError(result.stderr[:1200].decode(errors="replace"))
    return result.stdout


def measure(work):
    example = PROJECT / "examples/intent"
    shutil.copyfile(example / "aiv.toml", work / "aiv.toml")
    shutil.copytree(example / "src", work / "src")
    execute(work, CLI, "build")
    profiles = []
    for i, (shape, clients) in enumerate(PROFILES):
        modes = {}
        # Alternate which mode runs first. Each mode gets a fresh VM and ledger.
        for mode in (("off", "on") if i % 2 == 0 else ("on", "off")):
            run = json.loads(execute(work, "escript", HERE / "contention.escript",
                                     "build/main.escript", shape, str(clients), mode,
                                     str(ROUNDS), str(SAMPLES)))
            samples = run["measurements"]
            # Retain exact outcomes once after verifying every sample is identical.
            stable = ("outcomes", "events", "post_checks")
            for key in stable:
                if any(s[key] != samples[0][key] for s in samples):
                    raise ValueError(f"{shape}/{clients}/{mode}: inconsistent {key}")
            modes[mode] = {**{k: samples[0][k] for k in stable},
                           "overlapping_rounds": [s["overlapping_rounds"] for s in samples],
                           "elapsed_ns": [s["elapsed_ns"] for s in samples],
                           "latency_ns": [s["latency_ns"] for s in samples]}
        ratio = (statistics.median(modes["on"]["elapsed_ns"]) /
                 statistics.median(modes["off"]["elapsed_ns"]))
        profiles.append(dict(shape=shape, callers=clients, observer=modes,
                             median_observed_over_off=round(ratio, 4)))
    return dict(compiler=execute(work, CLI, "--version").decode().strip(),
                otp=run["otp"], schedulers=run["schedulers"], rounds=ROUNDS,
                samples=SAMPLES, warmups=1, latency_percentiles=[50, 95, 99],
                workload="Each round starts distinct IDs on one shared chapter or one per caller. All retry.",
                overlap="Rounds with at least two overlapping first calls, per sample.",
                observer="In-memory event validation, no console tracing. Median batch elapsed on/off.",
                timing="Per-call latency excludes barriers. Batch elapsed includes dispatch and replies.",
                counts="Per sample. Post-checks, staging and observer drain are untimed.",
                profiles=profiles)


def validate(report):
    if (report["rounds"], report["samples"], report["warmups"], report["latency_percentiles"]) != (
            ROUNDS, SAMPLES, 1, [50, 95, 99]):
        raise ValueError("Unexpected workload dimensions")
    rows = report["profiles"]
    if [(r["shape"], r["callers"]) for r in rows] != PROFILES:
        raise ValueError("Missing or repeated workload")
    for row in rows:
        wins = ROUNDS if row["shape"] == "shared" else ROUNDS * row["callers"]
        duplicates = ROUNDS * row["callers"] - wins
        for mode in ("off", "on"):
            result = row["observer"][mode]
            events = None if mode == "off" else dict(applied=wins, replayed=wins,
                                                     duplicate=2 * duplicates)
            outcomes = dict(first_ok=wins, retry_ok=wins, first_duplicate=duplicates,
                            retry_duplicate=duplicates)
            if (result["outcomes"] != outcomes or result["events"] != events or
                    result["post_checks"] != dict(confirmed=wins, conflict=wins)):
                raise ValueError(f"Outcome mismatch: {row['shape']}/{row['callers']}/{mode}")
            overlap = result["overlapping_rounds"]
            if (len(overlap) != SAMPLES or min(overlap) < 0 or max(overlap) > ROUNDS or
                    any((n > 0) != (row["callers"] > 1) for n in overlap)):
                raise ValueError("Unexpected overlap between concurrent callers")
            latencies, elapsed = result["latency_ns"], result["elapsed_ns"]
            if (len(latencies) != SAMPLES or len(elapsed) != SAMPLES or min(elapsed) <= 0 or
                    any(len(p) != 3 or p != sorted(p) or p[0] < 0 for p in latencies)):
                raise ValueError("Invalid sample timings")
        medians = [statistics.median(row["observer"][mode]["elapsed_ns"]) for mode in ("on", "off")]
        if round(medians[0] / medians[1], 4) != row["median_observed_over_off"]:
            raise ValueError("Observer ratio does not describe the recorded samples")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Replay outcomes without comparing timings")
    args = parser.parse_args()
    if args.check:
        validate(json.loads((HERE / "contention.json").read_text()))
    with TemporaryDirectory() as directory:
        data = measure(Path(directory))
    validate(data)
    if args.check:
        calls = sum(clients for _, clients in PROFILES) * 2 * 2 * SAMPLES * ROUNDS
        print(f"Verified {calls:,} timed calls across 12 profiles and all post-checks")
    else:
        print(json.dumps(data, indent=2))

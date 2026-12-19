# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Audit recorded timing reports against the original inputs and results."""
import argparse
import hashlib
from statistics import median
import json
import sys
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
WORKFLOW = BENCH / "workflow"
COMPILER = "aivk 0.2.0-dev.4"
# Both saved editions used the same loader and JSON sources. Recovery recorded
# just the Erlang implementation of these three inputs.
RECOVERY_SOURCES = {"runtime/aiv_json.erl": HERE / "archive/aiv_json.erl.txt"}
PAIRED_SOURCES = {
    **RECOVERY_SOURCES,
    "runtime/json.gleam": HERE / "archive/json.gleam.txt",
    "src/project.rs": HERE / "archive/project.rs.txt",
    "src/runtime.rs": HERE / "archive/runtime.rs.txt",
}

sys.path.insert(0, str(BENCH))
import contention
import run
import scale
from workflow import oracle as workflow_oracle

# The two benchmarks use distinct modules named "oracle" when run as scripts.
with patch.dict(sys.modules, oracle=workflow_oracle), patch.object(sys, "path", [str(WORKFLOW), *sys.path]):
    import indexed
    import speed


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Duplicate JSON field")
    return result


def compare(original, actual, path, varying, field=None):
    """Keep the original schema, types and all non-timing values."""
    if type(original) is not type(actual):
        raise ValueError(f"{path}: unexpected type")
    if isinstance(original, dict):
        if original.keys() != actual.keys():
            raise ValueError(f"{path}: mismatched fields {original.keys() ^ actual.keys()}")
        for key in original:
            compare(original[key], actual[key], f"{path}.{key}", varying, key)
    elif isinstance(original, list):
        if len(original) != len(actual):
            raise ValueError(f"{path}: mismatched sample count")
        for i, (before, after) in enumerate(zip(original, actual)):
            compare(before, after, f"{path}[{i}]", varying, field)
    elif original != actual and field not in varying:
        raise ValueError(f"{path}: change outside timing fields")


def check(name, directory=HERE / "dev4", compiler=COMPILER):
    folder = WORKFLOW if name in ("speed", "indexed") else BENCH
    original, actual = (json.loads((root / f"{name}.json").read_bytes(), object_pairs_hook=unique)
                        for root in (folder, directory))
    varying = {"raw_ns", "median_ns", "mad_ns"}
    if name == "contention":
        original["compiler"] = compiler
        varying = {"elapsed_ns", "latency_ns", "overlapping_rounds", "median_observed_over_off"}
        contention.validate(actual)
    elif name == "scale":
        varying |= {"base_ns", "extended_ns"}
        scale.audit_timings(actual)
    else:
        original["machine"]["aiv"] = compiler
        if name == "results":
            varying |= {"build_ns", "startup_ns", "ns", "warmup_ns", "million_per_second"}
            run.audit_timings(actual["timings"])
        else:
            profiles = (speed.PROFILES if name == "speed" else
                        {key: (lang, lang) for key, lang in indexed.TRIALS.items()})
            with patch.object(speed, "PROFILES", profiles):
                speed.audit(actual["timings"], dict(speed.traces()))
    compare(original, actual, name, varying)


def require(value, message):
    if not value:
        raise ValueError(message)


def read(path):
    return json.loads(path.read_bytes(), object_pairs_hook=unique)


def verify_service(directory):
    from native.run import summarize as native_summary
    from transfers.replay import summarize as transfer_summary

    for group in ("agents", "transfers", "native", "onboarding"):
        report = read(directory / f"{group}.json")
        reference = read(BENCH / group / "results.json")
        require(reference["evidence"] == report["evidence"], group + " evidence drift")
        if group == "agents":
            with patch.object(speed, "PROFILES", reference["timings"]):
                speed.audit(report["timings"], dict(speed.traces()))
        if group == "onboarding":
            for key, times in report["timings"].items():
                samples = times["raw_ns"]
                require(len(samples) == len(reference["timings"][key]["raw_ns"])
                        and min(samples) > 0 and median(samples) == times["median_ns"], key)
            require(report["timings"].keys() == reference["timings"].keys(), "onboarding coverage")
        if group == "native":
            require(native_summary(report["raw"]) == report["summary"], "native statistics")
        if group == "transfers":
            require(transfer_summary(report["raw_ns"]) == report["summary"], "transfer statistics")

    paired = read(directory / "paired.json")
    recovery = read(directory / "recovery.json")
    for report, archive in ((paired, PAIRED_SOURCES), (recovery, RECOVERY_SOURCES)):
        require(archive.keys() <= report["sha256"].keys(), f"{directory} · missing archived source hash")
        for path, digest in report["sha256"].items():
            source = archive.get(path, BENCH.parent / path)
            require(hashlib.sha256(source.read_bytes()).hexdigest() == digest, f"{directory} · {path}")
    require(paired["frames"] == 287 and len(paired["workers"]) == 3, "paired worker coverage")
    require(paired["probes"] == {
        "commit_with_payload": {"aiv": "T001", "checked_gleam": "T001", "gleam": "Type mismatch"},
        "echo_with_print_grant": {"aiv": "E201", "checked_gleam": "E201", "gleam": "accepted"},
        "approve_shortage": dict.fromkeys(("aiv", "checked_gleam", "gleam"), "accepted"),
    }, "compiler controls")
    for arm in paired["workers"].values():
        times = arm["batch_ns"]
        rate = paired["batch_size"] * len(times) * 1e9 / sum(times)
        require(len(times) == paired["timed_batches"] == 15 and min(times) > 0
                and arm["median_batch_ns"] == median(times)
                and arm["decisions_per_second"] == round(rate, 2), "paired speed")
    require(recovery["races"] == {reason: {"commit": 1, reason: 7} for reason in
                                 ("replay", "stale", "conflict")}, "wrong writer race")
    require(set(recovery["sigkill_recovery_ns"]) == {"before_commit", "after_commit"}, "kill coverage")
    require(recovery["failures"]["cancelled_vote_discarded"] is True and
            set(recovery["failures"]["blocked_hooks"]) ==
            {"write_in_load", "commit_in_apply", "write_after_rollback", "delete_receipts"},
            "interruption coverage")
    for times in recovery["sigkill_recovery_ns"].values():
        require(len(times) == 3 and min(times) > 0, "missing recovery times")
    require(sorted(r["clients"] for r in recovery["profiles"]) == [1, 1, 1, 8, 8, 8], "load coverage")
    for run in recovery["profiles"]:
        n = run["clients"] * recovery["rounds_per_client"]
        require(run["calls_per_second"] == round(2*n*1e9 / run["elapsed_ns"], 2), "rate")
        for stage in ("commit", "replay"):
            r = run[stage]
            require(r["n"] == n and 0 < r["p50_ns"] <= r["p95_ns"] <= r["p99_ns"] <= r["max_ns"],
                    "invalid response distribution")
    submissions = [json.loads(row) for row in (directory / "authors.jsonl").read_text().splitlines()]
    require(len(submissions) == 2, "author coverage")
    for entry, card, body in zip(submissions, ("card", "concise"), ("first", "second")):
        actual = {name: len(run_encoding.encode_ordinary((BENCH / "service" / f"{name}.txt").read_text()))
                  for name in ("brief", card, body)}
        require(entry["tokens"] == actual and entry["cases"] == sum(entry["outcomes"].values()) == 3920,
                "author counts")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Audit saved reports without retiming")
    parser.add_argument("--dev6", type=Path, default=HERE / "dev6")
    parser.add_argument("--dev7", type=Path, default=HERE / "dev7")
    args = parser.parse_args()
    import tiktoken
    run_encoding = tiktoken.get_encoding("o200k_base")
    for report in ("results", "contention", "scale", "speed", "indexed"):
        check(report)
        check(report, args.dev6, "aivk 0.2.0-dev.6")
        check(report, args.dev7, "aivk 0.2.0-dev.7")
    verify_service(args.dev6)
    verify_service(args.dev7)
    print("Audited dev.4, dev.6 and dev.7 inputs, outcomes, timings, service trials and source hashes.")

# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Audit the five dev.4 timing reports against the original dev.3 experiments."""
import argparse
import json
import sys
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
WORKFLOW = BENCH / "workflow"
COMPILER = "aivk 0.2.0-dev.4"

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


def check(name):
    folder = WORKFLOW if name in ("speed", "indexed") else BENCH
    original, actual = (json.loads((root / f"{name}.json").read_bytes(), object_pairs_hook=unique)
                        for root in (folder, HERE / "dev4"))
    varying = {"raw_ns", "median_ns", "mad_ns"}
    if name == "contention":
        original["compiler"] = COMPILER
        varying = {"elapsed_ns", "latency_ns", "overlapping_rounds", "median_observed_over_off"}
        contention.validate(actual)
    elif name == "scale":
        varying |= {"base_ns", "extended_ns"}
        scale.audit_timings(actual)
    else:
        original["machine"]["aiv"] = COMPILER
        if name == "results":
            varying |= {"build_ns", "startup_ns", "ns", "warmup_ns", "million_per_second"}
            run.audit_timings(actual["timings"])
        else:
            profiles = (speed.PROFILES if name == "speed" else
                        {key: (lang, lang) for key, lang in indexed.TRIALS.items()})
            with patch.object(speed, "PROFILES", profiles):
                speed.audit(actual["timings"], dict(speed.traces()))
    compare(original, actual, name, varying)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Audit saved reports without retiming")
    parser.parse_args()
    for report in ("results", "contention", "scale", "speed", "indexed"):
        check(report)
    print("Matched five dev.4 reports to dev.3 inputs and outcomes. Audited recorded timing statistics.")

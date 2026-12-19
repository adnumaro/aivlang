# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Measure the accepted read services. Run separately from the functional suite."""
import argparse
from contextlib import ExitStack
from itertools import permutations
import json
from pathlib import Path
import platform
import shutil
import sqlite3
import statistics
import subprocess
import tempfile
import time

from replay import HERE, KIT, inventory, request, serve

ARMS = ("aivroom", "tinyroom", "pyroom")
BATCH = 40
BLOCKS = list(permutations(ARMS))


def summarize(samples):
    if len(samples) != BATCH * len(BLOCKS) or min(samples) <= 0:
        raise ValueError("Incomplete HTTP sample")
    return dict(p50_ms=round(statistics.median(samples)/1e6,4),
                p95_ms=round(sorted(samples)[len(samples)*95//100-1]/1e6,4))


def trial():
    expected = [{"id":1,"name":"North","readings":[{"value":20},{"value":17}]},
                {"id":2,"name":"South","readings":[{"value":15}]}]
    results = {arm:[] for arm in ARMS}
    with tempfile.TemporaryDirectory() as work, ExitStack() as stack:
        hosts = {}
        for arm in ARMS:
            root = Path(work)/arm
            for path in inventory(HERE/arm):
                local = root / path.relative_to(HERE/arm)
                local.parent.mkdir(exist_ok=True,parents=True)
                shutil.copyfile(path, local)
            hosts[arm] = stack.enter_context(serve(root, root/"state", arm=="pyroom"))
        for order in BLOCKS:
            for arm in order:
                for i in range(-3, BATCH):
                    start = time.perf_counter_ns()
                    value = request(hosts[arm])
                    elapsed = time.perf_counter_ns()-start
                    if value != expected:
                        raise ValueError("Unexpected response")
                    if i >= 0:
                        results[arm].append(elapsed)
    return dict(kit=subprocess.check_output([KIT,"--version"],text=True).strip(),
                client_and_reference=platform.python_version(), reference_sqlite=sqlite3.sqlite_version,
                generated_host=subprocess.check_output(["python3","-I","-c",
                    "import platform,sqlite3; print(platform.python_version(), sqlite3.sqlite_version)"],
                    text=True).strip(),
                order=BLOCKS,warmup_per_block=3,samples_per_block=BATCH, raw_ns=results,
                summary={arm:summarize(samples) for arm,samples in results.items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    if parser.parse_args().check:
        report = json.loads((HERE / "timing.json").read_text())
        if (set(report["raw_ns"]) != set(ARMS) or report["order"] != list(map(list,BLOCKS))
                or report["samples_per_block"] != BATCH or report["warmup_per_block"] != 3
                or report["summary"] != {arm:summarize(row) for arm,row in report["raw_ns"].items()}):
            raise SystemExit("Service timing data changed")
        print("Checked service timing samples")
    else:
        print(json.dumps(trial(),indent=2))

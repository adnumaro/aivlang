# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Execute six saved first drafts. No author or model calls during replay."""
import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
KIT = ROOT / "bin/aivk"
SNAPSHOT = HERE / "results.json"
SIZES = (-10**15, -7, -1, 0, 1, 2, 3, 5, 6, 10**15)
CONFIG = """edition=3
entry="main"
[modules.main]
exports=["main","band"]
imports=["aiv/console"]
grants=["Print"]
"""


def run(cwd, *args, data=b""):
    process = subprocess.run(args, cwd=cwd, input=data, capture_output=True, timeout=30,
                             env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1", "ERL_CRASH_DUMP": os.devnull})
    if process.returncode:
        raise RuntimeError(f"{args} failed: {process.stderr[:1024]!r}")
    return process.stdout


def execute(source):
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        if run(folder, KIT, "single", data=source) != b"m:open\n":
            raise ValueError("Wrong main output")
        profile = json.loads(run(folder, KIT, "single", "--check", "--json", data=source))
        if profile["effects"]["main.band"] or profile["effects"]["main.main"] != ["Print"]:
            raise ValueError("Unexpected effects")
        # Only the probe manifest exports the private function. The bytes are unchanged.
        (folder / "aiv.toml").write_text(CONFIG)
        (folder / "src").mkdir()
        (folder / "src/main.aivl").write_bytes(source)
        run(folder, KIT, "build", ".")
        lines, expected = [], []
        for label, used, limit in itertools.product(("", "m", "λ:", "\n:"), SIZES, SIZES):
            lines.append(f"x{label.encode().hex()} {used} {limit}\n")
            status = {0: "full", 1: "open", -1: "over"}[(limit > used) - (limit < used)]
            expected.append("invalid" if min(used, limit) < 0 else f"{label}:{status}")
        wire = run(folder, "escript", HERE / "probe.escript", data="".join(lines).encode())
        actual = [bytes.fromhex(value).decode() for value in wire.decode().splitlines()]
        if actual != expected:
            raise ValueError("Incorrect band result or missing case")
        return len(actual)


def replay():
    results = {"model": "GPT-6.3 Astra Ultra", "tokenizer": tiktoken.__version__, "trials": {}}
    prompts = [(HERE / f"{group}.txt").read_text() for group in ("first", "rows")]
    if prompts[0].split("\n\n")[:2] != prompts[1].split("\n\n")[:2]:
        raise ValueError("Mismatched briefs")
    if prompts[1].split("\n\n", 2)[2] != run(ROOT, KIT, "teach", "--single").decode():
        raise ValueError("Card drift")
    for group, prompt in zip(("first", "rows"), prompts, strict=True):
        inputs = [(HERE / f"{group}-{i}.aivl").read_bytes() for i in range(1, 4)]
        trial = dict(checks=[execute(item) for item in inputs],
                     sha256=[hashlib.sha256(item).hexdigest() for item in [prompt.encode(), *inputs]])
        for name in ("o200k_base", "cl100k_base"):
            enc = tiktoken.get_encoding(name)
            sizes = [len(enc.encode(item.decode())) for item in inputs]
            supplied = len(enc.encode(prompt))
            trial[name] = dict(prompt=supplied, source=sizes, median_source=median(sizes),
                               median_total=median(sizes) + supplied)
        results["trials"][group] = trial
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = replay()
    if args.check:
        if result != json.loads(SNAPSHOT.read_text()):
            raise SystemExit("Draft evidence changed")
        print("Six drafts, six console outputs and 2,400 function observations matched.")
    else:
        print(json.dumps(result, indent=2))

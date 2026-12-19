"""Replay each reported behavioral difference through the two generated C++ programs."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
AIVC = ROOT / "bin/aivc"
EXAMPLE = ROOT / "examples/transfer"
SAVED = HERE / "witness.json"
SOURCE = EXAMPLE / "src/inventory.aivl"
CASES = {
    "destination": ("free -> held", "free -> sent"),
    "version": ("stop 11 if expected != revision\n", ""),
    "previous": ("set previous = revision", "set previous = revision + 1"),
    "identical": ("", ""),
}


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def native(root, label):
    path = root / label
    subprocess.run([AIVC, "build", "inventory.step", root, "-o", path], check=True, timeout=30)
    return path


def invoke(path, fields):
    p = subprocess.run([path], input=" ".join(map(str, fields)) + "\n", text=True,
                       capture_output=True, check=True, timeout=10)
    return list(map(int, p.stdout.split()))


def probe(body, limit):
    cmd = [AIVC, "witness", "inventory.step", EXAMPLE, "--limit", str(limit)]
    return json.loads(subprocess.run(cmd, input=body, capture_output=True, text=True,
                                     check=True, timeout=10).stdout)


def replay():
    reports = {}
    original = SOURCE.read_text()
    with tempfile.TemporaryDirectory() as work:
        root = Path(work) / "transfer"
        shutil.copytree(EXAMPLE, root, ignore=shutil.ignore_patterns("build"))
        baseline = native(root, "baseline")
        for label, (old, new) in CASES.items():
            body = original.replace(old, new) if old else original
            result = probe(body, 4096)
            require(result["different"] == bool(old) and not result["exhaustive"], label)
            require(0 < result["checked"] <= 4096, "Work limit")
            if old:
                (root / "src/inventory.aivl").write_text(body)
                revised = native(root, label)
                row = result["input"]
                a, b = invoke(baseline, row), invoke(revised, row)
                require(a == result["before"] and b == result["after"] and a != b, (label, a, b))
            reports[label] = result
        missed = probe(original.replace(*CASES["version"]), 1)
        require(not missed["different"] and missed["checked"] == 1, "Expected a bounded miss")
        reports["budget"] = missed
    return reports


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    fresh = replay()
    if parser.parse_args().check:
        require(json.loads(SAVED.read_text()) == fresh, "Witness replay changed")
        print("Matched three concrete differences, an unchanged control and a bounded miss.")
    else:
        print(json.dumps(fresh, sort_keys=True, indent=2))

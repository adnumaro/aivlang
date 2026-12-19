"""Cross-check public native transition fixtures against BEAM and Python."""

import argparse
import hashlib
import json
import platform
import runpy
import subprocess
import tempfile
from pathlib import Path

from edges import HIGH, edge_cases

HERE = Path(__file__).resolve().parent
ONBOARDING = HERE.parent / "onboarding"
PROJECTS = runpy.run_path(str(ONBOARDING / "projects.py"))
BIN = HERE.parents[1] / "bin"
AIVK = BIN / "aivk"
AIVC = BIN / "aivc"
FLAGS = (
    "-std=c++23",
    "-O2",
    "-Wall",
    "-Wextra",
    "-Werror",
    "-fsanitize=undefined",
    "-fno-sanitize-recover=all",
)


def run(directory, *args, data="", reject=None):
    task = subprocess.run(
        args, cwd=directory, text=True, input=data, capture_output=True, timeout=60, check=False
    )
    if reject:
        if task.returncode <= 0 or reject not in task.stderr or task.stdout:
            raise RuntimeError(f"Expected clean rejection {reject}, received {task}")
    elif task.returncode:
        raise RuntimeError(f"{args[0]} failed: {task.stderr[:1000]} {task.stdout[:300]}")
    return task.stdout


def digest(text):
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def encode(row):
    return " ".join(map(str, row))


def examples(name):
    if name == "edges":
        return (HERE / "edges.aivl").read_text(), list(edge_cases())
    oracle = runpy.run_path(str(ONBOARDING / "tasks" / name / "oracle.py"))
    rows = [(str(i), row, answer, False) for i, (row, answer) in enumerate(oracle["cases"](), 1)]
    if len(rows) != 3000 or len({row for _, row, _, _ in rows}) != 3000:
        raise ValueError(f"{name} must supply 3,000 distinct inputs")
    return (ONBOARDING / "submissions" / name / "rules/first.txt").read_text(), rows


def literals(root, source, body, compiler):
    # Check unrepresentable constants before requesting any C++ compilation.
    too_large = str(HIGH + 1)
    replacements = {
        "status": ("stop 40", f"stop {too_large}"),
        "route": ("3: idle", f"{too_large}: idle"),
        "literal": (str(HIGH), too_large),
        "unary_operand": (str(HIGH), "-" + too_large),
    }
    for old, new in replacements.values():
        source.write_text(body.replace(old, new, 1))
        run(root, *compiler, reject="N001")
    source.write_text(body)
    return list(replacements)


def verify(root, name):
    task = "pool" if name == "edges" else name
    body, rows = examples(name)
    source = PROJECTS["setup"](root, task, "rules")
    source.write_text(body)
    ni, no = len(rows[0][1]), len(rows[0][2])
    compiler = [AIVC, "cpp", PROJECTS["TARGET"], "."]
    header = run(root, *compiler)
    (root / "transition.hpp").write_text(header)
    run(
        root,
        "clang++",
        *FLAGS,
        f"-DINPUT_COUNT={ni}",
        f"-DOUTPUT_COUNT={no}",
        "-I.",
        HERE / "runner.cpp",
        "-o",
        "native",
    )
    run(root, AIVK, "build", ".")
    data = "".join(encode(row) + "\n" for _, row, _, _ in rows)
    beam = run(root, "escript", ONBOARDING / "driver.escript", "aiv", task, "1", "0", data=data)
    cpp = run(root, "./native", data=data)
    outputs = [beam.splitlines(), cpp.splitlines()]
    if any(len(lines) != len(rows) for lines in outputs):
        raise ValueError(f"{name} returned the wrong number of observations")
    for (label, row, answer, overflow), actual_beam, actual_cpp in zip(rows, *outputs):
        wanted_beam = encode(answer)
        wanted_cpp = "overflow" if overflow else wanted_beam
        if actual_beam != wanted_beam or actual_cpp != wanted_cpp:
            raise ValueError(
                f"{name} {label} {row}: expected {wanted_beam} / {wanted_cpp}, "
                f"observed BEAM {actual_beam} / C++ {actual_cpp}"
            )
    report = {
        "rows": len(rows),
        "overlapping_offsets_per_row": ni + no - 1,
        "native_calls": len(rows) * (ni + no),
        "native_overflows": [label for label, _, _, overflow in rows if overflow],
        "sha256": {
            "manifest": digest((root / "aiv.toml").read_text()),
            "rules": digest(body),
            "header": digest(header),
            "inputs": digest(data),
            "beam": digest(beam),
            "cpp": digest(cpp),
        },
    }
    if name == "edges":
        report["rejected_literals"] = literals(root, source, body, compiler)
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Replay and compare archived outcomes")
    args = parser.parse_args()
    evidence = {"flags": list(FLAGS), "runner_sha256": digest((HERE / "runner.cpp").read_text())}
    for name in ("pool", "power", "edges"):
        with tempfile.TemporaryDirectory() as work:
            evidence[name] = verify(Path(work), name)
    if args.check:
        archived = json.loads((HERE / "results.json").read_text())
        if archived["evidence"] != evidence:
            raise ValueError(
                "Native fixtures, compiler output or observations differ from the archive"
            )
        print("Native differential checks passed.")
        return
    tools = {
        "aivc": run(HERE, AIVC, "--version").strip(),
        "aivk": run(HERE, AIVK, "--version").strip(),
        "clang": run(HERE, "clang++", "--version").splitlines()[0],
        "otp": run(
            HERE,
            "erl",
            "+S",
            "1:1",
            "-noshell",
            "-eval",
            "io:put_chars(erlang:system_info(otp_release)), halt().",
        ),
        "python": platform.python_version(),
    }
    print(json.dumps({"tools": tools, "evidence": evidence}, indent=2))


if __name__ == "__main__":
    main()

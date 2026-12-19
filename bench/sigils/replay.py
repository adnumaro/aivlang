# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Check saved edits, predictions and trace output without calling a model."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
EXAMPLE = PROJECT / "examples/sigils"
ENC = tiktoken.get_encoding("o200k_base")
COUNTS = (-99, -1, 0, 1, 2, 3, 4, 5, 6, 99)
PROBE = """
probe count = case validate(count) {
  Ok(n) if n == count -> render(Ok(n))
  Error(code) if count < 1 && code == "empty" -> render(Error(code))
  Error(code) if count > 5 && code == "over_limit" -> render(Error(code))
  _ -> "bad"
}
"""


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def size(text):
    return len(ENC.encode_ordinary(text))


def execute(source):
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        (root / "src").mkdir()
        (root / "src/main.aivl").write_text(source)
        (root / "aiv.toml").write_bytes((EXAMPLE / "aiv.toml").read_bytes())
        out = subprocess.run([PROJECT / "bin/aivk", "run"], cwd=root, timeout=30,
                             env={**os.environ, "AIV_TRACE":"1", "ERL_FLAGS":"+S 1:1 +A 1"},
                             capture_output=True, text=True)
        if out.returncode:
            raise ValueError(out.stderr)
        return out.stdout, [json.loads(row) for row in out.stderr.splitlines()]


def check_source(source, expected):
    trace = dict(event="aiv_trace", site=f"main.main@{source.encode().index(b'~trace')}", shape="error")
    return execute(source) == (expected + "\n", [trace])


def check_edit(source):
    calls = "".join(f'  console.println(probe({n}))\n' for n in COUNTS)
    program = "main!Print = {\n" + calls + "}\n" + source.split("\n", 1)[1] + PROBE
    expected = "".join(("empty" if n < 1 else "over_limit" if n > 5 else "accepted") + "\n" for n in COUNTS)
    return execute(program) == (expected, [])


def replay():
    prompt = (HERE / "task.txt").read_text()
    report = dict(model="GPT-5.6 Luna", effort="xhigh", lesson=False, attempts=1,
                  encoding="o200k_base", counts=COUNTS, groups={})
    for group in ("explicit", "compact"):
        old = (HERE / f"{group}.aivl").read_text()
        if group == "compact" and old != (EXAMPLE / "src/main.aivl").read_text():
            raise ValueError("Example drift")
        if not check_source(old, "rejected"):
            raise ValueError("Reference output or trace drift")
        brief = prompt + old
        answers = []
        for i in "123":
            folder = HERE / (group + i)
            prediction = (folder / "predictions.txt").read_text()
            source = (folder / "answer.txt").read_text()
            same = source.splitlines()[0] == old.splitlines()[0]
            notation = ('~error"over_limit"' if group == "compact" else 'Error("over_limit")') in source
            passed = same and notation and check_source(source, "empty") and check_edit(source)
            answers.append(dict(predicted=json.loads(prediction) == "rejected\n", delivered=passed,
                                answer=size(source), total=size(brief)+size(prediction)+size(source),
                                sha256=digest(prediction+"\0"+source)))
        report["groups"][group] = dict(prompt=size(brief), sha256=digest(brief), trials=answers)
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    measured = json.dumps(replay(), indent=2) + "\n"
    if args.check:
        if measured != (HERE / "results.json").read_text():
            raise SystemExit("Sigil trial changed")
        print("Verified six predictions and edits against the saved record.")
    else:
        print(measured, end="")

# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Recheck immutable submissions from GPT-5.6 Luna, low effort."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import tiktoken
from cases import decide, probes

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
KIT = ROOT / "bin/aivk"
SNAPSHOT = HERE / "results.json"
ENC = tiktoken.get_encoding("o200k_base")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), allow_nan=False)


def run(cwd, args, data=b""):
    return subprocess.run(args, cwd=cwd, input=data, capture_output=True, timeout=60,
                          env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1", "ERL_CRASH_DUMP": os.devnull,
                               "GOPROXY": "off", "GOWORK": "off", "PYTHONDONTWRITEBYTECODE": "1"})


def prepare(folder, lang, source):
    if lang == "aiv":
        shutil.copy(HERE / "aiv.toml", folder)
        (folder / "src").mkdir()
        (folder / "src/main.aivl").write_bytes(source)
        report = run(folder, [KIT, "check", "--json", "."])
        if report.returncode:
            return None, json.loads(report.stderr)
        run(folder, [KIT, "build", "."]).check_returncode()
        return ["escript", "build/main.escript"], None
    if lang == "go":
        shutil.copy(HERE / "host.go", folder)
        (folder / "author.go").write_bytes(source)
        report = run(folder, ["go", "build", "-o", "worker", "host.go", "author.go"])
        if report.returncode:
            return None, {"code": "go", "message": report.stderr.decode()[:600]}
        return ["./worker"], None
    shutil.copy(HERE / "host.py", folder)
    (folder / "author.py").write_bytes(source)
    return [sys.executable, "-IB", "host.py"], None


def evaluate(lang, source, changed):
    corpus = list(probes(changed))
    data = "".join(encode(req) + "\n" for _, req in corpus).encode()
    report = dict(sha256=digest(source), source=len(ENC.encode(source.decode())),
                  cases=len(corpus), correct=0, passed=False)
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        command, error = prepare(folder, lang, source)
        if error is not None:
            return dict(report, rejected=error)
        child = run(folder, command, data)
        lines = child.stdout.splitlines()
        issues = Counter()
        for i, (tag, req) in enumerate(corpus):
            expected = decide(req, changed)
            try:
                actual = json.loads(lines[i])
            except (ValueError, IndexError):
                actual = None
            if encode(actual) == encode(expected):
                report["correct"] += 1
            else:
                report.setdefault("first_error", dict(request=req, want=expected, got=actual))
                issues[tag] += 1
        report.update(failures=dict(issues), frames=len(lines), exit=child.returncode,
                      passed=not issues and len(lines) == len(corpus) and child.returncode == 0)
        return report


def read(name):
    return (HERE / name).read_text()


def trial(path):
    lang = path.name[:-1]
    card = {"aiv": "first.txt", "python": "python.txt", "go": "go.txt",
            "guided": "guided.txt", "current": "current.txt"}.get(lang)
    if not card:
        raise ValueError(f"Unknown arm {lang}")
    brief = read("spec.txt") + "\n" + read(card)
    # Both prompts are archived. The current arm added a presence note to
    # the guided arm. The recorded brief digests pin the complete texts.
    if lang == "current" and not read(card).startswith(read("guided.txt")):
        raise ValueError("Worker lesson drift")

    result = {"brief": len(ENC.encode(brief)), "brief_sha256": digest(brief.encode())}
    total = result["brief"]
    for phase in ["draft", "repair", "change", "retry"]:
        if not (path / f"{phase}.txt").exists():
            continue
        if phase != "draft":
            prompt = (read("change.txt") if phase == "change" else
                      (path / ("feedback.txt" if phase == "repair" else "retry-feedback.txt")).read_text())
            total += len(ENC.encode(prompt))
            result[phase + "_prompt_sha256"] = digest(prompt.encode())
        entry = evaluate("aiv" if lang in ("guided", "current") else lang, (path / f"{phase}.txt").read_bytes(),
                         phase in ("change", "retry"))
        total += entry["source"]
        result[phase] = {**entry, "cumulative": total}
    if "draft" not in result:
        raise ValueError(f"{path.name} has no first draft")
    for first, retry in [("draft", "repair"), ("change", "retry")]:
        if first in result and result[first]["passed"] == (retry in result):
            raise ValueError(f"Expected exactly one repair per failure in {path.name} {first}")
    if result.get("repair", result["draft"])["passed"] != ("change" in result):
        raise ValueError(f"Extension eligibility mismatch in {path.name}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument("paths", nargs="*", type=Path)
    args = parser.parse_args()
    if args.paths:
        if args.check:
            parser.error("Use --check only for the complete trial")
        for path in args.paths:
            print(path.name, encode(trial(path)))
        return
    roster = {f"{arm}{i}" for arm in ("go", "python", "aiv", "guided", "current") for i in range(1,4)}
    if {p.name for p in (HERE/"authors").iterdir() if p.is_dir()} != roster:
        raise ValueError("Unexpected author roster")
    cases = {}
    for flag in (False, True):
        trace = [[tag, req, decide(req, flag)] for tag, req in probes(flag)]
        cases["change" if flag else "base"] = dict(observations=len(trace), sha256=digest(encode(trace).encode()))
    result = dict(model="GPT-5.6 Luna", effort="low", encoding="o200k_base",
                  cases=cases, trials={p.name: trial(p) for p in sorted((HERE / "authors").iterdir()) if p.is_dir()})
    if args.check:
        if json.loads(SNAPSHOT.read_text()) != result:
            raise SystemExit("Author records or outcomes changed.")
        print("Replayed", len(result["trials"]), "Luna sessions.")
    else:
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()

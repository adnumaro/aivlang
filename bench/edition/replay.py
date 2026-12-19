# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay archived Aiv submissions unchanged under two explicit project editions."""
import argparse
from contextlib import redirect_stderr
import hashlib
import io
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path.insert(0, str(BENCH))
import harness as h
from workflow import trial


def read(name):
    return json.loads((BENCH / name).read_text())


def sha(data):
    return hashlib.sha256(data).hexdigest()


def tokens(text):
    return len(trial.ENC.encode_ordinary(text))


def verify(actual, expected, label):
    if actual != expected:
        raise ValueError(f"{label}: expected {expected!r}, got {actual!r}")


def set_edition(directory, edition):
    manifest = directory / "aiv.toml"
    manifest.write_bytes(f"edition = {edition}\n".encode() + manifest.read_bytes())


def micro(directory, source, edition):
    # Keep the original replicate.py driver contract and its unused, validated counterpart.
    task = source.stem
    files = {key: (source if key == task else h.source("aiv", "repair3", key)).read_text()
             for key in h.TASKS}
    h.setup(directory, "aiv", files)
    set_edition(directory, edition)
    try:
        h.compile_app(directory, "aiv")
    except RuntimeError as err:
        location = "src/fee.aivl:6:17"
        markers = ("P001", "This parenthesis cannot be understood here", location)
        if (edition != 1 or task != "fee" or source.parent.name != "first"
                or not all(marker in str(err) for marker in markers)):
            raise
        return dict(outcome="compiler rejection", diagnostic="P001", location=location)
    score = h.validate(directory, "aiv", task, False)
    verify(score, dict(cases={"fee": 3000, "ledger": 9000}[task], errors=0, first=None), source)
    return dict(outcome="pass", observations=score["cases"], wrong=score["errors"])


def workflow(directory, source, edition, batches):
    original = trial.aiv_project

    def setup(d):
        original(d)
        set_edition(d, edition)

    # Reuse the full original workflow scorer, including its exact rejection checks.
    with patch.object(trial, "aiv_project", setup), redirect_stderr(io.StringIO()):
        result = trial.evaluate(directory, "aiv", source, batches)
    result.pop("sha256")
    result.pop("tokens")
    return result


def replay(path, digest, count, batches, repaired=False):
    source = BENCH / path
    verify(sha(source.read_bytes()), digest, path)
    verify(tokens(source.read_text()), count, path)
    row = dict(path=path, sha256=digest, tokens=count)
    for edition in ([1] if repaired else [1, 2]):
        with TemporaryDirectory() as work:
            directory = Path(work)
            if source.stem == "workflow":
                score = workflow(directory, source, edition, batches)
            else:
                score = micro(directory, source, edition)
            verify(sha((directory / "src" / source.name).read_bytes()), digest, path)
            rejected = edition == 1 and not repaired and source.stem in ("fee", "workflow")
            verify(score["outcome"], "compiler rejection" if rejected else "pass", path)
            row[f"edition_{edition}"] = score
    return row


def negative_controls():
    probes = {
        "P001": "pub pure main() { (1, 2) }",
        "T001": "pub pure main() { (1 + True) }",
        "E201": 'import aiv/console\npub pure main() { ((console.println("no"))) }',
        "E203": "import aiv/console\npub pure main() { (console.println) }",
    }
    for expected, source in probes.items():
        with TemporaryDirectory() as work:
            directory = Path(work)
            (directory / "src").mkdir()
            (directory / "src/main.aivl").write_text(source)
            (directory / "aiv.toml").write_text(
                'edition = 2\nentry="main"\n[modules.main]\nexports=["main"]\n'
                'imports=["aiv/console"]\ngrants=["Print"]\n')
            try:
                h.execute(directory, h.CLI, "check", "--json", ".")
            except RuntimeError as err:
                diagnostic = json.loads(str(err).split("\n", 1)[1])
                verify(diagnostic["code"], expected, source)
            else:
                raise ValueError(f"Unexpected acceptance of {source}")
    return probes


def measure():
    archive = read("results.json")["evidence"]
    app = read("workflow/results.json")
    inputs = ("harness.py", "oracle.py", "drivers/beam.escript", "plan.json",
              "workflow/driver.escript", "workflow/trial.py", "workflow/oracle.py",
              "workflow/feedback.json")
    historical = archive["signatures"] | app["signatures"]
    signatures = {name: sha((BENCH / name).read_bytes()) for name in inputs}
    for name in inputs:
        verify(signatures[name], historical[name], name)
    signatures["edition/replay.py"] = sha(Path(__file__).read_bytes())
    batches = list(trial.cases())
    cases = {"workflow": sha(json.dumps(batches, separators=(",", ":")).encode())}
    verify(cases["workflow"], app["cases_sha256"], "workflow cases")
    for task, rows in h.oracle.cases(False).items():
        cases[task] = sha(h.encode(rows) + h.encode(h.answer(task, row, False) for row in rows))

    first = []
    repeats = read("repeats.json")["aiv"]
    for folder, pair in zip(("submissions", "repeats/2", "repeats/3"), repeats, strict=True):
        for task in h.TASKS:
            old = pair[task]
            path = f"{folder}/aiv/first/{task}.aivl"
            first.append(replay(path, old["source"], old["tokens"], batches))
    initial, repaired = app["results"]["aiv"]["attempts"]
    first.append(replay("workflow/solutions/aiv/first/workflow.aivl",
                        initial["sha256"], initial["tokens"], batches))

    costs = archive["agents"]["aiv"]["tokens"]
    fee = "submissions/aiv/repair1/fee.aivl"
    repairs = [
        replay(fee, archive["signatures"][fee], costs["fee"], batches, repaired=True),
        replay("workflow/solutions/aiv/repair1/workflow.aivl",
               repaired["sha256"], repaired["tokens"], batches, repaired=True),
    ]
    feedback = dict(fee=tokens(read("plan.json")["repair"]["aiv"]),
                    workflow=tokens(read("workflow/feedback.json")["aiv"]["repair1"]))
    verify(feedback, dict(fee=costs["feedback"], workflow=app["results"]["aiv"]["feedback_tokens"]),
           "recorded feedback")

    summary = {}
    for key in ("edition_1", "edition_2"):
        scores = [row[key] for row in first]
        summary[key] = dict(drafts=len(scores), passed=sum(s["outcome"] == "pass" for s in scores),
                            observations=sum(s.get("observations", 0) for s in scores))
    # Only the original trial and workflow have a recorded repair protocol.
    accepted = sum(row["tokens"] for row in first if not row["path"].startswith("repeats/"))
    extra = sum(row["tokens"] for row in repairs)
    summary["original_fee_ledger_workflow"] = dict(
        recorded_file_tokens=accepted + extra, edition_2_file_tokens=accepted,
        maximum_avoided_repair_file_tokens=extra, recorded_feedback_tokens=feedback,
        maximum_avoided_feedback_tokens=sum(feedback.values()))
    return dict(design="Retrospective replay of known drafts. Repair savings are upper bounds.",
                tokenizer=trial.ENC.name, summary=summary, first=first, recorded_repairs=repairs,
                edition_2_rejections=negative_controls(), cases_sha256=cases,
                signatures=signatures)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = measure()
    if args.check:
        if result != read("edition/results.json"):
            raise SystemExit("Edition replay differs from the saved evidence.")
        print("Both editions match the saved replay, including all four negative controls.")
    else:
        print(json.dumps(result, indent=2))

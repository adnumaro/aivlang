# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay reviewed decisions against independent state, receipt and crash checks."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

import tiktoken

from host import Host
from oracle import cases
from test_host import require, run, snapshot

HERE = Path(__file__).resolve().parent
CLI = HERE.parents[1] / "bin/aivk"
ENC = tiktoken.get_encoding("o200k_base")
SIG = "decide(stock: Int, amount: Int) -> Result(Int, Int)"
POLICY = """entry="driver"
[modules.driver]
exports=["main"]
[modules.allocation]
exports=["decide"]
"""
ROWS = list(cases())


def invoke(root, *args, body=None):
    child = subprocess.run(args, cwd=root, input=body, capture_output=True, text=True, timeout=90)
    require(child.returncode == 0, child.stderr)
    return child.stdout


def build(root, lang, body_only):
    source = root / "src"
    source.mkdir(parents=True)
    name = "allocation." + ("aivl" if lang == "aiv" else "gleam")
    card = "body" if body_only else lang
    text = (HERE / "solutions" / card / "first" / ("body.txt" if body_only else name)).read_text()
    policy = POLICY
    if lang == "gleam":
        policy += "[modules.driver.effects]\nmain=[]\n[modules.allocation.effects]\ndecide=[]\n"
    (root / "aiv.toml").write_text(policy)
    if lang == "aiv":
        (source / "driver.aivl").write_text("pub pure main() { Nil }\n")
    else:
        (source / "driver.gleam").write_text("pub fn main() { Nil }\n")
        (root / "gleam.toml").write_text('name="trial"\nversion="1.0.0"\ntarget="erlang"\n')

    module = source / name
    if body_only:
        # Both packages receive exactly the body admitted for the fixed operation.
        check = root / "scope"
        (check / "src").mkdir(parents=True)
        (check / "aiv.toml").write_text(POLICY)
        (check / "src/driver.aivl").write_text("pub pure main() { Nil }\n")
        (check / "src/allocation.aivl").write_text("pub pure " + SIG + " { Error(13) }\n")
        emitted = invoke(check, CLI, "fill", "allocation.decide", ".", "--emit", body=text)
        require(emitted == "pub pure " + SIG + " {\n" + text + "\n}\n", "Body escaped its scope")
        module.write_text(emitted if lang == "aiv" else emitted.replace("pub pure ", "pub fn ", 1))
    else:
        module.write_text(text)

    if lang == "aiv":
        invoke(root, CLI, "build", ".")
        artifact = root / "build/driver.escript"
    else:
        invoke(root, CLI, "check-gleam", ".")
        invoke(root, "gleam", "build", "--target", "erlang")
        artifact = root / "build/dev/erlang/trial/ebin"
    submission = len(ENC.encode_ordinary(text))
    prompt = sum(len(ENC.encode_ordinary((HERE / f).read_text())) for f in ("brief.md", card + ".txt"))
    return artifact, dict(submission=submission, prompt=prompt, visible=submission + prompt,
                          fixed_policy=len(ENC.encode_ordinary(policy)))


def observe(db, row, answer, trace, origin, accounts, receipts):
    request, _, expected, applied = row
    code, revision, stock = expected
    event = {0: "applied" if applied else "replayed", 10: "forbidden", 11: "conflict",
             12: "stale", 13: "rejected", 14: "rejected"}[code]
    if applied:
        accounts[request[0]] = (request[0], revision, stock)
        receipts[request[:3]] = (*request, revision, stock)
    expected_trace = dict(event=event, status=code, write=applied, origin=origin)
    expected_db = sorted(accounts.values()), sorted(receipts.values())
    # This connection observes the committed tables, independently of the response and trace.
    return {"answer": answer == expected, "trace": trace == expected_trace,
            "state": snapshot(db) == expected_db}


def replay(root, artifact, lang):
    db = root / "events.sqlite"
    outcomes, accounts, receipts = Counter(), {}, {}
    with Host(db, artifact, lang) as host:
        for i, row in enumerate(ROWS):
            answer = host.apply(*row[:2])
            require(len(host.trace) == i + 1, "Missing or duplicate event")
            trace = host.trace[-1]
            checks = observe(db, row, answer, trace, host.origin, accounts, receipts)
            require(all(checks.values()), f"Mismatch at {i}: {checks}")
            outcomes[trace["event"]] += 1
    return dict(observed=len(ROWS), events=dict(outcomes), receipts=len(receipts), accounts=len(accounts))


def falsify(root, program, lang):
    results = {}
    denied, approved = ROWS[:2]
    for fault in ("omit_write", "wrong_account", "false_success", "expand_authority",
                  "incorrect_result", "conceal_write"):
        db = root / f"{fault}.sqlite"
        with Host(db, program, lang) as host:
            row = denied if fault in ("false_success", "expand_authority") else approved
            request, allowed = row[:2]
            if fault == "wrong_account":
                request = (7, *request[1:])
            if fault == "expand_authority":
                allowed = True
            if fault == "omit_write":
                answer = approved[2]
                trace = dict(event="applied", status=0, write=True, origin=host.origin)
            else:
                answer = host.apply(request, allowed)
                trace = host.trace[-1]
            if fault == "false_success":
                answer = approved[2]
            if fault == "incorrect_result":
                answer = (0, 1, 81)
            if fault == "conceal_write":
                trace = dict(trace, write=False)
            checks = observe(db, row, answer, trace, host.origin, {}, {})
            results[fault] = [key for key, ok in checks.items() if not ok]
            require(results[fault], "Undetected fault: " + fault)
    require(results["omit_write"] == results["wrong_account"] == ["state"], "Wrong detector")
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    inputs = {str(f.relative_to(HERE)): hashlib.sha256(f.read_bytes()).hexdigest()
              for f in sorted(HERE.rglob("*")) if f.is_file() and
              f.suffix in {".md", ".py", ".txt", ".escript", ".gleam", ".aivl"}}
    reports = {}
    with tempfile.TemporaryDirectory() as work:
        for lang in ("aiv", "gleam"):
            for body in (False, True):
                key = lang + ("_body" if body else "")
                root = Path(work) / key
                program, costs = build(root, lang, body)
                reports[key] = dict(tokens=costs, **replay(root, program, lang))
                if not body:
                    reports[key].update(run(root, program, lang))
                    reports[key]["detected_by"] = falsify(root, program, lang)
    result = dict(inputs=inputs, candidates=reports)
    if args.check:
        require(json.loads((HERE / "results.json").read_text()) == result, "Durable trial changed")
        print("Four committed-state replays and two recovery, contention and fault suites passed.")
    else:
        print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()

# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Issue tickets, assemble independent replies and verify the resulting station."""
import argparse
import hashlib
import itertools
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
PROJECT = HERE / "fixture"
CLI = HERE.parents[1] / "bin/aivk"
OPERATIONS = ("access.gate", "access.units", "rack.step")
ENCODING = tiktoken.get_encoding("o200k_base")
SAVED = HERE / "results.json"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def command(*args, root=PROJECT, payload=None, failure=None):
    text = json.dumps(payload) if payload is not None else ""
    proc = subprocess.run([CLI, *args, root], input=text, capture_output=True, text=True, timeout=30)
    if failure:
        require(proc.returncode and not proc.stdout and json.loads(proc.stderr)["code"] == failure,
                (failure, proc.stdout, proc.stderr))
        return
    require(not proc.returncode, proc.stderr)
    return proc.stdout


def base_for(version):
    digest = hashlib.sha256()
    def field(value):
        digest.update(len(value).to_bytes(8, "big") + value)
    field(version.encode())
    field(b"aivl")
    field((PROJECT / "aiv.toml").read_bytes())
    for source in sorted((PROJECT / "src").glob("*.aivl")):
        field(source.stem.encode())
        field(source.read_bytes())
    return digest.hexdigest()


def issue(operation):
    ticket = json.loads(command("ticket", operation))
    require(ticket["operation"] == operation, "Wrong ticket operation")
    require(ticket["markdown"] == command("teach", operation), "Ticket and default lesson differ")
    require(ticket["base"] == base_for(ticket["version"]), "Changed ticket inputs")
    # Retain today's ticket for compose. Charge the full card the author saw.
    stem = operation.split(".")[1]
    reference = command("teach", "--reference", operation)
    packet = (HERE / f"{stem}.md").read_text() + "\n" + reference
    packet = packet.replace(" · Kit " + ticket["version"] + " · ", " · Kit 0.2.0-dev.5 · ")
    packet = packet.replace("# Aiv " + ticket["version"] + " · ", "# Aiv 0.2.0-dev.5 · ")
    require(packet == (HERE / stem / "request.md").read_text(), "Lesson changed")
    body = (HERE / stem / "first.txt").read_text()
    return (dict(operation=operation, base=ticket["base"], body=body),
            dict(brief=len(ENCODING.encode(packet)), answer=len(ENCODING.encode(body))))


def compose(proposals, **kwargs):
    args = [v for op in OPERATIONS for v in ("--allow", op)]
    return command("compose", *args, payload=proposals, **kwargs)


def expected(row):
    ready, out, charging, version, last, action, packs, revision, serial, role, lock = row
    state = row[:5]
    if action not in (1, 2, 3) or role not in (1, 2) or lock not in (0, 1):
        return (*state, 41)
    if lock and action != 2:
        return (*state, 42)
    if action == 3 and role == 1:
        return (*state, 43)
    if not 1 <= packs <= 12 or serial < 1:
        return (*state, 51)
    if serial <= last:
        return (*state, 52)
    if revision != version:
        return (*state, 53)
    # Net changes per pack. All admissible actions have a route.
    delta = {1: (-4, 4, 0), 2: (0, -2, 2), 3: (1, 0, -1)}[action]
    counts = tuple(a + packs*b for a, b in zip((ready, out, charging), delta))
    if min(counts) < 0:
        return (*state, 55)
    return (*counts, version+1, serial, 0)


def run(checked, rows):
    with tempfile.TemporaryDirectory() as work:
        root = Path(work) / "station"
        shutil.copytree(PROJECT, root)
        modules = json.loads(checked)["modules"]
        require(set(modules) == {"access", "rack"}, "Touched unassigned modules")
        for module in ("access", "rack"):
            (root / "src" / f"{module}.aivl").write_text(modules[module])
        command("build", root=root)
        data = "".join(" ".join(map(str, row)) + "\n" for row in rows)
        result = subprocess.run(["escript", HERE / "check.escript"], cwd=root, input=data, text=True,
                                capture_output=True, check=True, timeout=45)
        actual = [tuple(map(int, x.split())) for x in result.stdout.splitlines()]
        require(len(actual) == len(rows), "Truncated station output")
        return [r for r, got in zip(rows, actual) if got != expected(r)]


def replay():
    items = [issue(op) for op in OPERATIONS]
    batch = [e for e, _ in items]
    outputs = {compose(list(order)) for order in itertools.permutations(batch)}
    require(len(outputs) == 1, "Order changed the program")
    checked = outputs.pop()
    compose(batch[:-1], failure="C007")
    compose(batch+[batch[0]], failure="C007")
    compose([dict(batch[0], base="stale"), *batch[1:]], failure="C006")
    compose([dict(batch[0], body="0 } fn extra() -> Int { 1"), *batch[1:]], failure="C004")
    changed = dict(batch[-1], body="move quantity by action invalid 54 short 55\n1: ready -> charging\n")
    compose([*batch[:-1], changed], failure="R011")
    rows = [(a, b, c, 7, 11, *args)
            for a, b, c in [(4, 2, 1), (48, 24, 12), (0, 0, 0)]
            for args in itertools.product((0,1,2,3,4), (-1,0,1,2,12,13), (6,7), (0,11,12),
                                          (0,1,2,3), (0,1,2))]
    errors = run(checked, rows)
    require(not errors, f"Bad station delivery, first failures: {errors[:2]}")
    # Well-typed, effect-preserving, still wrong for locked and restricted access.
    permissive = compose([dict(batch[0], body="0"), *batch[1:]])
    bad = run(permissive, rows)
    require(len(bad)>0, "Test missed bypassed access control")
    # The saved merge includes the versioned base. Verify the live base above
    # and reconstruct the original envelope without changing any source bytes.
    require(json.loads(checked)["base"] == batch[0]["base"], "Wrong merge base")
    archived = base_for("0.2.0-dev.5")
    checked = checked.replace(batch[0]["base"], archived, 1)
    return dict(base=archived, version="0.2.0-dev.5",
                cases=len(rows), errors=len(errors), merged_sha256=hashlib.sha256(checked.encode()).hexdigest(),
                orders=6, negative_errors=len(bad), tokens={op:item[1] for op,item in zip(OPERATIONS,items)},
                coverage=sorted({expected(row)[-1] for row in rows}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    report = replay()
    if parser.parse_args().check:
        require(json.loads(SAVED.read_text()) == report, "Changed team replay")
        print("Matched all six orderings, controls and station observations.")
    else:
        print(json.dumps(report, indent=2, sort_keys=True))

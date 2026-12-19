# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay two unfamiliar authors’ first transactions, including strict type boundaries."""
from collections import Counter
import itertools
import json
from pathlib import Path
import subprocess
import tempfile

import tiktoken
from historical_card import dev6_card

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
KIT = PROJECT / "bin/aivk"
EXAMPLE = PROJECT / "examples/reservation"


def contract(action, quantity, enabled, available):
    valid = (action == "reserve" and type(quantity) is int and 1 <= quantity <= 200
             and type(enabled) is bool and type(available) is int and 0 <= available <= 1_000_000)
    if not valid:
        return {"reject": "invalid"}
    if not enabled:
        return {"reject": "closed"}
    if quantity > available:
        return {"reject": "short"}
    return {"commit": True}


def run(answer):
    body = (HERE / (answer + ".txt")).read_bytes()
    card = (HERE / "concise.txt").read_bytes()
    version = subprocess.check_output([KIT, "--version"], text=True).split()[1]
    live = subprocess.check_output([KIT, "teach", "--reference", "main.main", EXAMPLE], text=True)
    if card != dev6_card(live, version, "main.main").encode():
        raise ValueError("Check the exact compiler guidance before replay")
    # The earlier rendering repeated fully qualified identifiers and aliases.
    original = []
    for line in card.decode().splitlines(keepends=True):
        if line.startswith("j."):
            if not any(s.startswith("aiv/json.") for s in original):
                original.append("Allowed IDs below. Use the actual imported name or alias for calls.\n")
            name, signature = line.rstrip().split("(", 1)
            line = f"aiv/json.{name[2:]} fn({signature} as {name}\n"
        original.append(line)
    if "".join(original) != (HERE / "card.txt").read_text():
        raise ValueError("Archived and current names or signatures differ")
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        (root / "src").mkdir()
        (root / "aiv.toml").write_bytes((EXAMPLE / "aiv.toml").read_bytes())
        example = (EXAMPLE / "src/main.aivl").read_bytes()
        src = root / "src/main.aivl"
        src.write_bytes(example.split(b"{", 1)[0] + b'{ tx.Reject("pending") }\n')
        output = subprocess.check_output([KIT, "fill", "main.main", root, "--emit"], input=body)
        if answer == "first" and output != example:
            raise ValueError("The published example differs from the accepted first answer")
        src.write_bytes(output)
        subprocess.check_output([KIT, "build", root])
        requests, expected = [], []
        for args in itertools.product(("reserve", "other", None, True),
                (None, True, 1.0, "4", [], {}, -1, 0, 1, 2, 199, 200, 201),
                (None, 0, "true", True, False),
                (None, False, 2.0, "2", {}, -1, 0, 1, 2, 200, 1000000, 1000001)):
            a, q, e, n = args
            requests.append({"intent": {"action": a, "quantity": q, "extra": 1},
                             "state": {"enabled": e, "available": n}})
            expected.append(contract(*args))
        # Exercise all successful sizes and each adjacent shortage, too.
        for q in range(1, 201):
            for enabled, available in ((True, q), (True, q-1), (False, q), (True, q+1)):
                requests.append({"intent": {"action": "reserve", "quantity": q},
                                 "state": {"enabled": enabled, "available": available}})
                expected.append(contract("reserve", q, enabled, available))
        stream = "".join(json.dumps(r) + "\n" for r in requests)
        result = subprocess.run(["escript", root / "build/main.escript", "--transaction"],
                                text=True, input=stream, stdout=subprocess.PIPE, check=True, timeout=30)
        actual = [json.loads(row) for row in result.stdout.splitlines()]
        for i, (got, wanted) in enumerate(zip(actual, expected, strict=True)):
            if got != wanted:
                raise ValueError((requests[i], got, wanted))
        enc = tiktoken.get_encoding("o200k_base")
        tokens = {name: len(enc.encode_ordinary((HERE / f"{name}.txt").read_text()))
                  for name in ("brief", "card" if answer == "first" else "concise", answer)}
        print(json.dumps({"cases": len(actual), "outcomes": Counter(
            v.get("reject", "commit") for v in actual), "tokens": tokens}, sort_keys=True))


if __name__ == "__main__":
    run("first")
    run("second")

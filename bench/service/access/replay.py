# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay one read-authorization task with two compiler cards and a hand-filtered card."""
import argparse
from itertools import product
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from historical_card import dev6_card

PROJECT = HERE.parents[2]
KIT = PROJECT / "bin/aivk"
RUNTIME = PROJECT / "runtime"
OPERATIONS = ("overview", "browse", "detail", "media")
TIME_FIELDS = ("version", "session_version", "now", "expires")


def allowed(req):
    if type(req) is not dict or req.get("exists") is not True:
        return False
    if not any(req.get(flag) is True for flag in ("view", "edit")):
        return False
    if any(type(req.get(k)) is not int or req[k] < 0 for k in TIME_FIELDS):
        return False
    return (req["version"] == req["session_version"] and req["now"] < req["expires"]
            and req.get("operation") in OPERATIONS)


def cases():
    yield from (None, [], 1, "read", True, {})
    valid = dict(exists=True, view=True, edit=False, version=1, session_version=1,
                 now=1, expires=2, operation="detail", extra={"view": False})
    for key in list(valid):
        yield {k: v for k, v in valid.items() if k != key}
    malformed = (False, True, 0, 1, -1, 0.0, 1.0, 2.0, "0", "1", "2", "true", None, [], {})
    for key, value in product(valid, malformed):
        yield {**valid, key: value}
    for op, flags in product((*OPERATIONS, "publish", "edit", "Media", "", " media"),
                             product((True, False, 1, None, "true"), repeat=3)):
        yield dict(valid, operation=op, exists=flags[0], view=flags[1], edit=flags[2])
    for a, b in product((-1, 0, 1, 2, 1.0, True, "1", 2**60), repeat=2):
        yield dict(valid, version=a, session_version=b)
        yield dict(valid, now=a, expires=b)
    for op, editor, rev, tick in product(OPERATIONS, (True, False), range(12), range(12)):
        yield dict(valid, operation=op, edit=editor, view=not editor, version=rev,
                   session_version=rev, now=tick, expires=tick+1)


def build_stock(root):
    # Stage trusted runtime files only after checking the exact application.
    subprocess.check_output([KIT, "check-gleam", root])
    (root / "gleam.toml").write_text('name = "access_trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
    shutil.copyfile(RUNTIME / "aiv_json.erl", root / "src/aiv_json.erl")
    wrapper = (RUNTIME / "worker.erl").read_text().replace("$args", "[]")
    (root / "src/aiv_entry.erl").write_text(wrapper.replace("$invoke", "invoke(Input) -> access:main(Input)."))
    subprocess.check_output(["gleam", "build", "--target", "erlang"], cwd=root, stderr=subprocess.STDOUT)
    ebin = root / "build/dev/erlang/access_trial/ebin"
    for name in ("access.beam", "aiv_entry.beam"):
        shutil.copyfile(ebin / name, root / name)
    shutil.copyfile(RUNTIME / "aiv_json.erl", root / "aiv_json.erl")
    subprocess.run(["escript", RUNTIME / "package.escript"], cwd=root, check=True)
    return root / "program.escript"


def replay(root, arm, rows):
    stock = arm == "gleam"
    flags = ["--gleam"] if stock else []
    (root / "src").mkdir(parents=True)
    target = root / ("src/access.gleam" if stock else "src/access.aivl")
    src = (HERE / "access.aivl").read_text()
    policy = (HERE / "aiv.toml").read_text()
    if stock:
        src = src.replace("pub pure", "pub fn")
        policy = policy.removeprefix("edition=2\n") + "effects.main=[]\n"
        (root / "src/aiv").mkdir()
        shutil.copyfile(RUNTIME / "json.gleam", root / "src/aiv/json.gleam")
    target.write_text(src)
    (root / "aiv.toml").write_text(policy)
    card = subprocess.check_output([KIT, "teach", "--reference", *flags, "access.main", root], text=True)
    version = subprocess.check_output([KIT, "--version"], text=True).split()[1]
    card = dev6_card(card, version, "access.main")
    if arm == "selection":
        chosen = {"bool", "get", "int", "kind", "obj", "str", "text"}
        card = "".join(line for line in card.splitlines(keepends=True)
                       if not line.startswith("j.") or line[2:].split("(")[0] in chosen)
    if card != (HERE / f"{arm}.txt").read_text():
        raise ValueError(f"{arm} card drift")
    body = (HERE / f"{arm}-body.txt").read_text()
    target.write_text(subprocess.check_output([KIT, "fill", *flags, "access.main", root, "--emit"],
                                              input=body, text=True))
    if stock:
        program = build_stock(root)
    else:
        subprocess.check_output([KIT, "build", root])
        program = root / "build/access.escript"
    stream = "".join(json.dumps(row, separators=(",", ":"))+"\n" for row in rows)
    replies = subprocess.check_output(["escript", program], input=stream, text=True, timeout=30)
    for row, reply in zip(rows, replies.splitlines(), strict=True):
        expected = {"action": "read" if allowed(row) else "denied"}
        if json.loads(reply) != expected:
            raise ValueError((arm, row, reply, expected))
    encode = tiktoken.get_encoding("o200k_base").encode_ordinary
    tokens = {name: len(encode(text)) for name, text in
              [("brief", (HERE / "brief.txt").read_text()), ("card", card), ("body", body)]}
    return dict(tokens=tokens, visible=sum(tokens.values()), attempts=1, passed=len(rows))


def run():
    rows = list(cases())
    with tempfile.TemporaryDirectory() as work:
        arms = {arm: replay(Path(work) / arm, arm, rows) for arm in ("aiv", "gleam", "selection")}
    return dict(cases=len(rows), reads=sum(map(allowed, rows)), arms=arms)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    result = run()
    if parser.parse_args().check and result != json.loads((HERE / "results.json").read_text()):
        raise SystemExit("Access results changed")
    print(json.dumps(result, indent=2))

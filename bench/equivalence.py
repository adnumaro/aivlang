"""Paired BEAM control and a post-trial replay of compiler-generated edits."""
import argparse
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import harness as h


def compare(root):
    # Hold the implementation fixed in both directions. Only the public
    # declaration changes, and isolated host harnesses invoke the functions.
    result = {}
    for origin in ("aiv", "gleam"):
        for target in ("aiv", "gleam"):
            folder = root / origin / target
            decl = "pub pure " if target == "aiv" else "pub fn "
            sources = {}
            for task in h.TASKS:
                code = h.source(origin, "change", task).read_text()
                sources[task] = code.replace("pub pure ", decl).replace("pub fn ", decl)
            h.setup(folder, target, sources)
            h.compile_app(folder, target)
            for task in h.TASKS:
                report = h.validate(folder, target, task, True)
                if report["errors"]:
                    raise ValueError(report)
        result[origin] = json.loads(h.execute(root/origin, "escript", str(h.HERE/"opcodes.escript"),
                                               "aiv/build/driver.escript", "gleam/build/dev/erlang/trial/ebin"))
    return result


def repair(root, trial):
    folder = h.HERE / ("submissions" if trial == 1 else f"repeats/{trial}") / "aiv/first"
    d = root / f"repair{trial}"
    h.setup(d, "aiv", {k:(folder/f"{k}.aivl").read_text() for k in h.TASKS})
    before = {p: p.read_bytes() for p in (d/"src").iterdir()}
    try:
        proposal = json.loads(h.execute(d, h.CLI, "suggest", "."))
    except RuntimeError as err:
        if '"ok":false' not in str(err):
            raise
        return {"outcome": "no proposal"}
    if not proposal["ok"] or before != {p:p.read_bytes() for p in (d/"src").iterdir()}:
        raise ValueError("Invalid suggestion or project mutation")
    for item in proposal["edits"]:
        path = (d / item["file"]).resolve()
        src = path.read_bytes()
        index = item["start"]
        if path not in before or src[index:index+1] != item["from"].encode():
            raise ValueError("Stale or out-of-project edit")
        path.write_bytes(src[:index] + item["to"].encode() + src[index+1:])
    h.compile_app(d, "aiv")
    results = {k: h.validate(d, "aiv", k, False) for k in h.TASKS}
    return {"edits":len(proposal["edits"]), "results":results}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        root = Path(work).resolve()
        evidence = {"opcodes":compare(root), "posthoc":[repair(root, t) for t in (1, 2, 3)]}
    if args.check:
        if json.loads((h.HERE/"equivalence.json").read_text()) != evidence:
            raise SystemExit("Opcode or repair result changed. Review OTP version and source.")
        print("Matched the paired BEAM and post-trial repair results")
    else:
        print(json.dumps(evidence, indent=2))

# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Measure complete source and manifest files, then check the compiled examples."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import tomllib

import tiktoken

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
KIT = PROJECT / "bin/aivk"
ENCODINGS = {name: tiktoken.get_encoding(name) for name in ("o200k_base", "cl100k_base")}
EXAMPLES = PROJECT / "examples"
POLICY = {
    "hello": EXAMPLES / "hello/aiv.toml",
    "parking": HERE / "parking.toml",
    "tickets": EXAMPLES / "worker/aiv.toml",
}


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def count(raw):
    text = raw.decode("utf-8")
    return {name: len(enc.encode_ordinary(text)) for name, enc in ENCODINGS.items()}


def same(actual, expected, label):
    if actual != expected:
        raise ValueError(f"{label} mismatch: {str(actual)[:200]} vs {str(expected)[:200]}")


def execute(folder, *command, data=b"", success=True):
    run = subprocess.run(command, cwd=folder, capture_output=True, input=data, timeout=60,
                         env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1", "ERL_CRASH_DUMP": os.devnull})
    if (run.returncode == 0) != success:
        raise RuntimeError(f"{command} exited {run.returncode}\n" +
                           (run.stderr + run.stdout)[:2000].decode(errors="replace"))
    return run.stdout if success else run.stderr


def parking(folder):
    # Every started hour after the first 15 minutes costs the given number of cents.
    cases = [(minutes, rate) for minutes in range(-2, 245) for rate in (0, 1, 11, 101, 700, 1999)]
    data = "".join(f"{minutes} {rate}\n" for minutes, rate in cases).encode()
    expected = [sum(start < minutes for start in range(15, 245, 60)) * rate
                for minutes, rate in cases]
    raw = execute(folder, "escript", HERE / "parking.escript", data=data)
    same([int(v) for v in raw.splitlines()], expected, "parking charges")
    return len(cases), raw


def tickets(folder):
    # Integer strings are accepted. Only a Boolean true earns the discount.
    requests = [None, "invalid", [], {}, {"member": True}]
    for qty in [*range(-2, 10), "4", "bad", None, False, [], {}, 1.5]:
        for member in [False, True, 1, None, "true"]:
            requests.append({"qty": qty, "member": member})
    data = "".join(json.dumps(item) + "\n" for item in requests).encode()
    raw = execute(folder, "escript", "build/main.escript", data=data)
    lines = raw.splitlines()
    same(len(lines), len(requests), "worker frame count")
    for item, line in zip(requests, lines, strict=True):
        fields = item if isinstance(item, dict) else {}
        qty = fields.get("qty")
        if isinstance(qty, str) and qty.isdecimal():
            qty = int(qty)
        if type(qty) is int and 1 <= qty <= 6:
            want = {"cents": qty * (700 if fields.get("member") is True else 900)}
        else:
            want = {"error": "invalid_quantity"}
        same(json.loads(line), want, f"worker response to {item!r}")
    return len(requests), raw


def hello(folder):
    raw = execute(folder, "escript", "build/main.escript")
    same(raw, b"Hello, Aiv!\n", "console output")
    return 1, raw


def manifest(template, edition):
    # Change one byte. Preserve ordering, whitespace and explicitly granted permissions.
    original = template.read_bytes()
    first, rest = original.split(b"\n", 1)
    old = tomllib.loads(original.decode())
    same(first.decode(), f"edition = {old['edition']}", "edition line")
    raw = f"edition = {edition}\n".encode() + rest
    same(tomllib.loads(raw.decode()), dict(old, edition=edition), "policy")
    return raw


def validate(task, source, config):
    with TemporaryDirectory(dir=HERE, prefix=".verify-") as work:
        folder = Path(work)
        (folder / "src").mkdir()
        (folder / "src/main.aivl").write_bytes(source)
        (folder / "aiv.toml").write_bytes(config)
        execute(folder, KIT, "check", "--json", ".")
        info = json.loads(execute(folder, KIT, "inspect", "--json", "."))
        execute(folder, KIT, "build", ".")
        n, out = {"hello": hello, "parking": parking, "tickets": tickets}[task](folder)
        if task == "hello":
            # Leaving out a capability must still fail with the shorter spelling.
            revoked = config.replace(b'grants = ["Print"]', b"grants = []")
            (folder / "aiv.toml").write_bytes(revoked)
            error = json.loads(execute(folder, KIT, "check", "--json", ".", success=False))
            same(error["code"], "E301", "revoked Print grant")
        return {"cases": n, "output_sha256": digest(out), "effects": info["effects"],
                "modules": info["modules"], "entry": info["entry"]}


def limits():
    """Probe the missing information that compact headers cannot supply."""
    result = {}
    greeting = (HERE / "hello.3.aivl").read_bytes()
    policy = manifest(POLICY["hello"], 3)
    worker = manifest(POLICY["tickets"], 3)
    trials = [
        ("pure_print", greeting.replace(b"!Print", b""), policy, "E201"),
        ("wrong_parameter", greeting.replace(b"name =", b"name:Int ="), policy, "T001"),
        ("unapproved_import", greeting, policy.replace(b'["aiv/console"]', b"[]"), "T001"),
        ("untyped_identity", b"main value = value\n", worker, "A009"),
    ]
    with TemporaryDirectory(dir=HERE, prefix=".verify-") as work:
        folder = Path(work)
        (folder / "src").mkdir()
        for name, source, config, code in trials:
            (folder / "src/main.aivl").write_bytes(source)
            (folder / "aiv.toml").write_bytes(config)
            err = json.loads(execute(folder, KIT, "check", "--json", ".", success=False))
            same(err["code"], code, name)
            result[name] = code
        identity = b"main value:json.Value = value\n"
        (folder / "src/main.aivl").write_bytes(identity)
        (folder / "aiv.toml").write_bytes(worker)
        execute(folder, KIT, "build", ".")
        values = [None, False, 2, "café", [3], {"ok": True}]
        frames = "".join(json.dumps(item, ensure_ascii=False) + "\n" for item in values).encode()
        raw = execute(folder, "escript", "build/main.escript", data=frames)
        same([json.loads(line) for line in raw.splitlines()], values, "typed identity")
        result["typed_identity"] = {"cases": len(values), "output_sha256": digest(raw)}
    return result


def compare_bodies(compact, equations):
    # The paired fixtures use one definition per line. Compare their complete expressions.
    functions = [line for line in compact.read_bytes().splitlines() if not line.startswith(b"import ")]
    for fn, equation in zip(functions, equations.read_bytes().splitlines(), strict=True):
        prefix, expression = equation.split(b" = ", 1)
        same(fn.endswith(b"{ " + expression + b" }"), True, prefix.decode())


def measure():
    sketch = (HERE / "sketch.txt").read_bytes()
    report = {
        "tokenizer": f"tiktoken {tiktoken.__version__}",
        "sketch": {"executed": False, "source": count(sketch), "source_sha256": digest(sketch)},
        "driver_sha256": digest((HERE / "parking.escript").read_bytes()),
        "runner_sha256": digest(Path(__file__).read_bytes()),
        "tasks": {},
    }
    for task, template in POLICY.items():
        programs = {"compact": (2, HERE / f"{task}.2.aivl"),
                    "equations": (3, HERE / f"{task}.3.aivl")}
        compare_bodies(programs["compact"][1], programs["equations"][1])
        if task == "hello":
            programs["canonical"] = (1, EXAMPLES / "hello/src/main.aivl")
            programs["annotated"] = (3, HERE / "typed.3.aivl")
        observed, rows = None, {}
        for label, (edition, path) in programs.items():
            source = path.read_bytes()
            config = manifest(template, edition)
            if label == "canonical":
                same(config, template.read_bytes(), "canonical manifest")
            result = validate(task, source, config)
            if observed is None:
                observed = result
            same(result, observed, f"{task}/{label} behavior and authority")
            a, b = count(source), count(config)
            rows[label] = {
                "file": str(path.relative_to(PROJECT)), "edition": edition,
                "source": a, "manifest": b, "total": {name: a[name] + b[name] for name in a},
                "source_sha256": digest(source), "manifest_sha256": digest(config),
            }
        report["tasks"][task] = {
            "manifest_template": str(template.relative_to(PROJECT)),
            "checks_per_program": observed, "programs": rows,
        }
    report["paired_totals"] = {
        label: {
            group: {name: sum(task["programs"][label][group][name] for task in report["tasks"].values())
                    for name in ENCODINGS}
            for group in ("source", "manifest", "total")
        }
        for label in ("compact", "equations")
    }
    report["limits"] = limits()
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Require the saved inputs and measurements.")
    args = parser.parse_args()
    result = measure()
    if args.check:
        same(result, json.loads((HERE / "results.json").read_bytes()), "saved measurements")
    print(json.dumps(result, indent=2))

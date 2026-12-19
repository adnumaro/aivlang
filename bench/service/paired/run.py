"""Compare the reservation gate over identical single-flight worker pipes."""
import argparse
from contextlib import ExitStack, closing
import hashlib
import json
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
from time import perf_counter_ns

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
RUNTIME = ROOT / "runtime"
EXAMPLE = ROOT / "examples/reservation"
KIT = ROOT / "bin/aivk"
sys.dont_write_bytecode = True
sys.path.insert(0, str(RUNTIME))
from aiv_service import Worker, encode


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"Expected one occurrence of {old!r}")
    return source.replace(old, new)


def compile_gate(work, source, *, grant=False, errors=None):
    """Compile the same expressions, changing only the function declaration."""
    aiv, gleam = work / "aiv", work / "gleam"
    (aiv / "src").mkdir(parents=True)
    lib = gleam / "src/aiv"
    lib.mkdir(parents=True)
    policy = (EXAMPLE / "aiv.toml").read_text()
    (aiv / "aiv.toml").write_text(policy + ('\ngrants = ["Print"]\n' if grant else ''))
    (aiv / "src/main.aivl").write_text(source)
    (gleam / "gleam.toml").write_text('name = "paired"\nversion = "1.0.0"\ntarget = "erlang"\n')
    (gleam / "src/main.gleam").write_text(replace_once(source, "pub pure main", "pub fn main"))
    shutil.copyfile(RUNTIME / "tx.gleam", lib / "tx.gleam")
    shutil.copyfile(RUNTIME / "json.gleam", lib / "json.gleam")
    # Verify the same files before the trusted builder adds the OTP adapter.
    sidecar = policy.replace("edition = 2\n", "") + "effects.main = []\n"
    (gleam / "aiv.toml").write_text(sidecar + ('grants = ["Print"]\n' if grant else ''))
    checked = subprocess.run([KIT, "check-gleam", "."], cwd=gleam, text=True, capture_output=True, timeout=60)
    if checked.returncode:
        diagnostic = json.loads(checked.stderr)
        if diagnostic["file"] != "src/main.gleam":
            raise AssertionError(diagnostic)
        status = diagnostic["code"]
    else:
        if json.loads(checked.stdout)["effects"]["main.main"] != []:
            raise AssertionError(checked.stdout)
        status = "accepted"
    if status != (errors or {}).get("aiv", "accepted"):
        raise AssertionError((work.name, "checked_gleam", status, checked.stderr))
    shutil.copyfile(RUNTIME / "aiv_json.erl", gleam / "src/aiv_json.erl")
    wrapper = (RUNTIME / "worker.erl").read_text().replace("$args", '["--transaction"]')
    wrapper = wrapper.replace("$invoke", (RUNTIME / "transaction.hrl").read_text())
    (gleam / "src/aiv_entry.erl").write_text(wrapper.replace("$entry", "main"))

    checks = {"aiv": (aiv, [KIT, "check", "--json", "."]),
              "gleam": (gleam, ["gleam", "build", "--target", "erlang"])}
    observed = {"checked_gleam": status}
    for language, (path, command) in checks.items():
        result = subprocess.run(command, cwd=path, text=True, capture_output=True, timeout=60)
        status = "accepted"
        if result.returncode:
            if language == "aiv":
                status = json.loads(result.stderr)["code"]
            elif all(part in result.stderr for part in ("Type mismatch", "tx.Decision", "main.gleam")):
                status = "Type mismatch"
            else:
                raise RuntimeError(result.stderr)
        if status != (errors or {}).get(language, "accepted"):
            raise AssertionError((work.name, language, status, result.stdout, result.stderr))
        observed[language] = status
    return observed


def prepare(root):
    source = (EXAMPLE / "src/main.aivl").read_text()
    compile_gate(root, source)
    subprocess.run([KIT, "build", "."], cwd=root / "aiv", check=True, stdout=subprocess.PIPE,
                   timeout=60)
    # The stock compiler calls aiv_json directly. Give the same packager the
    # two application modules and the Erlang runtime it links from source.
    ebin = root / "gleam/build/dev/erlang/paired/ebin"
    package = root / "package"
    package.mkdir()
    for module in ("main.beam", "aiv_entry.beam"):
        shutil.copyfile(ebin / module, package / module)
    shutil.copyfile(RUNTIME / "aiv_json.erl", package / "aiv_json.erl")
    subprocess.run(["escript", RUNTIME / "package.escript"], cwd=package, check=True, timeout=60)
    probes = {
        "commit_with_payload": compile_gate(
            root / "payload", replace_once(source, "tx.Commit", "tx.Commit(j.num(42))"),
            errors={"aiv": "T001", "gleam": "Type mismatch"}),
        "echo_with_print_grant": compile_gate(
            root / "echo", replace_once(source, "let action", 'echo "trace"\nlet action'),
            grant=True, errors={"aiv": "E201"}),
        "approve_shortage": compile_gate(
            root / "short", replace_once(source, 'tx.Reject("short")', "tx.Commit")),
    }
    programs = {"aiv": ["escript", root / "aiv/build/main.escript", "--transaction"],
                "gleam": ["escript", package / "program.escript", "--transaction"],
                "python": [sys.executable, HERE / "worker.py", "--transaction"]}
    return programs, probes


def request(quantity, available, enabled=True):
    return {"intent": {"action": "reserve", "expected": 7, "quantity": quantity, "room": 1},
            "state": {"enabled": enabled, "available": available}}


def batch():
    for i in range(64):
        q = 1 + (i * 73) % 200
        yield request(q, q), {"commit": True}
        yield request(q, q - 1), {"reject": "short"}
        yield request(q, 0, False), {"reject": "closed"}
        yield request((str(q), float(q), True, 201)[i % 4], 0, False), {"reject": "invalid"}


def frames(rows):
    for message, expected in rows:
        yield encode(message), encode(expected)
    invalid = encode({"reject": "invalid"})
    extra = request(200, 1_000_000)
    extra["intent"]["extra"] = ["雪", None]
    yield encode(extra), encode({"commit": True})
    for key, values in {
        "quantity": [None, [], {}, 0, -1, 201, True, 1.0, "1"],
        "action": ["other", True, None, {}],
        "available": [-1, 1_000_001, False, 2.0, "2", None],
        "enabled": [None, 0, 1, "true"],
    }.items():
        for value in values:
            message = request(1, 2)
            message["intent" if key in message["intent"] else "state"][key] = value
            yield encode(message), invalid
    yield b'{"intent":{},"state":{}}', invalid
    yield b'{"intent":null,"state":[]}', invalid
    for malformed in (b'{', b'{}', b'{"intent":{},"state":{},"extra":true}',
                      b'{"intent":{"a":1,"a":2},"state":{}}', b'{"intent":{},"state":{}} {}'):
        yield malformed, b""


def compare(programs, rows, rounds):
    corpus = list(frames(rows))
    wire = b"".join(line + b"\n" for line, _ in corpus)
    answers = b"".join(line + b"\n" for _, line in corpus)
    for name, command in programs.items():
        actual = subprocess.check_output(command, input=wire, timeout=30)
        if actual != answers:
            for i, (got, want) in enumerate(zip(actual.splitlines(), answers.splitlines()), 1):
                if got != want:
                    raise AssertionError(f"{name} frame {i}: expected {want!r}, got {got!r}")
            raise AssertionError(f"{name} returned a different frame count or line ending")
    messages, expected = zip(*rows)
    samples = {name: [] for name in programs}
    with ExitStack() as stack:
        workers = {}
        for name, command in programs.items():
            worker = stack.enter_context(closing(Worker(command[1], transaction=True)))
            worker.command = command
            workers[name] = worker
        names = list(workers)
        for i in range(rounds + 1):
            start = i % len(names)
            for name in names[start:] + names[:start]:
                before = perf_counter_ns()
                replies = [workers[name](message) for message in messages]
                elapsed = perf_counter_ns() - before
                if encode(replies) != encode(expected):
                    raise AssertionError(f"{name} returned unexpected decisions")
                if i:
                    samples[name].append(elapsed)
    timings = {name: dict(batch_ns=times, median_batch_ns=statistics.median(times),
                          decisions_per_second=round(len(rows) * rounds * 1e9 / sum(times), 2))
               for name, times in samples.items()}
    return dict(frames=len(corpus), input_sha256=hashlib.sha256(wire).hexdigest(),
                output_sha256=hashlib.sha256(answers).hexdigest(), batch_size=len(rows),
                warmup_batches=1, timed_batches=rounds, workers=timings)


def run(check):
    paths = [HERE / "run.py", HERE / "worker.py", EXAMPLE / "aiv.toml", EXAMPLE / "src/main.aivl",
             ROOT / "src/runtime.rs", ROOT / "src/project.rs", ROOT / "src/gleam.rs",
             *(RUNTIME / name for name in (
                 "tx.gleam",
                 "worker.erl", "transaction.hrl", "json.gleam", "aiv_json.erl",
                 "package.escript", "aiv_service.py"))]
    hashes = {str(p.relative_to(ROOT)): hashlib.sha256(p.read_bytes()).hexdigest() for p in paths}
    with tempfile.TemporaryDirectory() as work:
        programs, probes = prepare(Path(work))
        report = compare(programs, list(batch()), 1 if check else 15)
    versions = {"python": platform.python_version(), "system": platform.system(),
                "machine": platform.machine()}
    for name, cmd in {"aiv": [KIT, "--version"], "gleam": ["gleam", "--version"],
                      "otp": ["erl", "-noshell", "-eval",
                              'io:put_chars(erlang:system_info(otp_release)), halt().']}.items():
        versions[name] = subprocess.check_output(cmd, text=True, timeout=30).strip()
    return dict(versions=versions, sha256=hashes, probes=probes, **report)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Run a shorter verification")
    args = parser.parse_args()
    result = run(args.check)
    if args.check:
        print(f"Verified {result['frames']} frames per worker and three compiler probes.")
    else:
        print(json.dumps(result, indent=2, sort_keys=True))

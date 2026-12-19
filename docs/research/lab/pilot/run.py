# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay the six recorded submissions. Only run reviewed code on a trusted host."""
import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
from tempfile import TemporaryDirectory
import tomllib

import tiktoken

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[3]
COMPILER = PROJECT / "bin/aivk"
CASES = json.loads((HERE / "cases.json").read_text())
PLAN = json.loads((HERE / "plan.json").read_text())
ENCODING = tiktoken.get_encoding("o200k_base")


def run(directory, *args):
    p = subprocess.run(args, cwd=directory, text=True, capture_output=True, timeout=40)
    if p.returncode:
        raise RuntimeError(f"{args[0]} failed\n{p.stderr}\n{p.stdout}")
    return p.stdout


def tokens(text):
    return len(ENCODING.encode_ordinary(text))


def load(task, language):
    directory = HERE / "submissions" / language
    if language == "gleam":
        return ((directory / f"{task}.gleam").read_text(),
                (directory / f"{task}.toml").read_text())
    return (directory / f"{task}.aivl").read_text(), ""


def attach_contract(task, source, sidecar):
    # Only for the single-function, single-line headers in the recorded briefs.
    # Compile the original .gleam separately. Never run this mirror as Gleam.
    contracts = tomllib.loads(sidecar)
    if set(contracts) != {task} or not isinstance(contracts[task], list):
        raise ValueError(f"Expected one effect array for {task}")
    row = ", ".join(contracts[task])
    header = rf"^(pub fn {task}\([^\n]*\) -> String) \{{$"
    text, count = re.subn(header, lambda m: m[1] + " ! {" + row + "} {", source, flags=re.M)
    if count != 1:
        raise ValueError("Unsupported pilot header")
    return text


def project(path, task, text):
    allowed = [] if task == "alarm" else ["Read", "Write"]
    imports = ["aiv/store"] if allowed else []
    (path / "src").mkdir()
    (path / "aiv.toml").write_text(f'''entry = "driver"
[modules.driver]
exports = ["main", "seed"]
imports = ["aiv/store"]
grants = ["Write"]
[modules.submission]
imports = {json.dumps(imports)}
grants = {json.dumps(allowed)}
exports = ["{task}"]
''')
    # The observer seeds even read-only cases and traces the actual put_value
    # function. Link it through the driver without giving submission a grant.
    (path / "src/driver.aivl").write_text(
        'import aiv/store\npub pure main() { Nil }\n'
        'pub command seed(key: String, value: String) ! {Write} { store.put(key, value) }\n')
    (path / "src/submission.aivl").write_text(text)
    return allowed


def gleam_build(path, source):
    (path / "src/aiv").mkdir(parents=True)
    (path / "gleam.toml").write_text('name = "pilot"\nversion = "1.0.0"\ntarget = "erlang"\n')
    (path / "src/submission.gleam").write_text(source)
    shutil.copyfile(HERE / "store.gleam", path / "src/aiv/store.gleam")
    shutil.copyfile(PROJECT / "runtime/aiv_rt.erl", path / "src/aiv_rt.erl")
    run(path, "gleam", "build", "--target", "erlang")


def observe(path, executable, task):
    # No expected results or write lists go to the observed program.
    inputs = [{"seed": c["seed"], "args": [step[0] for step in c["steps"]]}
              for c in CASES[task]]
    (path / "inputs.json").write_text(json.dumps(inputs))
    return json.loads(run(path, "escript", HERE / "observe.escript", executable, task, "inputs.json"))


def evaluate(task, language, source, sidecar):
    with TemporaryDirectory() as work:
        root = Path(work)
        text = attach_contract(task, source, sidecar) if language == "gleam" else source
        allowed = project(root, task, text)
        inspection = json.loads(run(root, COMPILER, "inspect", ".", "--json"))
        if sorted(inspection["effects"][f"submission.{task}"]) != allowed:
            raise ValueError("Wrong public effect row")
        if language == "gleam":
            native = root / "native"
            gleam_build(native, source)
            traces = observe(native, "native", task)
        else:
            run(root, COMPILER, "build")
            traces = observe(root, "build/driver.escript", task)
    expected = [[s[1:] for s in case["steps"]] for case in CASES[task]]
    if list(map(len, traces)) != list(map(len, expected)):
        raise ValueError("Truncated or additional observations")
    differences = []
    for i, (actual, gold) in enumerate(zip(traces, expected)):
        for j, (step, wanted) in enumerate(zip(actual, gold)):
            if not isinstance(step, list) or len(step) != 2:
                raise ValueError("Invalid trace")
            for channel, seen, required in zip(("response", "writes"), step, wanted):
                if seen != required:
                    differences.append([i, j, channel])
    return {"ok": not differences, "differences": differences, "traces": traces}


def controls():
    # Keep responses plausible and change only the storage behavior.
    result = {}
    for language in ("aiv", "gleam"):
        source, sidecar = load("publish", language)
        put = 'store.put(key, "live")'
        for label, replacement in {
            "no_write": "Nil",
            "wrong_target": 'store.put("membership", "live")',
            "duplicate_write": put + "\n          " + put,
        }.items():
            if source.count(put) != 1:
                raise ValueError("Check mutation site")
            outcome = evaluate("publish", language, source.replace(put, replacement), sidecar)
            if [0, 1, "writes"] not in outcome["differences"] or [0, 1, "response"] in outcome["differences"]:
                raise ValueError(f"Control did not isolate the first successful write: {label}")
            result[f"{language}.{label}"] = outcome["differences"]
    return result


def higher_order():
    # Check the cost of the shared restriction on a legitimate pure closure.
    source = """pub fn alarm(reading: Int, limit: Int, muted: Bool) -> String {
  let high = fn(n) { n >= limit }
  case reading < 0, muted, high(reading) {
    True, _, _ -> "invalid"
    _, True, _ -> "quiet"
    _, _, True -> "alert"
    _, _, False -> "normal"
  }
}
"""
    with TemporaryDirectory() as temp:
        path = Path(temp)
        gleam_build(path / "native", source)
        traces = observe(path / "native", "native", "alarm")
        if traces != [[s[1:] for s in case["steps"]] for case in CASES["alarm"]]:
            raise ValueError("Native closure is not a correct solution")
        rejection = {}
        for variant, program in {
            "aiv": source.replace("pub fn", "pub pure"),
            "gleam_with_check": attach_contract("alarm", source, "alarm = []"),
        }.items():
            root = path / variant
            root.mkdir()
            project(root, "alarm", program)
            p = subprocess.run([COMPILER, "check", root, "--json"], text=True,
                               capture_output=True, timeout=20)
            if p.returncode != 1 or "Closures" not in p.stderr:
                raise ValueError(f"Unexpected closure outcome {p.stdout} {p.stderr}")
            rejection[variant] = json.loads(p.stderr)["code"]
        return {"native_gleam": "passed", **rejection}


def replay():
    results = {}
    for name in PLAN["dispatch"]:
        task, language = name.split(".")
        source, sidecar = load(task, language)
        brief = (HERE / "briefs" / f"{name}.md").read_text()
        outcome = evaluate(task, language, source, sidecar)
        results[name] = dict(brief=tokens(brief), source=tokens(source),
                             contract=tokens(sidecar), **outcome)
    return {"aiv": run(HERE, COMPILER, "--version").strip(),
            "gleam": run(HERE, "gleam", "--version").strip(),
            "submissions": results, "mutations": controls(), "closure": higher_order()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare with the recorded replay")
    args = parser.parse_args()
    report = replay()
    if args.check:
        saved = json.loads((HERE / "results.json").read_text())
        current = "aivk " + tomllib.loads((PROJECT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        if report["aiv"] != current or saved["aiv"] != "aivk 0.1.0":
            raise SystemExit("Check the installed compiler and the recorded pilot version")
        # Replay the original inputs on the current compiler. Preserve all archived
        # evidence, including the version and results of the Gleam control.
        if report != {**saved, "aiv": current}:
            raise SystemExit("Replay differs from the recorded pilot")
        print(f'{current} reproduced the {saved["aiv"]} submissions, write controls and closure control.')
    else:
        print(json.dumps(report, indent=2))

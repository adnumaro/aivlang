# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay stock Gleam submissions with a separate policy, then compare paired mutations."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from unittest.mock import patch

import measure
from measure import ENC, HERE, WF, h, require, sha, trial

SAVED = HERE / "overlay.json"
BASE = HERE / "flow/gleam/1/first/workflow.gleam"


def manifest(tool, lang, grant=False, command=False):
    imports = ["aiv/dict"] + (["aiv/flow"] if tool == "flow" else [])
    header = 'entry="driver"\n[modules.driver]\nexports=["main"]\n'
    policy = '[modules.workflow]\nexports=["run"]\nimports=' + json.dumps(imports) + "\n"
    if grant:
        policy += 'grants=["Print"]\n'
    if lang == "aiv":
        return "edition=2\n" + header + policy
    effects = '["Print"]' if command else "[]"
    return header + "effects.main=[]\n" + policy + f"effects.run={effects}\n"


def prepare(folder, lang, source, tool, policy):
    src = folder / "src"
    src.mkdir(parents=True)
    shutil.copyfile(WF / "driver.escript", folder / "driver.escript")
    (folder / "aiv.toml").write_text(policy)
    if lang == "gleam":
        (src / "aiv").mkdir()
        for module in (["dict", "flow"] if tool == "flow" else ["dict"]):
            shutil.copyfile(h.PROJECT / f"runtime/{module}.gleam", src / f"aiv/{module}.gleam")
        (folder / "gleam.toml").write_text('name = "trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
        (src / "driver.gleam").write_text("pub fn main() { Nil }\n")
    else:
        (src / "driver.aivl").write_text("pub pure main() { Nil }\n")
    target = src / ("workflow." + h.LANG[lang])
    target.write_bytes(source)
    return target


def checked(folder, lang, expected):
    cmd = ["check-gleam"] if lang == "gleam" else ["check", "--json"]
    result = subprocess.run([h.CLI, *cmd, "."], cwd=folder, capture_output=True, timeout=30)
    if result.returncode == 0:
        report = json.loads(result.stdout)
        require(report["ok"] and report["entry"] == "driver" and report["modules"] == 2, report)
        if lang == "gleam":
            require(report["effects"]["workflow.run"] == [], report)
        code = "pass"
    else:
        report = json.loads(result.stderr)
        require(not report["ok"] and report["file"] == "src/workflow." + h.LANG[lang], report)
        code = report["code"]
    require(code == expected, (folder.name, lang, expected, report))
    return code


def stock(folder, expected="pass"):
    try:
        h.execute(folder, "gleam", "build", "--target", "erlang")
    except RuntimeError as err:
        if expected != "type error" or "Type mismatch" not in str(err) or "workflow.gleam" not in str(err):
            raise
        return "type error"
    require(expected == "pass", "Gleam accepted a malformed program")
    return "pass"


def observe(folder, lang, target, batches):
    # Both programs here have already passed their compiler checks.
    if lang == "aiv":
        h.execute(folder, h.CLI, "build", ".")
    execute = h.execute
    traces = []

    def capture(*args, **kwargs):
        output = execute(*args, **kwargs)
        traces.append(sha(output))
        return output

    with patch.object(trial, "build", return_value=["escript", "driver.escript", lang]), \
            patch.object(h, "execute", capture):
        report = trial.evaluate(folder, lang, target, batches)
    digest, = traces
    return report, digest


def first_drafts(root, batches):
    original = json.loads(measure.SAVED.read_text())["evidence"]
    require(sha(json.dumps(batches, separators=(",", ":")).encode()) == original["cases"], "case drift")
    for path in ("runtime/dict.gleam", "runtime/flow.gleam", "bench/workflow/driver.escript"):
        require(sha((h.PROJECT / path).read_bytes()) == original["files"][path], path)
    rows = {}
    for key, (lang, tool, n) in measure.RUNS.items():
        if lang != "gleam":
            continue
        source = (HERE / tool / lang / n / "first/workflow.gleam").read_bytes()
        folder = root / key
        target = prepare(folder, lang, source, tool, manifest(tool, lang))
        compiler = stock(folder)
        policy = checked(folder, lang, "pass")
        require(target.read_bytes() == source, "source changed during build or check")
        run, _ = observe(folder, lang, target, batches)
        require(run["outcome"] == "pass" and run == original["trial"][key]["attempts"][0], key)
        rows[key] = dict(stock=compiler, sidecar=policy, sha256=run["sha256"],
                         observations=run["observations"], wrong=run["wrong"])
    require(len(rows) == 6, "incomplete Gleam cohort")
    return rows


def variants():
    source = BASE.read_text()

    def replace(old, new):
        require(source.count(old) == 1, old)
        return source.replace(old, new)

    yield "baseline", source, "pass"
    logging = replace("fn key(event) {", "fn key(event) {\n  record(event)") + "\nfn record(x) { echo x }\n"
    yield "ungranted_echo", logging, "E301"
    yield "granted_echo_in_pure_run", logging, "E201"
    yield "granted_echo_in_flow_step", logging, "E207"
    yield "panic", replace("flow.Deny(10)", "panic"), "E301"
    yield "anonymous_step", replace("initial, key, gate", "initial, fn(e) { key(e) }, gate"), "E203"
    yield "forbidden_import", source, "A002"
    yield "wrong_type", replace("score + delta", 'score + "bad"'), "T001"
    yield "authorization_bypass", replace("flow.Deny(10)", "flow.Change(#(actor, request), expected)"), "pass"


def controls(root, batches):
    rows = {}
    for key, source, expected in variants():
        row = rows[key] = {}
        tool = "dict" if key == "forbidden_import" else "flow"
        grant, command = key.startswith("granted_"), key == "granted_echo_in_flow_step"
        for lang in ("gleam", "aiv"):
            text = source
            if lang == "aiv":
                # Keep every expression identical. Only the effect declaration changes.
                signature = "pub command run(events) ! {Print}" if command else "pub pure run(events)"
                text = text.replace("pub fn run(events)", signature)
            folder = root / key / lang
            target = prepare(folder, lang, text.encode(), "flow", manifest(tool, lang, grant, command))
            if lang == "gleam":
                row["stock"] = stock(folder, "type error" if expected == "T001" else "pass")
            row["sidecar" if lang == "gleam" else lang] = checked(folder, lang, expected)
            if expected == "pass":
                result, digest = observe(folder, lang, target, batches)
                require(result["outcome"] == ("pass" if key == "baseline" else "wrong"), key)
                summary = {k: result[k] for k in ("observations", "wrong", "failed_batches", "first")}
                summary["trace_sha256"] = digest
                require(row.setdefault("oracle", summary) == summary, "different behavioral result")
    return rows


def run(root):
    batches = list(trial.cases())
    costs = {tool: {lang: len(ENC.encode_ordinary(manifest(tool, lang))) for lang in ("gleam", "aiv")}
             for tool in ("dict", "flow")}
    return dict(script=sha(Path(__file__).read_bytes()), first_drafts=first_drafts(root, batches),
                controls=controls(root, batches), manifest_tokens=costs,
                token_scope="o200k_base, full generated aiv.toml for driver and workflow. Excluded from agent prompts.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        data = run(Path(work))
    if args.check:
        require(json.loads(SAVED.read_text()) == data, "Gleam overlay results changed")
        print("Verified six unchanged Gleam submissions and nine paired policy controls.")
    else:
        print(json.dumps(data, indent=2, sort_keys=True))

# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Verify nominal contracts and replay six saved one-shot edits. No model calls."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
from briefs import ARMS, HERE, brief
from oracle import BAD_CALLS, PREDICTION, cases, expected

KIT = HERE.parents[1] / "bin/aivk"
MANIFEST = (HERE / "aiv.toml").read_text()
BASE = MANIFEST.split("\n[inputs]")[0]
PARAMS = tomllib.loads(MANIFEST)["inputs"]["main.assess"]
WORKER = (HERE / "worker.aivl").read_text()
DOMAIN = (HERE / "domain.aivl").read_text()
CALL = "assess(reading, baseline, limits)"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def verify_inputs():
    for line in (HERE / "frozen.txt").read_text().splitlines():
        sha, name = line.split("  ")
        if digest((HERE / name).read_bytes()) != sha:
            raise ValueError(f"Trial input changed: {name}")
    if len({(HERE / f"{arm}.aivl").read_bytes().split(b"\n", 1)[1] for arm in ARMS}) != 1:
        raise ValueError("Initial implementations differ")


def capture(root):
    # Check every brief and destination before writing any answer.
    copies = {}
    for arm in ARMS:
        for i in "123":
            folder = root / (arm + i)
            if (folder / "brief").read_bytes() != brief(arm).encode():
                raise ValueError(f"Brief mismatch in {folder.name}")
            for name in ("answer", "predictions"):
                data = (folder / name).read_bytes()
                dest = HERE / folder.name / f"{name}.txt"
                if dest.exists() and dest.read_bytes() != data:
                    raise ValueError(f"Existing submission differs in {folder.name}")
                copies[dest] = data
    for dest, data in copies.items():
        dest.parent.mkdir(exist_ok=True)
        dest.write_bytes(data)


def invoke(root, *args, data=b""):
    return subprocess.run([KIT, *args], input=data, capture_output=True, timeout=60, cwd=root,
                          env={**os.environ, "ERL_FLAGS": "+S 1:1 +A 1", "ERL_CRASH_DUMP": os.devnull})


def install(root, source, worker=WORKER, manifest=MANIFEST):
    (root / "src").mkdir(exist_ok=True)
    (root / "aiv.toml").write_text(manifest)
    (root / "src/domain.aivl").write_text(DOMAIN)
    (root / "src/main.aivl").write_text(worker + source)


def signature(root, name="main.assess"):
    result = invoke(root, "describe", name, "--json")
    result.check_returncode()
    info = json.loads(result.stdout)["inferred"]
    return {k: info[k] for k in ("params", "returns", "public", "effects")}


def controls(arm, original):
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        install(root, original, manifest=BASE)
        bare = invoke(root, "check", "--json")
        if (bare.returncode == 0) != (arm == "explicit"):
            raise ValueError(f"Unexpected no-contract control for {arm}")
        report = {"without_contract": json.loads(bare.stderr)["code"] if bare.returncode else "ok"}
        install(root, original)
        if signature(root) != dict(params=PARAMS, returns="String", public=True, effects=[]):
            raise ValueError("Unexpected baseline signature")
        out = invoke(root, "run", data=json.dumps(PREDICTION).encode() + b"\n")
        out.check_returncode()
        if json.loads(out.stdout) != {"result": "hold"}:
            raise ValueError("Wrong baseline prediction target")
        for defect, call in BAD_CALLS.items():
            install(root, original, worker=WORKER.replace(CALL, call))
            if defect == "impostor":
                (root / "src/domain.aivl").write_text(
                    DOMAIN + "pub type Copy { Copy(value: Int, tick: Int, trusted: Bool) }\n")
            probe = invoke(root, "check", "--json")
            if not probe.returncode:
                raise ValueError(f"{arm} accepted {defect}")
            error = json.loads(probe.stderr)
            if (error["code"], error["file"], error["line"]) != ("T001", "src/main.aivl", 5):
                raise ValueError(f"{arm} unexpected {defect} diagnostic: {error}")
            report[defect] = error["code"]
        return report


def evaluate(source, header, wire, answers, helper=""):
    # Keep comparison evidence separate from the original one-shot scores.
    result = dict(header=source.partition("\n")[0] == header, correct=0, delivered=False)
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        install(root, source, worker=WORKER + helper)
        check = invoke(root, "inspect", "--json")
        if check.returncode:
            error = json.loads(check.stderr)
            return dict(result, diagnostic=error["code"]), error
        effects = {"main.assess": [], "main.main": []}
        if helper:
            effects["main.abs"] = []
            if signature(root, "main.abs") != dict(params=["n:Int"], returns="Int", public=False, effects=[]):
                raise ValueError("Unexpected guard lesson helper")
        observed = json.loads(check.stdout)["effects"]
        if observed != effects:
            return dict(result, diagnostic="scope"), observed
        interface = signature(root)
        if interface != dict(params=PARAMS, returns="String", public=True, effects=[]):
            return dict(result, diagnostic="signature"), interface
        try:
            run = invoke(root, "run", data=wire)
        except subprocess.TimeoutExpired:
            return dict(result, diagnostic="timeout"), None
        lines = run.stdout.splitlines()
        for line, want in zip(lines, answers):
            try:
                result["correct"] += json.loads(line) == {"result": want}
            except ValueError:
                continue
        result.update(frames=len(lines), exit=run.returncode)
        result["delivered"] = (result["header"] and run.returncode == 0
                               and len(lines) == len(answers) == result["correct"])
        return result, (interface, digest(run.stdout))


def paired(source, header, other, wire, answers, helper=""):
    original = evaluate(source, header, wire, answers, helper)
    if original[0]["header"]:
        swapped = other + source[len(header):]
        if evaluate(swapped, other, wire, answers, helper) != original:
            raise ValueError("Changing only the header changed diagnostics, signature or output")
    return original


def replay():
    import tiktoken
    enc = tiktoken.get_encoding("o200k_base")

    def tokens(text):
        return len(enc.encode_ordinary(text))

    corpus = list(cases())
    wire = "".join(json.dumps(row, separators=(",", ":")) + "\n" for row in corpus).encode()
    answers = [expected(**row) for row in corpus]
    delta = tokens(MANIFEST) - tokens(BASE)
    report = dict(model="GPT-5.6 Luna", effort="xhigh", attempts=1, lesson=False,
                  encoding="o200k_base", cases=len(corpus), outcomes=dict(sorted(Counter(answers).items())),
                  frames_sha256=digest(wire), expected_sha256=digest(json.dumps(answers).encode()),
                  manifest_tokens=tokens(MANIFEST), base_manifest_tokens=tokens(BASE),
                  contract_delta=delta, groups={})
    helper = subprocess.check_output([KIT, "teach", "--conditions=guard"], text=True)
    post = dict(header_pairs=0, helper=helper, helper_tokens=tokens(helper),
                missing_abs=[], recovered=[], passed_with_helper=0)
    for arm, opposite in zip(ARMS, reversed(ARMS)):
        original = (HERE / f"{arm}.aivl").read_text()
        header = original.partition("\n")[0]
        other = (HERE / f"{opposite}.aivl").read_text().partition("\n")[0]
        prompt = brief(arm)
        group = dict(prompt=tokens(prompt), prompt_sha256=digest(prompt.encode()),
                     header=tokens(header), controls=controls(arm, original), trials=[])
        for i in "123":
            folder = HERE / (arm + i)
            prediction = (folder / "predictions.txt").read_bytes()
            source = (folder / "answer.txt").read_bytes()
            try:
                predicted = json.loads(prediction) == "hold"
            except ValueError:
                predicted = False
            total = tokens(prompt) + tokens(prediction.decode()) + tokens(source.decode())
            trial, evidence = paired(source.decode(), header, other, wire, answers)
            post["header_pairs"] += trial["header"]
            supplied = paired(source.decode(), header, other, wire, answers, helper)
            post["passed_with_helper"] += supplied[0]["delivered"]
            if trial.get("diagnostic") == "T001" and "`abs`" in evidence["message"]:
                post["missing_abs"].append(folder.name)
                if supplied[0]["delivered"]:
                    post["recovered"].append(folder.name)
            elif trial["delivered"] and (trial, evidence) != supplied:
                raise ValueError(f"Unexpected helper effect on {folder.name}")
            trial.update(predicted=predicted, answer=tokens(source.decode()), visible=total,
                         with_manifest=total + tokens(MANIFEST), with_contract_delta=total + delta,
                         answer_sha256=digest(source), prediction_sha256=digest(prediction))
            group["trials"].append(trial)
        trials = group["trials"]
        group["passed"] = sum(row["delivered"] for row in trials)
        group["predicted"] = sum(row["predicted"] for row in trials)
        group["median"] = {k: median(row[k] for row in trials)
                           for k in ("answer", "visible", "with_manifest", "with_contract_delta")}
        report["groups"][arm] = group
    report["post_hoc"] = post
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--import-answers", type=Path)
    args = parser.parse_args()
    verify_inputs()
    if args.import_answers:
        capture(args.import_answers)
        print("Copied six prediction and source pairs after checking brief bytes.")
    else:
        text = json.dumps(replay(), indent=2) + "\n"
        if args.check:
            if text != (HERE / "results.json").read_text():
                raise SystemExit("Input trial changed")
            print("Checked six saved predictions and edits, signatures and ten negative type controls.")
        else:
            print(text, end="")

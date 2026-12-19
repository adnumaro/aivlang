# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Multi-project application. Replay saved attempts without a model or network."""
import argparse
import collections
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import harness as h
from workflow.oracle import cases

ENC = tiktoken.get_encoding("o200k_base")


def signatures():
    inputs = [HERE / name for name in ("brief.md", "feedback.json", "oracle.py", "trial.py")]
    inputs.extend([HERE.parent / "harness.py", *HERE.glob("driver.*"), *HERE.glob("*.txt")])
    return {str(p.relative_to(HERE.parent)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in sorted(inputs)}


def aiv_project(d):
    (d / "aiv.toml").write_text('entry="driver"\n[modules.driver]\nexports=["main"]\n'
                                '[modules.workflow]\nexports=["run"]\n')
    (d / "src/driver.aivl").write_text("pub pure main() { Nil }\n")


def build(d, lang, submission):
    d.mkdir(exist_ok=True, parents=True)
    name = "workflow." + h.LANG[lang]
    if lang in h.BEAM:
        (d / "src").mkdir()
        shutil.copyfile(submission, d / "src" / name)
        shutil.copyfile(HERE / "driver.escript", d / "driver.escript")
        if lang == "aiv":
            aiv_project(d)
            h.execute(d, h.CLI, "build", ".")
        elif lang == "gleam":
            (d / "gleam.toml").write_text('name = "trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
            h.execute(d, "gleam", "build", "--target", "erlang")
        else:
            lib = h.execute(d, "elixir", "-e", "IO.puts(:code.lib_dir(:elixir, :ebin))")
            (d / "elixir_ebin").symlink_to(lib.decode().strip(), target_is_directory=True)
            h.execute(d, "elixirc", "-o", "ebin", "src/workflow.ex")
        return ["escript", "driver.escript", lang]
    driver = "driver." + h.LANG[lang]
    shutil.copyfile(submission, d / name)
    shutil.copyfile(HERE / driver, d / driver)
    args = {"cpp": ["clang++", "-std=c++23", "-O3", driver, "-o", "app"],
            "rust": ["rustc", "--edition=2024", "-O", driver, "-o", "app"],
            "go": ["go", "build", "-o", "app", driver, name]}
    h.execute(d, *args[lang])
    return ["./app"]


def evaluate(d, lang, file, batches):
    record = dict(tokens=len(ENC.encode_ordinary(file.read_text())),
                  sha256=hashlib.sha256(file.read_bytes()).hexdigest())
    try:
        cmd = build(d, lang, file)
    except RuntimeError as err:
        # Never count an unrelated build or toolchain failure as this recorded rejection.
        markers = ("P001", "This parenthesis cannot be understood here", "src/workflow.aivl:133:30")
        if (lang != "aiv" or file.parent.name != "first"
                or not all(marker in str(err) for marker in markers)):
            raise
        print(lang, file.parent.name, str(err)[:900], file=sys.stderr)
        return dict(record, outcome="compiler rejection", diagnostic="P001", location=markers[-1])
    data = b"".join((str(len(events))+"\n").encode() + h.encode(events) for events, _ in batches)
    (d / "inputs").write_bytes(data)
    output = h.execute(d, *cmd, data=b"" if lang in h.BEAM else data)
    actual = [list(map(int, row.split())) for row in output.splitlines()]
    if len(actual) != sum(len(events) for events, _ in batches):
        raise ValueError(f"{lang} returned an unexpected observation count")
    pos, failed = 0, []
    for index, (events, expected) in enumerate(batches):
        for k, row in enumerate(expected):
            if actual[pos] != list(row):
                failed.append(dict(batch=index, event=k, input=list(events[k]), expected=list(row), got=actual[pos]))
            pos += 1
    return dict(record, outcome="wrong" if failed else "pass", observations=pos, wrong=len(failed),
                failed_batches=len({f["batch"] for f in failed}), first=failed[0] if failed else None)


def posthoc(d, batches):
    # This feature was designed after observing the failure. Keep the original attempts intact.
    (d / "src").mkdir()
    aiv_project(d)
    target = d / "src/workflow.aivl"
    shutil.copyfile(HERE / "solutions/aiv/first/workflow.aivl", target)
    before = {p: p.read_bytes() for p in d.rglob("*") if p.is_file()}
    proposal = json.loads(h.execute(d, h.CLI, "suggest", "."))
    if before != {p: p.read_bytes() for p in d.rglob("*") if p.is_file()}:
        raise ValueError("Suggestion changed the project")
    if not proposal["ok"] or proposal["offsets"] != "utf8_bytes" or not proposal["edits"]:
        raise ValueError("Missing or unsupported proposal")
    patched = bytearray(before[target])
    for edit in proposal["edits"]:
        offset = edit["start"]
        if (edit["file"] != "src/workflow.aivl" or not 0 <= offset < len(patched)
                or (edit["from"], edit["to"]) not in (("(", "{"), (")", "}"))
                or patched[offset] != ord(edit["from"])):
            raise ValueError("Stale or unexpected edit")
        patched[offset] = ord(edit["to"])
    target.write_bytes(patched)
    replay = evaluate(d / "replay", "aiv", target, batches)
    if replay["outcome"] != "pass":
        raise ValueError("Suggested edit failed the independent cases")
    return dict(tool="aivk suggest", edits=proposal["edits"], replay=replay)


def measure(languages):
    batches = list(cases())
    feedback = json.loads((HERE / "feedback.json").read_text())
    results = {}
    for lang in languages:
        attempts = []
        for stage in ("first", "repair1", "repair2", "repair3"):
            path = HERE / "solutions" / lang / stage / ("workflow." + h.LANG[lang])
            if not path.exists():
                break
            with tempfile.TemporaryDirectory() as work:
                row = evaluate(Path(work), lang, path, batches)
                attempts.append(row)
                print(lang, stage, row["outcome"], row.get("first") or "", file=sys.stderr, flush=True)
                if row["outcome"] == "pass":
                    break
        if not attempts:
            raise ValueError(f"Missing submission for {lang}")
        messages = feedback.get(lang, {})
        if set(messages) != {f"repair{i}" for i in range(1, len(attempts))}:
            raise ValueError(f"Recorded feedback differs from attempts for {lang}")
        results[lang] = dict(attempts=attempts, total_submitted=sum(x["tokens"] for x in attempts),
                             feedback_tokens=sum(len(ENC.encode_ordinary(s)) for s in messages.values()),
                             abi_tokens=len(ENC.encode_ordinary((HERE / (lang+".txt")).read_text())))
    with tempfile.TemporaryDirectory() as work:
        extra = posthoc(Path(work), batches) if "aiv" in results else None
    return dict(signatures=signatures(), posthoc=extra,
                prompt_tokens=len(ENC.encode_ordinary((HERE/"brief.md").read_text())),
                batches=len(batches), events=sum(len(e) for e,_ in batches),
                observations=collections.Counter(str(row[0]) for _,expected in batches for row in expected),
                cases_sha256=hashlib.sha256(json.dumps(batches,separators=(",",":")).encode()).hexdigest(),
                results=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lang", choices=h.LANG)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    if args.check and args.lang:
        parser.error("--check requires all languages")
    result = measure([args.lang] if args.lang else h.LANG)
    if args.check:
        if json.loads((HERE / "results.json").read_text()) != result:
            raise SystemExit("Application replay differs from saved evidence")
        print("Matched the workflow application submissions.")
    else:
        print(json.dumps(result, indent=2, sort_keys=True))

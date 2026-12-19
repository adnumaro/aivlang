# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Score independent first drafts. Isolate tasks to avoid cross-file compile failures."""
import argparse
import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import tiktoken
import harness as h


ENC = tiktoken.get_encoding("o200k_base")


def score(lang, trial, task, directory):
    base = h.HERE / ("submissions" if trial == 1 else f"repeats/{trial}")
    file = base / lang / "first" / f"{task}.{h.LANG[lang]}"
    data = file.read_text()
    record = {"tokens": len(ENC.encode_ordinary(data)), "source": hashlib.sha256(file.read_bytes()).hexdigest()}
    # A validated counterpart satisfies the driver for the other task. It is never invoked.
    sources = {key: data if key == task else h.source(lang, "repair3", key).read_text() for key in h.TASKS}
    h.setup(directory, lang, sources)
    try:
        h.compile_app(directory, lang)
    except RuntimeError as err:
        # A compiler or environment problem must never count as a submission defect.
        text = str(err)
        if f"{task}.{h.LANG[lang]}" not in text or "parenthesis" not in text or "Syntax error" not in text:
            raise
        record.update(outcome="compile", reason="grouping")
    else:
        assessment = h.validate(directory, lang, task, False)
        record.update(assessment, outcome="wrong" if assessment["errors"] else "pass")
    return record


def evaluate(languages, indexes):
    with TemporaryDirectory() as w:
        return {lang: [{task: score(lang, i, task, Path(w)/lang/str(i)/task)
                         for task in h.TASKS} for i in indexes] for lang in languages}


if __name__ == "__main__":
    cmd = argparse.ArgumentParser(description=__doc__)
    cmd.add_argument("--check", action="store_true")
    cmd.add_argument("--lang", choices=h.LANG)
    cmd.add_argument("--trial", type=int)
    args = cmd.parse_args()
    if args.check and (args.trial or args.lang):
        cmd.error("--check replays all languages and trials")
    report = evaluate([args.lang] if args.lang else h.LANG, [args.trial] if args.trial else [1,2,3])
    if args.check:
        if report != json.loads((h.HERE / "repeats.json").read_text()):
            raise SystemExit("First-draft behavior or source has changed")
        print("First-draft results match the archived trials.")
    else:
        print(json.dumps(report, indent=2))

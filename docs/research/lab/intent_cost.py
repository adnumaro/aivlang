# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Compare publishing and intent source and context sizes with the same Aiv Kit."""
import argparse
from importlib.metadata import version
import json
from pathlib import Path
import subprocess
import tomllib

import tiktoken

ROOT = Path(__file__).resolve().parents[3]
CLI = ROOT / "bin/aivk"
MODULE = "narrative/publish"
ENCODING = tiktoken.get_encoding("o200k_base")


def tokens(data):
    # Encode each file and the original CLI output separately, including final newlines.
    return len(ENCODING.encode_ordinary(data.decode("utf-8")))


def context_tokens(project, module):
    context = subprocess.check_output([CLI, "context", module, project, "--json"])
    response = json.loads(context)
    if not response["ok"] or response["module"] != module:
        raise ValueError(f"Unexpected context for {project.name}")
    return tokens(context)


def measure(project):
    files = {path: tokens(path.read_bytes()) for path in (project / "src").rglob("*.aivl")}
    source = sum(files.values())
    manifest = tokens((project / "aiv.toml").read_bytes())
    service = files[project / "src" / f"{MODULE}.aivl"]
    modules = (path.relative_to(project / "src").with_suffix("").as_posix() for path in files)
    contexts = {module: context_tokens(project, module) for module in modules}
    context_json = contexts[MODULE]
    return {
        "source": source,
        "manifest": manifest,
        "application": source + manifest,
        "service": service,
        "context_json": context_json,
        "local_edit": service + context_json,
        "entry_context": contexts["main"],
        "all_contexts": sum(contexts.values()),
        "application_with_contexts": source + manifest + sum(contexts.values()),
    }


def compare():
    publishing = measure(ROOT / "examples/publishing")
    intent = measure(ROOT / "examples/intent")
    return {
        "aiv": subprocess.check_output([CLI, "--version"], text=True).strip(),
        "tiktoken": version("tiktoken"),
        "encoding": ENCODING.name,
        "module": MODULE,
        "tokens": {
            "publishing": publishing,
            "intent": intent,
            "intent_minus_publishing": {key: intent[key] - publishing[key] for key in publishing},
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare with intent_cost.json")
    args = parser.parse_args()
    report = compare()
    if args.check:
        recorded = Path(__file__).with_suffix(".json")
        saved = json.loads(recorded.read_text(encoding="utf-8"))
        current = "aivk " + tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
        if report["aiv"] != current or saved["aiv"] != "aivk 0.2.0-dev.2":
            raise SystemExit("Unexpected current or historical compiler version")
        if report != {**saved, "aiv": current}:
            raise SystemExit("Missing or different intent_cost.json. Run without --check to inspect.")
    print(json.dumps(report, indent=2))

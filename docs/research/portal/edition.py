"""Project inventory, verified state and Aiv release history."""
from __future__ import annotations

import hashlib
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import tomllib
from datetime import date
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
PROJECT = ROOT.parents[1]
GLEAM = ROOT / "precursor"
CORE = PROJECT / "core"
BENCH = PROJECT / "bench"
TRACK = ROOT / "tracking.json"
LOG = ROOT / "releases.json"
DEST = ROOT / "Aiv.html"
# Only include project sources. Never package an entire working directory.
LANGUAGE = {
    "src": {".rs"}, "runtime": {".txt", ".py", ".erl", ".escript", ".gleam", ".hrl"},
    "tests": {".rs", ".aivl", ".toml", ".snap", ".json"},
    "examples": {".aivl", ".toml", ".gleam", ".rs"},
    "stdlib": {".aivl", ".toml", ".rs", ".gleam", ".erl"},
}
ROOT_FILES = ("Cargo.toml", "Cargo.lock", "justfile", "build.rs")
EXCLUDE = {"build", "target", "node_modules", "__pycache__", "dist", "vendor"}


def safe_files(base, suffixes, allowed=()):
    if not base.exists():
        return
    if base.is_symlink():
        raise ValueError(f"Unexpected symlink in {base}")
    for path in sorted(base.rglob("*")):
        parts = path.relative_to(base).parts
        if any(s in EXCLUDE or s.startswith(".") for s in parts):
            continue
        if path.is_file() and (path.suffix in suffixes or path.name in allowed):
            if path.resolve() != path:
                raise ValueError(f"Symlink outside the allowed inventory: {path}")
            yield path


def language_files():
    for name in ROOT_FILES:
        p = PROJECT / name
        if p.is_file():
            yield p
    for folder, suffixes in LANGUAGE.items():
        yield from safe_files(PROJECT / folder, suffixes)
    # compiler/src/build is part of Aiv. Include the documentation,
    # snapshots, licences, test archives and fonts alongside the Rust modules.
    for p in sorted(CORE.rglob("*")):
        if "target" in p.relative_to(CORE).parts or p.name == ".DS_Store":
            continue
        if p.is_file() and (p.suffix in {
            ".rs", ".cpp", ".toml", ".md", ".snap", ".txt", ".woff2", ".html",
            ".js", ".css", ".mjs", ".mts", ".proto", ".erl", ".tar", ".gz",
        } or p.name in {".gitignore", "LICENCE", "package_exfmt", "versions", "public_key"}):
            yield p


def assets():
    yield from language_files()
    yield PROJECT / "AGENTS.md"
    yield PROJECT / ".gitignore"
    yield PROJECT / "README.md"
    yield from safe_files(BENCH, {".args", ".py", ".md", ".txt", ".json", ".go", ".rs", ".cpp",
                                 ".ex", ".gleam", ".aivl", ".escript", ".toml", ".erl", ".csv", ".jsonl"})
    yield from safe_files(PROJECT / "docs", {".md", ".py", ".js", ".css", ".toml", ".escript", ".csv", ".json", ".png"})
    yield from safe_files(ROOT / "lab/pilot", {".aivl", ".gleam"})
    yield from safe_files(HERE, {".html"})
    yield GLEAM / ".gitignore"
    yield from safe_files(GLEAM, {".rs", ".lock", ".gleam", ".txt"}, {"justfile"})


def key(path):
    return os.path.relpath(path, PROJECT).replace(os.sep, "/")


def fingerprint(body):
    return hashlib.sha256(body).hexdigest()


def snapshot():
    files = {}
    for p in assets():
        if p.resolve() != p:
            raise ValueError(f"Skipped symlink: {p}")
        files[p] = p.read_bytes()
    return files


def delta(old, new):
    return {f: ("removed" if f not in new else "added" if f not in old else "modified")
            for f in sorted(set(old) | set(new)) if old.get(f) != new.get(f)}


def atomic(dest, body):
    if dest.exists() and dest.read_bytes() == body:
        return
    with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as f:
        f.write(body)
        name = f.name
    try:
        os.chmod(name, 0o644)
        os.replace(name, dest)
    finally:
        Path(name).unlink(missing_ok=True)


def acceptance():
    for name in ("acceptance", "protocols"):
        script = ROOT / "lab" / (name + ".py")
        result = subprocess.check_output([sys.executable, str(script)], cwd=PROJECT)
        if json.loads(result) != json.loads(script.with_suffix(".json").read_bytes()):
            raise ValueError(f"{name}.py output differs from the saved evidence")


def rust_tests():
    cmd = shlex.split(os.environ.get("CARGO", "cargo")) + ["test", "--locked", "--workspace"]
    run = subprocess.run(cmd, cwd=PROJECT, stdout=subprocess.PIPE, text=True,
                         env={**os.environ, "INSTA_UPDATE": "no"})
    print(run.stdout, end="")
    run.check_returncode()
    passed = sorted(re.findall(r"^test (.+?) \.\.\. ok$", run.stdout, re.M))
    total = sum(map(int, re.findall(r"^test result: ok\. (\d+) passed", run.stdout, re.M)))
    if not total or len(passed) != total:
        raise ValueError("Could not identify the list of passing tests")
    listing = subprocess.check_output(cmd[:-1] + ["-p", "aivlang", "--", "--list"],
                                      cwd=PROJECT, text=True)
    kit = re.findall(r"^(.+): test$", listing, re.M)
    if not kit or not set(kit).issubset(passed):
        raise ValueError("Could not match the Kit tests to the workspace run")
    authored = sum(name.startswith("parse::tests::aiv_") for name in passed)
    listing = subprocess.check_output(cmd[:-1] + ["-p", "aiv-transition", "--", "--list"],
                                      cwd=PROJECT, text=True)
    transitions = re.findall(r"^(.+): test$", listing, re.M)
    if not transitions or not set(transitions).issubset(passed):
        raise ValueError("Could not match transition tests to the workspace run")
    counts = dict(kit=len(kit), parser=authored, transitions=len(transitions),
                  inherited=total-len(kit)-authored-len(transitions))
    return passed, counts


class Edition:
    def __init__(self):
        self.files = snapshot()
        self.version = tomllib.loads(self.files[PROJECT / "Cargo.toml"].decode())["workspace"]["package"]["version"]
        self.track = json.loads(self.files[TRACK])
        self.log = json.loads(self.files.get(LOG, b'{"entries":[]}'))
        self.entries = self.log["entries"]
        self.manifest = {key(p): fingerprint(self.files[p]) for p in language_files()}
        self.digest = fingerprint(json.dumps(self.manifest, sort_keys=True).encode())
        self.chapters = {key(p): fingerprint(b) for p,b in self.files.items()
                         if p.suffix == ".md" and p != PROJECT / "AGENTS.md"
                         and not p.is_relative_to(ROOT / "lab") and not p.is_relative_to(CORE)
                         and not p.is_relative_to(BENCH) and p.is_relative_to(PROJECT)}
        self.drift = delta(self.log.get("files", {}), self.manifest)
        self.warnings = []
        if self.track["version"] != self.version:
            self.warnings.append("Project status and Cargo.toml disagree on the current version.")
        if self.drift:
            self.warnings.append("Language changes still need documentation and verification.")
        if not self.entries or self.entries[-1]["revision"] != self.digest:
            self.warnings.append("The latest test record covers a different source revision.")
        if self.entries and self.entries[-1]["version"] != self.version:
            self.warnings.append("The last entry refers to another version.")

    def record(self, summary, impact):
        if not summary or not summary.strip() or not impact or not impact.strip():
            raise ValueError("Provide SUMMARY and IMPACT to describe this change")
        if self.track["version"] != self.version:
            raise ValueError("Update tracking.json to the version being verified")
        if self.entries and not self.drift:
            raise ValueError("Language revision already recorded. Use just docs for documentation changes.")
        chapters = delta(self.log.get("chapters", {}), self.chapters)
        if self.entries and not any(f in self.chapters for f in chapters):
            raise ValueError("Update the affected chapter before recording the change. A summary alone is insufficient.")
        reviewed = {p: b for p,b in self.files.items() if p != DEST}
        acceptance()
        tests, counts = rust_tests()
        if snapshot() != reviewed:
            raise ValueError("Files changed during verification. Run the checks again.")
        self.entries.append({"id": len(self.entries)+1, "date": date.today().isoformat(),
            "version": self.version, "revision": self.digest, "summary": summary.strip(),
            "impact": impact.strip(), "next": self.track["next"], "changes": self.drift,
            "chapters": list(chapters), "tests": tests, "test_counts": counts,
            "test_command": "INSTA_UPDATE=no cargo test --locked --workspace", "acceptance": "Matches lab/acceptance.json and lab/protocols.json"})
        self.log.update(files=self.manifest, chapters=self.chapters)
        self.files[LOG] = (json.dumps(self.log, ensure_ascii=False, indent=2)+"\n").encode()
        self.drift = {}
        self.warnings = []

    def info(self, pages):
        last = self.entries[-1] if self.entries else {}
        return {"document":"Aiv · Product and language source of truth",
            "reading":"Start with just brief, then open the affected chapter. External data and proposals do not change the approved policy.",
            "source_version":self.version, "revision":self.digest,
            "pending_review":self.warnings, "pending_files":self.drift,
            "last_check":{k:last.get(k) for k in ("id","date","version","revision","summary","impact")},
            "tests_passed_at_revision":len(last.get("tests",[])),
            "test_counts":last.get("test_counts"),
            "project_status":self.track,
            "chapters":{key:label for key,label,*_ in pages},
            "maintenance":"Update affected contracts and evidence. Keep the research archive historical. Finish with just docs-check."}

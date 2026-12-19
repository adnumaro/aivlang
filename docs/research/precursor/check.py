"""Compare the checker with Gleam and run test cases in temporary copies."""
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def run(cwd, *args, failure=None):
    command = [str(arg) for arg in args]
    result = subprocess.run(command, cwd=cwd, text=True, capture_output=True,
                            timeout=1200 if command[0] == "cargo" else 60)
    log = result.stdout + result.stderr
    if failure is None:
        ok = result.returncode == 0
    else:
        ok = result.returncode != 0 and failure.lower() in log.lower()
    if not ok:
        raise RuntimeError(f"{' '.join(command)} · expected {failure or 'success'}\n{log}")
    return log


def build_checker():
    artifacts = run(ROOT, "cargo", "build", "--locked", "--manifest-path",
                    "checker/Cargo.toml", "--message-format=json")
    return next(Path(rec["executable"]) for rec in map(json.loads, artifacts.splitlines())
                if rec.get("executable") and rec["target"]["name"] == "architecture-checker")


def demo():
    directory = tempfile.TemporaryDirectory()
    app = Path(directory.name)
    for name in ("architecture.toml", "gleam.toml", "manifest.toml"):
        shutil.copyfile(ROOT / name, app / name)
    shutil.copytree(ROOT / "src", app / "src")
    return directory


def replace(path, before, after):
    original = path.read_text()
    if original.count(before) != 1:
        raise ValueError(f"Expected exactly one occurrence of {before} in {path}")
    path.write_text(original.replace(before, after))


def main():
    checker = build_checker()
    print(run(ROOT, "gleam", "--version").strip())
    with demo() as tmp:
        print(run(tmp, checker).strip())
        run(tmp, "gleam", "build", "--warnings-as-errors")
        run(tmp, "gleam", "run")
        print("OK · Publication and 9 additional checks on BEAM")

    # Gleam accepts these changes. The architecture checker must reject them.
    arch_cases = [
        ("New module", "bypass.gleam", "pub fn bypass() { Nil }", "A001"),
        ("Store access from web", "web.gleam",
         "import narrative/store as db\npub fn direct() { db.prepare }", "A002"),
        ("Project access from the domain", "narrative/chapter.gleam",
         "import projects/access.{editor}\npub fn fake() { editor() }", "A002"),
        ("Native function in web", "web.gleam",
         '@external(erlang, "erlang", "abs")\npub fn absolute(n: Int) -> Int', "A003"),
        ("Extra Erlang file", "helper.erl",
         "-module(helper).\n-export([ok/0]).\nok() -> ok.", "A004"),
    ]
    for name, file, extra, code in arch_cases:
        with demo() as tmp:
            src = Path(tmp, "src", file)
            src.write_text(extra + "\n" + (src.read_text() if src.exists() else ""))
            run(tmp, "gleam", "build", "--warnings-as-errors")
            log = run(tmp, checker, failure=code)
            print(f"OK · {name} · Accepted by Gleam · {log.strip()}")

    # These cases use allowed dependencies but fail Gleam's type checks.
    type_cases = [
        ("Project ID used as chapter ID", "storyarn.gleam",
         "web.post(db, editor, id, v7)", "web.post(db, editor, project, v7)", "type mismatch"),
        ("Publish a draft", "storyarn.gleam", "let db =",
         "let _ = chapter.publish(chapter.draft(project, id, v7))\n  let db =", "type mismatch"),
        ("Forge a permit", "storyarn.gleam", "let db =",
         "let _ = store.Permit(editor, reviewed)\n  let db =", "Use of private value"),
        ("Omit a failure case", "narrative/publish.gleam",
         "    Error(reason) -> Error(reason)\n    Ok(permit)", "    Ok(permit)", "exhaustive"),
    ]
    for name, file, before, after, error in type_cases:
        with demo() as tmp:
            replace(Path(tmp, "src", file), before, after)
            run(tmp, checker)
            log = run(tmp, "gleam", "build", failure=error)
            print(f"OK · {name} · {next(line for line in log.splitlines() if 'error:' in line)}")

    # A well-typed business logic error passes both checks and fails the v6 test.
    with demo() as tmp:
        replace(Path(tmp, "src/narrative/store.gleam"),
                "chapter.revision(current) == revision",
                "chapter.revision(current) == revision || revision == ids.Revision(6)")
        run(tmp, checker)
        run(tmp, "gleam", "build", "--warnings-as-errors")
        # The VM includes the failed assertion's line number in the stack trace.
        source = Path(tmp, "src/storyarn.gleam").read_text().splitlines()
        line = next(i for i, text in enumerate(source, 1)
                    if "Error(store.StaleRevision) = web.post" in text)
        run(tmp, "gleam", "run", failure=f"src/storyarn.gleam:{line}")
        print("OK · Incorrectly accepting v6 compiles and fails the runtime test")


if __name__ == "__main__":
    main()

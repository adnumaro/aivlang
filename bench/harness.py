"""Build the submitted sources offline with equivalent drivers. Only run reviewed code."""
import os
from pathlib import Path
import shutil
import subprocess
import time

import oracle

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent
CLI = str(PROJECT / "bin/aivk")
LANG = dict(aiv="aivl", gleam="gleam", elixir="ex", rust="rs", go="go", cpp="cpp")
BEAM = ("aiv", "gleam", "elixir")
TASKS = ("fee", "ledger")
STAGES = ("first", "repair1", "repair2", "repair3", "change", "change1", "change2", "change3")


def execute(directory, *args, data=b"", timeout=120):
    run = subprocess.run(args, cwd=directory, input=data, capture_output=True, timeout=timeout,
                         env={**os.environ, "GOTOOLCHAIN": "local", "GOPROXY": "off", "NO_COLOR": "1"})
    if run.returncode:
        raise RuntimeError(f"{args[0]} exited {run.returncode}\n" +
                           (run.stderr + run.stdout)[:2000].decode(errors="replace").replace(str(directory), "."))
    return run.stdout


def source(lang, index, task):
    path = HERE / "submissions" / lang
    for folder in reversed(STAGES[:STAGES.index(index)+1]):
        file = path / folder / f"{task}.{LANG[lang]}"
        if file.is_file():
            return file
    raise FileNotFoundError((lang, index, task))


def setup(directory, lang, files):
    directory.mkdir(parents=True, exist_ok=True)
    src = directory
    if lang in BEAM:
        src = directory / "src"
        src.mkdir(exist_ok=True)
        shutil.copyfile(HERE / "drivers/beam.escript", directory / "beam.escript")
    else:
        file = "native." + LANG[lang]
        shutil.copyfile(HERE / "drivers" / file, directory / file)
    for task, text in files.items():
        (src / f"{task}.{LANG[lang]}").write_text(text)
    if lang == "aiv":
        (directory / "aiv.toml").write_text('entry = "driver"\n[modules.driver]\nexports = ["main"]\n'
             '[modules.fee]\nexports = ["fee"]\n[modules.ledger]\nexports = ["step"]\n')
        (src / "driver.aivl").write_text("pub pure main() { Nil }\n")
    if lang == "gleam":
        (directory / "gleam.toml").write_text('name = "trial"\nversion = "1.0.0"\ntarget = "erlang"\n')
    if lang == "elixir":
        # escript starts without the Elixir standard library on its code path.
        lib = execute(directory, "elixir", "-e", "IO.puts(:code.lib_dir(:elixir, :ebin))")
        (directory / "elixir_ebin").symlink_to(lib.decode().strip(), target_is_directory=True)


def compile_app(directory, lang):
    commands = {
        "aiv": [CLI, "build", "."],
        "gleam": ["gleam", "build", "--target", "erlang"],
        "elixir": ["elixirc", "-o", "ebin", "src/fee.ex", "src/ledger.ex"],
        "rust": ["rustc", "--edition=2024", "-O", "native.rs", "-o", "trial"],
        "cpp": ["clang++", "-std=c++23", "-O3", "-pthread", "native.cpp", "-o", "trial"],
        "go": ["go", "build", "-o", "trial", "native.go", "ledger.go", "fee.go"]
    }
    started = time.monotonic_ns()
    execute(directory, *commands[lang])
    return time.monotonic_ns() - started


def run(d, lang, task, data, count=0, workers=1, samples=0):
    args = ["escript", "beam.escript", lang] if lang in BEAM else ["./trial"]
    result = execute(d, *args, task, str(count), str(workers), str(samples), data=data)
    return [tuple(map(int, row.split())) for row in result.splitlines()]


def encode(rows):
    return "".join(" ".join(map(str, row)) + "\n" for row in rows).encode()


def answer(task, row, extended):
    if task == "fee":
        return (oracle.fee(*row),)
    return oracle.step(row[:8], *row[8:], extended=extended)


def validate(d, lang, task, extended):
    rows = oracle.cases(extended)[task]
    outputs = run(d, lang, task, encode(rows))
    if len(outputs) != len(rows):
        raise ValueError(f"{task}: {len(outputs)} responses to {len(rows)} inputs")
    wrong = []
    for row, output in zip(rows, outputs):
        expected = answer(task, row, extended)
        if output != expected:
            wrong.append(dict(input=list(row), expected=list(expected), actual=list(output)))
    return dict(cases=len(rows), errors=len(wrong), first=wrong[0] if wrong else None)


def attempt(directory, lang, index):
    files = {task: source(lang, index, task).read_text() for task in TASKS}
    setup(directory, lang, files)
    build = compile_app(directory, lang)
    return {task: validate(directory, lang, task, index.startswith("change")) for task in TASKS}, build


if __name__ == "__main__":
    import sys
    from tempfile import TemporaryDirectory
    for language in sys.argv[2:]:
        with TemporaryDirectory() as work:
            try:
                print(language, attempt(Path(work), language, sys.argv[1]), flush=True)
            except Exception as error:
                print(language, str(error)[:1100], flush=True)

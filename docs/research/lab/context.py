"""Synthetic probes of the existing binary. Leaves the application unchanged."""
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from importlib.metadata import version

import tiktoken

ROOT = Path(__file__).resolve().parents[3]
CLI = Path(os.environ.get("AIVK", ROOT / "bin/aivk")).resolve()
ENC = tiktoken.get_encoding("o200k_base")
N = 21


def tokens(s):
    return len(ENC.encode(s))


def run(*args):
    return subprocess.check_output([CLI, *args], text=True)


def bench(*args):
    # Independent calls include startup and reading the output.
    for _ in range(3):
        run(*args)
    measures = []
    for _ in range(N):
        start = time.perf_counter_ns()
        run(*args)
        measures.append(round((time.perf_counter_ns() - start) / 1e6, 3))
    return {"median_ms": statistics.median(measures),
            "p95_ms": sorted(measures)[math.ceil(0.95 * N) - 1],
            "samples_ms": measures}


def probe(size, allowed):
    with tempfile.TemporaryDirectory() as app:
        root = Path(app)
        (root / "src/work").mkdir(parents=True)
        names = [f"work/unit_{i}" for i in range(size)]
        main = "import work/unit_0\n\npub pure main() -> Int { unit_0.transform(9) }\n"
        (root / "src/main.aivl").write_text(main)
        config = ['entry = "main"', '[modules.main]', 'exports = ["main"]',
                  'imports = ' + json.dumps(names[:allowed])]
        source_tokens = tokens(main)
        for i, name in enumerate(names):
            src = f"pub pure transform(x: Int) -> Int {{ x + {i} }}\n"
            (root / f"src/{name}.aivl").write_text(src)
            source_tokens += tokens(src)
            config += [f'[modules."{name}"]', 'exports = ["transform"]']
        policy = "\n".join(config) + "\n"
        (root / "aiv.toml").write_text(policy)
        args = ["context", "main", root]
        text = run(*args)
        js = run(*args, "--json")
        exposed = json.loads(js)["available"]
        assert set(exposed) == {n + ".transform" for n in names[:allowed]}
        entry = {
            "auxiliary_modules": size, "authorized_functions": allowed,
            "source_tokens": source_tokens, "policy_tokens": tokens(policy),
            "main_tokens": tokens(main), "context_text": tokens(text),
            "context_json": tokens(js), "context_latency": bench(*args, "--json"),
            "check_latency": bench("check", root, "--json")}
        # Inject an error into a module that main never calls.
        (root / f"src/{names[-1]}.aivl").write_text(
            'pub pure transform(x: Int) -> Int { "bad" }\n')
        check = subprocess.run([CLI, *args, "--json"], capture_output=True, text=True)
        assert check.returncode == 1
        entry["unrelated_error"] = json.loads(check.stderr)["code"]
        assert entry["unrelated_error"] == "T001"
        return entry


if __name__ == "__main__":
    data = {"cli": run("--version").strip(), "tiktoken": version("tiktoken"),
            "encoding": ENC.name, "python": platform.python_version(),
            "host": [platform.system(), platform.release(), platform.machine()],
            "repetitions": N, "results": []}
    for size in (8, 64, 256, 1024):
        for allowed in (1, size):
            row = probe(size, allowed)
            data["results"].append(row)
            print(size, allowed, row["context_json"], row["context_text"],
                  row["context_latency"]["median_ms"], row["check_latency"]["median_ms"],
                  file=sys.stderr)
    print(json.dumps(data, ensure_ascii=False, indent=2))

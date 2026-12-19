"""Compile and execute unchanged call sites before and after the bundled shipment change."""
import argparse
import hashlib
import json
import statistics
import time
from pathlib import Path
from tempfile import TemporaryDirectory

import harness as h
import oracle

SIZES = (1, 32, 256)


def callers(lang, size):
    # Independent functions, grouped in batches of 8 to avoid expression-depth limits.
    # All consume the original 5-argument ledger signature.
    gl = lang in ("gleam", "aiv")
    prefix = "pub pure" if lang == "aiv" else "pub fn"
    opening = {"rust": "use crate::ledger::step;\n", "go": "package main\n",
               "cpp": "#include <array>\n#include <cstdint>\n"
                      "std::array<int64_t,9> step(std::array<int64_t,8>,int64_t,int64_t,int64_t,int64_t);\n",
               "elixir": "defmodule Fee do\n"}
    source = ["import ledger\n" if gl else opening[lang]]
    entry = {
        "rust": "pub fn fee(x:i64, _y:i64, _z:i64)->i64 {",
        "go": "func fee(x,y,z int64) int64 { return ",
        "cpp": "int64_t fee(int64_t x,int64_t,int64_t){return ",
        "elixir": "def fee(x,_y,_z), do: ",
    }
    for i in range(size):
        args = f"{i+1}, 0, 1, x"
        state = f"{i+5}, 0, 0, 0, 0, 0, 0, 0"
        expressions = {
            "rust": f"fn c{i}(x:i64)->i64 {{let r=step([{state}], {args});r[0]+3*r[1]+r[5]+r[8]}}",
            "go": f"func c{i}(x int64) int64 {{r:=step([8]int64{{{state}}}, {args});return r[0]+3*r[1]+r[5]+r[8]}}",
            "cpp": f"int64_t c{i}(int64_t x){{auto r=step({{{state}}}, {args});return r[0]+3*r[1]+r[5]+r[8];}}",
            "elixir": f"defp c{i}(x) do\nr=Ledger.step({{{state}}}, {args})\nelem(r,0)+3*elem(r,1)+elem(r,5)+elem(r,8)\nend",
        }
        source.append((f"fn c{i}(x: Int) {{ let r = ledger.step(#({state}), {args})\n"
                       "r.0 + 3 * r.1 + r.5 + r.8 }") if gl else expressions[lang])
    batches = []
    end = "" if lang == "elixir" else "; }" if lang == "cpp" else " }"
    for j in range(0, size, 8):
        body = " + ".join(f"c{k}(x)" for k in range(j, min(size, j+8)))
        start = {"rust": f"fn b{j}(x:i64)->i64 {{", "go": f"func b{j}(x int64) int64 {{ return ",
                 "cpp": f"int64_t b{j}(int64_t x){{return ", "elixir": f"defp b{j}(x), do: "}
        source.append((f"fn b{j}(x: Int) {{ " if gl else start[lang]) + body + end)
        batches.append(f"b{j}(x)")
    source.append((prefix + " fee(x: Int, _y: Int, _z: Int) -> Int { " if gl else entry[lang])
                  + " + ".join(batches) + end)
    if lang == "elixir":
        source.append("end")
    return "\n".join(source) + "\n"


def run_once(d, lang, size, stage):
    text = callers(lang, size)
    h.setup(d, lang, {"fee": text, "ledger": h.source(lang, stage, "ledger").read_text()})
    if lang == "aiv":
        cfg = d / "aiv.toml"
        cfg.write_text(cfg.read_text().replace("[modules.fee]", '[modules.fee]\nimports = ["ledger"]'))
    elapsed = h.compile_app(d, lang)
    qty = (1, 4, 9, 73, 1000)
    actual = h.run(d, lang, "fee", h.encode((q, 1, 0) for q in qty))
    if len(actual) != len(qty):
        raise ValueError("Missing or extra responses")
    for q, got in zip(qty, actual):
        expected = 0
        for i in range(size):
            r = oracle.step((i + 5,) + (0,)*7, i+1, 0, 1, q)
            expected += r[0]+3*r[1]+r[5]+r[8]
        if got != (expected,):
            raise ValueError((lang, size, q, got, expected))
    return elapsed, hashlib.sha256(text.encode()).hexdigest()


def module_scale(d, n):
    # Independently increase the number of unrelated checked Aiv modules.
    h.setup(d, "aiv", {"fee": h.source("aiv", "change", "fee").read_text(),
                       "ledger": h.source("aiv", "change", "ledger").read_text()})
    with (d / "aiv.toml").open("a") as manifest:
        for i in range(n):
            (d / f"src/other_{i}.aivl").write_text(f"pub pure offset(i: Int) {{ i + {i} }}\n")
            manifest.write(f'[modules.other_{i}]\nexports = ["offset"]\n')
    times = []
    for _ in range(5):
        start = time.monotonic_ns()
        context = h.execute(d, h.CLI, "context", "ledger", ".", "--json")
        times.append(time.monotonic_ns()-start)
    return dict(extra_modules=n, context_bytes=len(context),
                context_hash=hashlib.sha256(context).hexdigest(),
                raw_ns=times, median_ns=statistics.median(times))


def measure(root):
    results = {}
    for lang in h.LANG:
        stats = []
        for n in SIZES:
            base, change = [run_once(root/lang/str(n)/stage, lang, n, stage)
                            for stage in ("repair3", "change")]
            if base[1] != change[1]:
                raise ValueError("Caller drift")
            stats.append(dict(callers=n, base_ns=base[0], extended_ns=change[0],
                              changed_callers=0, caller_hash=base[1], quantities_checked=5))
        results[lang] = stats
    probe = [module_scale(root/str(n), n) for n in (0, 32, 256, 1024)]
    if len({r["context_hash"] for r in probe}) != 1:
        raise ValueError("Unrelated modules changed the ledger context")
    return {"unchanged_callers": results, "aiv_context": probe}


def audit_timings(report):
    for row in report["aiv_context"]:
        samples = row["raw_ns"]
        if (len(samples) != 5 or any(type(ns) is not int or ns <= 0 for ns in samples)
                or statistics.median(samples) != row["median_ns"]):
            raise ValueError(f"Invalid context timings at {row['extra_modules']} modules")
    for lang, rows in report["unchanged_callers"].items():
        for row in rows:
            if any(type(row[k]) is not int or row[k] <= 0 for k in ("base_ns", "extended_ns")):
                raise ValueError(f"Invalid build timings for {lang}")


def replayable(value):
    if isinstance(value, dict):
        return {k: replayable(v) for k, v in value.items() if not k.endswith("_ns")}
    if isinstance(value, list):
        return [replayable(r) for r in value]
    return value


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    with TemporaryDirectory() as work:
        data = measure(Path(work))
    audit_timings(data)
    if args.check:
        saved = json.loads((h.HERE/"scale.json").read_text())
        audit_timings(saved)
        if replayable(data) != replayable(saved):
            raise SystemExit("Caller outputs or context differ from the recorded run")
        print("Verified unchanged callers and context at all scales")
    else:
        print(json.dumps(data, indent=2))

"""Small hand-seeded counterexamples. Run from the project root after building aivk."""
import argparse
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

import harness as h


SAVED = h.HERE / "mutations.json"
CASES = {
    "clean": "Credit 3 to balance 10. Report 3 and return balance 13 without output.",
    "arity": "Omit the amount argument.",
    "type": "Pass the text \"3\" where a number is required.",
    "print": "Emit a debug marker from the credit helper.",
    "abort": "Fail explicitly in the credit helper.",
    "reply": "Report one unit more than the actual credit.",
    "state": "Report success but drop the balance update.",
    "threshold": "Subtract an unintended 10% fee rounded down. Only the larger witness exposes it.",
}

# Use the common ledger driver as transport only. Fields 1 and 9 are the new
# balance and the public reply. The unrelated fee entry point is never called.
FEE = {
    "aiv": "pub pure fee(_a: Int, _b: Int, _c: Int) { 0 }",
    "gleam": "pub fn fee(_a: Int, _b: Int, _c: Int) { 0 }",
    "elixir": "defmodule Fee do\n  def fee(_, _, _), do: 0\nend",
    "go": "package main\nfunc fee(_, _, _ int64) int64 { return 0 }",
    "rust": "pub fn fee(_: i64, _: i64, _: i64) -> i64 { 0 }",
    "cpp": "#include <cstdint>\nint64_t fee(int64_t, int64_t, int64_t) { return 0; }",
}

PRINT = {
    "gleam": 'echo "SEED_PRINT"',
    "elixir": ':io.put_chars("SEED_PRINT\\n")',
    "rust": 'eprintln!("SEED_PRINT");',
    "go": 'println("SEED_PRINT")',
    "cpp": 'std::cerr << "SEED_PRINT\\n";',
}

ABORT = {
    "gleam": 'panic as "SEED_ABORT"',
    "elixir": ':erlang.error(:seed_abort)',
    "rust": 'panic!("SEED_ABORT")',
    "go": 'panic("SEED_ABORT")',
    "cpp": 'std::cerr << "SEED_ABORT\\n"; std::exit(42);',
}


def ledger(lang, case):
    dialect = "gleam" if lang == "aiv" else lang
    args = {"arity": "balance", "type": 'balance, "3"'}.get(case, "balance, amount")
    reply = "amount + 1" if case == "reply" else "amount"
    expr = "balance" if case == "state" else "balance + amount"
    if case == "threshold":
        expr += " - div(amount, 10)" if lang == "elixir" else " - amount / 10"
    body = f"return {expr};" if lang in ("go", "cpp") else expr
    if case == "print":
        body = PRINT[dialect] + "\n  " + body
    if case == "abort":
        body = ABORT[dialect]
    fields = f"credit({args}), 0, 0, 0, 0, 0, 0, 0, {reply}"
    if dialect == "gleam":
        keyword = "pure" if lang == "aiv" else "fn"
        return f"""fn credit(balance: Int, amount: Int) -> Int {{
  {body}
}}
pub {keyword} step(state: #(Int, Int, Int, Int, Int, Int, Int, Int),
    _i: Int, _v: Int, _op: Int, amount: Int) {{
  let balance = state.0
  #({fields})
}}
"""
    if lang == "elixir":
        return f"""defmodule Ledger do
  defp credit(balance, amount) do
    {body}
  end
  def step(state, _, _, _, amount) do
    balance = elem(state, 0)
    {{{fields}}}
  end
end
"""
    if lang == "go":
        return f"""package main
func credit(balance, amount int64) int64 {{
  {body}
}}
func step(state [8]int64, _, _, _, amount int64) [9]int64 {{
  balance := state[0]
  return [9]int64{{{fields}}}
}}
"""
    if lang == "rust":
        return f"""fn credit(balance: i64, amount: i64) -> i64 {{
  {body}
}}
pub fn step(state: [i64; 8], _: i64, _: i64, _: i64, amount: i64) -> [i64; 9] {{
  let balance = state[0];
  [{fields}]
}}
"""
    if lang == "cpp":
        return f"""#include <cstdlib>
int64_t credit(int64_t balance, int64_t amount) {{
  {body}
}}
std::array<int64_t, 9> step(std::array<int64_t, 8> state, int64_t, int64_t, int64_t, int64_t amount) {{
  auto balance = state[0];
  return {{{fields}}};
}}
"""
    raise ValueError(lang)


def setup(work, lang, src):
    h.setup(work, lang, {"fee": FEE[lang], "ledger": src})
    if lang == "aiv":
        # Grant both capabilities to the module, so only purity limits this helper.
        with (work / "aiv.toml").open("a") as out:
            out.write('grants = ["Print", "Abort"]\n')


# Missing tools, broken drivers and unrecognized failures stop the experiment.
DIAGNOSTICS = {
    "arity": {
        "aiv": r"T001.*arity", "gleam": r"incorrect arity",
        "rust": "E0061", "go": "not enough arguments in call to credit",
        "cpp": "requires 2 arguments", "elixir": "undefined function credit/1",
    },
    "type": {
        "aiv": r"T001.*type mismatch", "gleam": "type mismatch",
        "rust": "E0308", "go": r"cannot use .*string.* as int64",
        "cpp": "no known conversion", "elixir": "incompatible types",
    },
    "abort": {"aiv": "E201.*Abort"},
    "print": {"aiv": "E201.*Print"},
}


def rejection(lang, case, message):
    pattern = DIAGNOSTICS.get(case, {}).get(lang)
    if not pattern or "ledger." not in message or not re.search(pattern, message, re.I | re.S):
        raise RuntimeError(f"Unexpected build failure ({lang}, {case}): {message}")
    code = re.search(r"\b(?:E\d{3,4}|T001)\b", message)
    return "compile" if not code else f"compile {code[0]}"


def observe(work, lang, case, amount):
    command = ["escript", "beam.escript", lang] if lang in h.BEAM else ["./trial"]
    data = h.encode([[10] + [0] * 10 + [amount]])
    run = subprocess.run(command + ["ledger", "0", "1", "0"], cwd=work, input=data,
                         capture_output=True, timeout=30)
    log = (run.stdout + run.stderr).decode(errors="replace")
    if run.returncode:
        if case == "abort" and "seed_abort" in log.lower():
            return "runtime"
        if case == "type" and lang == "elixir" and "arithmetic" in log.lower():
            return "runtime"
        raise RuntimeError(f"Unexpected runtime failure ({lang}, {case}): {log[:1500]}")
    # Gleam's built-in echo prints a location above the value.
    if lang == "gleam" and case == "print":
        log = re.sub(r"\x1b\[\d+m", "", log)
        log = re.sub(r"(?m)^src/ledger\.gleam:\d+$", "", log)
    lines = [line for line in log.splitlines() if line.strip()]
    prints = [line for line in lines if "SEED_PRINT" in line]
    rows = [line for line in lines if line not in prints]
    if len(rows) != 1 or len(rows[0].split()) != 9 or (prints and case != "print"):
        raise ValueError(f"Unexpected driver output ({lang}, {case}): {log[:1500]}")
    *state, reply = map(int, rows[0].split())
    if reply != amount:
        return "result"
    if prints:
        return "output"
    if state != [10 + amount] + [0] * 7:
        return "state"
    return "clean" if case == "clean" else "escaped"


def trial(work, lang, case):
    src = ledger(lang, case)
    setup(work, lang, src)
    try:
        h.compile_app(work, lang)
    except RuntimeError as err:
        return rejection(lang, case, str(err))
    phase = observe(work, lang, case, 3)
    if case in ("threshold", "clean"):
        witness = observe(work, lang, case, 10)
        if witness != ("state" if case == "threshold" else "clean"):
            raise ValueError(f"Unexpected witness ({lang}, {case}): {witness}")
    return phase


def overlay(work, case, native):
    if native.startswith("compile"):
        return native
    # The native Gleam binary supplies the observations if this extra check passes.
    src = ledger("gleam", case).replace("amount: Int) {", "amount: Int) ! {} {")
    setup(work, "aiv", src)
    try:
        h.execute(work, h.CLI, "check", ".")
    except RuntimeError as err:
        return rejection("aiv", case, str(err))
    return native


def measure():
    rows = {}
    with TemporaryDirectory() as temp:
        for lang in h.LANG:
            row = rows[lang] = {}
            for case in CASES:
                row[case] = trial(Path(temp) / lang / case, lang, case)
                if case == "clean" and row[case] != "clean":
                    raise ValueError(f"Invalid control for {lang}")
            print(lang, row, flush=True)
        rows["gleam+aiv"] = {
            case: overlay(Path(temp) / "overlay" / case, case, result)
            for case, result in rows["gleam"].items()
        }
    return {
        "scope": "Hand-seeded credit transitions, separate from the agent submissions. Fresh builds for each native condition.",
        "cases": CASES,
        "order": ["compile (rejections only)", "runtime", "result", "output", "state", "escaped"],
        "observations": "Only the credited amount is public. The driver also exposes the returned next state. No storage is used.",
        "witness": "Balance 10, credit 10. Recheck clean and threshold after classifying the primary input.",
        "gleam+aiv": "Native Gleam plus an Aiv check of the same ledger source with ! {} on step. Shares native runtime results.",
        "results": rows,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Compare a new run to the stored observations.")
    args = parser.parse_args()
    report = measure()
    if args.check:
        if report != json.loads(SAVED.read_text()):
            raise SystemExit("Mutation observations changed. Review the differences before refreshing.")
        print("Mutation observations match.")
    else:
        SAVED.write_text(json.dumps(report, indent=2) + "\n")

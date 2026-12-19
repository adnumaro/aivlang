"""Compare generated Aiv transitions on BEAM and both native modes with Python."""

import argparse
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

from programs import ROWS, generate

HERE = Path(__file__).resolve().parent
BIN = HERE.parents[1] / "bin"
SEED = 6901
COUNT = 96


def run(root, *args, data=""):
    result = subprocess.run(args, cwd=root, input=data, text=True, capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"{args} failed ({result.returncode})\n{result.stderr}\n{result.stdout[:400]}")
    return result.stdout


def line(row):
    return " ".join(map(str, row))


def setup(root, cases):
    src = root / "src"
    src.mkdir()
    (src / "driver.aivl").write_text("pub pure main() { Nil }\n")
    policy = 'edition=2\nentry="driver"\n[modules.driver]\nexports=["main"]\n'
    data = []
    for index, case in enumerate(cases):
        name = f"trial{index}"
        policy += case.program.manifest(name)
        (src / f"{name}.aivl").write_text(case.source)
        size = len(case.program.balances) + len(case.program.metadata)
        data.extend(line((index, size, *row)) for row in case.rows)
    (root / "aiv.toml").write_text(policy)
    return "\n".join(data) + "\n"


def build_native(root, cases):
    headers, table = [], []
    different = 0
    for index, case in enumerate(cases):
        inputs, outputs = len(case.rows[0]), len(case.answers[0])
        for ns, options in ((f"d{index}", []), (f"c{index}", ["--compact"])):
            header = run(root, BIN / "aivc", "cpp", *options, f"trial{index}.step", ".")
            (root / f"{ns}.hpp").write_text(header)
            headers.append(f'namespace {ns} {{\n#include "{ns}.hpp"\n}}\n'
                           f'static_assert({ns}::aiv_input_count == {inputs});\n'
                           f'static_assert({ns}::aiv_output_count == {outputs});')
        if (root / f"d{index}.hpp").read_bytes() != (root / f"c{index}.hpp").read_bytes():
            different += 1
        table.append(f"  {{{inputs}, {outputs}, d{index}::aiv_step, c{index}::aiv_step}},")
    (root / "cases.hpp").write_text("\n".join([
        *headers, "constexpr Program programs[] = {", *table, "};", "",
    ]))
    run(root, "clang++", "-std=c++23", "-O2", "-Wall", "-Wextra", "-Werror",
        "-fsanitize=undefined", "-fno-sanitize-recover=all", "-I.", HERE / "runner.cpp", "-o", "native")
    print(f"Default and compact headers differ for {different} of {len(cases)} programs.")


def compare(seed, cases, beam, native):
    outputs = {"BEAM": beam, "C++": native[::2], "C++ compact": native[1::2]}
    expected = len(cases) * ROWS
    for target, results in outputs.items():
        if len(results) != expected:
            raise ValueError(f"{target} returned {len(results)} rows, expected {expected}")
    totals = Counter()
    for i, case in enumerate(cases):
        totals.update(case.counts)
        for j, (row, answer) in enumerate(zip(case.rows, case.answers)):
            wanted = line(answer)
            for target, results in outputs.items():
                actual = results[i * ROWS + j]
                if wanted != actual:
                    raise ValueError(
                        f"{target} mismatch at seed {seed + i}, row {j}\n"
                        f"python3 -B bench/counterexamples/check.py --seed {seed + i} --programs 1\n"
                        f"{case.program.manifest(f'trial{i}')}\n{case.source}\n"
                        f"Input {line(row)}\nExpected {wanted}\nObserved {actual}"
                    )
    print(f"Seeds {seed}..{seed + len(cases) - 1}, {expected} rows matched on all three targets.")
    print(dict(sorted(totals.items())))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", type=int, default=SEED, help="first program seed")
    parser.add_argument("--programs", type=int, default=COUNT, help="number of consecutive seeds")
    args = parser.parse_args()
    if args.seed < 0:
        parser.error("--seed must be nonnegative")
    if args.programs < 1:
        parser.error("--programs must be positive")
    cases = [generate(args.seed + i) for i in range(args.programs)]
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        data = setup(root, cases)
        run(root, BIN / "aivk", "build", ".")
        beam = run(root, "escript", HERE / "driver.escript", data=data)
        build_native(root, cases)
        native = run(root, "./native", data=data)
        compare(args.seed, cases, beam.splitlines(), native.splitlines())


if __name__ == "__main__":
    main()

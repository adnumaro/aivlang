"""Verify the standalone executable and its row protocol on the agent's inventory example."""
from itertools import product
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
AIVC = ROOT / "bin/aivc"
EXAMPLE = ROOT / "examples/transfer"


def expected(row):
    free, held, sent, version, previous, action, qty, want = row
    if not 1 <= action <= 3 or qty <= 0:
        return (*row[:5], 10)
    if want != version:
        return (*row[:5], 11)
    from_balance = free if action == 1 else held
    if qty > from_balance:
        return (*row[:5], 12)
    take = qty if action == 1 else -qty if action == 2 else 0
    ship = qty if action == 3 else 0
    return (free - take, held + take - ship, sent + ship, version + 1, version, 0)


def verify():
    with tempfile.TemporaryDirectory() as work:
        binary = Path(work) / "inventory"
        command = [AIVC, "build", "inventory.step", EXAMPLE, "-o", binary]
        subprocess.run(command, cwd=work, check=True, timeout=30)
        original = binary.read_bytes()
        retry = subprocess.run(command, cwd=work, capture_output=True, timeout=30)
        if not retry.returncode or b"IO01" not in retry.stderr or binary.read_bytes() != original:
            raise ValueError("Overwrote executable")
        rows = list(product(range(6), range(7), [2], range(4), [19], range(6), range(-1, 6), range(4)))
        text = "".join(" ".join(map(str, row)) + "\n" for row in rows)
        p = subprocess.run([binary], text=True, input=text, capture_output=True, check=True, timeout=15)
        outputs = [tuple(map(int, x.split())) for x in p.stdout.splitlines()]
        if len(rows) != len(outputs):
            raise ValueError("Incomplete output")
        for row, actual in zip(rows, outputs):
            if expected(row) != actual:
                raise ValueError((row, expected(row), actual))
        for line, code in [
            ("4+1 16 5 16 1 4 5", "N003"), ("", "N003"),
            ("1 2 3 4 5 6 7 8 9", "N003"), ("1 2 3 4 5 6 7 8x", "N003"),
            ("9223372036854775808 0 0 0 0 1 1 0", "N003"),
            ("1 9223372036854775807 0 0 0 1 1 0", "N004"),
        ]:
            p = subprocess.run([binary], text=True, input=line+"\n", capture_output=True, timeout=10)
            if p.stdout or not p.returncode or code not in p.stderr:
                raise ValueError((line, p))
        print(f"Verified {len(rows):,} native rows, no overwrite and six bad inputs.")


if __name__ == "__main__":
    verify()

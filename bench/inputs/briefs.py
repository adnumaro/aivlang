"""Prepare the six author directories outside the project. No model calls."""
import argparse
from pathlib import Path

HERE = Path(__file__).resolve().parent
ARMS = ("explicit", "inferred")


def brief(arm):
    return ((HERE / "task.txt").read_text() + (HERE / "domain.aivl").read_text()
            + "\nExisting equation\n\n" + (HERE / f"{arm}.aivl").read_text())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    for arm in ARMS:
        for i in "123":
            folder = args.directory / (arm + i)
            folder.mkdir(parents=True, exist_ok=False)
            (folder / "brief").write_text(brief(arm))

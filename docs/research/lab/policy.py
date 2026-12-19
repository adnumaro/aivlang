"""Compare Aiv 0.1.0 permissions on two externally supplied, stable snapshots.

The caller must control the reference, this tool and the compiler. This checks
authority visible to inspect, not the meaning of operations or their arguments.
"""
import argparse
import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[3]


def names(values):
    if not isinstance(values, list) or not all(isinstance(v, str) for v in values):
        raise ValueError("Expected an array of names from inspect")
    return set(values)


def authority(compiler, project):
    result = subprocess.run(
        [compiler, "inspect", project.resolve(), "--json"],
        text=True, capture_output=True, timeout=30,
    )
    if result.returncode:
        raise ValueError(f"Cannot inspect {project}: {result.stderr.strip()}")
    report = json.loads(result.stdout)
    modules, effects = report["modules"], report["effects"]
    if (report["ok"] is not True or not isinstance(modules, dict)
            or not isinstance(effects, dict) or report["entry"] not in modules):
        raise ValueError("Invalid inspection report")

    rights = {("entry", "project", report["entry"])}
    for module, policy in modules.items():
        if not isinstance(policy, dict) or policy.keys() - {"imports", "exports", "grants", "calls"}:
            raise ValueError(f"Unsupported policy for {module}")
        rights.add(("module", "project", module))
        for field in ("imports", "exports", "grants"):
            rights.update((field, module, name) for name in names(policy[field]))

        # An absent calls list allows all imported application operations.
        # Built-ins are controlled by imports and grants instead.
        available = {
            f"{dep}.{op}" for dep in policy["imports"] if dep in modules
            for op in names(modules[dep]["exports"])
        }
        calls = names(policy["calls"]) if "calls" in policy else available
        if not calls <= available:
            raise ValueError(f"Unresolved calls for {module}")
        rights.update(("calls", module, name) for name in calls)
        for op in policy["exports"]:
            symbol = f"{module}.{op}"
            rights.update(("effects", symbol, effect) for effect in names(effects[symbol]))
    return rights


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--compiler", type=Path, default=ROOT / "bin/aivk")
    args = parser.parse_args()
    try:
        compiler = args.compiler.resolve(strict=True)
        baseline = authority(compiler, args.reference)
        added = sorted(authority(compiler, args.candidate) - baseline)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as error:
        print(json.dumps({"ok": False, "error": str(error)}))
        return 2
    print(json.dumps({"ok": not added, "added": added}))
    return 1 if added else 0


if __name__ == "__main__":
    raise SystemExit(main())

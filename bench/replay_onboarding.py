# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay the dev.5 onboarding trial with the full, checked reference cards."""
import hashlib
import json
from pathlib import Path
import sys


if __name__ == "__main__":
    # The original trial hashes every Python file inside onboarding. Keep
    # that complete inventory, the measurements and the runner unchanged.
    here = Path(__file__).resolve().parent / "onboarding"
    files = json.loads((here / "results.json").read_text())["evidence"]["files"]
    for name in ("projects.py", "trial.py"):
        if hashlib.sha256((here / name).read_bytes()).hexdigest() != files[name]:
            raise ValueError(f"Changed onboarding input {name}")

    sys.path.insert(0, str(here))
    import projects

    def reference(root, arm):
        flags = ["--gleam"] if arm == "gleam" else []
        return projects.command(root, projects.CLI, "teach", "--reference",
                                projects.TARGET, ".", *flags).stdout

    # Both the initial packet and the repair prompt use projects.card.
    projects.card = reference
    import trial
    trial.main()

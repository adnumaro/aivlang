"""Fixed program shells shared by instruction and evaluation. No answers in the shells."""
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
CLI = HERE.parents[1] / "bin/aivk"
PLAN = json.loads((HERE / "plan.json").read_text())
TARGET = "trialop.apply_event"
ARMS = [(task, arm) for task, schema in PLAN["tasks"].items() for arm in PLAN["profiles"]
        if schema["balances"] or arm not in ("rules", "outline")]


def command(root, *args, data=None, check=True):
    process = subprocess.run(args, cwd=root, input=data, text=True, capture_output=True, timeout=60)
    if check and process.returncode:
        raise RuntimeError(f"{args[0]} failed: {process.stderr[:900]}")
    return process


def setup(root, task, arm):
    schema = PLAN["tasks"][task]
    state = schema["balances"] + schema["metadata"]
    inputs = schema["inputs"]
    stock = arm == "gleam"
    transition = arm in ("rules", "outline")
    keyword = "fn" if stock else "pure"
    ext = "gleam" if stock else "aivl"
    src = root / "src"
    src.mkdir(parents=True)
    file = src / ("trialop." + ext)
    (src / ("driver." + ext)).write_text(f"pub {keyword} main() {{ Nil }}\n")
    policy = ("" if stock else "edition=2\n") + (
        'entry="driver"\n[modules.driver]\nexports=["main"]\n[modules.trialop]\nexports=["apply_event"]\n')
    if stock:
        policy += "[modules.driver.effects]\nmain=[]\n[modules.trialop.effects]\napply_event=[]\n"
        (root / "gleam.toml").write_text('name="trial"\nversion="1.0.0"\ntarget="erlang"\n')
    if transition:
        policy += f'[transitions."{TARGET}"]\n'
        policy += "".join(f"{key}={json.dumps(names)}\n" for key,names in schema.items())
        # A valid neutral placeholder for fill. The author sees no placeholder or answer.
        file.write_text(f"stop 1 if 1 == 1\nmove 0 by {inputs[0]} invalid 1 short 1\n"
                        f"0: {state[0]} -> {state[1]}\n")
    else:
        def tup(items):
            return "#(" + ", ".join(items) + ")"
        args = [n + ": Int" for n in inputs]
        result, stub = "Int", "0"
        if state:
            args.insert(0, "state: "+tup(["Int"]*len(state)))
            result, stub = tup(["Int"]*(len(state)+1)), tup(["0"]*(len(state)+1))
        file.write_text(f"pub {keyword} apply_event({', '.join(args)}) -> {result} {{ {stub} }}\n")
    (root / "aiv.toml").write_text(policy)
    return file


def card(root, arm):
    flags = ["--gleam"] if arm == "gleam" else []
    return command(root, CLI, "teach", TARGET, ".", *flags).stdout


def packet(root, task, arm):
    brief = (HERE / "tasks" / task / "brief.md").read_text().strip()
    instruction = card(root,arm)
    if arm == "bare":
        instruction = "\n".join(instruction.splitlines()[:2]) + "\nReturn only the pure function body. No imports.\n"
    if arm == "outline":
        instruction = "\n".join(instruction.splitlines()[:5]) + (
            "\nUse Aiv stop, move, numeric routes and set clauses. Supply no function wrapper.\n")
    schema = PLAN["tasks"][task]
    state = schema["balances"] + schema["metadata"]
    if state:
        brief += "\nState order is " + ", ".join(state) + ". Return those fields followed by the status."
    return brief + "\n\n" + instruction + "Keep the answer concise. No Markdown fences.\n"


if __name__ == "__main__":
    import sys
    import tempfile
    for task, arm in ARMS:
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            setup(root,task,arm)
            text = packet(root,task,arm)
            out = Path(sys.argv[1]) / task / arm
            out.mkdir(parents=True,exist_ok=True)
            (out / "task.md").write_text(text)

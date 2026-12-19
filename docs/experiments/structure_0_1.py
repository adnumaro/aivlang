"""Compare variants of examples/chapters in disposable directories."""
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess

ROOT = Path(__file__).resolve().parents[2]
SAMPLE = ROOT / "examples/chapters"
CLI = ROOT / "bin/aivk"
CHAPTER = "src/narrative/domain/chapter.aivl"
PUBLISH = "src/narrative/ops/publish.aivl"
REVIEW = "src/narrative/rules/review.aivl"
CONFIG = "aiv.toml"
EXPECTED = "Chapter published: The Threshold\nThis revision has already been published.\n"


def invoke(app, cmd, error=None):
    with TemporaryDirectory() as work:
        for path, text in app.items():
            dest = Path(work) / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_text(text, encoding="utf-8")
        args = [str(CLI), cmd, work] + (["--json"] if cmd != "run" else [])
        proc = subprocess.run(args, text=True, capture_output=True)
        if error:
            report = json.loads(proc.stderr)
            assert proc.returncode == 1 and report["code"] == error, proc
            return report
        assert proc.returncode == 0, proc
        return proc.stdout if cmd == "run" else json.loads(proc.stdout)


def measure(name, app, policy=None):
    assert invoke(app, "check")["ok"]
    assert invoke(app, "run") == EXPECTED
    try:
        import tiktoken
    except ImportError:
        print(name, "OK", len(app) - 1, "modules")
        return
    enc = tiktoken.get_encoding("o200k_base")
    # Count the written input before expanding the manifest.
    inputs = app if policy is None else {**app, CONFIG: policy}
    counts = {p: len(enc.encode(s)) for p, s in inputs.items()}
    manifest = counts.pop(CONFIG)
    print(name, "sources", sum(counts.values()), "manifest", manifest,
          "total", sum(counts.values()) + manifest)


def compare_policy(app):
    """This experiment covers only the modules and primitives in chapters."""
    entry = "main"
    uses = {
        "main": ["narrative/publish.run", "aiv/console.println"],
        "narrative/publish": ["narrative/chapter.sample", "narrative/chapter.key",
                              "narrative/chapter.title", "aiv/store.get", "aiv/store.put"],
    }
    compact = f'entry = "{entry}"\n\n[uses]\n' + "".join(
        f'"{name}" = {json.dumps(targets)}\n' for name, targets in uses.items())
    primitives = {"aiv/console.println": "Print", "aiv/store.get": "Read", "aiv/store.put": "Write"}
    # Never grant authority based on imports added by an agent.
    names = {entry} | {t.split(".")[0] for row in uses.values() for t in row if t not in primitives}
    modules = {n: dict(imports=set(), grants=set(), exports=set(), calls=set()) for n in names}
    modules[entry]["exports"].add("main")
    for source, targets in uses.items():
        for target in targets:
            dest, symbol = target.split(".")
            modules[source]["imports"].add(dest)
            if target in primitives:
                modules[source]["grants"].add(primitives[target])
            else:
                modules[source]["calls"].add(target)
                modules[dest]["exports"].add(symbol)
    expanded = f'entry = "{entry}"\n'
    for name in sorted(modules):
        expanded += f'\n[modules."{name}"]\n'
        for field, values in modules[name].items():
            expanded += f'{field} = {json.dumps(sorted(values))}\n'
    derived = {**app, CONFIG: expanded}
    baseline = invoke(app, "inspect")
    for module in baseline["modules"].values():
        # When calls is absent, Aiv 0.1 allows importable public operations.
        module.setdefault("calls", sorted(
            f"{dep}.{f}" for dep in module["imports"] if dep in baseline["modules"]
            for f in baseline["modules"][dep]["exports"]))
    assert baseline == invoke(derived, "inspect")
    measure("Derived policy", derived, compact)


def main():
    app = {str(f.relative_to(SAMPLE)): f.read_text(encoding="utf-8")
           for f in [SAMPLE / CONFIG, *(SAMPLE / "src").rglob("*.aivl")]}
    measure("Original", app)
    compare_policy(app)

    minimal = app.copy()
    minimal[CONFIG] = app[CONFIG].replace("imports = []\n", "").replace("grants = []\n", "")
    assert invoke(minimal, "inspect") == invoke(app, "inspect")
    measure("Omitting redundant empty lists", minimal)

    def layout(s):
        return s.replace("narrative/chapter", "narrative/domain/chapter").replace(
            "narrative/publish", "narrative/ops/publish")

    roles = {layout(p): layout(s) for p, s in app.items()}
    measure("Directory layout only", roles)
    fake = 'chapter.Reviewed(key: "fake", title: "Fabricated")'
    forged = roles.copy()
    forged[PUBLISH] = roles[PUBLISH].replace("chapter.sample()", fake)
    print("External use of an opaque constructor", invoke(forged, "check", "T001")["message"].splitlines()[0])

    # Passive data model. The use case builds the sample and reads its fields.
    passive = roles.copy()
    passive[CHAPTER] = roles[CHAPTER].split("\n\n//")[0] + "\n"
    passive[CONFIG] = roles[CONFIG].replace('exports = ["sample", "key", "title"]',
                                          'exports = []').replace('exports = ["run"]',
                                                                   'exports = ["run"]\ncalls = []')
    sample = 'chapter.Reviewed(key: "chapter:42:revision:7", title: "The Threshold")'
    passive[PUBLISH] = roles[PUBLISH].replace("chapter.sample()", sample).replace(
        "chapter.key(item)", "item.key").replace("chapter.title(item)", "item.title")
    # Keep all comments when measuring each variant.
    comment = roles[CHAPTER].split("\n\n")[1].splitlines()[0]
    passive[PUBLISH] = passive[PUBLISH].replace("pub command", comment + "\npub command")
    print("Opaque data without a factory", invoke(passive, "check", "T001")["message"].splitlines()[0])
    passive[CHAPTER] = passive[CHAPTER].replace("pub opaque type", "pub type")
    measure("Public data (weaker guarantee)", passive)
    forged = passive.copy()
    forged[PUBLISH] = passive[PUBLISH].replace(sample, fake)
    assert invoke(forged, "check")["ok"]
    result = invoke(forged, "run")
    assert result.startswith("Chapter published: Fabricated\n"), result
    print("Public constructor with calls = []", result.splitlines()[0])

    # Separate the record from proof of review. The factory returns a fixed sample.
    split = roles.copy()
    split[CHAPTER] = passive[CHAPTER].replace("Reviewed", "Chapter")
    split[REVIEW] = "import narrative/domain/chapter\n\n" + roles[CHAPTER].replace(
        "Reviewed(key: String, title: String)", "Reviewed(data: chapter.Chapter)").replace(
        'Reviewed(key: "chapter:42:revision:7", title: "The Threshold")',
        'Reviewed(chapter.Chapter(key: "chapter:42:revision:7", title: "The Threshold"))').replace(
        "item.key", "item.data.key").replace("item.title", "item.data.title")
    split[PUBLISH] = roles[PUBLISH].replace("narrative/domain/chapter", "narrative/rules/review").replace(
        "chapter.", "review.")
    split[CONFIG] = roles[CONFIG].replace("narrative/domain/chapter", "narrative/rules/review").replace(
        "imports = []", 'imports = ["narrative/domain/chapter"]'
    ) + '\n[modules."narrative/domain/chapter"]\nimports = []\nexports = []\ngrants = []\n'
    measure("Data and opaque proof of review", split)
    forged = split.copy()
    forged[PUBLISH] = split[PUBLISH].replace("review.sample()", "review.Reviewed(review.sample().data)")
    print("External use of opaque proof", invoke(forged, "check", "T001")["message"].splitlines()[0])

    broken = split.copy()
    broken[PUBLISH] = split[PUBLISH].replace("Ok(_) -> True", "Ok(_) -> False")
    assert invoke(broken, "check")["ok"]
    duplicate = invoke(broken, "run")
    assert duplicate == "Chapter published: The Threshold\n" * 2, duplicate
    print("Incorrect rule accepted by the type checker", duplicate.splitlines())

    wrong_key = split.copy()
    wrong_key[PUBLISH] = split[PUBLISH].replace("store.put(review.key(item),", 'store.put("membership:42",')
    assert wrong_key[PUBLISH] != split[PUBLISH]
    assert invoke(wrong_key, "check")["ok"]
    print("Key for another resource accepted under generic Write")


if __name__ == "__main__":
    main()

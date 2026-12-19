# /// script
# requires-python = ">=3.11"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Measure the accepted graph applications on identical, validated in-memory event batches."""
import argparse
import hashlib
import json
from pathlib import Path
import random
from statistics import median
import tempfile
from unittest.mock import patch

from oracle import _Batch
import trial
from trial import h
from run import metadata

HERE = Path(__file__).resolve().parent
SAVED = HERE / "speed.json"
SIZES = (100, 500, 2000)
ROUNDS, WARMUP, SAMPLES = 3, 4, 11
SEED = 198103
PROFILES = {lang: (lang, lang) for lang in h.LANG}
PROFILES.update({"aiv_on_gleam": ("aiv", "gleam"), "gleam_on_aiv": ("gleam", "aiv")})


def require(test, detail):
    if not test:
        raise ValueError(detail)


def traces():
    for n in SIZES:
        batch = _Batch()
        rng = random.Random(SEED)
        nodes = rng.sample(range(1, 10001), n - 2)
        batch.send(7, 1, 1, 1, 2, 1)
        for i, node in enumerate(nodes):
            successor = nodes[i + 1] if i + 1 < len(nodes) else 0
            batch.send(7, 2, i + 1, 2, node, rng.randint(-9999, 9999), successor)
        batch.send(7, 1, 2, 4, nodes[0])
        require(len(batch.events) == n and all(r[0] == 0 for r in batch.expected)
                and batch.expected[-1][-1] == n - 2, "path fixture")
        yield f"path_{n}", batch.pair()

        batch = _Batch()
        projects = range(1, n // 10 + 1)
        for p in projects:
            batch.send(p, 1, 1, 1, 2, 1)
        edits = {}
        for node in range(1, 7):
            for p in projects:
                event = batch.send(p, 2, node, 2, node, p - node, node + 1 if node < 6 else 0)
                if node == 1:
                    edits[p] = event
        for p in projects:
            batch.send(*edits[p])  # replay the original historical response
        for p in projects:
            batch.send(p, 2, 7, 3, 1, expected=0)  # stale delete
        for p in projects:
            batch.send(p, 1, 2, 4, 1)
        require(len(batch.events) == n and sum(r[0] == 12 for r in batch.expected) == len(projects)
                and all(r[-1] == 6 for r in batch.expected[-len(projects):]), "interleaved fixture")
        yield f"interleaved_{n}", batch.pair()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def checksum(rows):
    digest = 0
    for row in rows:
        for v in row:
            digest = (digest * 6449 + v) % 1000000007
    return digest


def accepted(root):
    results = json.loads((HERE / "results.json").read_text())["results"]
    sources = {}
    for profile, (origin, target) in PROFILES.items():
        attempts = results[origin]["attempts"]
        require(attempts[-1]["outcome"] == "pass", origin)
        stage = "first" if len(attempts) == 1 else f"repair{len(attempts)-1}"
        path = HERE / "solutions" / origin / stage / ("workflow." + h.LANG[origin])
        require(sha(path.read_bytes()) == attempts[-1]["sha256"], path)
        if origin != target:
            decl = {"aiv": "pub pure run(", "gleam": "pub fn run("}
            src = path.read_text()
            require(src.count(decl[origin]) == 1, origin)
            path = root / (profile + "." + h.LANG[target])
            path.write_text(src.replace(decl[origin], decl[target]))
        sources[profile] = path
    return sources


def schedule(batches):
    rng = random.Random(SEED)
    rounds = []
    for _ in range(ROUNDS):
        profiles = list(PROFILES)
        names = list(batches)
        rng.shuffle(profiles)
        rng.shuffle(names)
        rounds.append(dict(profiles=profiles, batches=names))
    return rounds


def evidence(sources, batches):
    files = [HERE / name for name in ("speed.py", "trial.py", "oracle.py", "../harness.py")]
    files += sorted((HERE / "speed").glob("driver.*"))
    return dict(
        rounds=schedule(batches), warmup=WARMUP, samples=SAMPLES,
        drivers={str(path.relative_to(h.HERE)): sha(path.read_bytes()) for path in files},
        sources={key: sha(path.read_bytes()) for key, path in sources.items()},
        batches={name: dict(events=len(events), checksum=checksum(expected),
                            sha256=sha(h.encode(events) + h.encode(expected)))
                 for name, (events, expected) in batches.items()},
    )


def execute(folder, profile, cmd, batches, names, count):
    payload = b"".join(f"{len(batches[name][0])} {count}\n".encode()
                       + h.encode(batches[name][0]) + h.encode(batches[name][1]) for name in names)
    if PROFILES[profile][1] in h.BEAM:
        (folder / "inputs").write_bytes(payload)
        payload = b""
    raw = h.execute(folder, *cmd, data=payload)
    rows = [tuple(map(int, row.split())) for row in raw.splitlines()]
    require(len(rows) == count * len(names), profile)
    for i, name in enumerate(names):
        digest = checksum(batches[name][1])
        runs = rows[i * count:(i + 1) * count]
        require(all(ns > 0 and result == digest for ns, result in runs), (profile, name))
        yield name, [ns for ns, _ in runs]


def stats(rounds):
    samples = [ns for times in rounds for ns in times[WARMUP:]]
    center = median(samples)
    return dict(raw_ns=rounds, median_ns=center, mad_ns=median(abs(ns - center) for ns in samples))


def audit(data, batches):
    require(set(data) == set(PROFILES), "missing profile")
    for profile, values in data.items():
        require(set(values) == set(batches), profile)
        for name, info in values.items():
            rounds = info["raw_ns"]
            require(len(rounds) == ROUNDS
                    and all(len(times) == WARMUP + SAMPLES and min(times) > 0 for times in rounds)
                    and info == stats(rounds), (profile, name))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Replay outputs and audit saved timings")
    args = parser.parse_args()
    batches = dict(traces())
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        sources = accepted(root)
        stable = evidence(sources, batches)
        if args.check:
            saved = json.loads(SAVED.read_text())
            require(saved["evidence"] == stable, "recorded inputs changed")
            audit(saved["timings"], batches)
        else:
            machine = metadata()
        # Only redirect the driver template directory. Reuse the exact trial build commands.
        with patch.object(trial, "HERE", HERE / "speed"):
            cmds = {key: trial.build(root / key, PROFILES[key][1], path)
                    for key, path in sources.items()}
        runs = {profile: {name: [] for name in batches} for profile in PROFILES}
        for plan in stable["rounds"][:1 if args.check else ROUNDS]:
            for profile in plan["profiles"]:
                for name, times in execute(root / profile, profile, cmds[profile], batches,
                                           plan["batches"], 1 if args.check else WARMUP + SAMPLES):
                    runs[profile][name].append(times)
        if args.check:
            print("Validated six application workloads on six submissions and two compiler controls.")
            return
        timings = {profile: {key: stats(rounds) for key, rounds in values.items()}
                   for profile, values in runs.items()}
        audit(timings, batches)
        print(json.dumps(dict(evidence=stable, machine=machine, timings=timings), sort_keys=True, indent=2))


if __name__ == "__main__":
    main()

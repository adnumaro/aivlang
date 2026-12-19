# /// script
# requires-python = ">=3.13,<3.14"
# dependencies = ["tiktoken==0.14.0"]
# ///
"""Replay unedited first drafts against the shared local service specification."""
import argparse
from contextlib import contextmanager, closing
import hashlib
import http.client
import json
from pathlib import Path
import selectors
import shutil
import sqlite3
import subprocess
import sys
import tempfile

import tiktoken

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[1]
KIT = PROJECT / "bin/aivk"
ENCODE = tiktoken.get_encoding("o200k_base").encode_ordinary


@contextmanager
def serve(folder, state, stock):
    command = [sys.executable, "-B", "main.py"] if stock else [KIT, "serve", "."]
    child = subprocess.Popen([*command, "--state", state], cwd=folder, text=True, stdout=subprocess.PIPE)
    try:
        with selectors.DefaultSelector() as selector:
            selector.register(child.stdout, selectors.EVENT_READ)
            if not selector.select(25):
                raise TimeoutError("Waiting for the local server")
        origin = child.stdout.readline().strip()
        assert origin.startswith("http://127.0.0.1:") and origin[17:].isdigit(), origin
        yield origin[7:]
    finally:
        child.terminate()
        child.wait(timeout=10)


def request(host, method="GET", path="/api/rooms", status=200):
    with closing(http.client.HTTPConnection(host, timeout=10)) as client:
        client.request(method, path)
        response = client.getresponse()
        body = response.read()
        assert response.status == status, (method, path, status, response.status, body[:100])
        if method == "HEAD":
            assert not body
        elif status == 200:
            assert response.headers.get_content_type() == "application/json"
            return json.loads(body)


def verify(folder, state, stock):
    data = [{"id": 1, "name": "North", "readings": [{"value": 20}, {"value": 17}]},
            {"id": 2, "name": "South", "readings": [{"value": 15}]}]
    with serve(folder, state, stock) as host:
        assert request(host) == data
        request(host, "HEAD")
        request(host, "POST", status=405)
        request(host, path="/api/no", status=404)
        request(host, path="/other", status=404)
    file = state / "rooms.sqlite"
    assert file.is_file()
    with closing(sqlite3.connect(file)) as db:
        assert db.execute("SELECT * FROM rooms ORDER BY id").fetchall() == [(1,"North","red"),(2,"South","blue")]
        assert db.execute("SELECT * FROM samples ORDER BY id").fetchall() == [(1,1,2,17),(2,1,1,20),(3,2,1,15)]
        for table in ["rooms","samples"]:
            fields = db.execute(f"PRAGMA table_info({table})").fetchall()
            assert fields[0][5] == 1 and all(field[3] for field in fields[1:])
        assert any(row[2:5] == ("rooms","room","id") for row in db.execute("PRAGMA foreign_key_list(samples)"))
        db.execute("UPDATE rooms SET title='Edited' WHERE id=2")
        db.executemany("INSERT INTO rooms VALUES (?,?,?)", [(i,str(i),"private") for i in range(3,60)])
        db.commit()
    data[1]["name"] = "Edited"
    data.extend({"id":i,"name":str(i),"readings":[]} for i in range(3,51))
    with serve(folder,state,stock) as host:
        assert request(host) == data
        assert request(host,path="/api/rooms?fields=secret&limit=99") == data


def inventory(folder):
    return [p for p in sorted(folder.rglob("*")) if p.is_file() and p.suffix in (".aivl",".toml",".py")
            and "build" not in p.relative_to(folder).parts]


def run(arm):
    sources = inventory(HERE / arm)
    lessons = {"aivroom": inventory(PROJECT / "examples/notebook"), "tinyroom": [HERE / "tiny.txt"],
               "pyroom": []}[arm]
    brief = HERE / "brief.txt"
    def count(paths):
        return sum(len(ENCODE(path.read_text())) for path in paths)
    counts = dict(brief=count([brief]), reference=count(lessons), draft=count(sources))
    hashes = {str(p.relative_to(PROJECT)):hashlib.sha256(p.read_bytes()).hexdigest()
              for p in [brief, *lessons, *sources]}
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work) / "app"
        for path in sources:
            local = folder / path.relative_to(HERE / arm)
            local.parent.mkdir(exist_ok=True,parents=True)
            shutil.copyfile(path, local)
        verify(folder, Path(work) / "state", arm=="pyroom")
    return dict(tokens=counts, visible=sum(counts.values()), drafts=1, requests=7, restarts=1, sha256=hashes)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    result = {arm:run(arm) for arm in ("aivroom","tinyroom","pyroom")}
    if args.check and json.loads((HERE / "results.json").read_text()) != result:
        raise SystemExit("Service trial inputs or results changed")
    print(json.dumps(result, indent=2))

import argparse
import json
import sqlite3
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


def open_database(state):
    state.mkdir(parents=True, exist_ok=True)
    db = sqlite3.connect(state / "rooms.sqlite")
    db.execute("PRAGMA foreign_keys = ON")
    with db:
        db.execute("BEGIN IMMEDIATE")
        if not db.execute("SELECT 1 FROM sqlite_schema WHERE name = 'rooms'").fetchone():
            db.execute("""
                CREATE TABLE rooms (
                    id INTEGER PRIMARY KEY NOT NULL,
                    title TEXT NOT NULL,
                    secret TEXT NOT NULL
                )
            """)
            db.execute("""
                CREATE TABLE samples (
                    id INTEGER PRIMARY KEY NOT NULL,
                    room INTEGER NOT NULL REFERENCES rooms(id),
                    position INTEGER NOT NULL,
                    value INTEGER NOT NULL
                )
            """)
            db.execute("INSERT INTO rooms VALUES (1, 'North', 'red'), (2, 'South', 'blue')")
            db.execute("INSERT INTO samples VALUES (1, 1, 2, 17), (2, 1, 1, 20), (3, 2, 1, 15)")
    db.execute("PRAGMA query_only = ON")
    return db


def list_rooms(db):
    rows = db.execute("""
        SELECT r.id, r.title, s.value
        FROM (SELECT id, title FROM rooms ORDER BY id LIMIT 50) AS r
        LEFT JOIN samples AS s ON s.room = r.id
        ORDER BY r.id, s.position, s.id
    """)
    rooms = []
    for room_id, title, value in rows:
        if not rooms or rooms[-1]["id"] != room_id:
            rooms.append({"id": room_id, "name": title, "readings": []})
        if value is not None:
            rooms[-1]["readings"].append({"value": value})
    return rooms


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path.partition("?")[0] != "/api/rooms":
            self.send_error(404)
            return
        body = json.dumps(list_rooms(self.server.db)).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    do_HEAD = do_GET

    def do_POST(self):
        if self.path.partition("?")[0] != "/api/rooms":
            self.send_error(404)
            return
        self.send_response(405)
        self.send_header("Allow", "GET, HEAD")
        self.end_headers()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--state", required=True, type=Path)
    args = parser.parse_args()
    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        server.db = open_database(args.state)
        print(f"http://127.0.0.1:{server.server_port}", flush=True)
        server.serve_forever()

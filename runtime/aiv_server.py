"""Start a generated public read service. Only a fixed projection and bound are exposed."""
import json
from pathlib import Path
import sys

bundle = Path(__file__).resolve().parent
sys.path[:0] = [str(bundle), str(bundle.parent)]
from aiv_infra import initialize, reads, routes

contract = routes._contract


def respond(db, root, request, plan):
    headers = {"Content-Type": "application/json", "Cache-Control": "no-store"}
    if plan["action"] == "missing":
        return 404, headers, b'{"error":"missing"}'
    endpoint = contract["public"][plan["action"]]
    _, rows = reads.query(db, endpoint["view"], limit=endpoint["limit"])
    body = json.dumps(rows, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode()
    return 200, headers, body


def run():
    state, port, workers = sys.argv[1:]
    root = Path(state)
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    initialize(root / contract["database"])
    server = routes.bind(bundle.parents[1], {"public": respond}, base="http://127.0.0.1")
    with server(root, ("127.0.0.1", int(port)), int(workers)) as http:
        http.base = f"http://127.0.0.1:{http.server_port}"
        print(http.base, flush=True)
        try:
            http.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    run()

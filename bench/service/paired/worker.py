"""Standard-library reservation worker with the same private JSON line protocol."""
import json
import sys


def decide(intent, state):
    if not isinstance(intent, dict) or not isinstance(state, dict):
        return {"reject": "invalid"}
    quantity, available = intent.get("quantity"), state.get("available")
    enabled = state.get("enabled")
    if (intent.get("action") != "reserve"
            or type(quantity) is not int or not 1 <= quantity <= 200
            or type(available) is not int or not 0 <= available <= 1_000_000
            or type(enabled) is not bool):
        return {"reject": "invalid"}
    if not enabled:
        return {"reject": "closed"}
    if quantity > available:
        return {"reject": "short"}
    return {"commit": True}


def unique(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("Duplicate key")
    return fields


def invalid_number(value):
    raise ValueError(value)


def reply(line):
    if len(line) > 1 << 20:
        return None
    try:
        request = json.loads(line.decode("utf-8"), object_pairs_hook=unique,
                             parse_constant=invalid_number)
    except (ValueError, RecursionError):
        return None
    if isinstance(request, dict) and request.keys() == {"intent", "state"}:
        return decide(request["intent"], request["state"])
    return None


if __name__ == "__main__":
    if sys.argv[1:] != ["--transaction"]:
        sys.exit(64)
    for frame in sys.stdin.buffer:
        vote = reply(frame)
        print("" if vote is None else json.dumps(vote, separators=(",", ":")), flush=True)

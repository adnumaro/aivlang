"""Independent transition model and deterministic validation and lifecycle probes."""
from copy import deepcopy
from itertools import product
from random import Random


def decide(req, changed):
    identifier = req.get("id")
    letters = "abcdefghijklmnopqrstuvwxyz"
    if (type(identifier) is not str or not 1 <= len(identifier) <= 12 or identifier[0] not in letters
            or not set(identifier).issubset(letters + "0123456789")):
        return {"error": "id"}
    batch = req.get("moves")
    if type(batch) is not list or not 1 <= len(batch) <= 8:
        return {"error": "moves"}
    for m in batch:
        if (type(m) is not dict or m.get("from") not in ("a", "b")
                or type(m.get("qty")) is not int or not 1 <= m["qty"] <= 30):
            return {"error": "moves"}
    reserve = req.get("reserve", 0) if changed else 0
    if type(reserve) is not int or not 0 <= reserve <= 20:
        return {"error": "reserve"}
    last = req["last"]
    if last and identifier == last["id"]:
        def key(items):
            return [(m["from"], m["qty"]) for m in items]
        if key(batch) != key(last["moves"]) or (changed and last.get("reserve", 0) != reserve):
            return {"error": "conflict"}
        return {"status": "replay", **{k: last[k] for k in ("rev", "a", "b")}}
    if type(req.get("expected")) is not int or req["expected"] != req["rev"]:
        return {"error": "stale"}
    values = {k: req[k] for k in ("a", "b")}
    for m in batch:
        src, qty = m["from"], m["qty"]
        dest = "b" if src == "a" else "a"
        values[src] -= qty
        values[dest] += qty
        if values[src] < 0:
            return {"error": "short"}
        if values[dest] > 100:
            return {"error": "full"}
        if values[src] < reserve:
            return {"error": "reserve_low"}
    return dict(status="commit", rev=req["rev"] + 1, **values)


def probes(changed):
    transfer = {"from": "a", "qty": 2}
    back = {"from": "b", "qty": 1}
    pair = [transfer, back]
    receipt = dict(id="x", moves=pair, a=2, b=38, rev=17)
    seed = dict(a=30, b=70, id="x", rev=7, expected=7, moves=pair, last=None)
    yield "example", seed
    odd = [None, True, False, 0, 1, [], {}, "a", "1", "λ", -1, 10000]
    for key in ["id", "moves", "expected"]:
        yield "missing", {k: v for k, v in seed.items() if k != key}
    for v in odd + ["", "a0", "a"*12, "a"*13, "x\n", "a ", "X", "0a", "aλ", "x-y", "a\0"]:
        yield "identifier", dict(seed, id=v)
        yield "precedence", dict(seed, id=v, moves=[], expected=0)
    for v in odd + [30, 31, 7, "7", [back], [back]*8, [back]*9]:
        yield "shape", dict(seed, moves=v)
        yield "shape", dict(seed, moves=[v])
        yield "revision", dict(seed, expected=v)
        for key in ["qty", "from"]:
            yield "item", dict(seed, moves=[dict(transfer, **{key: v})])
            yield "precedence", dict(seed, moves=[transfer, dict(transfer, **{key: v})],
                                     a=0, b=100, last=receipt, expected=None)
    yield "revision", dict(seed, expected=True, rev=1)
    yield "revision", dict(seed, expected=False, rev=0)
    for items, expected in product((pair, [back, transfer], [back], pair * 2, [transfer],
                                    [dict(transfer, note=True), back]), [0, "x", 7, None]):
        yield "replay", dict(seed, last=receipt, moves=items, expected=expected)
    limits = [0, 1, 2, 20, 30, 69, 70, 99, 100]
    for a, b, side, q in product(limits, limits, "ab", [1, 2, 30]):
        yield "boundary", dict(seed, a=a, b=b, moves=[{"from": side, "qty": q}])
    rng = Random(8807)
    for i in range(1200):
        batch = [{"from": rng.choice("ab"), "qty": rng.randint(1, 30)}
                 for _ in range(rng.randint(1, 8))]
        req = dict(seed, a=rng.randrange(101), b=rng.randrange(101), moves=batch, id=f"o{i}", last=receipt)
        if changed and i % 2:
            req["reserve"] = rng.randrange(21)
        yield "batch", req
    if changed:
        for reserve in odd + [20, 21, "20", 2, 19]:
            for last in [None, receipt, dict(receipt, reserve=20)]:
                req = dict(seed, reserve=reserve, last=last)
                yield "reserve", req
                yield "precedence", dict(req, expected=0)
                yield "precedence", dict(req, moves=[])
        for a, b, reserve in product(limits, limits, [1, 19, 20]):
            yield "floor", dict(seed, a=a, b=b, reserve=reserve)
        yield "reserve", dict(seed, last=dict(receipt, reserve=20))
        yield "reserve", dict(seed, last=dict(receipt, reserve=0))
    # Reconstruct the next request from only committed results. Retry and
    # conflict requests never advance the reference state.
    state = dict(a=50, b=50, rev=0, last=None)
    for i in range(200):
        batch = [{"from": rng.choice("ab"), "qty": rng.randint(1, 15)} for _ in range(2)]
        req = dict(state, id=f"k{i}", expected=state["rev"], moves=batch)
        if changed:
            req["reserve"] = i % 21
        yield "sequence", req
        result = decide(req, changed)
        if result.get("status") != "commit":
            continue
        state = {k: result[k] for k in state if k != "last"}
        state["last"] = dict(deepcopy(state), id=req["id"], moves=batch)
        if changed:
            state["last"]["reserve"] = req["reserve"]
        yield "retry", dict(req, **state)
        yield "conflict", dict(req, **state, moves=[transfer])

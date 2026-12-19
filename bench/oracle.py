"""Independent reference functions and deterministic black-box test inputs."""

from itertools import product
from random import Random


def fee(km, items, priority):
    if not (0 <= km <= 500 and 1 <= items <= 50 and priority in (0, 1)):
        return -1
    subtotal = 275 + 12 * max(0, km - 5) + 35 * max(0, items - 3)
    return min(2200, subtotal) + 150 * priority


# Source and destination indexes for operations 1 through 6.
_MOVES = ((0, 1), (1, 0), (1, 2), (2, 3), (3, 0), (0, 2))


def step(state, id, expected, op, qty, extended=False):
    state = tuple(state)
    version, last_id, last_op, last_qty = state[4:]
    if id <= 0 or expected < 0 or not 1 <= op <= (6 if extended else 5) or not 1 <= qty <= 1000:
        return state + (10,)
    if id == last_id:
        retry = (expected, op, qty) == (version - 1, last_op, last_qty)
        return state + (1 if retry else 11,)
    if id < last_id:
        return state + (12,)
    if expected != version:
        return state + (13,)
    if op == 6 and qty % 3:
        return state + (15,)
    src, dst = _MOVES[op - 1]
    balances = list(state[:4])
    if balances[src] < qty:
        return state + (14,)
    balances[src] -= qty
    balances[dst] += qty
    return (*balances, version + 1, id, op, qty, 0)


def _fees():
    rows = dict.fromkeys(product(
        (-999999, -1, 0, 1, 4, 5, 6, 7, 164, 165, 166, 167, 499, 500, 501, 999999),
        (-999999, -1, 0, 1, 2, 3, 4, 5, 49, 50, 51, 999999),
        (-999999, -1, 0, 1, 2, 999999),
    ))
    for priority in (0, 1):
        for km in range(501):
            rows[km, 3, priority] = None
        for items in range(1, 51):
            # Last distance at or below the cap, including exact ties.
            edge = 5 + (1925 - max(0, items - 3) * 35) // 12
            for km in (0, 5, 6, edge - 1, edge, edge + 1, edge + 2):
                rows[km, items, priority] = None
    rng = Random(1701)
    while len(rows) < 3000:
        rows[rng.randrange(1, 167), rng.randrange(1, 51), rng.randrange(2)] = None
    return list(rows)


def _boundaries():
    states = [(n,) + (0,) * 7 for n in (0, 1, 2, 3, 998, 999, 1000, 1001, 999999)]
    # Reachable after alternating single-unit reserves and releases.
    states.append((999999, 0, 0, 0, 999996, 999996, 2, 1))
    state = (4000,) + (0,) * 7
    # Visit a state with exactly 1000 in every balance, then vary all four.
    for op, qty in ((1, 1000), (1, 1000), (1, 1000), (3, 1000), (3, 1000),
                    (4, 1000), (2, 102), (3, 123), (4, 17), (5, 498)):
        event = (state[5] + 7, state[4], op, qty)
        yield state + event
        state = step(state, *event)[:8]
        states.append(state)
    for s in states:
        version, last = s[4:6]
        for op, (src, _) in enumerate(_MOVES, 1):
            stock = s[src]
            for n in (-1, 0, 1, 2, 3, 998, 999, 1000, 1001, stock - 1, stock, stock + 1):
                if n < 1000000:
                    yield s + (last + 1, version, op, n)

    # Combine faults to distinguish checks that return different error codes.
    v, last, op, n = state[4:]
    for request, expected, payload in product(
        (-999999, -1, 0, 1, last - 1, last, last + 1, 999999),
        (-999999, -1, 0, v - 1, v, v + 1, 999999),
        ((-999999, 1), (0, 1), (7, 1), (999999, 1), (op, -999999), (op, 0),
         (op, 1001), (op, 999999), (op, n), (op, n + 1), (1, n), (6, 2), (6, 3), (6, 1001)),
    ):
        yield state + (request, expected, *payload)


def _stream(extended):
    """Interleave feasible moves with rejected events, resubmissions and retries."""
    rng = Random(8309 + extended)
    state = (7501,) + (0,) * 7
    moves = _MOVES if extended else _MOVES[:5]
    while True:
        v, last, old_op, old_qty = state[4:]
        request = last + rng.randint(2, 7)
        choices = [op for op, (src, _) in enumerate(moves, 1)
                   if state[src] >= (3 if op == 6 else 1)]
        op = rng.choice(choices)
        unit = 3 if op == 6 else 1
        limit = min(state[moves[op - 1][0]], 1000) // unit
        qty = unit * rng.choice((1, limit, rng.randint(1, limit)))
        event = (request, v, op, qty)
        if v:
            yield state + rng.choice((
                (last, v, old_op, old_qty), (last, v - 1, old_op, old_qty + 1),
                (last - 1, v - 1, op, qty), (request, v - 1, op, qty),
                (request + 1, v + 1, op, qty), (request, v, op, 0),
            ))
        if op == 6:
            yield state + (request, v, 6, qty + 1)
        yield state + event
        result = step(state, *event, extended=extended)
        assert result[-1] == 0
        state = result[:8]
        if op == 6 or rng.randrange(3) == 0:
            yield state + event


def cases(extended=False):
    """Return unique, flattened inputs. The extended suite retains the base prefix."""
    ledger = dict.fromkeys(_boundaries())
    for bundles, target in ((False, 9000), (True, 9900)):
        if bundles and not extended:
            break
        for row in _stream(bundles):
            ledger[row] = None
            if len(ledger) >= target:
                break
    return {"fee": _fees(), "ledger": list(ledger)}


def _self_test():
    assert fee(5, 3, 0) == 275 and fee(6, 4, 1) == 472
    assert fee(145, 10, 0) == 2200 and fee(500, 50, 1) == 2350
    assert fee(501, 50, 1) == -1
    state = (100,) + (0,) * 7
    for op, qty, balances in (
        (1, 80, (20, 80, 0, 0)),
        (2, 10, (30, 70, 0, 0)),
        (3, 60, (30, 10, 60, 0)),
        (4, 25, (30, 10, 35, 25)),
        (5, 5, (35, 10, 35, 20)),
    ):
        want = balances + (op, 2 * op, op, qty)
        for extended in (False, True):
            assert step(state, 2 * op, op - 1, op, qty, extended) == want + (0,)
        state = want

    initial = (3,) + (0,) * 7
    bundle = (9, 0, 6, 3)
    shipped = (0, 0, 3, 0, 1, 9, 6, 3)
    assert step(initial, *bundle) == initial + (10,)
    assert step(initial, *bundle, True) == shipped + (0,)
    assert step(shipped, *bundle, True) == shipped + (1,)
    for event, code in (((9, -1, 6, 2), 10), ((9, 0, 6, 2), 11), ((8, 0, 6, 2), 12),
                        ((10, 0, 6, 2), 13), ((10, 1, 6, 2), 15), ((10, 1, 6, 3), 14)):
        assert step(shipped, *event, True) == shipped + (code,)

    for extended in (False, True):
        seen = set()
        for row in cases(extended)["ledger"]:
            assert len(row) == 12 and all(abs(x) < 1000000 for x in row)
            before, event = row[:8], row[8:]
            after = step(before, *event, extended=extended)
            seen.add(after[-1])
            if after[-1]:
                assert after[:8] == before
                continue
            assert min(after[:4]) >= 0 and sum(after[:4]) == sum(before[:4])
            assert after[4:8] == (before[4] + 1, event[0], event[2], event[3])
            assert step(after[:8], *event, extended=extended) == after[:8] + (1,)
        assert seen == {0, 1, 10, 11, 12, 13, 14} | ({15} if extended else set())


if __name__ == "__main__":
    _self_test()

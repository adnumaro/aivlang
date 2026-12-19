"""Independent simulator with a route table and pulse-by-pulse accounting."""
from itertools import product
from random import Random


# Pool order is solar, engine, shield, reserve.
_ROUTES = {2: (0, 1), 5: (0, 2), 7: (2, 3), 9: (3, 0)}


def _answer(row):
    state = row[:5]
    mode, pulses, boost, locked = row[5:]
    if pulses not in range(1, 9) or boost not in (0, 1) or locked not in (0, 1):
        return state + (31,)
    if locked and mode in (5, 7):
        return state + (32,)
    if mode not in _ROUTES:
        return state + (33,)
    source, target = _ROUTES[mode]
    trial = list(state)
    for _ in range(pulses):
        cost = 3 if boost else 2
        if trial[source] < cost:
            return state + (34,)
        trial[source] -= cost
        trial[target] += cost
        trial[4] += 1
    return (*trial, 0)


def cases():
    states = ((0, 0, 0, 0, 0), (2, 5, 3, 4, 1), (3, 17, 2, 1, 9),
              (16, 0, 15, 17, 91), (23, 31, 24, 25, 2000), (24, 0, 25, 23, 8))
    # Every supported route has a successful exact drain and a near miss.
    rows = {}
    for state, mode, pulses, boost, locked in product(
        states, (1, 2, 3, 5, 6, 7, 8, 9, 10), (0, 1, 2, 7, 8, 9), (0, 1), (0, 1)
    ):
        rows[state + (mode, pulses, boost, locked)] = None
    for flags in product((-1, 0, 1, 2), repeat=2):
        rows[states[1] + (5, 8) + flags] = None

    rng = Random(810379)
    while len(rows) < 3000:
        state = tuple(rng.randrange(35) for _ in range(4)) + (rng.randrange(100000),)
        mode = rng.choice(tuple(_ROUTES)) if rng.randrange(6) else rng.randint(-10, 12)
        pulses = rng.randint(1, 8) if rng.randrange(6) else rng.randint(-5, 12)
        rows[state + (mode, pulses, rng.randrange(2), rng.randrange(2))] = None

    for row in rows:
        yield row, _answer(row)


if __name__ == "__main__":
    data = dict(cases())
    assert len(data) == 3000
    assert data[(2, 5, 3, 4, 1, 2, 1, 0, 1)] == (0, 7, 3, 4, 2, 0)
    assert data[(24, 0, 25, 23, 8, 5, 8, 1, 0)] == (0, 0, 49, 23, 16, 0)
    assert data[(23, 31, 24, 25, 2000, 7, 8, 1, 0)] == (23, 31, 0, 49, 2008, 0)
    assert data[(2, 5, 3, 4, 1, 9, 2, 0, 1)] == (6, 5, 3, 0, 3, 0)
    assert data[(2, 5, 3, 4, 1, 5, 8, 2, 1)][-1] == 31
    assert data[(2, 5, 3, 4, 1, 5, 8, 1, 1)][-1] == 32
    assert data[(2, 5, 3, 4, 1, 6, 8, 1, 1)][-1] == 33
    assert data[(23, 31, 24, 25, 2000, 5, 8, 1, 0)][-1] == 34
    for before, after in data.items():
        assert sum(before[:4]) == sum(after[:4]) and min(after[:4]) >= 0
        if after[-1]:
            assert after[:5] == before[:5]
        else:
            assert after[4] == before[4] + before[6]

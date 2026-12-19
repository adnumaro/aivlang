"""Reference worker counts from the net flow of a single batch."""
from itertools import product
from random import Random


# Coordinates are idle, busy, cooling.
_DELTA = {1: (-1, 1, 0), 2: (0, -1, 1), 3: (1, 0, -1), 4: (1, -1, 0)}


def _answer(row):
    state = row[:5]
    revision = state[3]
    expected, action, count = row[5:]
    if action not in _DELTA or not 1 <= count <= 16:
        return state + (21,)
    if expected != revision:
        return state + (22,)
    if action == 1 and count % 4:
        return state + (23,)
    after = tuple(n + count * delta for n, delta in zip(state[:3], _DELTA[action]))
    if min(after) < 0:
        return state + (24,)
    return (*after, revision + 1, count, 0)


def cases():
    states = ((0, 0, 0, 0, 0), (4, 1, 16, 5, 16), (15, 16, 4, 8, 2),
              (16, 15, 1, 25, 4), (16000, 382, 3177, 120000, 7))
    rows = {}
    for state, offset, action, count in product(
        states, (-1, 0, 1), range(6), (0, 1, 3, 4, 5, 8, 15, 16, 17)
    ):
        rows[state + (state[3] + offset, action, count)] = None

    rng = Random(541129)
    while len(rows) < 3000:
        revision = rng.randrange(10000)
        expected = revision if rng.randrange(5) else rng.randint(-1, 10000)
        action = rng.choice((1, 2, 3, 4)) if rng.randrange(8) else rng.randint(-9, 9)
        count = rng.randint(1, 16) if rng.randrange(8) else rng.randint(-10, 25)
        state = (rng.randrange(25), rng.randrange(25), rng.randrange(25), revision, rng.randrange(17))
        rows[state + (expected, action, count)] = None

    for row in rows:
        yield row, _answer(row)


if __name__ == "__main__":
    data = dict(cases())
    assert len(data) == 3000
    assert data[(4, 1, 16, 5, 16, 5, 1, 4)] == (0, 5, 16, 6, 4, 0)
    assert data[(4, 1, 16, 5, 16, 5, 2, 1)] == (4, 0, 17, 6, 1, 0)
    assert data[(4, 1, 16, 5, 16, 5, 3, 16)] == (20, 1, 0, 6, 16, 0)
    assert data[(4, 1, 16, 5, 16, 5, 4, 1)] == (5, 0, 16, 6, 1, 0)
    assert data[(0, 0, 0, 0, 0, 1, 1, 17)][-1] == 21
    assert data[(0, 0, 0, 0, 0, 1, 1, 3)][-1] == 22
    assert data[(0, 0, 0, 0, 0, 0, 1, 3)][-1] == 23
    assert data[(0, 0, 0, 0, 0, 0, 1, 4)][-1] == 24
    for before, after in data.items():
        assert sum(before[:3]) == sum(after[:3]) and min(after[:3]) >= 0
        if after[-1]:
            assert after[:5] == before[:5]
        else:
            assert after[3:5] == (before[3] + 1, before[-1])

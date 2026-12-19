"""Reference radio score and edge coverage for each threshold."""
from itertools import product
from random import Random


def _answer(level, noise, age, urgent):
    if not (0 <= level <= 100 and 0 <= noise <= 20 and 0 <= age <= 60 and urgent in (0, 1)):
        return -1
    margin = level - 2 * noise
    if margin < 5 or (age > 30 and urgent == 0):
        return 0
    return min(200, 3 * margin + (7 if age <= 5 else 0)) + 15 * urgent


def cases():
    rows = dict.fromkeys(product(
        (-1, 0, 4, 5, 6, 100, 101), (-1, 0, 1, 20, 21),
        (-1, 0, 5, 6, 30, 31, 60, 61), (-1, 0, 1, 2)
    ))
    for noise, margin, age, urgent in product(
        (0, 1, 7, 19, 20), (4, 5, 6, 63, 64, 65, 66, 67, 68), (5, 6, 30, 31), (0, 1)
    ):
        rows[(margin + 2 * noise, noise, age, urgent)] = None

    # Exercise every attainable positive score before sampling other noise levels.
    for level, age, urgent in product(range(5, 101), (5, 6), (0, 1)):
        rows[(level, 0, age, urgent)] = None

    rng = Random(230039)
    while len(rows) < 3000:
        rows[(rng.randrange(101), rng.randrange(21), rng.randrange(61), rng.randrange(2))] = None
    for row in rows:
        yield row, (_answer(*row),)


if __name__ == "__main__":
    data = dict(cases())
    assert len(data) == 3000
    assert data[(4, 0, -1, 1)] == (-1,)
    assert data[(4, 0, 0, 1)] == (0,)
    assert data[(5, 0, 5, 0)] == (22,)
    assert data[(5, 0, 6, 0)] == (15,)
    assert data[(5, 0, 30, 0)] == (15,)
    assert data[(5, 0, 31, 0)] == (0,)
    assert data[(5, 0, 31, 1)] == (30,)
    assert data[(64, 0, 5, 1)] == (214,)
    assert data[(65, 0, 5, 1)] == (215,)
    assert data[(66, 0, 6, 0)] == (198,)
    assert data[(67, 0, 6, 0)] == (200,)
    assert data[(100, 0, 60, 1)] == (215,)
    assert all(-1 <= score <= 215 for (score,) in data.values())
    assert len(set(data.values())) == 136

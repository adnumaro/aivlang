"""Finite behavior oracle fixed before author sessions."""
from itertools import product

PREDICTION = dict(x=17, t=8, xt=True, y=15, b=8, yt=True, band=2, age=3)


def cases():
    yield PREDICTION
    values = (-4, -1, 0, 1, 4)
    ticks = ((-1, 0), (0, 0), (1, 0), (2, 0), (5, 2), (7, 3), (0, -3))
    for x, y, (t, b), xt, yt, band, age in product(
        values, values, ticks, (True, False), (True, False), (-1, 0, 1, 3), (-1, 0, 1, 3)
    ):
        yield dict(x=x, t=t, xt=xt, y=y, b=b, yt=yt, band=band, age=age)


def expected(x, y, t, b, xt, yt, band, age):
    if min(band, age) < 0:
        return "invalid"
    if not (xt and yt):
        return "discard" if yt else "calibrate"
    dt, delta = t - b, x - y
    if dt < 0:
        return "late"
    if not dt:
        return "conflict" if delta else "duplicate"
    if dt > age:
        return "stale"
    if abs(delta) <= band:
        return "steady"
    return "fall" if delta < 0 else "rise"


# Each mutation must be rejected before the new business logic is tested.
BAD_CALLS = {
    "swapped": "assess(baseline, reading, limits)",
    "duplicated": "assess(reading, reading, limits)",
    "impostor": "assess(domain.Copy(1, 0, True), baseline, limits)",
    "wrong_label_type": 'assess(domain.Reading("1", 0, True), baseline, limits)',
    "missing_argument": "assess(reading, baseline)",
}

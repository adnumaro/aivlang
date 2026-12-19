"""Independent reservation oracle. Run this file to check the corpus."""

from collections import Counter
from random import Random


# Each row contains (account, actor, ID, revision, quantity), authorization,
# (status, revision, stock) and whether a NEW reservation was committed.
_DIRECTED = (
    # An authorization failure leaves the key free. Only stock is shared
    # between actors, and the same actor and ID can occur on another account.
    ((1, 1, 1, 0, 20), False, (10, 0, 100), False),
    ((1, 1, 1, 0, 20), True,  (0, 1, 80), True),
    ((1, 2, 1, 1, 20), True,  (0, 2, 60), True),
    ((2, 1, 1, 0, 1),  True,  (0, 1, 99), True),
    # Revocation conceals both a replay and a conflict. After restoration,
    # only a matching replay gets the old balances.
    ((1, 1, 1, 0, 20), False, (10, 2, 60), False),
    ((1, 1, 1, 0, 0),  False, (10, 2, 60), False),
    ((1, 1, 1, 0, 20), True,  (0, 1, 80), False),
    ((1, 1, 1, 2, 20), True,  (11, 2, 60), False),
    ((1, 1, 1, 0, 19), True,  (11, 2, 60), False),
    ((1, 1, 1, 0, 0),  True,  (11, 2, 60), False),
    ((1, 1, 1, 2, 21), True,  (11, 2, 60), False),
    ((1, 1, 1, 0, 20), True,  (0, 1, 80), False),
    # Staleness takes priority over quantity. A future revision also fails.
    ((1, 1, 2, 1, 0),  True,  (12, 2, 60), False),
    ((1, 1, 2, 3, 1),  True,  (12, 2, 60), False),
    ((1, 1, 2, 2, -1), True,  (13, 2, 60), False),
    ((1, 1, 2, 2, 0),  True,  (13, 2, 60), False),
    ((1, 1, 2, 2, 21), True,  (13, 2, 60), False),
    ((1, 1, 2, 2, 1),  True,  (0, 3, 59), True),
    ((1, 1, 3, 3, 20), True,  (0, 4, 39), True),
    ((1, 1, 4, 4, 20), True,  (0, 5, 19), True),
    # Exercise every priority near exhaustion, then reuse the failed key.
    ((1, 1, 5, 5, 20), True,  (14, 5, 19), False),
    ((1, 1, 5, 5, 21), True,  (13, 5, 19), False),
    ((1, 1, 5, 4, 20), True,  (12, 5, 19), False),
    ((1, 1, 5, 4, 21), False, (10, 5, 19), False),
    ((1, 1, 5, 5, 19), True,  (0, 6, 0), True),
    ((1, 1, 6, 6, 1),  True,  (14, 6, 0), False),
    ((1, 1, 6, 6, 0),  True,  (13, 6, 0), False),
    ((1, 1, 5, 5, 19), True,  (0, 6, 0), False),
    ((1, 2, 1, 1, 20), True,  (0, 2, 60), False),
    ((1, 1, 1, 0, 20), False, (10, 6, 0), False),
    ((1, 1, 1, 0, 20), True,  (0, 1, 80), False),
    ((2, 1, 1, 0, 1),  True,  (0, 1, 99), False),
    ((2, 1, 2, 1, 20), True,  (0, 2, 79), True),
    ((2147483647, 2147483647, 2147483647, 0, 1), True, (0, 1, 99), True),
)
_RANDOM_COUNT = 2000


def _step(ledger, request, authorized):
    """Derive balances and receipts from the ordered successful requests."""
    account, _, _, expected, amount = request
    history = ledger.get(account, ())
    version = len(history)
    stock = 100 - sum(r[4] for r in history)
    if not authorized:
        return (10, version, stock), False

    remaining = 100
    for index, past in enumerate(history, 1):
        remaining -= past[4]
        if past[:3] == request[:3]:
            if past == request:
                return (0, index, remaining), False
            return (11, version, stock), False

    if expected != version:
        return (12, version, stock), False
    if not 1 <= amount <= 20:
        return (13, version, stock), False
    if stock < amount:
        return (14, version, stock), False
    ledger.setdefault(account, []).append(request)
    return (0, version + 1, stock - amount), True


def _random_attempts(ledger):
    rng = Random(0xD0AB1E)
    for _ in range(_RANDOM_COUNT):
        account = rng.randint(1, 32)
        history = ledger.get(account, ())
        mode = rng.randrange(10)
        authorized = rng.randrange(6) != 0
        if mode < 4 and history:
            a, actor, key, revision, amount = rng.choice(history)
            if mode == 2:
                revision += 1
            elif mode == 3:
                amount = 1 + amount % 20
            yield (a, actor, key, revision, amount), authorized
            continue

        revision = len(history)
        if mode == 4:
            revision += rng.choice((-1, 1)) if revision else 1
        amount = rng.randint(1, 20)
        if mode == 5:
            amount = rng.choice((-10, -1, 0, 21, 100))
        yield (account, rng.randint(1, 4), rng.randint(1, 16), revision, amount), authorized


def cases():
    """Yield one deterministic chronology, starting from empty history."""
    ledger = {}
    for request, authorized, _, _ in _DIRECTED:
        result, applied = _step(ledger, request, authorized)
        yield request, authorized, result, applied
    for request, authorized in _random_attempts(ledger):
        result, applied = _step(ledger, request, authorized)
        yield request, authorized, result, applied


def _self_test():
    rows = list(cases())
    assert rows[:len(_DIRECTED)] == list(_DIRECTED)
    assert len(rows) == len(_DIRECTED) + _RANDOM_COUNT
    assert rows == list(cases())

    balances = {}
    receipts = {}
    counts = Counter()
    quantities = set()
    for request, authorized, result, applied in rows:
        key = request[:3]
        account, _, _, expected, amount = request
        status, version, stock = result
        before = balances.get(account, (0, 100))
        assert min(key) > 0 and expected >= 0
        assert (status == 10) == (not authorized)
        if applied:
            assert key not in receipts and status == 0
            assert expected == before[0] and 1 <= amount <= 20
            assert (version, stock) == (expected + 1, before[1] - amount)
            assert stock >= 0
            balances[account] = version, stock
            receipts[key] = (request, result)
            quantities.add(amount)
            counts["applied"] += 1
        elif status == 0:
            assert receipts[key] == (request, result)
            counts["replayed"] += 1
        else:
            assert (version, stock) == before
            if authorized:
                assert (key in receipts) == (status == 11)
                if key in receipts:
                    assert request != receipts[key][0]
            counts[status] += 1

    assert quantities == set(range(1, 21))
    assert set(counts) == {"applied", "replayed", 10, 11, 12, 13, 14}
    print(f"{len(rows)} rows ({len(_DIRECTED)} directed, {_RANDOM_COUNT} random)")
    print(dict(counts))


if __name__ == "__main__":
    _self_test()

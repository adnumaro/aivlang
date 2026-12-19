"""Independent sequential interpretation of the command stream."""
from itertools import product

PREDICTION = ["pop", "push", "push", "undo", "stop", "push"]


def expected(items, original=False):
    depth = 0
    for item in items:
        if item == "stop":
            break
        if original:
            if item == "push":
                depth += 1
            if item == "pop":
                depth = max(0, depth - 1)
            continue
        if item == "reset":
            depth = 0
        if item == "push":
            depth += 1
        if item == "pop":
            depth -= 1
        if item == "pair":
            depth += 2
        if depth < 0:
            return -1
        if depth > 4:
            return -2
    return depth


def cases():
    commands = ("push", "pop", "pair", "stop", "reset", "other")
    for length in range(6):
        yield from product(commands, repeat=length)
    for skip in [None, 42, False, {}, [], "Push", "push ", "", "🚀"]:
        yield ("push", skip, "pair")
    yield ("push", "pop") * 256 + ("pair", "stop", "pop")

"""Hand-computed outcomes for edges.aivl, including unbounded BEAM answers."""

LOW = -(1 << 63)
HIGH = (1 << 63) - 1


def edge_cases():
    # item = (name, input, mathematical result, evaluated native overflow)
    def row(name, result, action=1, expected=8, count=1, state=(4, 3, 10, 9, 11), overflow=False):
        answer = state + (result,) if isinstance(result, int) else result
        return name, state + (expected, action, count), answer, overflow

    yield row("stop before selector", 40, action=HIGH, expected=HIGH, count=HIGH)
    yield row("or skips addition", 41, action=0, expected=HIGH)
    yield row("or takes addition", 41, expected=-1)
    yield row("guard addition", 47, action=11, expected=HIGH, overflow=True)
    yield row("guard subtraction", 42, action=2, expected=LOW, overflow=True)
    yield row("and skips subtraction and negation", 48, expected=LOW, count=-1)
    yield row("unary negation", 47, action=3, expected=LOW, overflow=True)
    yield row("guard multiplication", 44, action=4, expected=LOW, count=-1, overflow=True)
    yield row("minimum product", 47, action=4, expected=LOW)
    yield row("minimum remainder", 45, action=5, expected=LOW)
    yield row("negative remainder", 45, action=5, expected=-5)
    yield row("cancelled intermediate", 46, action=6, count=HIGH, overflow=True)
    yield row("selector addition", 47, action=HIGH - 1, overflow=True)
    yield row("invalid skips amount", 47, action=9, count=HIGH)
    yield row("amount too large", 48, count=HIGH, overflow=True)
    yield row("amount too small", 48, count=LOW, overflow=True)
    yield row("minimum amount", 48, count=LOW // 2)
    yield row("short skips target and metadata", 48, count=3, state=(4, HIGH, 10, 9, HIGH))
    yield row(
        "target overflow",
        (2, HIGH + 1, 10, 15, 1, 0),
        state=(4, HIGH - 1, 10, 9, 11),
        overflow=True,
    )
    yield row(
        "first update overflow",
        (2, 5, 10, HIGH + 1, 1, 0),
        state=(4, 3, 10, 9, HIGH - 3),
        overflow=True,
    )
    yield row(
        "last update overflow",
        (2, 5, 10, 15, LOW - 1, 0),
        expected=1,
        state=(4, 3, 10, LOW, 11),
        overflow=True,
    )
    yield row("minimum update", (2, 5, 10, 15, LOW, 0), expected=0, state=(4, 3, 10, LOW, 11))
    yield row(
        "maximum target and update", (2, HIGH, 10, HIGH, 1, 0), state=(4, HIGH - 2, 10, 9, HIGH - 4)
    )
    yield row("simultaneous updates", (0, 7, 10, 15, 1, 0), count=2)
    yield row("zero movement still updates", (4, 3, 10, 15, 1, 0), count=0)
    yield row("second route reads old idle", (14, 3, 0, 15, 8, 0), action=2, expected=1, count=5)
    yield row(
        "large exact drain",
        (0, HIGH, 10, HIGH, 1, 0),
        count=HIGH // 2,
        state=(HIGH - 1, 1, 10, 9, 1),
    )

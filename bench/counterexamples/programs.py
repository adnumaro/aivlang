"""Generate typed expression trees and evaluate them before printing any Aiv source."""

from __future__ import annotations

import json
import operator
from collections import Counter
from dataclasses import dataclass
from random import Random

ROWS = 160
NAMES = (
    "from to in out class operator when end rem return x x1 x_ slot slot2 old new "
    "v0 v1 next2 step aiv_step count delta total reject mask rev dispatch value_0"
).split()
PRECEDENCE = {
    op: level
    for level, group in enumerate(("||", "&&", "== !=", "< <= > >=", "+ -", "* %", "neg"), 1)
    for op in group.split()
}
OPS = {
    "+": operator.add, "-": operator.sub, "*": operator.mul,
    # Aiv truncates the quotient toward zero. Python uses floor division.
    "%": lambda a, b: -(abs(a) % b) if a < 0 else a % b,
    "<": operator.lt, "<=": operator.le, ">": operator.gt, ">=": operator.ge,
    "==": operator.eq, "!=": operator.ne,
}


def value(expr, env):
    if isinstance(expr, int):
        return expr
    if isinstance(expr, str):
        return env[expr]
    op, left, *rest = expr
    a = value(left, env)
    if op == "neg":
        return -a
    if op == "&&":
        return a and value(rest[0], env)
    if op == "||":
        return a or value(rest[0], env)
    return OPS[op](a, value(rest[0], env))


def render(rng, expr, minimum=0):
    if isinstance(expr, int):
        text = str(expr).zfill(rng.choice((1, 1, 1, 3)))
    elif isinstance(expr, str):
        text = expr
    else:
        op = expr[0]
        prec = PRECEDENCE[op]
        left = render(rng, expr[1], prec)
        if op == "neg":
            text = "-" + left
        else:
            right = render(rng, expr[2], prec + 1)
            gap = rng.choice((" ", " ", "", "\t"))
            text = f"{left}{gap}{op}{gap}{right}"
        if prec < minimum:
            return f"({text})"
    return f"({text})" if rng.randrange(8) == 0 else text


def integer(rng, fields, depth):
    if depth == 0 or rng.randrange(5) == 0:
        return rng.choice(fields) if rng.randrange(4) else rng.randrange(10)
    op = rng.choice(("+", "-", "*", "%", "neg"))
    left = integer(rng, fields, depth - 1)
    if op == "neg":
        return op, left
    right = rng.randint(1, 7) if op == "%" else integer(rng, fields, depth - 1)
    return op, left, right


def boolean(rng, fields, depth):
    if depth and rng.randrange(4):
        op = rng.choice(("&&", "||", "==", "!="))
        return op, boolean(rng, fields, depth - 1), boolean(rng, fields, depth - 1)
    op = rng.choice(("<", ">", "<=", ">=", "==", "!="))
    return op, integer(rng, fields, 2), integer(rng, fields, 2)


def control(rng, name, fields):
    # A coefficient of one lets us target any route or quantity with small inputs.
    offset = ("%", integer(rng, fields, 3), rng.randint(2, 6))
    return rng.choice((
        name, ("+", name, offset), ("+", offset, name), ("-", name, offset),
        ("neg", ("-", offset, name)), ("-", name, ("neg", offset)),
    ))


@dataclass
class Program:
    balances: list
    metadata: list
    inputs: list
    routes: dict
    amount: tuple | str
    selector: tuple | str
    stops: dict
    updates: dict

    def manifest(self, name):
        return (
            f'[modules.{name}]\nexports=["step"]\n[transitions."{name}.step"]\n'
            f'balances={json.dumps(self.balances)}\nmetadata={json.dumps(self.metadata)}\n'
            f'inputs={json.dumps(self.inputs)}\n'
        )

    def source(self, rng):
        lines = [f"stop {code} if {render(rng, guard)}" for code, guard in self.stops.items()]
        lines.append(f"move {render(rng, self.amount)} by {render(rng, self.selector)} "
                     "invalid 8 short 9")
        for label, (a, b) in self.routes.items():
            lines.append(f"{label:02}: {a} -> {b}")
        for field, expr in self.updates.items():
            lines.append(f"set {field} = {render(rng, expr)}")
        lines[0] += " // generated"
        return rng.choice(("\n", "\r\n")).join(lines) + rng.choice(("", "\n"))

    def oracle(self, row):
        fields = self.balances + self.metadata
        state = row[:len(fields)]
        env = dict(zip(fields + self.inputs, row))
        for code, guard in self.stops.items():
            if value(guard, env):
                return state + (code,), f"stop {code}", None
        label = value(self.selector, env)
        if label not in self.routes:
            return state + (8,), "unknown", None
        src, dst = self.routes[label]
        qty = value(self.amount, env)
        if qty < 0 or qty > env[src]:
            return state + (9,), "negative" if qty < 0 else "insufficient", None
        kind = "zero" if qty == 0 else "drain" if qty == env[src] else "partial"
        changes = {src: env[src] - qty, dst: env[dst] + qty}
        changes.update({field: value(expr, env) for field, expr in self.updates.items()})
        return tuple(changes.get(key, env[key]) for key in fields) + (0,), kind, label

    def inputs_for(self, rng, qty, route):
        fields = self.balances + self.metadata + self.inputs
        choices = list(self.routes) + [-1]
        seen = set()
        while len(seen) < ROWS:
            env = {field: rng.randint(-9, 9) for field in fields}
            if len(seen) % 4:
                label = rng.choice(choices)
                src = self.routes[label][0] if label != -1 else self.balances[0]
                stock = env[src] = rng.randint(2, 9)
                aim = rng.choice((-1, 0, stock - 1, stock, stock + 1))
                env[qty] = env[route] = 0
                env[qty] = aim - value(self.amount, env)
                env[route] = label - value(self.selector, env)
            row = tuple(env[field] for field in fields)
            if row not in seen:
                seen.add(row)
                yield row


@dataclass
class Case:
    program: Program
    source: str
    rows: list
    answers: tuple
    counts: Counter


def generate(seed):
    rng = Random(seed)
    names = rng.sample(NAMES, 15)
    balances = names[:rng.randint(2, 5)]
    metadata = names[5:5 + rng.randint(0, 5)]
    inputs = names[10:10 + rng.randint(1 if metadata else 2, 5)]
    if len(inputs) == 1:
        qty, route = inputs[0], rng.choice(metadata)
    else:
        qty, route = rng.sample(inputs, 2)
    fields = balances + metadata + inputs
    free = [f for f in fields if f not in (qty, route)]
    labels = rng.sample([0, 1, 2, 5, 10, 12], rng.randint(1, 4))
    routes = {label: rng.sample(balances, 2) for label in labels}
    assigned = rng.sample(metadata, rng.randint(0, len(metadata)))
    updates = {f: integer(rng, fields, 3) for f in assigned}
    if len(metadata) >= 2 and rng.randrange(2):
        a, b = rng.sample(metadata, 2)
        updates[a] = b
        updates[b] = ("+", a, rng.choice(balances))
    program = Program(balances, metadata, inputs, routes, control(rng, qty, free),
                      control(rng, route, free), {}, updates)
    rows = list(program.inputs_for(rng, qty, route))
    # Discard guards that mask a route, a later stop or an entire outcome class.
    count = rng.randint(0, 2)
    required = {"unknown", "negative", "insufficient", "zero", "drain", "partial"}
    required.update(f"stop {i + 1}" for i in range(count))
    for _ in range(100):
        program.stops = {i + 1: boolean(rng, fields, 2) for i in range(count)}
        answers, kinds, seen = zip(*(program.oracle(row) for row in rows))
        if required == set(kinds) and set(labels) <= set(seen):
            return Case(program, program.source(rng), rows, answers, Counter(kinds))
    raise ValueError(f"Seed {seed} did not cover all outcomes")

"""Independent publishing reference and deterministic event batches."""

from collections import Counter, defaultdict
from random import Random


class _Project:
    def __init__(self):
        self.version = 0
        self.publication = (0, 0, 0)
        self.nodes = {}
        self.editors = set()
        self.receipts = {}

    def view(self, code):
        return (code, self.version, *self.publication)

    def apply(self, event):
        _, actor, request, op, a, b, c, expected = event
        if op == 5:
            return self.view(0)
        if actor != 1 and (op in (1, 4) or actor not in self.editors):
            return self.view(10)

        key = (actor, request)
        if key in self.receipts:
            original, reply = self.receipts[key]
            return reply if original == event else self.view(11)
        if expected != self.version:
            return self.view(12)

        if op == 1:
            if b:
                self.editors.add(a)
            else:
                self.editors.discard(a)
        elif op == 2:
            self.nodes[a] = (b, c)
        elif op == 3:
            if a not in self.nodes:
                return self.view(13)
            del self.nodes[a]
        else:
            assert op == 4
            visited = set()
            score = 0
            node = a
            while node:
                if node in visited:
                    return self.view(14)
                if node not in self.nodes:
                    return self.view(13)
                visited.add(node)
                delta, node = self.nodes[node]
                score += delta
            self.publication = (self.version + 1, score, len(visited))

        self.version += 1
        result = self.view(0)
        self.receipts[key] = (event, result)
        return result


class _Batch:
    def __init__(self):
        self.projects = defaultdict(_Project)
        self.events = []
        self.expected = []

    def send(self, project, actor, request, op, a=0, b=0, c=0, expected=None):
        state = self.projects[project]
        if expected is None:
            expected = state.version
        event = (project, actor, request, op, a, b, c, expected)
        self.events.append(event)
        self.expected.append(state.apply(event))
        return event

    def pair(self):
        return self.events, self.expected


def _access():
    batch = _Batch()
    send = batch.send
    send(1, 2, 1, 5, expected=-10000)
    grant = send(1, 1, 1, 1, 2, 1)
    edit = send(1, 2, 1, 2, 10000, -9)
    send(1, 2, 1, 4, 10000, expected=1)  # forbidden outranks changed ID
    send(1, 2, 1, 1, 3, 1, expected=-1)
    first = send(1, 1, 2, 4, 10000)
    send(1, 1, 3, 1, 2, 0)
    send(*edit)
    send(1, 2, 1, 2, 10000, -8, expected=1)
    send(1, 2, 1, 5, expected=-3)
    send(*grant)  # return the historic grant without restoring access
    send(1, 2, 2, 2, 10000, 13)
    send(1, 1, 4, 1, 2, 1)
    send(*edit)
    send(1, 2, 2, 2, 10000, 13)  # same ID as the failed request
    send(1, 1, 5, 4, 10000)
    send(*first)
    send(1, 1, 2, 5, 4, 5, 6, 10000)
    send(1, 2, 1, 2, 10000, -9)  # only expected version differs
    return batch.pair()


def _paths():
    batch = _Batch()
    send = batch.send
    send(2, 1, 9, 3, 7)  # missing
    send(2, 1, 9, 2, 7, 0, 7)  # self-cycle
    send(2, 1, 1, 4, 7)
    send(2, 1, 3, 2, 3, 18, 8)
    send(2, 1, 1, 4, 3)
    send(2, 1, 4, 2, 8, -18, 3)
    send(2, 1, 1, 4, 3)
    send(2, 1, 5, 2, 8, -18)
    publication = send(2, 1, 1, 4, 3)  # unreachable self-cycle, reachable sum zero
    send(2, 1, 6, 2, 5, -12, 8)  # different starting node, shared tail
    send(2, 1, 7, 4, 5)
    removed = send(2, 1, 8, 3, 8)
    send(2, 1, 10, 4, 5)
    send(2, 1, 10, 4, 3)
    send(2, 1, 10, 4, 7)
    send(2, 1, 11, 2, 8, 20)
    send(*removed)  # must not remove the replacement
    send(2, 1, 10, 4, 3)
    send(*publication)
    send(2, 9, 1, 5)
    return batch.pair()


def _identity():
    batch = _Batch()
    send = batch.send
    send(10000, 1, 10000, 2, 1, 1, expected=1)
    row = send(10000, 1, 10000, 2, 1, 1)
    for i, new_value in ((3, 4), (4, 3), (5, -1), (6, 9), (7, -1)):
        altered = list(row)
        altered[i] = new_value
        send(*altered)
    send(*row)
    send(10000, 1, 1, 2, 1, 1)  # identical upsert is a new write
    send(10000, 1, 2, 4, 1)
    send(10000, 1, 2, 4, 1, 0, 7, 2)  # unused payload fields still matter
    send(10000, 1, 2, 4, 1, 7, 0, 2)
    send(10000, 1, 3, 4, 1)  # publication itself advances both versions
    send(10000, 1, 4, 5, expected=-1)
    send(10000, 1, 4, 1, 10000, 1)
    send(10000, 1, 5, 1, 10000, 1)
    send(10000, 10000, 10000, 3, 1, expected=0)
    send(10000, 10000, 10000, 3, 1)
    send(10000, 10000, 10000, 5)
    return batch.pair()


def _long_path():
    batch = _Batch()
    send = batch.send
    nodes = Random(299).sample(range(1, 10001), 1980)
    head, second, tail = nodes[0], nodes[1], nodes[-1]
    send(7, 1, 1, 1, 10000, 1)
    for request, (node, successor) in enumerate(zip(nodes, nodes[1:] + [0]), 1):
        send(7, 10000, request, 2, node, 10000, successor)
    old = send(7, 1, 2, 4, head)
    send(7, 11, 2, 5)
    send(7, 10000, 1981, 3, tail)
    send(7, 1, 3, 4, head)
    send(7, 10000, 1982, 2, tail, -10000, head)
    send(7, 1, 3, 4, head)
    send(7, 1, 4, 1, 10000, 0)
    send(*batch.events[1])
    send(7, 1, 5, 1, 10000, 1)
    send(*batch.events[1])
    send(7, 10000, 1983, 2, tail, -10000)
    send(7, 1, 3, 4, head)
    send(*old)
    send(7, 10000, 2, 5)
    send(7, 1, 6, 3, head)
    send(7, 1, 7, 4, head)
    send(7, 1, 7, 4, second)
    send(7, 10000, 1984, 2, head, 10000, second)
    send(7, 1, 8, 4, head)
    return batch.pair()


def _many_projects():
    batch = _Batch()
    projects = Random(170).sample(range(1, 10001), 96)
    for p in projects:
        batch.send(p, 1, 1, 1, 2, 1)
    for p in reversed(projects):
        batch.send(p, 2, 1, 2, 9, p)
        batch.send(p, 1, 2, 4, 9)
        batch.send(p, 1, 3, 2, 9, -p)
    for p in projects:
        batch.send(p, 2, 1, 2, 9, p, expected=1)
        batch.send(p, 2, 1, 5)
        batch.send(p, 1, 4, 4, 9)
    return batch.pair()


def _many_actors():
    batch = _Batch()
    for actor in range(2, 82):
        batch.send(3, 1, actor, 1, actor, 1)
    for actor in range(2, 82):
        batch.send(3, actor, 1, 2, actor, -actor, actor + 1 if actor < 81 else 0)
    batch.send(3, 1, 1, 4, 2)
    for actor in range(2, 82, 2):
        batch.send(3, 1, actor + 100, 1, actor, 0)
    for actor in range(2, 82):
        batch.send(*batch.events[80 + actor - 2])
        batch.send(3, actor, 2, 3, actor)
        batch.send(3, actor, 1, 5)
    return batch.pair()


def _mixed(seed):
    rng = Random(62000 + seed)
    batch = _Batch()
    send = batch.send
    projects = rng.sample(range(1, 10001), 1 + seed % 4)
    users = [2, 3, 10000] + rng.sample(range(4, 10000), 3)
    nodes = rng.sample(range(1, 10001), 8 + seed % 11)
    for p in projects:
        send(p, 1, 1, 1, users[0], 1)
        send(p, users[0], 1, 2, nodes[0], rng.randint(-50, 50), nodes[1])
        send(p, 1, 2, 4, nodes[0])
        send(p, users[0], 2, 2, nodes[1], rng.randint(-50, 50))
        send(p, 1, 2, 4, nodes[0])

    while len(batch.events) < 146 + 12 * (seed % 8):
        p = rng.choice(projects)
        current = batch.projects[p]
        roll = rng.randrange(100)
        if roll < 19:
            event, _ = rng.choice(list(current.receipts.values()))
            if roll < 10:
                send(*event)
            else:
                # Vary just one field of a successful request.
                changed = list(event)
                index = rng.choice((6, 7))
                changed[index] = (changed[index] + 1) % 10001
                send(*changed)
            continue

        request = rng.randint(1, 15) if rng.randrange(5) == 0 else len(batch.events) + 1
        version = current.version
        if rng.randrange(8) == 0:
            version += rng.choice((-1, 1, 3))
        actor = rng.choice([1, 1] + sorted(current.editors))
        if rng.randrange(7) == 0:
            actor = rng.choice(users)
        node = rng.choice(nodes)
        if current.nodes and rng.randrange(3):
            node = rng.choice(list(current.nodes))
        if roll < 31:
            target = rng.choice(users)
            send(p, actor, request, 1, target, int(target not in current.editors), 0, version)
        elif roll < 63:
            delta = rng.choice((-10000, 0, 10000, rng.randint(-120, 120)))
            successor = rng.choice(nodes) if rng.randrange(3) else 0
            send(p, actor, request, 2, node, delta, successor, version)
        elif roll < 75:
            send(p, actor, request, 3, node, expected=version)
        elif roll < 91:
            send(p, 1 if rng.randrange(4) else actor, request, 4, node, expected=version)
        else:
            send(p, rng.choice(users), request, 5, expected=rng.randint(-10000, 10000))
    return batch.pair()


def cases():
    directed = [_access(), _paths(), _identity(), _long_path(), _many_projects(), _many_actors()]
    return directed + [_mixed(seed) for seed in range(64)]


def _self_test():
    batches = cases()
    assert batches == cases()
    access, paths, identity, deep, projects, actors = (b[1] for b in batches[:6])
    assert [r[0] for r in access] == [0, 0, 0, 10, 10, 0, 0, 10, 10, 0, 0, 10, 0, 0, 0, 0, 0, 0, 11]
    assert access[13] == (0, 2, 0, 0, 0) and access[16] == (0, 3, 3, -9, 1)
    assert access[-1] == (11, 7, 7, 13, 1)
    assert paths[8] == (0, 5, 5, 0, 2) and paths[-1] == (0, 10, 10, 38, 2)
    assert identity[2:7] == [(11, 1, 0, 0, 0)] * 5
    assert len(deep) == 2000 and deep[1981] == (0, 1982, 1982, 19800000, 1980)
    assert deep[1984][0] == 13 and deep[1986][0] == 14 and deep[1988][0] == 10
    assert deep[-1][3:] == (19780000, 1980)
    assert actors[160] == (0, 161, 161, -3320, 80)
    for index, (p, *_) in enumerate(batches[4][0][:96]):
        assert projects[384 + 3 * index + 1] == (0, 4, 3, p, 1)
        assert projects[384 + 3 * index + 2] == (0, 5, 5, -p, 1)

    codes = Counter()
    replays = 0
    for events, answers in batches:
        assert len(events) == len(answers) and 1 <= len(events) <= 2000
        states = defaultdict(_Project)
        for event, expected in zip(events, answers):
            p, actor, request, op, a, b, c, _ = event
            assert all(type(v) is int and abs(v) <= 10000 for v in event)
            assert min(p, actor, request) > 0 and 1 <= op <= 5
            assert op != 1 or (a >= 2 and b in (0, 1))
            assert op not in (2, 3, 4) or a > 0
            assert op != 2 or c >= 0
            state = states[p]
            before = (state.version, state.publication, set(state.editors),
                      dict(state.nodes), dict(state.receipts))
            old = state.receipts.get((actor, request))
            assert state.apply(event) == expected
            code, version, published, _, count = expected
            codes[code] += 1
            assert 0 <= published <= version and (published == 0) == (count == 0)
            if code or op == 5 or old:
                assert before == (state.version, state.publication, state.editors,
                                  state.nodes, state.receipts)
                if not code and op != 5:
                    assert old == (event, expected)
                    replays += 1
                else:
                    assert expected == state.view(code)
            else:
                assert state.version == before[0] + 1 == len(state.receipts) == version
                assert expected == state.view(0)
                assert state.publication == (expected[2:] if op == 4 else before[1])
                assert state.apply(event) == expected
    assert set(codes) == {0, 10, 11, 12, 13, 14} and replays > 500
    print(len(batches), "batches,", sum(codes.values()), "events,", replays, "successful retries")
    print("Outcome counts", dict(sorted(codes.items())))


if __name__ == "__main__":
    _self_test()

"""Finite model of sample typed traces. No Aiv parsing is involved.

Each IR line has an operation, a resource identity and successors.
Operations such as CONFIRMED represent branches returned by a trusted
adapter. The model makes no assumption that arbitrary programs emit them.
"""
from collections import deque
from dataclasses import dataclass
import json


@dataclass(frozen=True)
class Protocol:
    initial: str
    steps: dict
    finals: dict
    requires: frozenset


def verify(protocol, identity, nodes, grants, support):
    """Explore the finite product of program points and resource states."""
    missing = protocol.requires - support
    if missing:
        return ("support", sorted(missing))
    queue = deque([(0, protocol.initial, [])])
    seen = set()
    while queue:
        pc, state, path = queue.popleft()
        if (pc, state) in seen:
            continue
        seen.add((pc, state))
        if not 0 <= pc < len(nodes):
            return ("target", path)
        op, subject, *successors = nodes[pc]
        trace = path + [f"{pc} {op} [{state}]"]
        if op in protocol.finals:
            if successors or subject is not None:
                return ("malformed exit", trace)
            if state not in protocol.finals[op]:
                return ("obligation", trace)
            continue
        if not successors:
            return ("missing exit", trace)
        if op == "branch" and subject is None:
            new_state = state
        else:
            if subject != identity:
                return ("identity", trace)
            if op not in grants:
                return ("permission", trace)
            new_state = protocol.steps.get((state, op))
            if new_state is None:
                return ("order", trace)
        for target in successors:
            queue.append((target, new_state, trace))
    return ("accepted", len(seen))


# Each transition name represents one resolved branch of an operation.
PUBLISH = Protocol("idle", {
    ("idle", "prepare"): "proposal",
    ("proposal", "confirmed"): "receipt",
    ("proposal", "conflict"): "rejected",
    ("proposal", "uncertain"): "no_reply",
}, {"ok": {"receipt"}, "deny": {"idle", "rejected"},
    "pending": {"no_reply"}}, frozenset({"version", "change+event"}))

# This models a resource loan from the demo adapter. It covers only part of OpenXR.
FRAME = Protocol("empty", {
    ("empty", "acquire"): "borrowed",
    ("borrowed", "map"): "mapped",
    ("mapped", "unmap"): "borrowed",
    ("borrowed", "release"): "released",
}, {"exit": {"empty", "released"}}, frozenset({"borrow"}))


def experiments():
    rev = "chapter 42 / rev 7 / request X"
    frame = "image 17 / generation 3"
    publish = [
        ("branch", None, 1, 2), ("deny", None),
        ("prepare", rev, 3, 4, 5), ("confirmed", rev, 6),
        ("conflict", rev, 1), ("uncertain", rev, 7),
        ("ok", None), ("pending", None),
    ]
    # Cancellation after acquisition must release the resource before exit.
    render = [
        ("acquire", frame, 1, 3), ("map", frame, 2),
        ("unmap", frame, 3), ("release", frame, 4), ("exit", None),
    ]
    records = []

    def case(name, base, expected, replace=None, deny=(), lacks=()):
        proto, identity, original = base
        graph = list(original)
        for idx, step in (replace or {}).items():
            graph[idx] = step
        rights = {action for _, action in proto.steps} - set(deny)
        allowed = all(action in rights or action in proto.finals or action == "branch"
                      for action, _, *rest in graph)
        code, reason = verify(proto, identity, graph, rights, proto.requires - set(lacks))
        if code != expected:
            raise AssertionError((name, code, expected, reason))
        records.append(dict(name=name, actions_permitted=allowed, result=code, detail=reason))

    p, f = (PUBLISH, rev, publish), (FRAME, frame, render)
    case("Confirmation, conflict or uncertain outcome", p, "accepted")
    case("Immediate success without a receipt", p, "obligation", {0: ("branch", None, 6, 2)})
    case("Conflict treated as success", p, "obligation", {4: ("conflict", rev, 6)})
    case("Lost reply treated as denial", p, "obligation", {5: ("uncertain", rev, 1)})
    case("Receipt for another revision", p, "identity", {3: ("confirmed", rev.replace("7", "6"), 6)})
    case("Receipt for another request", p, "identity", {3: ("confirmed", rev[:-1] + "Y", 6)})
    case("Missing authorization", p, "permission", deny=["prepare"])
    case("Adapter cannot store the event", p, "support", lacks=["change+event"])
    case("Cancellation with release", f, "accepted")
    case("Cancellation leaks the image", f, "obligation", {0: ("acquire", frame, 1, 4)})
    case("Release while still mapped", f, "order", {1: ("map", frame, 3)})
    case("Double release", f, "order", {3: ("release", frame, 3)})
    case("Image from another generation", f, "identity", {1: ("map", "image 17 / generation 4", 2)})
    # Test the algorithm's limit. The loop never exits and can hold the resource forever.
    case("Infinite loop with an outstanding loan", f, "accepted", {1: ("branch", None, 1)})
    return records


if __name__ == "__main__":
    print(json.dumps(experiments(), ensure_ascii=False, indent=2))

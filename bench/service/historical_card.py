"""Reproduce the dev.6 service cards while checking the live JSON interface."""


def dev6_card(live, version, operation):
    lines = live.splitlines(keepends=True)
    for signature in (
        "j.has(j.Value, String) -> Bool\n",
        "j.integer(j.Value, Int) -> Int\n",
        "j.value(a) -> j.Value\n",
    ):
        name = signature.split("(", 1)[0]
        if [line for line in lines if line.startswith(name + "(")] != [signature]:
            raise ValueError(f"{operation} · expected one exact {name} signature")
        lines.remove(signature)
    return "".join(lines).replace(f" · Kit {version} · {operation}\n",
                                  f" · Kit 0.2.0-dev.6 · {operation}\n", 1)

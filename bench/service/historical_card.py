"""Reproduce the dev.6 service cards while checking the live JSON interface."""


def dev6_card(live, version, operation):
    lines = live.splitlines(keepends=True)
    signature = "j.has(j.Value, String) -> Bool\n"
    if [line for line in lines if line.startswith("j.has(")] != [signature]:
        raise ValueError(f"{operation} · expected one exact json.has signature")
    lines.remove(signature)
    return "".join(lines).replace(f" · Kit {version} · {operation}\n",
                                  f" · Kit 0.2.0-dev.6 · {operation}\n", 1)

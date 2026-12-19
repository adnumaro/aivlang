"""Checked map execution. Only the generated plan supplies SQL and column names."""
import math


def _check(value, kind, path):
    if value is None and kind.endswith("?"):
        return None
    base = kind.removesuffix("?")
    if base == "String" and type(value) is str:
        return value
    if base == "Bool" and type(value) is bool:
        return value
    if base == "Int" and type(value) is int and -(2**63) <= value < 2**63:
        return value
    if base == "Float" and type(value) in (float, int):
        try:
            if math.isfinite(value):
                return float(value)
        except OverflowError:
            pass
    if base == "Bytes" and type(value) is bytes:
        return value
    raise ValueError(f"{path} requires {kind}")


def _tree(plan):
    root = {}
    for field in plan["fields"]:
        group = root
        *parents, key = field["path"].split(".")
        for parent in parents:
            node = group.setdefault(parent.removesuffix("?"), {"object": {}, "nullable": parent.endswith("?")})
            group = node["object"]
        if "column" in field and plan["columns"][field["column"]].endswith("?"):
            field["type"] += "?"
        field["read"] = field["read"].split(".")
        group[key] = field
    return root


def _unpack(fields, item, path, values, children, absent=False):
    if not absent and "$" not in fields:
        if type(item) is not dict:
            raise ValueError(f"{path} requires an object")
        extra = item.keys() - fields.keys()
        if extra:
            raise ValueError(f"{path} has unmapped fields {sorted(extra)}")
    for key, field in fields.items():
        here = f"{path}.{key}"
        if absent:
            value = None
        elif key == "$":
            value = item
        elif key in item:
            value = item[key]
        elif field.get("omit"):
            value = False if field["type"] == "Bool" else None
        else:
            raise ValueError(f"Missing field {here}")
        if "object" in field:
            _unpack(field["object"], value, here, values, children,
                    absent or (field["nullable"] and value is None))
        elif "child" in field:
            if type(value) is not list:
                raise ValueError(f"{here} requires an array")
            children.append((field["child"], value, here))
        else:
            value = _check(value, field["type"], here)
            values[field["column"]] = int(value) if type(value) is bool else value


class Maps:
    def __init__(self, plans):
        self.plans = plans
        for plan in plans.values():
            plan["fields"] = _tree(plan)

    def insert(self, db, name, item, /, **args):
        """One record and its children inside the caller's existing transaction."""
        plan = self.plans[name]
        if plan["parent"] or args.keys() != set(plan["args"]):
            raise ValueError(f"{name} requires root arguments {plan['args']}")
        if not db.in_transaction:
            raise ValueError("A map insert requires a transaction")
        db.execute("SAVEPOINT aiv_map")
        try:
            key = self._insert(db, plan, item, args, name)
        except BaseException:
            if db.in_transaction:
                db.execute("ROLLBACK TO aiv_map")
            raise
        finally:
            if db.in_transaction:
                db.execute("RELEASE aiv_map")
        return key

    def _insert(self, db, plan, item, args, path):
        values = {**plan["set"], **args}
        children = []
        _unpack(plan["fields"], item, path, values, children)
        params = tuple(_check(values[col], kind, f"{path}.{col}") for col, kind in plan["columns"].items())
        row = db.execute(plan["sql"], params)
        key = values.get(plan["key"], row.lastrowid)
        for name, items, here in children:
            child = self.plans[name]
            for i, sub in enumerate(items):
                context = {child["parent"]: key}
                if child["position"]:
                    context[child["position"]] = i + 1
                self._insert(db, child, sub, context, f"{here}[{i}]")
        return key

    def project(self, name, row):
        """Read only declared paths from a supplied row or relation projection."""
        return self._project(self.plans[name]["fields"], row, name)

    def _project(self, fields, row, path):
        out = {}
        for key, field in fields.items():
            here = f"{path}.{key}"
            if "object" in field:
                value = self._project(field["object"], row, here)
                if field["nullable"] and all(v is None for v in value.values()):
                    value = None
            else:
                value = row
                for segment in field["read"]:
                    if key == "$" or value is None:
                        break
                    value = value[segment]
                if "child" in field:
                    if type(value) is not list:
                        raise ValueError(f"{here} requires an array")
                    child = self.plans[field["child"]]["fields"]
                    value = [self._project(child, v, f"{here}[{i}]") for i, v in enumerate(value)]
                else:
                    if field["type"].startswith("Bool") and type(value) is int and value in (0, 1):
                        value = bool(value)
                    value = _check(value, field["type"], here)
                    if key == "$":
                        return value
                    if field["omit"] and (value is None or value is False and field["type"] == "Bool"):
                        continue
            out[key] = value
        return out

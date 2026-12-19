"""Execute compiled SQLite projections in the caller's transaction."""

from collections import defaultdict
import json
import math
import re


def _rows(cursor):
    names = [entry[0] for entry in cursor.description]
    return [dict(zip(names, row)) for row in cursor]


def _integer(value):
    if type(value) is int and 0 <= value < 2**63:
        return value
    raise ValueError("Expected a nonnegative SQLite integer")


def _parameter(kind, value):
    if kind == "Int":
        if isinstance(value, str) and re.fullmatch(r"[+-]?[0-9]+", value):
            value = int(value)
        if type(value) is int and -(2**63) <= value < 2**63:
            return value
    elif kind == "Float" and type(value) in (float, int) and math.isfinite(value):
        return float(value)
    elif kind == "String" and isinstance(value, str):
        return value
    elif kind == "Bytes" and isinstance(value, bytes):
        return value
    raise ValueError(f"Expected a {kind} filter value")


def _shape(fields, row, links):
    if isinstance(fields, str):
        return row[fields]
    result = {}
    for key, expr in fields:
        op, source = expr[:2]
        if op == "link":
            value = links[source]
        elif op == "object":
            value = None if source and row[source] is None else _shape(expr[2], row, links)
        elif op == "fallback":
            # SQL already evaluated the guard. Preselected storage rows need the same check.
            if key in row.keys():
                value = row[key]
            else:
                value = row[source] if all(row[field] is None for field in expr[2]) else None
        else:
            value = row[source]
            if op == "bool" and value is not None:
                value = bool(value)
            elif op == "number" and isinstance(value, float) and value.is_integer():
                value = int(value)
        result[key] = value
    return result


def _links(fields):
    for _, expr in fields:
        if expr[0] == "link":
            yield expr[1]
        elif expr[0] == "object":
            yield from _links(expr[2])


class Reads:
    def __init__(self, views, counts):
        self._views = views
        self._counts = counts

    def names(self, name, group=None):
        """Return ordered output names from a checked view or one of its objects."""
        shape = self._views[name]["shape"]
        if group is not None:
            expr = dict(shape)[group]
            if expr[0] != "object":
                raise ValueError("Expected an object field")
            shape = expr[2]
        return [key for key, _ in shape]

    def counts(self, db, name):
        return _rows(db.execute(self._counts[name]))[0]

    def query(self, db, name, filters=(), *, limit=None, offset=0, count=False, only=None):
        """Bind validated values. Only compiled predicates contribute to SQL syntax."""
        view = self._views[name]
        where, params = [], []
        for key, value in filters:
            rule = view["filters"][key]
            where.append(rule[0])
            kind = rule[1]
            if kind == "like":
                db.create_function("aiv_lower", 1, lambda s: s.lower() if s is not None else None,
                                   deterministic=True)
                params.extend([_parameter("String", value).lower()] * rule[2])
            elif kind == "in":
                if not isinstance(value, (tuple, list)):
                    raise ValueError(f"Expected a list for {key}")
                params.append(json.dumps([_parameter(rule[2], item) for item in value], allow_nan=False))
            elif kind != "constant":
                params.append(_parameter(kind, value))
        condition = " WHERE " + " AND ".join(where) if where else ""
        sql = view["select"] + condition + view["order"]
        if limit is None and offset != 0:
            raise ValueError("An offset requires a limit")
        if limit is not None:
            sql += " LIMIT ? OFFSET ?"
            bounds = (_integer(limit), _integer(offset))
        else:
            bounds = ()
        total = db.execute(view["count"] + condition, params).fetchone()[0] if count else None
        rows = _rows(db.execute(sql, (*params, *bounds)))
        return total, self.project(db, name, rows, only=only)

    def project(self, db, name, rows, *, only=None):
        """Project preselected mapping rows using the same batched child reads."""
        view = self._views[name]
        fields, relations = view["shape"], view["links"]
        if only is not None:
            selected = set(only)
            fields = [field for field in fields if field[0] in selected]
            if not fields or len(fields) != len(selected):
                raise ValueError(f"Unknown or empty field selection for {name}")
            relations = {key: relations[key] for key in _links(fields)}
        if not isinstance(rows, (list, tuple)):
            rows = list(rows)
        related = {}
        for key, link in relations.items():
            local = link["local"]
            keys = list(dict.fromkeys(row[local] for row in rows if row[local] is not None))
            groups = defaultdict(list)
            if keys:
                children = _rows(db.execute(link["sql"], (json.dumps(keys, allow_nan=False),)))
                if link["target"] is not None:
                    values = self.project(db, link["target"], children)
                else:
                    values = [_shape(link["shape"], child, {}) for child in children]
                for child, value in zip(children, values):
                    groups[child[link["remote"]]].append(value)
            related[key] = groups
        result = []
        for row in rows:
            links = {}
            for key, link in relations.items():
                group = related[key].get(row[link["local"]], [])
                if link["one"]:
                    if len(group) > 1:
                        raise ValueError(f"{name}.{key} matched more than one row")
                    group = group[0] if group else None
                links[key] = group
            result.append(_shape(fields, row, links))
        return result

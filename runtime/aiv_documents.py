"""Revision-guarded document storage within the caller's transaction."""
import json
import uuid

from aiv_service import Refused, decode, encode


class Documents:
    def __init__(self, spec):
        self.spec = spec
        self.kinds = frozenset(spec["kinds"])

    def _check(self, kind, key):
        if not isinstance(kind, str) or kind not in self.kinds or not isinstance(key, str):
            raise Refused("bad_key")

    def state(self, db, kind, key):
        self._check(kind, key)
        row = db.execute(self.spec["read"], (key, kind)).fetchone()
        if not row:
            return None
        fields = decode(row[1])
        if not isinstance(fields, dict) or fields.pop("id", None) != key:
            raise Refused("invalid_document")
        return dict(id=key, kind=kind, expected=row[0], fields=fields)

    def references(self, db, kind):
        query = self.spec["references"].get(kind)
        values = {}
        if query:
            for key, value in db.execute(query):
                if key in values:
                    raise Refused("ambiguous_reference")
                values[key] = value
        return values

    def save(self, db, intent):
        if not db.in_transaction:
            raise Refused("transaction_required")
        key, kind = intent["id"], intent["kind"]
        self._check(kind, key)
        action, expected = intent["action"], intent["expected"]
        if action not in ("start", "save", "publish", "withdraw"):
            raise Refused("bad_action")
        if (action == "start" and expected is not None) or (action != "start" and not isinstance(expected, str)):
            raise Refused("stale")
        revision = str(uuid.uuid4())
        params = (revision, key, kind, expected)
        if action != "withdraw":
            fields = intent["fields"]
            if not isinstance(fields, dict) or "id" in fields:
                raise Refused("invalid_document")
            selected = {"id": key, **fields}
            body = json.dumps(selected, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
            if action == "start":
                params = (key, kind, body, revision)
            else:
                prior = db.execute(self.spec["read"], (key, kind)).fetchone()
                if not prior or prior[0] != expected:
                    raise Refused("stale")
                # Keep identity bytes when canonical key ordering alone changed.
                for raw in (prior[2], prior[1]):
                    if raw and encode(decode(raw)) == encode(selected):
                        body = raw
                        break
                params = (body,) * (2 if action == "publish" else 1) + params
        if db.execute(self.spec[action], params).rowcount != 1:
            raise Refused("stale")
        return revision

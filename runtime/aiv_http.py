"""Loopback HTTP host for checked read plans. Optional legacy JSON helpers."""
from collections import Counter, defaultdict
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import re
from socketserver import ThreadingMixIn
import threading
from urllib.parse import parse_qsl, unquote, quote, urlencode

from aiv_service import Pool, Unavailable, snapshot


def negotiate(accept_encoding: str, etag: str) -> dict:
    """Parse quality and entity-tag tokens. Order equally weighted values alike."""
    qualities = {}
    for part in accept_encoding.lower().split(","):
        token, *params = [s.strip().strip('"') if i == 0 else s.strip()
                          for i, s in enumerate(part.split(";"))]
        if token not in {"*", "identity", "gzip"}:
            continue
        quality = 1.0
        for parameter in params:
            if not parameter:
                continue
            name, eq, value = parameter.partition("=")
            if name.strip() != "q":
                break
            if eq:
                number = re.match(r"[+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:e[+-]?[0-9]+)?",
                                  value.strip().strip('"'))
                quality = float(number[0]) if number else 0.0
        else:
            qualities[token] = quality
    ranks = sorted(set(qualities.values()) | {0.0})
    return {
        "codings": {key: ranks.index(q) - ranks.index(0.0) for key, q in qualities.items()},
        "validators": [tag.strip().removeprefix("W/") for tag in etag.split(",") if tag.strip()],
    }


def _window(page, last):
    # Laravel's UrlWindow with three pages on each side of the current one.
    if last < 14:
        return range(1, last + 1)
    if page <= 7:
        return [*range(1, 11), None, last - 1, last]
    if page > last - 7:
        return [1, 2, None, *range(last - 9, last + 1)]
    return [1, 2, None, *range(page - 3, page + 4), None, last - 1, last]


def _query_fields(key, value):
    if isinstance(value, (list, dict)):
        for sub_key, item in (enumerate(value) if isinstance(value, list) else value.items()):
            yield from _query_fields(f"{key}[{sub_key}]", item)
    elif value is not None and value != "":
        yield key, value


def _paginate(request, plan, items, total):
    path = request["base"] + request.get("mount", "") + "/" + plan["entity"]
    params = [pair for key, value in request["query"].items() if key != "page"
              for pair in _query_fields(key, value)]
    query = urlencode(params, quote_via=quote)
    prefix = path + "?" + (query + "&" if query else "") + "page="
    page, limit = plan["page"], plan["limit"]
    last = max(1, (total + limit - 1) // limit)
    previous = page - 1 if page > 1 else None
    following = page + 1 if page < last else None

    def url(number):
        return prefix + str(number) if number else None

    def link(number, label=None):
        if not number and not label:
            return {"url": None, "label": "...", "active": False}
        return {"url": url(number), "label": label or str(number), "page": number,
                "active": label is None and number == page}

    return {
        "data": items,
        "links": {"first": url(1), "last": url(last), "prev": url(previous), "next": url(following)},
        "meta": {
            "current_page": page,
            "from": plan["offset"] + 1 if items else None,
            "last_page": last,
            "links": [
                link(previous, "&laquo; Previous"),
                *(link(number) for number in _window(page, last)),
                link(following, "Next &raquo;"),
            ],
            "path": path, "per_page": limit, "to": plan["offset"] + len(items) if items else None,
            "total": total,
        },
    }


def _json(data):
    return json.dumps(data, ensure_ascii=True, separators=(",", ":"), allow_nan=False).replace("/", "\\/").encode()


def etag(body: bytes) -> str:
    import xxhash
    return '"' + xxhash.xxh3_128_hexdigest(body) + '"'


def _response(request, cache, body, status=200):
    headers = {"Cache-Control": cache}
    if status == 200 and cache != "no-cache, private" and request.get("method") != "HEAD":
        headers["ETag"] = tag = etag(body)
        if any(value.strip().removeprefix("W/") in (tag, "*") for value in request.get("etag", "").split(",")):
            return 304, headers, b""
    headers["Content-Type"] = "application/json"
    return status, headers, body


def _error(request, status, message, errors=None):
    data = {"message": message}
    if errors:
        data["errors"] = errors
    body = json.dumps(data, indent=4).encode() if status == 400 else _json(data)
    return _response(request, "no-cache, private", body, status)


def _invalid(request, issues):
    errors = defaultdict(list)
    for field, message in issues:
        errors[field].append(message)
    summary = issues[0][1]
    count = len(issues) - 1
    if count:
        summary += f" (and {count} more error{'s' if count > 1 else ''})"
    return _error(request, 422, summary, errors)


def normalize(method, target, headers, base, contract):
    raw_path, _, raw = target.partition("?")
    decoded = unquote(raw_path, errors="strict").rstrip("/")
    mount = contract["mount"]
    prefix, _, leaf = decoded.rpartition("/")
    if prefix in contract["aliases"]:
        suffix, target = contract["aliases"][prefix]
        if re.fullmatch(r"[0-9a-f]{64}\." + re.escape(suffix), leaf):
            decoded = target + "/" + leaf
    if decoded != mount and not decoded.startswith(mount + "/"):
        return None
    local = decoded[len(mount) + 1:]
    fields = {}
    for key, value in parse_qsl(raw, keep_blank_values=True, max_num_fields=1000, errors="strict"):
        key, bracket, _ = key.partition("[")
        key = key.strip().replace(" ", "_").replace(".", "_")
        if not key:
            continue
        if "\0" in value or "\0" in key:
            raise ValueError
        if bracket:
            if not isinstance(fields.get(key), list):
                fields[key] = []
            fields[key].append(value.strip())
        else:
            fields[key] = value.strip()
    if "\0" in decoded:
        raise ValueError
    encoding = headers.get("Accept-Encoding", "")
    tag = headers.get("If-None-Match", "")
    return dict(path=local, parts=local.split("/") if local else [],
                raw_query=raw, query=fields, method=method, base=base,
                gzip="gzip" in encoding.lower(), etag=tag, accept_encoding=encoding,
                mount=mount, **negotiate(encoding, tag))


def error(status, text, **headers):
    return status, {"Cache-Control": "no-cache, private", "Content-Type": "application/json",
                    **headers}, json.dumps({"message": text}, indent=4).encode()


def accepts(kind, value):
    if kind == "String":
        return isinstance(value, str)
    if kind == "Digest":
        return isinstance(value, str) and re.fullmatch(r"[a-f0-9]{64}", value)
    if kind == "Relative":
        return isinstance(value, str) and all(
            re.fullmatch(r"[a-zA-Z0-9_-]+(?:\.[a-zA-Z0-9_-]+)*", part)
            for part in value.split("/"))
    if kind == "Bool":
        return type(value) is bool
    if kind in ("Int", "Natural", "Positive", "Status"):
        return type(value) is int and (kind == "Int" or kind == "Natural" and value >= 0
            or kind == "Positive" and value > 0 or kind == "Status" and 100 <= value <= 599)
    if not isinstance(value, list):
        return False
    if kind == "Strings":
        return all(isinstance(item, str) for item in value)
    return kind == "Pairs" and all(isinstance(item, list) and len(item) == 2 and
                                    accepts("Strings", item) for item in value)


class Listener:
    def __init__(self, contract, root, adapters, *, assets, base):
        names = {adapter for adapter, fields in contract["plans"].values()}
        if set(adapters) != names or not all(callable(a) for a in adapters.values()):
            raise ValueError("Provide exactly the declared read adapters")
        self.contract, self.root, self.adapters = contract, Path(root), dict(adapters)
        self.assets = assets or (lambda path, db: path)
        self.base = base

    def resolve(self, plan):
        action = plan.get("action") if isinstance(plan, dict) else None
        if not isinstance(action, str) or action not in self.contract["plans"]:
            raise Unavailable("Unknown read action")
        adapter, fields = self.contract["plans"][action]
        if plan.keys() - {"action"} != fields.keys() or not all(
                accepts(ty, plan[name]) for name, ty in fields.items()):
            raise Unavailable(f"Invalid fields for {action}")
        return self.adapters[adapter]

    def server(self):
        listener = self

        class Bound(Server):
            def __init__(self, root, address=("127.0.0.1", 0), workers=4, base=listener.base):
                super().__init__(listener, root, address, workers, base)

        return Bound

    def handle(self, root, pool, method, target, headers, base):
        try:
            req = normalize(method, target, headers, base, self.contract)
        except ValueError:
            return error(400, "Invalid value.")
        if req is None:
            return error(404, "Not Found")
        if method == "OPTIONS" and "Access-Control-Request-Method" in headers:
            return 204, {"Content-Type": "text/html; charset=UTF-8", "Cache-Control": "no-cache, private",
                         "Access-Control-Allow-Methods": headers["Access-Control-Request-Method"].replace("\r", "").replace("\n", ""),
                         "Access-Control-Allow-Headers": headers.get("Access-Control-Request-Headers", "").replace("\r", "").replace("\n", ""),
                         "Access-Control-Max-Age": "0", "Vary": "Access-Control-Request-Method, Access-Control-Request-Headers"}, b""
        with pool.lease() as vm:
            plan = vm(req)
            adapter = self.resolve(plan)
            absent = plan["action"] in self.contract["absent"] and plan.get("status", 404) == 404
            if method not in ("GET", "HEAD") and not absent:
                if method == "OPTIONS":
                    return 200, {"Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-cache, private",
                                 "Allow": "GET,HEAD", "Vary": "Access-Control-Request-Method"}, b""
                route = target.split("?")[0].strip("/")
                return error(405, f"The {method} method is not supported for route {route}. Supported methods: GET, HEAD.",
                             Allow="GET, HEAD")
            if plan["action"] in self.contract["stateless"]:
                return adapter(None, root, dict(req, vm=vm), plan)
            with snapshot(root / self.contract["database"]) as db:
                return adapter(db, self.assets(root, db), dict(req, vm=vm), plan)


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    server_version = "Aiv"
    sys_version = ""

    def log_message(self, *args):
        pass

    def serve(self):
        srv = self.server
        try:
            status, headers, body = srv.listener.handle(srv.root, srv.pool, self.command, self.path, self.headers, srv.base)
        except Exception as exc:
            with srv.lock:
                srv.outcomes[type(exc).__name__] += 1
            status, headers, body = error(503, "Unavailable")
        with srv.lock:
            srv.outcomes[status] += 1
        self.send_response(status)
        self.send_header("Access-Control-Allow-Origin", "*")
        for key, value in headers.items():
            if key.lower() not in ("content-length", "access-control-allow-origin"):
                self.send_header(key, str(value))
        if self.command not in ("GET", "HEAD") or self.headers.get("Content-Length", "0") != "0" or "Transfer-Encoding" in self.headers:
            self.close_connection = True
            self.send_header("Connection", "close")
        if status not in (204, 304) and self.command != "HEAD":
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD" and body and status not in (204, 304):
            self.wfile.write(body)

    do_GET = do_HEAD = do_POST = do_DELETE = do_PUT = do_PATCH = do_OPTIONS = serve


class Server(ThreadingMixIn, HTTPServer):
    daemon_threads = False
    request_queue_size = 128

    def __init__(self, listener, root, address, workers, base):
        if address[0] != "127.0.0.1":
            raise ValueError("This host is loopback-only")
        self.listener = listener
        self.root, self.base = root.resolve(strict=True), base
        self.outcomes, self.lock = Counter(), threading.Lock()
        self.slots = threading.BoundedSemaphore(workers * 8)
        self.pool = Pool(listener.root / "build" / listener.contract["worker"], workers)
        super().__init__(address, Handler)

    def process_request(self, request, address):
        request.settimeout(8)
        self.slots.acquire()
        try:
            super().process_request(request, address)
        except BaseException:
            self.slots.release()
            raise

    def process_request_thread(self, request, address):
        try:
            super().process_request_thread(request, address)
        finally:
            self.slots.release()

    def handle_error(self, request, client_address):
        with self.lock:
            self.outcomes["transport"] += 1

    def server_close(self):
        super().server_close()
        self.pool.close()

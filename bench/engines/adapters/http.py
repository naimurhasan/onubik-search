import json
import time
import urllib.error
import urllib.request


def request(method, url, body=None, headers=None, timeout=600):
    data = None
    head = {"Content-Type": "application/json"}
    head.update(headers or {})
    if body is not None:
        data = body if isinstance(body, bytes) else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(url, data=data, headers=head, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read()
    return json.loads(raw) if raw else {}


def raw(method, url, body=None, headers=None, timeout=600):
    head = dict(headers or {})
    data = body if isinstance(body, (bytes, type(None))) else json.dumps(body).encode("utf-8")
    req = urllib.request.Request(url, data=data, headers=head, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read().decode("utf-8", "replace")


def timed(method, url, body=None, headers=None, timeout=600):
    start = time.perf_counter()
    out = request(method, url, body, headers, timeout)
    return (time.perf_counter() - start) * 1000.0, out


def wait(url, timeout_s=600, headers=None, accept=None):
    deadline = time.time() + timeout_s
    last = None
    while time.time() < deadline:
        try:
            out = request("GET", url, headers=headers, timeout=30)
            if accept is None or accept(out):
                return out
            last = out
        except (urllib.error.URLError, urllib.error.HTTPError, TimeoutError, ConnectionError) as exc:
            last = exc
        time.sleep(3)
    raise TimeoutError(f"{url} not ready: {last}")


def ndjson(records, line):
    out = bytearray()
    for record in records:
        for part in line(record):
            out += json.dumps(part, ensure_ascii=False).encode("utf-8")
            out += b"\n"
    return bytes(out)


def text(value):
    if isinstance(value, list):
        return str(value[0]) if value else ""
    return "" if value is None else str(value)

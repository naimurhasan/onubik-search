import urllib.parse

from . import http

NAME = "typesense"
SERVICE = "typesense"
VOLUME = "engines_typesense_data"
BASE = "http://127.0.0.1:8108"
COLLECTION = "onubik"
KEY = "onubik-bench-key"
HEAD = {"X-TYPESENSE-API-KEY": KEY}

SCHEMA = {
    "name": COLLECTION,
    "fields": [
        {"name": "id", "type": "string"},
        {"name": "title", "type": "string"},
        {"name": "body", "type": "string"},
        {"name": "url", "type": "string", "index": False, "optional": True},
        {"name": "lang", "type": "string", "facet": True},
        {"name": "rank", "type": "float"},
    ],
    "default_sorting_field": "rank",
}


def ready():
    http.wait(f"{BASE}/health", headers=HEAD, accept=lambda d: d.get("ok"))


def setup():
    ready()
    try:
        http.request("DELETE", f"{BASE}/collections/{COLLECTION}", headers=HEAD)
    except Exception:
        pass
    http.request("POST", f"{BASE}/collections", SCHEMA, HEAD)


def index(batch):
    payload = http.ndjson(batch, lambda r: (r,))
    out = http.raw(
        "POST",
        f"{BASE}/collections/{COLLECTION}/documents/import?action=create",
        payload,
        {**HEAD, "Content-Type": "text/plain"},
    )
    return sum(1 for line in out.splitlines() if '"success":true' in line)


def commit():
    return None


def search(query, limit=10):
    url = f"{BASE}/collections/{COLLECTION}/documents/search?q={urllib.parse.quote(query)}&query_by=title,body&per_page={limit}"
    ms, out = http.timed("GET", url, headers=HEAD)
    return ms, [h["document"].get("title", "") for h in out.get("hits", [])]

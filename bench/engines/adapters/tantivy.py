import urllib.parse

from . import http

NAME = "tantivy"
SERVICE = "tantivy"
VOLUME = "engines_tantivy_data"
BASE = "http://127.0.0.1:7800"
OFFLINE_INGEST = True


def ready():
    http.wait(f"{BASE}/?q=onubik", accept=lambda d: "hits" in d)


def setup():
    return None


def index(batch):
    raise RuntimeError("tantivy ingests offline via the container entrypoint")


def commit():
    return None


def search(query, limit=10):
    url = f"{BASE}/?q={urllib.parse.quote(query)}&limit={limit}"
    ms, out = http.timed("GET", url)
    return ms, out.get("hits", [])

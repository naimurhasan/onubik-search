import dockerctl

from . import http

NAME = "solr"
SERVICE = "solr"
VOLUME = "engines_solr_data"
BASE = "http://127.0.0.1:8983/solr"
CORE = "onubik"

FIELDS = [
    {"name": "title", "type": "text_general", "stored": True, "indexed": True},
    {"name": "body", "type": "text_general", "stored": False, "indexed": True},
    {"name": "url", "type": "string", "stored": True, "indexed": False},
    {"name": "lang", "type": "string", "stored": True, "indexed": True},
    {"name": "rank", "type": "pfloat", "stored": False, "indexed": True},
]


_created = False


def ready():
    http.wait(f"{BASE}/admin/cores?action=STATUS&wt=json", accept=lambda d: "status" in d)
    if _created:
        http.wait(
            f"{BASE}/{CORE}/admin/ping?wt=json",
            timeout_s=900,
            accept=lambda d: d.get("status") == "OK",
        )
        http.wait(f"{BASE}/{CORE}/select?q=*:*&rows=1", timeout_s=900, accept=lambda d: "response" in d)


def setup():
    ready()
    dockerctl.run(
        ["docker", "exec", "engines-solr-1", "solr", "delete", "-c", CORE],
        timeout=600,
        check=False,
    )
    dockerctl.run(
        ["docker", "exec", "engines-solr-1", "solr", "create", "-c", CORE, "-n", "_default"],
        timeout=1800,
    )
    http.wait(
        f"{BASE}/{CORE}/admin/ping?wt=json",
        timeout_s=600,
        accept=lambda d: d.get("status") == "OK",
    )
    http.request("POST", f"{BASE}/{CORE}/schema", {"add-field": FIELDS})
    global _created
    _created = True


def index(batch):
    docs = [
        {"id": r["id"], "title": r["title"], "body": r["body"], "url": r["url"], "lang": r["lang"], "rank": r["rank"]}
        for r in batch
    ]
    http.request("POST", f"{BASE}/{CORE}/update?overwrite=true", docs)
    return len(batch)


def commit():
    http.request("GET", f"{BASE}/{CORE}/update?commit=true&wt=json", timeout=3600)
    http.request("GET", f"{BASE}/{CORE}/update?optimize=true&maxSegments=1&wt=json", timeout=7200)


def search(query, limit=10):
    body = {
        "query": query,
        "limit": limit,
        "fields": ["title"],
        "params": {"defType": "edismax", "qf": "title^3 body"},
    }
    ms, out = http.timed("POST", f"{BASE}/{CORE}/select", body)
    return ms, [http.text(d.get("title")) for d in out["response"]["docs"]]

import time

from . import http

NAME = "meilisearch"
SERVICE = "meilisearch"
VOLUME = "engines_meili_data"
BASE = "http://127.0.0.1:7700"
INDEX = "onubik"
KEY = "onubik-bench-key"
HEAD = {"Authorization": f"Bearer {KEY}"}


def ready():
    http.wait(f"{BASE}/health", headers=HEAD, accept=lambda d: d.get("status") == "available")


def _task(out):
    uid = out.get("taskUid", out.get("uid"))
    if uid is None:
        return
    while True:
        task = http.request("GET", f"{BASE}/tasks/{uid}", headers=HEAD)
        if task["status"] in ("succeeded", "failed", "canceled"):
            return task
        time.sleep(1)


def setup():
    ready()
    _task(http.request("DELETE", f"{BASE}/indexes/{INDEX}", headers=HEAD))
    _task(http.request("POST", f"{BASE}/indexes", {"uid": INDEX, "primaryKey": "id"}, HEAD))
    _task(
        http.request(
            "PATCH",
            f"{BASE}/indexes/{INDEX}/settings",
            {
                "searchableAttributes": ["title", "body"],
                "displayedAttributes": ["title", "url"],
                "filterableAttributes": ["lang"],
                "rankingRules": ["words", "typo", "proximity", "attribute", "exactness"],
            },
            HEAD,
        )
    )


def index(batch):
    http.request("POST", f"{BASE}/indexes/{INDEX}/documents", batch, HEAD)
    return len(batch)


def commit():
    while True:
        out = http.request("GET", f"{BASE}/tasks?statuses=enqueued,processing&limit=1", headers=HEAD)
        if not out.get("results"):
            return
        time.sleep(5)


def search(query, limit=10):
    ms, out = http.timed("POST", f"{BASE}/indexes/{INDEX}/search", {"q": query, "limit": limit}, HEAD)
    return ms, [h.get("title", "") for h in out["hits"]]

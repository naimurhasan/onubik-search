from . import http

NAME = "elasticsearch"
SERVICE = "elasticsearch"
VOLUME = "engines_es_data"
BASE = "http://127.0.0.1:9200"
INDEX = "onubik"

SETTINGS = {
    "settings": {
        "number_of_shards": 1,
        "number_of_replicas": 0,
        "refresh_interval": "-1",
        "index": {"translog": {"durability": "async"}},
        "analysis": {
            "analyzer": {
                "bn": {"type": "bengali"},
                "en": {"type": "english"},
            }
        },
    },
    "mappings": {
        "properties": {
            "title": {"type": "text", "analyzer": "en", "fields": {"bn": {"type": "text", "analyzer": "bn"}}},
            "body": {"type": "text", "analyzer": "en", "fields": {"bn": {"type": "text", "analyzer": "bn"}}},
            "url": {"type": "keyword", "index": False},
            "lang": {"type": "keyword"},
            "rank": {"type": "float"},
        }
    },
}


def ready():
    http.wait(f"{BASE}/_cluster/health", accept=lambda d: d.get("status") in ("green", "yellow"))


def setup():
    ready()
    try:
        http.request("DELETE", f"{BASE}/{INDEX}")
    except Exception:
        pass
    http.request("PUT", f"{BASE}/{INDEX}", SETTINGS)


def index(batch):
    payload = http.ndjson(
        batch,
        lambda r: (
            {"index": {"_id": r["id"]}},
            {"title": r["title"], "body": r["body"], "url": r["url"], "lang": r["lang"], "rank": r["rank"]},
        ),
    )
    out = http.request(
        "POST",
        f"{BASE}/{INDEX}/_bulk",
        payload,
        {"Content-Type": "application/x-ndjson"},
    )
    return len(batch) if not out.get("errors") else sum(1 for i in out["items"] if "error" not in i["index"])


def commit():
    http.request("POST", f"{BASE}/{INDEX}/_refresh")
    http.request("POST", f"{BASE}/{INDEX}/_forcemerge?max_num_segments=1", timeout=7200)
    http.request("POST", f"{BASE}/{INDEX}/_flush")


def search(query, limit=10):
    body = {
        "size": limit,
        "_source": ["title", "url"],
        "query": {
            "multi_match": {
                "query": query,
                "fields": ["title^3", "title.bn^3", "body", "body.bn"],
            }
        },
    }
    ms, out = http.timed("POST", f"{BASE}/{INDEX}/_search", body)
    hits = [h["_source"]["title"] for h in out["hits"]["hits"]]
    return ms, hits

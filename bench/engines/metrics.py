import os
import sys

CACHE = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "cache")
if CACHE not in sys.path:
    sys.path.insert(0, CACHE)

from stats import summary  # noqa: E402


def latency(values):
    return summary(values)


def by_key(rows, key):
    groups = {}
    for row in rows:
        groups.setdefault(row[key], []).append(row["ms"])
    return {k: latency(v) for k, v in groups.items()}


def throughput(count, seconds):
    return count / seconds if seconds > 0 else 0.0

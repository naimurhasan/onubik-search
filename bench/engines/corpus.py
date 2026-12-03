import json


def records(path, limit=None):
    with open(path, "r", encoding="utf-8") as fh:
        for n, line in enumerate(fh):
            if limit is not None and n >= limit:
                return
            yield json.loads(line)


def batches(path, size, limit=None):
    batch = []
    for record in records(path, limit):
        batch.append(record)
        if len(batch) >= size:
            yield batch
            batch = []
    if batch:
        yield batch


def count(path):
    with open(path, "rb") as fh:
        return sum(1 for _ in fh)

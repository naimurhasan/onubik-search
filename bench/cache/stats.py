def percentile(values, q):
    if not values:
        return 0.0
    ordered = sorted(values)
    if len(ordered) == 1:
        return ordered[0]
    pos = (len(ordered) - 1) * q
    low = int(pos)
    high = min(low + 1, len(ordered) - 1)
    return ordered[low] + (ordered[high] - ordered[low]) * (pos - low)


def summary(values):
    if not values:
        return {"n": 0, "p50": 0, "p90": 0, "p99": 0, "min": 0, "max": 0, "mean": 0}
    return {
        "n": len(values),
        "p50": percentile(values, 0.50),
        "p90": percentile(values, 0.90),
        "p99": percentile(values, 0.99),
        "min": min(values),
        "max": max(values),
        "mean": sum(values) / len(values),
    }


def group(rows, key):
    out = {}
    for r in rows:
        out.setdefault(r.get(key, "?"), []).append(r)
    return out


def hit_rate(logical, physical):
    if logical <= 0:
        return 1.0
    return max(0.0, 1.0 - physical / logical)


def histogram(values, edges):
    counts = [0] * (len(edges) + 1)
    for v in values:
        slot = len(edges)
        for i, e in enumerate(edges):
            if v < e:
                slot = i
                break
        counts[slot] += 1
    return counts


def bucket_labels(edges, unit):
    labels = []
    previous = 0
    for e in edges:
        labels.append("%g-%g%s" % (previous, e, unit))
        previous = e
    labels.append(">=%g%s" % (edges[-1], unit))
    return labels


def amplification(logical, physical):
    """Physical reads per logical read. Above 1 means the OS read more than asked."""
    if logical <= 0:
        return 0.0
    return physical / logical


def ram_share(logical, physical):
    """Share of requested reads that never reached the disk, floored at zero."""
    if logical <= 0:
        return 1.0
    return max(0.0, 1.0 - physical / logical)


def stage_medians(rows, keys):
    """Median (ms) for each stage_us key across rows."""
    out = {}
    for k in keys:
        vals = [r.get("stage_us", {}).get(k, 0) / 1000.0 for r in rows if "error" not in r]
        out[k] = percentile(vals, 0.50)
    return out


def sum_io(rows):
    """Total logical and physical ops/bytes across rows."""
    l_ops = sum(r.get("io", {}).get("logical_ops", 0) for r in rows)
    l_bytes = sum(r.get("io", {}).get("logical_bytes", 0) for r in rows)
    p_ops = sum(r.get("disk", {}).get("physical_ops", 0) for r in rows)
    p_bytes = sum(r.get("disk", {}).get("physical_bytes", 0) for r in rows)
    return {
        "logical_ops": l_ops,
        "logical_bytes": l_bytes,
        "physical_ops": p_ops,
        "physical_bytes": p_bytes,
    }

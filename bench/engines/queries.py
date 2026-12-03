import json
import random

import corpus


def words(title):
    return [w for w in title.replace("_", " ").split() if len(w) > 2]


def phrase(title, n):
    parts = words(title)
    return " ".join(parts[:n]) if parts else title


def build(jsonl_path, per_lang=250, seed=11, skip=0):
    pools = {}
    for record in corpus.records(jsonl_path):
        pools.setdefault(record["lang"], []).append(record["title"])
    rng = random.Random(seed)
    out = []
    for lang, titles in pools.items():
        rng.shuffle(titles)
        picked = titles[skip : skip + per_lang]
        for title in picked:
            out.append({"lang": lang, "kind": "title", "q": title})
            two = phrase(title, 2)
            if two and two != title:
                out.append({"lang": lang, "kind": "phrase", "q": two})
            one = phrase(title, 1)
            if one and one != two:
                out.append({"lang": lang, "kind": "term", "q": one})
    rng.shuffle(out)
    return out


def save(path, queries):
    with open(path, "w", encoding="utf-8") as fh:
        json.dump(queries, fh, ensure_ascii=False)


def load(path):
    with open(path, "r", encoding="utf-8") as fh:
        return json.load(fh)


if __name__ == "__main__":
    import argparse

    ap = argparse.ArgumentParser()
    ap.add_argument("--corpus", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--per-lang", type=int, default=250)
    args = ap.parse_args()
    qs = build(args.corpus, args.per_lang)
    save(args.out, qs)
    print(f"{len(qs)} queries -> {args.out}")

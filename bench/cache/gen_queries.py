import json
import random
import sqlite3
import sys

BANGLA = range(0x0980, 0x09FF)

NONSENSE_BN = ["খগফঢ", "য়ঙছঝ", "ঠডঢণ", "ক্ষৎঁ"]
NONSENSE_EN = ["qwrtzxv", "plmnjkh", "zzxqwv", "vbnmqwe"]
BANGLISH = [
    "dhaka", "bangladesh", "rabindranath", "kolkata", "chittagong",
    "nazrul", "padma", "sundarban", "bangla bhasha", "muktijuddho",
    "shahbagh", "rajshahi", "sylhet", "khulna", "barisal",
]


def words(title):
    return [w for w in title.replace("_", " ").split() if w]


def longest(title):
    ws = words(title)
    return max(ws, key=len) if ws else ""


def typo(text):
    if len(text) < 4:
        return text
    cut = len(text) // 2
    return text[:cut] + text[cut + 1 :]


def variants(title, lang):
    ws = words(title)
    out = [{"q": title, "cat": "title", "lang": lang}]
    if len(ws) >= 2:
        out.append({"q": " ".join(ws[:2]), "cat": "pair", "lang": lang})
        out.append({"q": '"%s"' % " ".join(ws[:2]), "cat": "phrase", "lang": lang})
    one = longest(title)
    if one and one != title:
        out.append({"q": one, "cat": "single", "lang": lang})
    out.append({"q": typo(title), "cat": "typo", "lang": lang})
    return out


def titles(conn, lang, n, skip=0):
    rows = conn.execute(
        "SELECT title FROM document WHERE lang = ? AND dupe_of IS NULL "
        "AND title <> '' LIMIT ? OFFSET ?",
        (lang, n * 40, skip),
    ).fetchall()
    pool = [r[0] for r in rows if r[0]]
    random.shuffle(pool)
    return pool[:n]


def build(catalog, per_lang, seed=7, skip=0):
    random.seed(seed)
    conn = sqlite3.connect(catalog)
    specs = []
    for lang in ("bn", "en"):
        for t in titles(conn, lang, per_lang, skip):
            specs.extend(variants(t, lang))
    conn.close()
    for q in BANGLISH:
        specs.append({"q": q, "cat": "banglish", "lang": "bn"})
    for q in NONSENSE_BN:
        specs.append({"q": q, "cat": "nonsense", "lang": "bn"})
    for q in NONSENSE_EN:
        specs.append({"q": q, "cat": "nonsense", "lang": "en"})
    random.shuffle(specs)
    return specs


def main():
    per_lang = int(sys.argv[3]) if len(sys.argv) > 3 else 200
    seed = int(sys.argv[4]) if len(sys.argv) > 4 else 7
    skip = int(sys.argv[5]) if len(sys.argv) > 5 else 0
    specs = build(sys.argv[1], per_lang, seed, skip)
    json.dump(specs, open(sys.argv[2], "w", encoding="utf-8"), ensure_ascii=False, indent=1)
    print("%d queries" % len(specs))
    seen = {}
    for s in specs:
        seen[s["cat"]] = seen.get(s["cat"], 0) + 1
    for k in sorted(seen):
        print("  %-10s %d" % (k, seen[k]))


main()

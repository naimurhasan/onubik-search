# 07 — Cached Snapshot View

The feature old Google had and nobody ships any more: next to each result, a **Cached** link
that opens the copy *you* stored, at the moment you stored it, with the query terms highlighted
and the page scrolled to the section that matched.

It is nearly free here, because [03](03-data-model.md) already stores exactly one copy of every
document body with byte offsets per chunk. The cache view is a different renderer over the same
bytes the snippet generator uses.

## Routes

| Route | Returns |
|-------|---------|
| `GET /cache/{doc_id}` | full stored document, rendered, with a provenance banner |
| `GET /cache/{doc_id}?q=…` | same, with every query term highlighted and a match counter |
| `GET /cache/{doc_id}?q=…&chunk=42` | same, scrolled/anchored to chunk 42 and that chunk outlined |
| `GET /cache/{doc_id}?view=chunks` | the document decomposed into its indexed chunks, each with heading path, token count, language and its score for `q` |
| `GET /cache/{doc_id}?view=raw` | the stored markdown as `text/plain` |
| `GET /cache/{doc_id}?view=terms&chunk=42` | the exact term list the analyzer produced for that chunk |

The last three are the ones that make this more than nostalgia. `view=chunks` and `view=terms`
turn the cache view into the debugging tool for everything in [04](04-text-pipeline.md): when a
document does not match a query it obviously should, you look at the terms the indexer actually
produced. That loop is worth more than any amount of reasoning about tokenizers.

## Rendering path

```
doc_id
  → catalog lookup: (pack_id, offset, len, mime, canonical_uri, snapshot_at,
                     source.licence, source.attribution, noarchive, allow_cache)
  → guard: noarchive or !allow_cache → 404 with an explanation, not a silent empty page
  → pread (offset, len) → zstd single-frame decompress → markdown bytes
  → pulldown-cmark → HTML
  → if q: re-run the SAME analyzer over the body, map term offsets → wrap in <mark>
  → if chunk: wrap the chunk's byte range in a highlighted container with id="chunk-42"
  → wrap in the provenance banner + CSP + lang attributes
```

Highlighting is the subtle part and the reason offsets are carried through the whole pipeline in
[04](04-text-pipeline.md). Do **not** highlight by string search on the rendered HTML: it misses
stemmed matches (`চলছে` matched by `চল`), breaks on markup boundaries, and can inject tags into
attributes. Re-running the analyzer to get `(start_byte, end_byte)` and splicing in the markdown
*before* rendering is correct for stemmed matches and safe by construction.

## Provenance banner

Non-negotiable, and partly a licence obligation:

```
┌────────────────────────────────────────────────────────────────────────┐
│ Onubik cached snapshot · taken 2026-11-01                              │
│ Source: bn.wikipedia.org/wiki/বাংলা_ভাষা  ↗ view live                  │
│ Dataset: wikipedia-bn-20261101 · CC BY-SA 4.0 · <attribution line>     │
│ 7 matches for "ভাষা আন্দোলন"  · jump to first · view chunks            │
└────────────────────────────────────────────────────────────────────────┘
```

CC BY-SA and most open corpora require attribution on redistribution, and serving a cached copy
is redistribution. The `licence` and `attribution` columns on `source` exist so this banner can
never be forgotten — it is rendered from data, not from the developer remembering.

## Safety

Serving stored third-party content from your own origin is the one genuinely dangerous surface in
this project. The stored form is markdown, which removes most of the risk, but:

- **Sanitize** rendered HTML with `ammonia` on a strict allowlist: no `<script>`, `<iframe>`,
  `<object>`, `<form>`, no `on*` attributes, no `javascript:`/`data:` URLs, no inline `style`.
- Serve cache pages under a strict **CSP**: `default-src 'none'; img-src data: https:;
  style-src 'self'; sandbox allow-popups`. If raw-HTML fidelity is ever added, serve it from a
  **separate origin/port** inside a sandboxed iframe — never same-origin as the search UI.
- Rewrite relative links to absolute against `canonical_uri` (the `link` table already has what
  you need), and mark them `rel="noopener noreferrer nofollow"` with an external-link indicator.
- Images: default to not loading remote images (privacy + broken-link noise); offer a
  "load images" toggle.
- Enforce a **decompressed size cap** (e.g. 8 MB) before rendering. Compression bombs are a real
  hazard with attacker-influenced corpora.
- `doc_id` is a hash, not a path. The packfile reader must take `(pack_id, offset, len)` from the
  catalog only — never a path from the URL. No traversal surface at all.
- Honour `noarchive`, `X-Robots-Tag: noarchive`, and per-source `allow_cache = 0`.
- Add `X-Robots-Tag: noindex` on your own cache routes, so you do not become a mirror in someone
  else's index.

## Snippets use the same machinery

The result snippet is the cache view's little sibling, and sharing code keeps them consistent:

1. Read the winning chunk's byte range (one `pread` + one frame decompress).
2. Split into sentences (Bangla `।` aware — see [04](04-text-pipeline.md)).
3. Score each window of 1–3 sentences by: query terms covered, rarest-term presence, term
   proximity, position in chunk.
4. Take the best ~200-character window, expand to sentence boundaries, ellipsize, highlight.

This is deliberately *not* Tantivy's `SnippetGenerator`, which needs the field value and
therefore needs the body in the docstore — the thing [03](03-data-model.md) refuses to do.
Generating from packfile byte ranges keeps the index small *and* gives better snippets, since the
scoring function is yours.

Cost control: 10 results × (1 pread + 1 small decompress) is well inside the 8 ms budget, and
snippet generation parallelises across results.

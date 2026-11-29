# 04 — Text Pipeline (Bangla + English)

The single most important invariant in the whole engine:

> Index-time text and query-time text pass through **the same function**.

Every "why can't it find a document I know is there" bug traces back to a violation of this.
So the pipeline lives in `onubik-text` as pure functions over `&str`, with no I/O and no
Tantivy types, and both the indexer and the query planner call it.

## Stage order

```
raw text
  │ 1. decode + strip        (HTML/wiki markup → markdown, entity decode, control chars out)
  │ 2. normalize             (NFC, Bangla-specific fixes, digit folding, ZWJ/ZWNJ)
  │ 3. sentence split        (for chunking + snippets; Bangla needs ।)
  │ 4. chunk                 (heading-aware, 300–800 tokens, overlap 1 sentence)
  │ 5. segment into tokens   (UAX#29 word boundaries + Bengali rules, both scripts)
  │ 6. per-token script tag  (Bengali / Latin / digit / other)
  │ 7. fold + stem           (lowercase Latin + Snowball; light Bangla suffix stripper)
  │ 8. emit terms with byte offsets
  ▼
terms
```

Steps 2, 3, 5, 6, 7 are pure and individually unit-tested with golden cases. Step 8's byte
offsets are what the highlighter in [07](07-cache-view.md) depends on, so they must survive
every filter — a stemmer that loses offsets breaks highlighting silently.

## 2. Normalization

Shared by index and query. Order matters.

| Step | Why |
|------|-----|
| Unicode **NFC** | Bengali vowel signs and conjuncts have multiple encodings; `NFC` makes `ক্ষ` one thing. Do this first or everything after it is unreliable |
| Strip **ZWNJ (U+200C) / ZWJ (U+200D)** | Bangla web text is littered with them, usually as rendering hacks. They make `বাংলাদেশ` ≠ `বাংলাদেশ` |
| Normalize **nukta forms** | `ড়` can arrive as `ড` + `়` (U+09BC) or as the precomposed U+09DC. NFC handles most; add an explicit map for the known stragglers |
| Fold **Bengali digits** ০–৯ → 0–9 | A user typing `২০২৪` and a document saying `2024` are the same query. Fold in both directions at index time by indexing the ASCII form |
| Normalize **chandrabindu / candrabindu-less** pairs | `চাঁদ`/`চাদ` — fold at the *spelling-correction* layer, not the index layer (folding here loses real distinctions) |
| **Legacy encoding repair** | Pre-Unicode Bangla (Bijoy/Boishakhi ASCII-mapped fonts) still appears in scraped text and renders as Latin garbage. Detect by character-frequency signature and either convert or drop the document. Flag it in ingest stats; do not silently index mojibake |
| Latin: lowercase, strip accents | standard |
| Collapse whitespace, normalize dashes/quotes | standard |
| `normalize(normalize(x)) == normalize(x)` | enforced by a property test — idempotence is the contract |

## 3. Sentence splitting

`unicode-segmentation` does **not** know that Bangla ends sentences with `।` (U+0964 DEVANAGARI
DANDA, used in Bengali too). Out of the box, a Bangla paragraph is one sentence, which destroys
both chunk boundaries and snippet quality.

Rules: break on `।`, `?`, `!`, `…`, and on `.` only when followed by whitespace+uppercase/Bengali
and not preceded by a known abbreviation. Keep the terminator with the sentence so offsets stay
contiguous. Golden-test this with real Bangla paragraphs — it is a 40-line function that
disproportionately affects perceived quality.

## 4. Chunking

- Split at markdown heading boundaries first; a chunk never spans two `##` sections.
- If a section exceeds ~800 tokens, split on sentence boundaries into ~500-token pieces with one
  sentence of overlap, so a fact straddling a boundary is still findable.
- If a section is tiny (< 40 tokens), merge it forward into the next one. Hundreds of
  three-word chunks wreck IDF statistics and bloat the chunk table.
- Record `heading_path`, `anchor`, `start_byte`, `end_byte`, `ord`, and the chunk's own detected
  language (a Bangla article can have an English quotation section).

Why chunks and not whole documents: BM25 normalizes by field length, so a 60-page article is
penalised for every paragraph that is not about the query, and a query matching two unrelated
paragraphs scores as if it matched a passage. Chunking fixes both, makes snippets trivially
local, and is the unit any future embedding/reranker stage will want anyway. The cost is
needing collapse at query time, which is ~20 lines of collector logic.

## 5. Segmentation (tokenization)

Use **pure-Rust UAX#29 word segmentation** (`unicode-segmentation`) plus a Bengali punctuation
and conjunct rule table. It handles Bengali and Latin in one pass, which is precisely why a
single `mixed` field works.

This was originally planned as ICU4C via `tantivy-analysis-contrib`, with the pure-Rust version
as the fallback. **Windows deployment reversed that** (see
[13-deployment-windows.md](13-deployment-windows.md)): ICU4C is a C++ system library — keg-only
on macOS, vcpkg on Windows — and keeping two toolchains in sync for it buys very little here.
ICU's hard-won value is segmenting scriptio continua languages like Thai and Chinese, which are
out of scope. Bengali is space-separated, so the remaining work is punctuation, conjunct
integrity and digit/Latin runs — a rule table you can read and test.

Bangla specifics worth knowing:

- Bengali is written with spaces between words, so segmentation is far easier than Thai or
  Chinese. ICU's main job is punctuation, conjunct integrity and digit/Latin runs.
- Bengali has **no case**, so case folding is a no-op there and must not be applied blindly in a
  way that corrupts conjuncts.
- Hyphenated and `/`-joined compounds should emit both the parts and the joined form.
- Keep a whitelist of Latin tokens inside Bangla text (brand names, `COVID-19`, URLs) unstemmed.

The golden tokenization snapshots below are the safety net for this choice: they are what prove
the rule table matches what you actually want on real Bangla text. If a case turns up that
genuinely needs ICU's locale data, it will show up there as a failing snapshot, with the input
attached — which is a better outcome than a build-system dependency taken on faith.

## 6–7. Script-aware filtering (the `mixed` analyzer)

```
ICU segment
  → for each token: classify script by first strong character
      Bengali → Bangla light stemmer (suffix stripper)
      Latin   → lowercase + Snowball(English)
      Digit   → keep as-is (already folded to ASCII)
      Other   → keep as-is
  → drop zero-length tokens, keep byte offsets
```

This is the deviation from the earlier ChatGPT plan, and it is deliberate. Per-language field
pairs (`title_bn`, `title_en`) mean: every document leaves half the fields empty, field norms are
computed over a corpus half the size, mixed-script documents get split across fields, the query
planner must commit to a language before searching, and the schema doubles. A script-aware
analyzer in one field avoids all of it. Keep a `minimal` analyzer (normalize + segment, no
stemming) registered too, for `title_exact` and `url_text`.

### Bangla light stemmer

No Snowball stemmer exists for Bengali in `rust-stemmers`, and aggressive stemming in a highly
inflected language costs precision. Write a **light suffix stripper** instead: ordered removal of
the common inflectional endings, with a minimum stem length guard (never strip below 3
characters / 2 graphemes) and an exception list.

Suffix families to cover, longest-match first: plural/classifier (`গুলি`, `গুলো`, `রা`, `দের`,
`টি`, `টা`, `খানা`), case (`কে`, `তে`, `য়`, `ের`, `র`, `এর`), verbal (`ছি`, `ছে`, `ছিল`, `বে`,
`ইয়া`, `ইতে`), and emphatics (`ই`, `ও`). Each rule gets a golden test with real word pairs.

Build it as a table-driven pure function so the rule set can be tuned against the nDCG harness
rather than by feel — this is exactly the kind of change where measurement beats intuition, and
where an over-eager rule silently merges unrelated words.

### Stopwords

Do **not** strip stopwords. BM25's IDF already drives `the`/`এবং` to near-zero weight, and
removing them breaks phrase queries (`"to be or not to be"`, `"যা কিছু"`). The only place a
stopword list belongs is as a tiebreaker in the spelling and autocomplete layers.

## 8. Offsets

Every token carries `(start_byte, end_byte)` relative to the chunk, and each chunk carries its
offset into the document body. That chain is what lets `/cache/{doc_id}?q=…` highlight the exact
original characters without storing a second highlighted copy, and what lets the snippet
generator work from a byte range instead of from the index.

## Testing this layer

| Test | Form |
|------|------|
| Normalization idempotence | `proptest`: `normalize(normalize(s)) == normalize(s)` |
| Golden tokenization | `insta` snapshots: ~100 curated Bangla + English + mixed strings → term lists |
| Offset integrity | property: every token's byte range slices back to a substring of the input |
| Stemmer rules | table test: `(word, expected_stem)` pairs, one row per suffix family |
| Sentence split | snapshot over real Bangla paragraphs including `।`, quotes, abbreviations, numerals |
| Index/query symmetry | property: `analyze_query(t) ⊆ analyze_doc(t)` for any text `t` |
| Legacy-encoding detector | fixtures of Bijoy-encoded text must be flagged, not indexed |

The last one — index/query symmetry as an executable property — is the test that prevents the
single most common class of search bug, and almost nobody writes it.

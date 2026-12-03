# 12 — Data Sources

The corpus is **downloaded open datasets**, normalized to markdown. Not personal files, no
crawler in v1.

## The selection criterion nobody mentions

> If a dataset's records do not carry a resolvable source URL, it cannot be used.

Two headline features depend on it: the clickable source link on every result, and the
provenance banner on the cached snapshot. A dataset of raw deduplicated text with no URL
produces results you cannot attribute, cannot link, and (for share-alike licences) cannot
legally serve a copy of. Many popular LLM-training corpora are exactly that shape — perfect for
pretraining, useless for a search engine.

So each candidate dataset gets checked against:

| Check | Requirement |
|-------|-------------|
| **Source URL** | present per record, or reconstructible via a `url_template` (e.g. Wikipedia title → URL) |
| **Licence** | explicit and redistribution-compatible; attribution string available |
| **Structure** | title + body separable; headings survive (markdown/HTML, not flattened text) |
| **Language label** | per record, or detectable reliably |
| **Date** | dump date at minimum, per-document `published_at` preferred |
| **Format** | streamable (parquet / JSONL / XML dump); never requires full in-RAM load |
| **Size** | a subset can be taken deterministically, so the pilot and the full run use the same code |

Record the verdict per dataset in a `SOURCES.md` at the repo root as you go.

## Candidate shortlist

Everything below must be **verified before committing** — availability, exact size, licence and
record schema all drift, and the earlier research report's figures (including a "B-CORE" Bangla
corpus of 16.5M documents / 52 GB) were not verifiable at planning time. Treat the table as a
list to check, not as facts.

### Bangla (dropped 2026-12-02 — English only; kept for history)

| Dataset | Why | URL per record? | Verify |
|---------|-----|-----------------|--------|
| **Bangla Wikipedia dump** | clean, structured, headings, CC BY-SA, URL from title | reconstructible | dump date, article count |
| **MIRACL (bn)** | Wikipedia passages **with human relevance judgments** — your eval set and corpus in one | reconstructible | qrels coverage, passage ids |
| **Mr. TyDi (bn)** | same shape, published BM25 baselines to compare against | reconstructible | baseline numbers |
| **IndicCorp v2 (bn)** | large web+news Bangla | check | licence terms, URL field presence |
| **OSCAR (bn)** | Common Crawl derived; newer releases keep `warc-target-uri` | check per release | which release retains URLs, licence |
| **CC-100 (bn)** | large, simple | likely not | probably fails the URL test |
| **Bangla news datasets** | real-world queries, dates, `published_at` | usually yes | licence is the risk; many are scrapes |
| **Bangla Wikisource / Wikibooks** | long-form, clean | reconstructible | size is modest |

Bangla reality check: high-quality, URL-bearing, licence-clean Bangla text is genuinely scarce.
Expect Bangla to be the smaller half of the corpus, and expect to spend real time on cleaning
(legacy font encodings, boilerplate, near-duplicate news wire copies). That constraint is itself
worth writing about.

### English

| Dataset | Why | URL per record? | Verify |
|---------|-----|-----------------|--------|
| **English Wikipedia dump** | the reference corpus; headings, links, CC BY-SA | reconstructible | use the HTML or cirrus dump to keep structure |
| **BEIR suite** | multiple corpora **with qrels** for evaluation | varies | which subsets to index |
| **MS MARCO (dev)** | 6,980 judged queries; industry reference | passage ids | licence is research-use — check before serving publicly |
| **Stack Exchange data dump** | Q&A, URL from post id, CC BY-SA, excellent for real queries | reconstructible | size per site; pick a few sites |
| **arXiv metadata + abstracts** | clean, dated, CC0 metadata | yes (`abs/` URL) | full text is a separate, messier question |
| **Project Gutenberg** | long-form books, public domain | yes | plain text means no headings |
| **MDN / Rust Book / OpenStax** | technical docs, markdown-native, great for your own use | yes | small but very high quality |

### Suggested v1 mix

1. **MIRACL-bn + Mr. TyDi-bn** — small, but they bring judgments. Index these first; they are
   your ruler.
2. **A BEIR subset or two** (e.g. `nfcorpus`, `scifact`, `quora`) — English judgments, small.
3. **Bangla Wikipedia** (full) — the Bangla backbone.
4. **English Wikipedia** — the bulk tier, truncated to whatever the pilot measurement says fits.
5. **Stack Exchange** (2–3 sites) — real-world query shapes, links, dates, and a different
   document structure to prove the adapter abstraction.

That mix gives: both languages, real judgments for both, link graphs (Wikipedia and Stack
Exchange both have them, which makes `anchor_in` and `static_rank` meaningful), genuine source
URLs, clean licences, and a size knob on tier 4.

## Adapter contract

One module per dataset in `onubik-ingest`, each producing `onubik_core::Doc` values:

```
trait SourceAdapter {
    fn source_meta(&self) -> SourceMeta;
    fn parts(&self) -> Vec<PartId>;
    fn stream(&self, part: PartId, from_cursor: u64) -> impl Iterator<Item = Result<RawRecord>>;
}
```

- `parts()` + `from_cursor` is what makes ingest resumable and parallel.
- Normalisation to markdown, chunking, dedupe and catalog writes are **shared** across adapters —
  the adapter only parses and maps fields. Dataset-specific cleaning logic leaking into the
  shared path is the thing to prevent.
- Every adapter ships a fixture of 20 real records and a snapshot test of the `Doc` it produces.

## Download hygiene

- Each dataset extracts into its own empty directory. Downloads are untrusted input.
- Verify checksums where published; record them.
- Delete the download once ingested — packfiles are the kept copy, and the 90 GB cap has no room
  for both.
- Record in `source`: dump date, licence, attribution, record count, and the `url_template`.
- Take subsets **deterministically** (e.g. `hash(id) % 100 < N`) so the pilot is a true sample of
  the full run and the measurement extrapolates honestly.

## Download manifest

You asked for the links to be ready so the big downloads can happen on the Windows box. Put them
in a checked-in `fetch.toml` so a download is reproducible on either machine rather than being a
command someone remembers:

```toml
[[dataset]]
name       = "wikipedia-bn"
url        = "https://dumps.wikimedia.org/bnwiki/latest/bnwiki-latest-pages-articles.xml.bz2"
dest       = "downloads/wikipedia-bn"
licence    = "CC-BY-SA-4.0"
url_template = "https://bn.wikipedia.org/wiki/{title}"
sha256     = ""
```

`onubik fetch` reads it, downloads with resume, verifies the checksum, extracts into its own
empty directory, and writes the `source` row from the manifest. Checksums go in once a file is
downloaded and verified — the dumps are mutable under `latest/`, so pinning a dated dump
directory instead is better where you can.

### Verified 2026-11-29

All of these returned HTTP 200 on the date above. Sizes are compressed download sizes.

| Dataset | Link | Size |
|---------|------|------|
| **Bangla Wikipedia** articles | `https://dumps.wikimedia.org/bnwiki/latest/bnwiki-latest-pages-articles.xml.bz2` | **0.51 GB** |
| **English Wikipedia** articles | `https://dumps.wikimedia.org/enwiki/latest/enwiki-latest-pages-articles.xml.bz2` | **24.1 GB** |
| Wikimedia **HTML** dumps (headings survive intact; prefer these if the parser allows) | `https://dumps.wikimedia.org/other/enterprise_html/` | varies |
| Dated dumps (pin these instead of `latest/`) | `https://dumps.wikimedia.org/bnwiki/` · `https://dumps.wikimedia.org/enwiki/` | — |
| **MIRACL** — Bangla queries + human judgments | `https://huggingface.co/datasets/miracl/miracl` | small |
| **MIRACL corpus** — the passages those judgments refer to | `https://huggingface.co/datasets/miracl/miracl-corpus` | medium |
| **Mr. TyDi** — Bangla, published BM25 baselines | `https://huggingface.co/datasets/castorini/mr-tydi` | small |
| **TyDi QA** — Bangla QA passages | `https://huggingface.co/datasets/google-research-datasets/tydiqa` | small |
| **BEIR / scifact** — English judgments | `https://huggingface.co/datasets/BeIR/scifact` | small |
| **BEIR / nfcorpus** — English judgments | `https://huggingface.co/datasets/BeIR/nfcorpus` | small |
| **Stack Exchange** data dumps | `https://archive.org/details/stackexchange` | per-site |

Notes:

- English Wikipedia's 24 GB `.bz2` expands to roughly 110 GB of XML, of which article text after
  stripping wikitext markup is on the order of 60–70 GB. That is the size knob for the whole
  project: take a deterministic fraction of it to hit whatever the Phase 3 measurement says fits.
- Bangla Wikipedia is only ~0.5 GB compressed. Bangla will be the small half of the corpus no
  matter what you do — plan around that rather than hunting for a corpus that does not exist.
- Prefer the **enterprise HTML dumps** over `pages-articles` XML if the adapter can handle them:
  wikitext parsing is a genuine time sink, and HTML preserves the heading structure that
  chunking in [04](04-text-pipeline.md) depends on.
- Download the 24 GB dump **on the Windows box, onto the HDD**, not on the Mac — the HDD is the
  right place for a large sequential file, and it avoids a second 24 GB transfer over the LAN.
  Delete it once ingested.
- Use a resumable downloader (`aria2c -c`, or `curl -C -`). A 24 GB download that fails at 90%
  with no resume is a bad evening.
- HuggingFace datasets download through `hf`/`huggingface-cli` or plain HTTPS from the repo's
  file listing. On Windows, use a modern Python in a venv rather than fighting a system Python.

## English-only corpus manifest

Moved to [15 — English Corpus Manifest](15-english-corpus-manifest.md): the per-dataset download
pages, verified sizes and document counts for the English-only VPS corpus.

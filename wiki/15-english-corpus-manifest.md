# 15 — English Corpus Manifest

Checked 2026-12-02.

Bangla is **dropped**. One language, one analyzer, one relevance ruler — covering every language
was the thing that made the corpus unaffordable and the evaluation unmeasurable. The Bangla
shortlist in [12 — Data sources](12-data-sources.md) is kept only as history.

Sizes marked ✓ are the `Content-Length` the server returned on the date above. Sizes marked ~ are
estimates from the project's own per-document measurements and must be confirmed by a HEAD request
before you budget disk for them. Document counts are the publisher's own figures.

| Title | Category | Download page | Size (GB) | Docs (M) | ✓ |
|-------|----------|---------------|----------:|---------:|:-:|
| Wikipedia — English articles | Encyclopedia | [dumps.wikimedia.org/enwiki/latest](https://dumps.wikimedia.org/enwiki/latest/) | 25.9 | 7.1 | ✓ |
| Wikimedia Enterprise HTML — enwiki | Encyclopedia | [dumps.wikimedia.org/other/enterprise_html/runs](https://dumps.wikimedia.org/other/enterprise_html/runs/) | ~100 | 7.1 | |
| Wikidata entities (JSON) | People · orgs · things | [dumps.wikimedia.org/wikidatawiki/entities](https://dumps.wikimedia.org/wikidatawiki/entities/) | 157 | 118 | ✓ |
| GeoNames allCountries | Places | [download.geonames.org/export/dump](https://download.geonames.org/export/dump/) | 0.42 | 13 | ✓ |
| OpenStreetMap planet PBF | Places | [planet.openstreetmap.org/pbf](https://planet.openstreetmap.org/pbf/) | ~85 | ~60 named | |
| PubMed annual baseline | Medicine | [ftp.ncbi.nlm.nih.gov/pubmed/baseline](https://ftp.ncbi.nlm.nih.gov/pubmed/baseline/) | ~45 (1,334 files) | 38 | ✓ count |
| PMC Open Access full text | Medicine | `s3://pmc-oa-opendata` · [id list](https://ftp.ncbi.nlm.nih.gov/pub/pmc/PMC-ids.csv.gz) | ~60 | 5.5 | |
| ClinicalTrials.gov studies | Medicine | [clinicaltrials.gov/api/v2/studies](https://clinicaltrials.gov/api/v2/studies) | ~6 | 0.54 | ✓ |
| Caselaw Access Project | Legal | [static.case.law](https://static.case.law/) | ~40 | 6.9 | ✓ |
| CourtListener bulk CSV | Legal | [bulk-data listing](https://com-courtlistener-storage.s3-us-west-2.amazonaws.com/list.html?prefix=bulk-data/) | ~120 | ~10 | ✓ |
| SEC EDGAR filings | Financial | [sec.gov/Archives/edgar/full-index](https://www.sec.gov/Archives/edgar/full-index/) | ~500 (all years) | ~16 | ✓ |
| Open Food Facts products | Products | [static.openfoodfacts.org/data](https://static.openfoodfacts.org/data/) | 13.8 | 4.0 | ✓ |
| Open Library dump | Products · books | [openlibrary.org/developers/dumps](https://openlibrary.org/developers/dumps) | ~10 | 42 | |
| OpenAlex works | Research papers | [help.openalex.org/access/snapshot](https://help.openalex.org/access/snapshot/) | ~350 | 270 | |
| arXiv metadata + abstracts | Research papers | [info.arxiv.org/help/bulk_data](https://info.arxiv.org/help/bulk_data/) | ~5 | 2.6 | |
| Stack Exchange data dumps | Q&A | [archive.org/details/stackexchange](https://archive.org/details/stackexchange) | ~90 | ~60 posts | |
| Project Gutenberg | Books | [gutenberg.org/ebooks/offline_catalogs.html](https://www.gutenberg.org/ebooks/offline_catalogs.html) | ~1 | 0.075 | |
| GDELT 2.0 — English news | News · events | [masterfilelist.txt](https://data.gdeltproject.org/gdeltv2/masterfilelist.txt) | ~2,500 cumulative | ~500 | ✓ |

## Access gotchas

| Source | What bites |
|--------|-----------|
| SEC EDGAR | 403 unless the request carries a descriptive `User-Agent` including a contact email |
| Wikidata | `latest-all.json.bz2` has been reported truncated; the `.gz` is 157 GB and is the one to trust |
| PMC | the old `pub/pmc/oa_bulk/` FTP path **404s now**; the S3 bucket is one prefix per PMCID, so bulk means millions of small GETs |
| OpenAlex | anonymous `aws s3 sync s3://openalex/data --no-sign-request`; sync `data/works/` only, not the whole bucket |
| arXiv / Stack Exchange | full-text arXiv is requester-pays S3; Stack Exchange is per-site archives, not one file |
| Jobs | **no open bulk dataset exists** — USAJOBS and Adzuna are rate-limited APIs with no redistribution right. Drop the category or crawl it. |

## Fetch order on the VPS

GDELT first (append-only, so start its clock early), then Wikipedia HTML, Wikidata, GeoNames,
PubMed, CAP, EDGAR, OpenAlex works, Stack Exchange, Open Food Facts, Gutenberg. Everything goes
through `onubik fetch` + `fetch.toml`, and each download is deleted once its packfiles exist — 2 TB
does not hold both the downloads and the stores.

## Storage: why no 3 TB staging disk is needed

Two facts kill the staging problem.

**1. GDELT is a frontier, not a corpus.** The master file list gives event rows, mention rows and
GKG rows — article **URLs plus metadata**, not article text. The ~2,500 GB cumulative figure is
10 years of 15-minute CSV zips, and nothing in it is a document you would index. GDELT's role here
is to supply URLs and dates; the text only exists if a crawler fetches it, which is a separate
decision with a separate cost. Download the last N months of zips only, extract the URL rows,
delete the zips. Peak disk: one zip at a time.

**2. Every other source streams.** The pipeline already reads dumps as streams and writes
packfiles + index as it goes, so the download is deleted as soon as its packfiles exist. Peak
staging is therefore **the largest single file**, not the sum of all of them:

| Source | Single-file landing requirement |
|--------|-------------------------------:|
| Wikidata `latest-all.json.gz` | 157 GB |
| OSM planet PBF | ~85 GB |
| Wikipedia enwiki articles | 26 GB |
| Open Food Facts JSONL | 14 GB |
| Everything else | chunked — PubMed is 1,334 files, OpenAlex is partitioned, EDGAR is per-filing |

So **~200 GB of scratch** covers the worst case, and 160 GB of it exists only while Wikidata is
being ingested. A separate 3 TB HDD buys nothing; a temp directory on the same NVMe does the job
and ingests faster.

### Does 1 TB fit?

| Tier | Stores (index + packs + catalog) |
|------|---------------------------------:|
| Wikipedia, Wikidata, GeoNames, PubMed, CAP, EDGAR, OpenAlex, OFF, Gutenberg | ~261 GB |
| Scratch, held transiently | ~200 GB peak |
| Headroom for merges, a rebuild of one tier, OS | ~150 GB |
| **Total on 1 TB** | **~610 GB — fits** |

1 TB fits the plan as written. It stops fitting the moment news article **text** is crawled from
GDELT's URLs: at 13 KB of text per article and 0.6× for index+packs, 100M crawled news articles is
~780 GB of stores on its own. That is the decision to make consciously — news text, not GDELT
metadata, is what forces 2 TB.

Recommended: one NVMe volume, 2 TB if news text is in scope, 1 TB if GDELT stays metadata-only.
No HDD in either case.

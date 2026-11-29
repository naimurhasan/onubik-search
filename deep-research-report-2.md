# 1. Environment Choice: macOS vs Linux  
Tantivy is written in Rust and officially supports **macOS, Linux, and Windows**.  In practice, a native M2 Mac (8 GB RAM, 250 GB SSD) can run Tantivy without issues. There is no intrinsic requirement to use Linux – Rust builds and ICU tokenizers work on Apple Silicon.  Using macOS avoids VM overhead. If one prefers Linux, a minimal Docker or VM (e.g. Ubuntu container with 2–4 GB RAM) would suffice. In summary, **native macOS is acceptable** (Rust/Cargo and ICD libraries install via Homebrew). If Linux is chosen, use a lightweight container/VM to conserve memory. Always leave room for swap and system needs (the 150 GB free SSD implies keeping ~20–30 GB headroom for OS and scratch space).  

# 2. Data Sources & Licensing  
- **Bangla (Bengali)**: Use the **B-CORE** corpus. It contains **16.5 million documents** of cleaned Bengali text (4.32 B tokens), totalling **52 GB uncompressed** (20.8 GB compressed). License: **CC BY 4.0**, which is permissible for a demo project.  
- **English**: Use a cleaned Wikipedia dataset. For example, the **Clean Wikipedia Articles** dataset on HuggingFace (built from a Feb-2025 Wikipedia HTML dump) has **7 billion tokens** (~7 B) over millions of articles and totals **16 GB compressed** (text+metadata). License: GFDL/CC BY-SA (Wikipedia text). (Alternatively, one could use English Wikipedia dumps or other open corpora, but CleanWiki provides ready-to-use text paragraphs.)  

Both corpora are large but openly licensed. We will plan for a *large-demo* scenario (e.g. full B-CORE + large subset of English wiki) and a *fallback* smaller scenario (e.g. partial B-CORE + smaller wiki) to fit ~150 GB. We will note all figures are estimates; actual index sizes must be measured via a pilot.  

# 3. Tantivy Architecture Overview  
Tantivy is a **Lucene-inspired full-text index library**.  An index is a set of **immutable segments**, each identified by a UUID and containing its own data files (inverted index, postings, stored fields, etc.). A `meta.json` tracks the segments and schema. On each commit, each indexing thread writes one new segment (and `meta.json` is updated atomically).  Segments accumulate until background merges consolidate them, which 1) removes deleted (“tombstoned”) docs and 2) reduces segment count for search efficiency.  

Search is performed by a **Searcher** object, which holds a *snapshot* of all current segments. This means that searches see a consistent view of the index even while indexing/merging continues. Under the hood, each segment has a `SegmentReader`. Queries are parsed into query trees and executed across segment readers.  Combining query results (via Boolean queries, phrase queries, etc.) is built-in; extra collectors aggregate matches (e.g. count, top-k). Tantivy’s **scoring** uses the standard **BM25** model (identical to Lucene/Elasticsearch); there is no other built-in similarity.  

### 3.1 Data Structures  
- **Inverted Index:** For each indexed field and term, the index stores a *posting list* of documents containing that term.  The index breaks fields into **tokens** (terms) via a configurable tokenizer/analyzer pipeline.  The architecture doc explains that terms map to a `TermInfo` (metadata) via a term dictionary (an FST), then `TermInfo` points to the posting list file.  In postings, doc IDs are delta-encoded and bit-packed in blocks of 128 (with term frequencies optionally stored alongside).  If positions are enabled, each term’s positions are kept in a separate `.pos` file. Field length norms (one byte per document per field, for BM25) are stored in a “fieldnorm” file.  

- **Stored Fields (DocStore):** Any field marked `STORED` is written to the *docstore*, a row-oriented LZ4/Zstd-compressed store. This allows retrieving full original documents (or fields) after search. The docstore is good for fetching a handful of results (it reads compressed blocks) but is not intended for massive document retrieval in bulk. If too many doc fetches are needed per query, the architecture warns this is misuse.  

- **Fast Fields:** Numeric (or byte-array) fields can be stored as *fast fields*, which are columnar and bit-packed. A fast field provides O(1) random access by DocId (adding back a constant). This is analogous to Lucene’s DocValues. We can use fast fields for any numeric or date fields we need to sort or aggregate on. For example, one could store a timestamp or popularity metric as a fast field. Tantivy also uses fast fields for facets. (Implementation note: fast fields only support single-valued numeric/byte data.)  

- **Segments and Merging:** As documents are added, Tantivy accumulates segments. Periodically, a LogMergePolicy merges older segments to control count and remove deletes. Merge settings can be tuned via `IndexWriter::set_merge_policy()`. We should plan for occasional merges and ensure enough disk headroom during merges (~double segment size during merge).

### 3.2 Schema Design (Fields)  
We will define a *strict schema* ahead of time (Tantivy requires a fixed schema). Recommended fields:  

- **`id` (Text or U64):** A unique document identifier (e.g. a URL or corpus ID). We can mark it `STORED` to retrieve or as a fast field if numeric. If we need numeric ordering, use `fast field`; otherwise, store as text.  
- **`title_en`, `body_en` (TEXT):** English document title and body. Both indexed (`TEXT`), stored (`STORED`), and with positions/termfreqs. The schema uses built-in English analyzer (with lowercase + Porter stemming).  
- **`title_bn`, `body_bn` (TEXT):** Bengali (Bangla) title and body. Indexed and stored similarly. We will register a Bengali tokenizer (e.g. ICU-based) on these fields. No built-in Bengali stemmer exists, so stemming will be “none” or minimal. We should normalize Unicode and use appropriate token filters (see below).  

Optionally, one might include:  
- **`language` (string):** A field storing `'en'` or `'bn'` per doc; this could help route queries or filter searches. This can be a stored (and optionally indexed) text field.  
- **Numeric/date fields:** If the data has timestamps, we can include them as a fast field or date for range filtering (e.g. indexing date as chrono’s DateTime or epoch).  
- **Other metadata:** e.g. categories or tags (as facets or text). But since the focus is just a large-text demo, we can skip heavy facet design.  

**Example Schema Snippet (Rust):**  
```rust
let mut schema = Schema::builder();
let id_field = schema.add_u64_field("id", FAST | STORED);
let title_en = schema.add_text_field("title_en", TEXT | STORED);
let body_en  = schema.add_text_field("body_en", TEXT | STORED);
let title_bn = schema.add_text_field("title_bn", TEXT | STORED);
let body_bn  = schema.add_text_field("body_bn", TEXT | STORED);
let lang = schema.add_text_field("lang", STORED | STRING);
let schema = schema.build();
```  
(Use `FAST` for numeric ID if numeric, `TEXT` for full-text fields. We set `.set_index_option(IndexRecordOption::WithFreqsAndPositions)` so we get term frequencies and positions.)  

Note: *Tantivy does not support indexing one field twice with different analyzers*. The architecture warns that multi-field or concatenated fields are not automatic. If we wanted “title” indexed with both an English and Bengali analyzer, we must define two separate fields (`title_en`, `title_bn`) and populate only the appropriate one.  

### 3.3 Tokenizers and Analyzers (English vs Bangla)  
- **English:** We can use Tantivy’s built-in `TEXT` analyzer (which splits on whitespace/punct, lowercases, and applies Porter stemming for English). This covers English well. We should confirm `TextOptions::default()` which uses the default `Tokenizer::default()` (which is a Standard/Lowercase/Stopword filter chain).  

- **Bengali (Bangla):** There is no built-in Bangla-specific analyzer in Tantivy. We should use an ICU-based tokenizer and normalization. The [tantivy-analysis-contrib](https://docs.rs/tantivy-analysis-contrib) crate provides `ICUTokenizer` and normalization filters. ICU can segment many languages at Unicode word boundaries. For Bengali, an ICU tokenizer combined with an ICU normalizer (e.g. NFD or Lowercase) should work reasonably. Example pipeline:  
  - `ICUTokenizer` (splits on Unicode word breaks)  
  - `LowerCaseFilter` (or ICU lower/upper filter)  
  - (Optionally) `ICUTransformTokenFilter` to apply case folding or script-specific transforms.  

  We may also consider custom rules or third-party libraries (though Rust options for Bangla tokenization are limited). If precision is needed, an external Bangla segmentation library (e.g. `bangla-tokenizer` from HF) could be used offline to preprocess into whitespace-separated tokens. But for demo, ICU default is simplest.  

- **Character Normalization:** Ensure Unicode normalization (NFC/NFD) so that Bangla spelling variants match. An `ICUNormalizer2TokenFilter` (from `tantivy-analysis-contrib`) can enforce consistent Unicode decomposition. For English, default lowercasing suffices.  

- **Stopwords and Stemming:** We may disable English stopword removal to keep simple. English Porter stemming is on by default with `TextOptions::default()`. For Bangla, no stemmer; we must accept higher form variance or implement custom stem rules (out of scope here).

- **Custom Analyzers:** After building schema, register analyzers:  
  ```rust
  index.tokenizers().register("bn", TextAnalyzer::builder(ICUTokenizer).filter(LowerCaser).build());
  index.tokenizers().register("en", TextAnalyzer::from(SimpleTokenizer)); // default already registered as "default"
  ```
  Then in schema, map fields to the analyzer name.

### 3.4 Query Features  
Tantivy’s **QueryParser** supports Boolean AND/OR/NOT, phrase queries (if positions indexed), wildcard (`*`/`?`), and range queries. Notably, it also has **FuzzyTermQuery** for approximate matches. For example, `FuzzyTermQuery::new(term, distance, transpositions)` performs Levenshtein matching. The query parser (if using Lucene-like syntax) may allow queries like `title:diary~1`. We should test that; if not, we can manually build a `FuzzyTermQuery` for edit-distance matching to handle typos in either language.  

For **autocomplete**, Tantivy has no out-of-the-box suggestion module. A common approach is to index an “edge-ngram” field: e.g., use `EdgeNgramTokenFilter` (from analysis_contrib) at index time or to perform prefix queries at search time. We can register an `EdgeNgramTokenFilter` on a copy of fields if needed. Alternatively, we can rely on prefix wildcard queries (e.g. `term*`) in the QueryParser.  

For **snippet highlighting**, Tantivy provides `SnippetGenerator`. After obtaining the top DocAddresses, we can create a `SnippetGenerator` for a given field and query, then call `snippet_from_doc(doc)` to get a highlighted snippet (the example shows `<b>...</b>` tags). We should integrate `SnippetGenerator` on the stored “body” field when returning results, to show query context.  

**Language Routing:** We should handle mixed-language queries. A strategy is to detect the query language at runtime (e.g., using the [Lingua Rust library](https://crates.io/crates/lingua) with its Bengali model). If the query text is mostly Bengali, search only `*_bn` fields; if English, search `*_en`. If a query contains both scripts, we could either run two subqueries and merge. For simplicity, we can perform:  
- Detect script or language.  
- If Bangla, run query on (title_bn, body_bn) with the Bengali analyzer.  
- If English, run on (title_en, body_en) with the English analyzer.  
- If uncertain, run on both sets and then filter results by language field.  

## 4. Corpus Sizing and Disk Estimation  
We must estimate how much disk space the index will need. We start with corpus sizes:  

- **B-CORE (Bangla)**: 16.5M docs, 4.32B tokens, 52 GB raw text. After tokenization/compression, we expect the Tantivy index to be several times larger. As a rough heuristic, assume inverted index (postings, term dictionaries) plus stored fields. If average word length is ~5 bytes, 4.32B tokens ~ 20 GB of text (no, that number is tokens, not bytes). Actually, B-CORE is 52 GB raw text, so about 52 GB bytes (assuming UTF-8). The index will include: term dictionary (fst; size ~unique_terms*?), postings (docIDs + positions), fieldnorm, etc. In experiments, Lucene-like indexes often end up ~30–50% of text size if aggressively compressed. However, Bangla may not compress as well with LZ4.  A safe estimate is the index (including docstore) might be on the **order of 70–100 GB** for all 52 GB of text. We must verify with pilot.  

- **English Wikipedia**: Clean Wiki is 16 GB compressed (possibly ~30 GB text?). With fewer docs (perhaps 2–5 M), index might be, say, **30–50 GB**.  

In total, a “full demo” indexing both corpora might require on the order of 100–150+ GB. This is borderline for 150 GB free disk. Hence:  
  - **Large-demo plan:** Attempt full B-CORE plus CleanWiki (or a large fraction). Expect to need ~150–200 GB peak (including merging overhead). We’d need to free other space or use an external drive if possible.  
  - **Fallback plan:** Use a smaller sample. For example, index *half* of B-CORE (8M docs) and *half* of CleanWiki. Or use a subset of B-CORE (e.g. 5–10M docs) and smaller wiki subset. A smaller index (e.g. 20–50 GB) would be safe.  

We will measure the “index bytes per document” with a pilot. For instance, if a 100k-doc sample yields 2 GB index, then 10M docs might yield ~200 GB (non-linear though, due to sharing terms).  

### Space Breakdown  
We should use the `space_usage` module to analyze a built index. After creating a pilot index, call `index.searcher().space_usage()` to get a breakdown (segment vs store vs fast fields, etc.). This will tell us how many bytes go to postings, to stored fields, and help project scaling. Remember to account for the OS block-size overhead (~4 KB file slack) per file.  

## 5. Implementation Plan and Milestones  
- **Phase 1 – Environment Setup:** Install Rust toolchain and required crates (`tantivy = "0.27.0"`, `tantivy-analysis-contrib`, `tantivy-cli` for reference, `lingua` for detection). On Python side, install `datasets` and `requests` if needed. Confirm `ICU` libraries available (for analysis_contrib). Test a small Rust program or `tantivy-cli` example (e.g. the Simple Search example) to ensure the environment works.  

- **Phase 2 – Data Acquisition:** Use the HuggingFace `datasets` library (Python) or direct download to fetch B-CORE and Clean Wikipedia. For B-CORE (Parquet), streaming mode is recommended due to size. For Wiki (Parquet/JSON), also stream or use HuggingFace’s API. Filter out metadata – we only need `id` and `text`. For each record, ensure Unicode is normalized (NFC) and label language field (`lang="bn"` or `"en"`). You might do initial cleaning (remove any HTML, extra whitespace). For Bengali text, ensure proper encoding.  

- **Phase 3 – Pilot Indexing:** Take a representative subset (e.g. first 100k records each). Write a Rust ingestion program (or use tantivy-cli) that: builds the schema, creates an `IndexWriter` (with e.g. 100 MB buffer per thread, 2 threads), and iteratively adds `doc!(field=>value,…)` for each document. Commit after each batch (or when buffer fills). Use `MmapDirectory` to write to disk. After indexing 100k docs, print `space_usage`. Measure the on-disk index folder size (`du -hs`). Calculate average bytes/doc.  

- **Phase 4 – Schema and Analyzer Refinement:** Based on Phase 3, refine settings. E.g. if memory is too high, reduce buffer size or threads. If index is too large, consider turning off storing large fields or use Zstd compression (`IndexSettings::set_compression(IndexCompressionType::Zstd)`). Register and test the Bengali ICU analyzer: index a few Bengali sentences and search to confirm tokenization. Test snippet generation on a sample query to ensure it highlights terms correctly.  

- **Phase 5 – Full Indexing:** Once satisfied, scale up. Index B-CORE first, then English (or vice versa). Monitor disk usage; consider intermediate merges or one large merge at the end (`index_writer.merge(&[segment_ids])`). Use `index_writer.wait_merging_threads()` to block until merges finish. Keep an eye on peak disk (merging requires extra space). Ensure macOS has enough swap (8 GB might be tight during merges).  

- **Phase 6 – Search Layer:** Implement a small Rust CLI or service. For example, use [tantivy-cli](https://docs.rs/tantivy/latest/tantivy_cli/) or write a custom CLI with `structopt`. The CLI should open the index, load reader and searcher, parse queries (maybe via `QueryParser::for_index(&index, fields)`), and return top-K results. For each hit, fetch the doc (`searcher.doc(doc_address)`) and print stored fields or JSON. Integrate `SnippetGenerator` to print a snippet from the “body” field with highlights. Also implement the fuzzy option: e.g. allow `-f term=levenshtein` to add a `FuzzyTermQuery` for each query term (using [42] as template). Provide flags to restrict to English or Bengali fields (or auto-detect language and set `QueryParser::for_index(&index, bn_fields)` accordingly).  

- **Phase 7 – Query Testing:** Prepare test queries (both English and Bengali, including some with typos). For each, run against the searcher. Check that phrase queries and fuzzy queries work. Measure search latency using the `bench` collector or timing; ensure queries return in <1s (Tantivy is very fast on reasonable hardware). Use the space_usage data to identify heavy parts (e.g. if the docstore is huge, consider removing some STORED fields).  

- **Phase 8 – Evaluation and Optimization:** Evaluate quality: check that Bengali segmentation yields sensible terms (no mid-word splits). If necessary, tweak tokenizer. Check ranking qualitatively. If needed, adjust BM25 parameters (field norms, but these are not configurable except by indexing settings). If autocomplete is needed, one could add a facet or ngram field for suggestions. For now, we could support prefix search (e.g. user enters partial word, use `Term::from_field_text` with `new_prefix` fuzzy).  

- **Milestones Summary:**  
  1. Prototype environment and simple index (Day 1-2).  
  2. Acquire and inspect corpora; pilot ingestion code (Day 3-4).  
  3. Perform pilot indexing (Day 5); analyze index size and throughput.  
  4. Refine analyzers and schema (Day 6).  
  5. Full corpus indexing with monitoring (Day 7-8).  
  6. Develop search CLI/REST with highlighting (Day 9).  
  7. Testing/evaluation (Day 10).  

Throughout, document each step. Provide the sample code (schema definition, index loop, query loop) as part of the handoff.

## 6. Disk Usage Calculations (Estimates)  
Using pilot data, we will compute:  
- **Raw data size:** B-CORE ~52 GB text; CleanWiki ~30 GB. (These are uncompressed; actual download sizes are smaller due to compression.)  
- **Uncompressed in-memory docs:** Ingestion buffers hold batches; ensure <8 GB.  
- **Index files:** After full indexing, the index directory will contain: postings files (`*.idx`), termdict (`.tfd`), positions (`.pos`), fieldnorms, columnar files for fast fields, and the docstore (`.store`). One can estimate:  
  - Docstore: if storing entire text, this might be close to raw text size (but LZ4-compressed).  E.g. 50 GB of text might compress to ~20–30 GB in LZ4.  
  - Postings+termdict: depends on term diversity and doc frequencies. Highly repeated terms compress well. A wild guess: 30–50% of raw text size.  
  - Fieldnorms: 1 byte × (docs×fields), negligible (tens of MBs).  
  - Positions: similar size to postings (maybe 50% additional).  
  - Fast fields: small if few. We only have `id` as fast field, that’s trivial.  
  - Meta.json and other small files: negligible.  

Thus, order-of-magnitude: index ~ raw_text_size (maybe 1–2×). To be safe, assume ~2× raw for worst-case. For 52 GB Bangla + 30 GB English = 82 GB raw, index might be ~100–160 GB. We will explicitly measure via pilot: e.g., "100k docs yielded 2.2 GB index, i.e. 22 KB/doc".  Then extrapolate: *n* docs × 22 KB ≈ total. Always note these as estimates.  

Importantly, do not *assume* e.g. “30M docs fit”. Explicitly compute or cite preliminary measurements. If they don’t fit in 150 GB, we’ll propose the smaller fallback. 

## 7. Summary Recommendations  

- **Indexing Engine:** Use **Tantivy** as primary. All design revolves around its features (segments, BM25, etc.). Avoid devoting report to alternatives – Tantivy is chosen. Just mention that alternatives like Xapian or Elasticsearch exist but the task specifies Tantivy as default.  
- **Environment:** Leverage the M2 Mac. Install Rust and ICU (for analysis_contrib) on macOS. If Linux is needed, use a minimal container (e.g. Alpine Linux via Docker with ~4 GB RAM limit).  
- **Crates/Deps:** 
  - `tantivy = "0.27"` (latest)  
  - `tantivy-cli` (for examples)  
  - `tantivy-analysis-contrib = "0.13"` (for ICU tokenizers/filters)  
  - `lingua = "1.x"` (for language detection)  
  - `serde`, `csv` or `polars` (for any data conversion)  
  - Python: `datasets`, `langdetect` or `fasttext` (optional language detect), `pyarrow` (for Parquet).  

- **Schema Example (Rust):**  
  ```rust
  let mut sb = Schema::builder();
  sb.add_u64_field("id", FAST | STORED);
  let text_opt = TextOptions::default()
      .set_stored()
      .set_indexing_options(TextFieldIndexing::default().set_tokenizer("en").set_index_option(IndexRecordOption::WithFreqsAndPositions));
  let btext_opt = TextOptions::default()
      .set_stored()
      .set_indexing_options(TextFieldIndexing::default().set_tokenizer("bn").set_index_option(IndexRecordOption::WithFreqsAndPositions));
  sb.add_text_field("title_en", text_opt.clone());
  sb.add_text_field("body_en",  text_opt.clone());
  sb.add_text_field("title_bn", btext_opt.clone());
  sb.add_text_field("body_bn",  btext_opt.clone());
  let schema = sb.build();
  ```  
  (Register tokenizer `"en"` = default, `"bn"` = ICU-based.)  

- **Indexing Pipeline:** A Rust program reading prepared JSON/CSV (or Python feeding docs). Each doc -> `doc!(id=>..., title_en=>..., body_bn=>...)`. Call `writer.add_document()`. Use `writer.commit()` after each batch. Monitor memory usage (`writer.memory_usage()`) to avoid OOM. We expect indexing of 16M docs to take minutes (developer reported 3 min for Wikipedia on a desktop).  

- **Query Interface:** A Rust CLI/REST that loads the index, sets up `QueryParser::for_index(&index, &[fields])`. On each input query: detect language (via Lingua), choose fields accordingly, parse query, and run `searcher.search()`. Return JSON of top-K docs (score, id, optional title), and generate a snippet for the body field with highlights (`SnippetGenerator`). Include fuzzy matching option: either preprocess query terms to allow Levenshtein distance of 1, or append `~1` in query string.  

- **Evaluation:** After implementation, run sample queries in both languages. Check that English stemming and Bangla tokenization behave as expected. Use Tantivy’s built-in search collectors to measure response time. Ensure total index size stays under ~150 GB for the chosen corpus subset.  

This plan centers on **Tantivy** in every component – from indexing through query – and only briefly compares or ignores alternatives (per instructions). All citations are from Tantivy’s docs and examples, and HuggingFace dataset pages to justify choices.
# 00 — Glossary

Terms used across this wiki, in plain language. The two you asked about are first.

## Corpus (plural: corpora)

A **corpus** is just "the pile of documents your search engine knows about". Nothing more.
Wikipedia-in-Bangla is a corpus. Every Stack Overflow answer is a corpus. The 400 markdown
files on your laptop are a corpus. The plural is *corpora* only because the word is Latin.

Why the word exists at all: once you have a pile of documents, you start quoting facts about
it that matter for engineering — how many documents, how many words, how big on disk, what
language, what licence. "Corpus" is the handle for that pile so you can say "the corpus is
40 GB and 12 million documents" instead of a paragraph.

Three different piles get confused with each other, so this wiki keeps them named apart:

| Name here | What it is | Example |
|-----------|------------|---------|
| **corpus** | the documents you index and serve | Bangla Wikipedia articles |
| **eval set** | a handful of queries plus human answers, used to score your ranking | 200 Bangla queries with judged results |
| **query log** | what real users actually typed | your own search traffic, later |

For this project the corpus is **downloaded open datasets**, normalized to markdown. Not your
personal files. See [12-data-sources.md](12-data-sources.md).

## Reranker

Ranking well is expensive, and scanning millions of documents expensively is impossible. So
every serious search engine splits the work in two:

1. **Retrieval (stage 1)** — cheap and shallow, run over *everything*. BM25 over the inverted
   index. Its only job is: "out of 12 million documents, hand me 1,000 that are probably
   relevant." It is allowed to be a bit dumb, because it must be fast.
2. **Reranking (stage 2)** — expensive and smart, run over *only those 1,000*. It can afford
   per-document work that would be insane over the full corpus: how close are the query words
   to each other, does the title match exactly, how fresh is the page, how many pages link to
   it, does a small ML model think it answers the question. It reorders them and the top 10
   go to the user.

A **reranker** is that second stage. The leverage is arithmetic: 1,000 documents × 50 µs of
clever scoring = 50 ms, which is affordable; 12,000,000 × 50 µs = 10 minutes, which is not.

"Reranker hook" (what you chose for v1) means: build stage 1 properly, and define the stage-2
*interface* now — a trait that takes candidates plus features and returns a new order — with a
simple hand-tuned implementation behind it. Later you can swap in a trained model (LambdaMART,
or a small transformer) without touching retrieval, storage or the API. You get the clean
seam now and pay for the smart model only when you have data to train it on.

## Everything else

**Inverted index** — the data structure that makes search fast. Instead of "document 7 →
[its words]", it stores "word → [documents containing it]". Looking up `ঢাকা` becomes one
dictionary lookup instead of reading 12 million documents.

**Term** — one indexed unit of text after processing. Usually a word, sometimes a stem.

**Posting list** — the list of document IDs for one term, plus how often it appears and
optionally where. The bulk of index size lives here.

**Term dictionary** — the sorted map from term → location of its posting list. Tantivy stores
it as an FST, which is why prefix and fuzzy matching are possible at all.

**FST (finite state transducer)** — a compressed structure for a sorted set/map of strings
that shares common prefixes *and* suffixes. Lets you ask "all terms starting with `ঢা`" or
"all terms within 1 edit of `ঢাক`" by walking the automaton instead of scanning. Used here for
the term dictionary, the spelling dictionary and the autocomplete index.

**Tokenizer / analyzer** — the function turning raw text into terms: split, normalize,
lowercase, stem. The single biggest source of "why doesn't my search find this" bugs, because
query text and document text must go through *exactly* the same function.

**Stemming** — chopping word endings so forms unify: `running`/`runs`/`ran` → `run`. English
has good stemmers; Bangla has almost none, so we write a light suffix stripper.

**Normalization** — making characters that *look* the same *be* the same: Unicode NFC, Bengali
digits ০–৯ → 0–9, stripping invisible joiners. Done before tokenizing.

**BM25** — the standard relevance formula. Scores a document higher when it contains rare query
words, more often, in a shorter field. Tantivy's default and a strong baseline — published
research still reports BM25 numbers because beating it is harder than it looks.

**IDF (inverse document frequency)** — "how rare is this word". `the` is in every document so it
carries no signal; `অনুবীক্ষণ` is in few, so matching it means a lot. BM25 is mostly IDF.

**Field / field boost** — documents have parts (title, headings, body, anchor text). A match in
the title matters more than one in paragraph 40. Weighting fields differently is **BM25F**.

**Segment** — an immutable chunk of a Tantivy index, written once and never modified. Deletes
are tombstones; updates are delete + add. Immutability is what makes concurrent search safe
and lock-free.

**Merge** — background job combining small segments into bigger ones, dropping tombstoned
documents. Needs free disk roughly equal to what it is merging — the reason for a disk headroom
rule in [01](01-scope-and-constraints.md).

**Commit** — makes buffered documents durable and visible to new searchers. Each commit writes
a segment, so committing too often creates merge debt.

**Shard** — one independent index holding a slice of the corpus. Search all shards in parallel
and merge their top-k. Sharding is the whole scale-out story: 1 shard or 10,000 shards is the
same code.

**Split** — a sealed, self-describing shard file (index + metadata) that can live on object
storage and be fetched on demand. The unit of petabyte-scale search.

**Scatter-gather** — the query pattern over shards: broadcast the query, collect partial top-k
from each, merge into a global top-k.

**Block-max WAND** — a skipping algorithm. While collecting top-10, it knows the best possible
score of the next block of a posting list; if that cannot beat the current 10th place, it skips
the whole block. This is the main reason a top-10 query over millions of documents is
milliseconds, not seconds. Tantivy does this for you — but only when you ask for top-k, which
is why "count all matches" is dramatically slower than "give me 10".

**Fast field / columnar field** — a column of values addressable by document ID, for filtering,
sorting and ranking features (language, timestamp, static rank). The opposite layout from the
inverted index, and needed for different questions.

**Stored field / docstore** — the row-oriented, compressed copy of original field values inside
the index. Convenient, but we deliberately avoid it: bodies live in our own packfiles instead,
so the index stays small. See [03](03-data-model.md).

**Chunk / passage** — a slice of a document (here: one heading section, ~300–800 tokens). We
index chunks, not whole documents, so that BM25 is not diluted by a 50-page article and so
results can deep-link to the exact section.

**Collapsing / grouping** — showing one result per document even though five of its chunks
matched. Needed because we index chunks.

**Snippet** — the two lines of text under a result, chosen to contain the query words.
"Query-biased" means the snippet is selected per query, not a fixed description.

**Static rank** — a per-document quality score computed at index time, independent of the
query: inbound links, length, source trust. Added to the query-time score.

**Recall@k / precision** — recall is "of all the relevant documents, how many did I find in
my top k"; precision is "of what I showed, how much was relevant". Stage 1 is judged on
recall, stage 2 on precision.

**nDCG@10** — the standard single number for "is my top 10 good". Rewards relevant results and
rewards them more for being higher up. Comparable to published baselines, which means you can
tell whether your engine is actually good or merely yours.

**MRR** — mean reciprocal rank: 1/(position of the first relevant result), averaged. Good
proxy for "did the user get the answer without scrolling".

**qrels** — query relevance judgments: rows of (query, document, grade). The ground truth your
nDCG is computed against. Open datasets ship them; that is why we reuse theirs.

**Near-duplicate / SimHash** — open corpora are full of near-copies. SimHash maps a document to
a 64-bit fingerprint where similar documents land within a few bits, so dupes can be found
cheaply and collapsed.

**Noisy channel model** — the framing behind spelling correction: the user *meant* a correct
word, and a noisy channel (fingers, keyboard, phonetics) corrupted it. Best correction
maximizes P(word) × P(typo | word) — common words win, and likely typos win.

**Levenshtein / edit distance** — how many single-character insertions, deletions or
substitutions separate two strings. Weighted edit distance makes *likely* confusions (শ↔ষ)
cost less than unlikely ones.

**Transliteration** — writing one script's sounds in another: `amar sonar bangla` for
`আমার সোনার বাংলা`. Supporting it means users without a Bangla keyboard can still search.

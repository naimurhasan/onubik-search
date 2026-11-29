# 05 — Spelling Correction & Suggestions

Three distinct features, often confused:

| Feature | Trigger | Looks like |
|---------|---------|-----------|
| **Autocomplete** | while typing | dropdown of completions |
| **Did you mean** | after search, low confidence | "Did you mean: **ঢাকা বিশ্ববিদ্যালয়**?" |
| **Auto-correction** | after search, high confidence + few results | "Showing results for **X** · Search instead for *Y*" |

All three run off FSTs built as a side-product of each index generation, loaded mmap, and
answered in under 3 ms. None of them queries the main index.

## The model

Spelling correction is the **noisy channel**: the user meant a correct word `w`, and something
noisy (fingers, phonetics, a missing Bangla keyboard) produced `t`. Pick the `w` maximizing

```
score(w | t) = log P(w)                     corpus/query frequency prior
             + λ_e · log P(t | w)           weighted edit cost
             + λ_c · log P(w | context)     bigram with neighbouring query words
             + λ_q · log P(w in query log)  what users actually search for
```

Weights `λ` are tuned against a held-out set of (typo → correct) pairs, not guessed. The whole
scorer is a pure function so that tuning is a loop over a fixture file.

## Artefacts built per generation

| File | Contents | Built from |
|------|----------|-----------|
| `terms.fst` | `fst::Map`: term → packed (doc_freq, lang_mask) | stream Tantivy's term dictionary for `title`+`body`, keep `df ≥ 3` and length ≥ 2 |
| `phonetic.fst` | `fst::Map`: phonetic_key → candidate block id | computed from each surviving term |
| `bigram.fst` | `fst::Map`: `"w1 w2"` → count | counted during ingest over normalized text |
| `suggest.fst` | `fst::Map`: prefix string → weight | document titles + headings + popular queries from `query_log` |

Each is a sorted-set build over data you already have — no extra pass over the corpus, and
nothing that needs to live in RAM. Streaming Tantivy's term dictionary is the trick: it is
already the vocabulary you want, already sorted, already frequency-annotated.

## Candidate generation

Four generators, union'd, then scored once:

1. **Levenshtein automaton over `terms.fst`.** `fst`'s `Levenshtein` automaton intersected with
   the term map returns everything within distance `d` without scanning. Budget: `d=1` for terms
   of 4–7 characters, `d=2` for ≥8, no fuzzy at all below 4 — short tokens have too many
   neighbours and no information.
2. **Phonetic bucket lookup.** Compute the query token's phonetic key and take every term sharing
   it. This catches errors that edit distance misses entirely (`শরীর`/`শরির`, `principle`/
   `principal`) and is the main engine for Bangla.
3. **Split / join.** Try inserting a space at every position (`searchengine` → `search engine`)
   and joining adjacent tokens, verifying both halves against `terms.fst` and scoring with
   `bigram.fst`. Bangla compounds make this common.
4. **Transliteration (Banglish).** If the token is pure Latin but the query or corpus context is
   Bangla, run it through the rule-based romanization table and verify the output against
   `terms.fst`.

### Grapheme-aware distance

Standard Levenshtein over `char`s is **wrong for Bengali**. `ক্ষ` is three code points
(`ক` + `্` + `ষ`); a single visual typo registers as distance 3 and gets rejected, while two
unrelated words look adjacent. Run distance over **grapheme clusters** (`unicode-segmentation`'s
`graphemes`), not `char`s. This is the single highest-impact correctness detail in this document.

### Weighted costs

A confusion table makes *likely* mistakes cheap. Default substitution cost 1.0; table entries
0.15–0.35.

**Bangla confusions** (these are how Bangla is actually misspelled, including by fluent writers):

| Pair | Why |
|------|-----|
| ই ↔ ঈ, ি ↔ ী | identical sound, orthographic rule only |
| উ ↔ ঊ, ু ↔ ূ | same |
| শ ↔ ষ ↔ স | three graphemes, effectively one sound |
| ন ↔ ণ | same sound |
| জ ↔ য | same sound |
| র ↔ ড় ↔ ঢ় | same/near sound |
| ও ↔ ো, ৌ ↔ ৌ-less | vowel-sign vs independent vowel |
| ং ↔ ঙ ↔ ঙ্গ | anusvara vs consonant |
| ্য ↔ য় ↔ য | ya-phala confusion |
| ঁ present/absent | chandrabindu is routinely dropped |
| ্ (hasanta) present/absent | conjunct written as two letters |
| ক্ষ ↔ খ্য ↔ ক্ষ্য | classic |
| ঋ ↔ রি | same sound |
| ব ↔ ভ | aspiration dropped |

**English confusions:** QWERTY adjacency (cost 0.4), transposition (0.3), doubled/undoubled
consonant (0.3), vowel-for-vowel (0.5), silent-letter omission (0.4).

### Bangla phonetic key

A Bengali equivalent of Soundex/Metaphone, as a pure function:

1. Normalize (§[04](04-text-pipeline.md)).
2. Strip chandrabindu, hasanta, and all vowel *signs* except position-initial vowels.
3. Map each confusion class above to a single representative (শ/ষ/স → `S`, ন/ণ → `N`,
   জ/য → `J`, র/ড়/ঢ় → `R`, ব/ভ → `B`, ই/ঈ → `I`, উ/ঊ → `U`, ক্ষ → `KH`).
4. Collapse repeats, truncate to 8 symbols.

Terms sharing a key are candidates. There is no off-the-shelf crate for this; it is ~80 lines
and table-driven, so every entry is testable and tunable.

### Banglish transliteration

Users without a Bangla keyboard type `amar sonar bangla`, `dhaka bisshobidyalay`, `sundorbon`.
Supporting this is probably the highest-value feature in this document for actual Bangla search
UX, and almost no small engine does it.

Implementation: an Avro-phonetic-style rule table (longest-match-first sequences like
`kkh → ক্ষ`, `sh → শ`, `oi → ৈ`, `ng → ং`, with a default consonant+`a` inherent-vowel rule),
generating a small set of candidate Bangla strings per Latin token, each verified against
`terms.fst` and scored by document frequency. Unverified candidates are discarded, so the term
dictionary acts as the language model and the rule table can be loose.

Behaviour: if a Latin query yields few results but its transliteration yields many, respond with
`Showing results for আমার সোনার বাংলা · Search instead for "amar sonar bangla"`. Exactly the
Google behaviour, and it is cheap because both sides are just FST lookups.

## Deciding what the UI shows

```
original_hits = count of results for the raw query
best = highest-scoring correction
margin = score(best) - score(original)

if original_hits == 0 and best exists                        → auto-correct  ("Showing results for")
else if margin > τ_high and freq(best) > 20 × freq(original)  → auto-correct
else if margin > τ_low                                        → did-you-mean ("Did you mean")
else                                                          → nothing
```

Three rules that keep this from becoming annoying:

- **Never correct a token that exists in the corpus with decent frequency.** Proper nouns,
  product names and transliterated words look like typos to a dictionary and are not.
- **Always offer the escape hatch** ("Search instead for …") and have it set a `nocorrect=1`
  flag that is honoured absolutely.
- **Log every correction shown and whether the user took the escape hatch.** That is the only
  honest signal for tuning `τ_high`/`τ_low`, and it is free once `query_log` exists.

Thresholds are tuned on a fixture of ~200 real typo/correct pairs per language, kept in the repo
and run as a test: precision (don't correct good queries) matters more than recall here, because
a wrong auto-correction destroys trust in a way a missing suggestion does not.

## Autocomplete

- `suggest.fst` is an `fst::Map` of completion → weight (title frequency + query-log count).
- Lookup walks the automaton on the prefix and collects top-k by weight, with a fuzzy fallback
  (`d=1`) on the *last* token only when the exact prefix yields fewer than k results.
- Handles both scripts in one structure, and handles Banglish by also inserting transliterated
  forms of popular Bangla completions as keys pointing at the Bangla string.
- Served by `GET /suggest?q=` with a hard 5 ms budget and an in-process LRU on prefixes. Debounce
  on the client at ~80 ms; htmx makes this a one-attribute change.

## Testing

| Test | Form |
|------|------|
| Grapheme distance | table test incl. conjuncts: `d(ক্ষ, কখ)` must be small, `d(কাজ, কাল)` = 1 |
| Phonetic key | table test: known same-sound Bangla pairs must collide, unrelated must not |
| Transliteration | ~150 `(banglish, bangla)` pairs as a fixture |
| Correction precision | fixture of correctly-spelled queries → engine must suggest nothing |
| Correction recall | fixture of typos → correct word in top 1 |
| Latency | criterion bench: p99 under 3 ms for suggest, 2 ms for correction |

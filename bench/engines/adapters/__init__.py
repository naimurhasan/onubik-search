from . import elasticsearch, meilisearch, solr, tantivy, typesense

ALL = {
    m.NAME: m
    for m in (tantivy, elasticsearch, solr, meilisearch, typesense)
}


def pick(names):
    return [ALL[n] for n in names]

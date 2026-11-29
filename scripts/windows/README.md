# Running Onubik on Windows

Numbered scripts, run in order. Each one prints what to run next.
Everything is driven by `config.ps1` — **edit that file first**, nothing else.

```powershell
cd scripts\windows
notepad config.ps1          # set your drive letters

.\00-check.ps1              # prerequisites — changes nothing
.\01-setup-windows.ps1      # Administrator PowerShell required
.\02-build.ps1              # cargo build --release + cargo test
.\03-download.ps1           # Wikipedia dump, resumable
.\04-ingest.ps1             # dump  -> packfiles + catalog
.\05-index.ps1              # catalog -> search index + dictionaries
.\06-verify.ps1             # doctor + four probe queries
.\07-serve.ps1              # http://127.0.0.1:8080
.\08-bench.ps1              # 100-query report (needs 07 running elsewhere)
```

## Smoke test before the real run

Prove the pipeline on a few thousand documents before spending hours:

```powershell
.\04-ingest.ps1 -Limit 5000
.\05-index.ps1
.\06-verify.ps1
```

Then delete the data directory and re-run 04 without `-Limit`.

## Timings measured on a MacBook Air M2 / 8 GB

| Step | Bangla (192k docs) | English (projected) |
|------|--------------------|---------------------|
| 03 download | 5 min · 0.5 GB | hours · 24 GB |
| 04 ingest | 35 min | ~10 h |
| 05 index | 4 min | ~2 h |
| on disk after | 3.8 GB | see `wiki/08-scaling-path.md` |

## Known limits before you use `-Corpus en`

**Ingest hardcodes the source as `wikipedia-bn`.** Every English document would be
labelled Bangla Wikipedia and given a `bn.wikipedia.org` source URL, so the clickable
links and the cached-view provenance banner would be wrong. Fix that before ingesting
English — it is one `SourceMeta` lookup in `src/ingest/mod.rs`, not a redesign.

**The link table does not scale as written.** 3.3M Bangla links already cost 2.2 GB
because `dst_uri` stores fully percent-encoded URLs (9 bytes per Bangla character)
across one table and two indexes. English has roughly 150M links. See D-25 / O-16 in
`wiki/decisions.md`; fix before scaling, not after.

**`resolve_links` uses correlated-subquery UPDATEs** — 13.6 minutes for 3.3M links,
and it does not scale linearly. See O-17.

## Paths

`config.ps1` defaults to the tiering the plan calls for: index and catalog on the SSD
(`$OnubikData`), the large download on the HDD (`$OnubikDownloads`). Nothing the query
path touches should live on the HDD — see `wiki/13-deployment-windows.md`.

The `.noindex` suffix in the default data path is a macOS Spotlight convention. On
Windows it does nothing; exclude the folder from Windows Search manually (step 01
prints the reminder — it is the one thing that step cannot automate).

## Why the long jobs use Start-Process, not `>` redirection

A scheduled task that runs `cmd /c "onubik.exe ingest > log 2>&1"` hangs part way
through: once the 8 KB stdout buffer fills, the write blocks in the kernel and never
returns. The symptom is a process stuck in `Wait / Executive` doing zero I/O and zero
CPU on an otherwise idle machine, which looks exactly like a slow disk and is not.

`Invoke-OnubikLogged` in `common.ps1` uses `Start-Process -RedirectStandardOutput`,
which hands the child a real file handle instead of an inherited console buffer.
Set `NO_COLOR=1` as well, so the log has no ANSI escapes in it.

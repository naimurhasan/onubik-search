# 13 — Deployment: Windows / Ryzen 5 / SATA HDD + SSD

Development happens on the Mac. **Production is a Windows box with an AMD Ryzen 5, 8 GB RAM, a
100 GB+ free SSD and an internal SATA HDD.** This doc is what changes, what does not, and the
Windows setup sheet.

## The two machines

| | Dev (Mac) | Prod (Windows) |
|---|---|---|
| CPU | Apple M2, 8 cores, aarch64 | Ryzen 5, x86_64 |
| RAM | 8 GB (3.8 GB swap already used) | 8 GB, upgrade to 16 GB planned |
| Fast storage | 170 GB free NVMe | **100 GB+ free SSD** |
| Bulk storage | — | internal SATA HDD |
| Role | build + test on 10 / 20 / 30 / 50 GB tiers | serve the full ~100 GB corpus |
| OS | macOS 24.3 (Darwin) | Windows |

**The good news first:** RAM is 8 GB on *both*, so the central constraint of this plan —
[01](01-scope-and-constraints.md)'s "RAM is binding, not disk" — is identical on dev and prod.
Dev/prod parity on the thing that actually hurts is rare and worth exploiting: a latency problem
you reproduce on the Mac is a real latency problem on the PC.

**The second piece of good news:** because the PC has a 100 GB SSD, the HDD never has to serve a
query. That removes the one thing that would have broken the latency targets. An HDD seek is
~10 ms; a query touching 20 random index locations would be 200 ms before any work happened, and
8 GB of RAM cannot cache its way out of that.

## Storage tiering on the PC

```
SSD  (100 GB free, reserve 25 GB for Windows → 75 GB usable)
  index/gen-NNNNNN/shard-*/      Tantivy segments: term dicts, postings, positions, columnar
  fst/gen-NNNNNN/*.fst           spell, phonetic, bigram, suggest
  catalog.sqlite  (+ -wal)       SQLite, WAL mode
  packs/                         document bodies  ← first choice, if they fit

HDD  (bulk, never on the query path)
  downloads/                     dataset archives, deleted after ingest
  retired/gen-NNNNNN/            previous generation, kept for rollback
  packs-cold/                    document bodies, if the SSD gets tight
  backup/                        a copy of packs (they are the only non-reproducible data)
```

Hard rules:

- **Nothing the query path touches lives on the HDD.** Index, FSTs and catalog are SSD-only.
  This is not a preference; it is the difference between 30 ms and 600 ms.
- **SQLite's database and WAL go on the SSD.** A WAL on an HDD serialises every write behind a
  seek.
- The HDD is for sequential work only: downloads, archives, backups, retired generations.

### Sizing, two ways

Using the model in [01](01-scope-and-constraints.md) with `R` = raw text bytes, and reserving
20 GB of the 75 GB for merge/rebuild headroom:

| Layout | Formula | Max corpus |
|--------|---------|-----------|
| **Packs on SSD** (recommended) | `0.40R` index + `0.28R` packs + 3 GB ≈ 55 GB | **R ≈ 75 GB raw text** |
| Packs on HDD + snippet lane on SSD | `0.40R` index + `0.08R` lane + 3 GB ≈ 55 GB | R ≈ 105 GB raw text |

Start with packs on SSD — it is simpler and ~75 GB of raw text is already more than English
Wikipedia's article text. Switch to the second layout only if the pilot measurement says the
corpus you want does not fit.

### The snippet lane (growth path, not v1)

If packs move to the HDD, snippet generation becomes 10 seeks ≈ 100 ms and blows its 8 ms
budget. The fix, should you need it: keep a second small pack lane on the SSD holding only the
**first ~600 bytes of every chunk**, which is all a 200-character snippet ever needs. That is
roughly a quarter of the body bytes. Snippets read the SSD lane; the cache view (one click, one
page, a human waiting) reads the full body from the HDD, where a 15 ms seek is invisible.

This is why [03](03-data-model.md) stores blobs as `(pack_id, offset, len)` behind a
`BlobStore` trait: a second lane is a config entry and a fallback, not a redesign.

## Portability rules (the real constraint)

Shipping to Windows MSVC means **C++ dependencies are the enemy**. They are the difference
between `cargo build` and an afternoon with vcpkg.

> **Rule: no C++ dependencies. C dependencies only if the crate vendors its source and builds
> through the `cc` crate on MSVC.**

| Verdict | Crate | Note |
|---------|-------|------|
| ✅ pure Rust | `tantivy`, `fst`, `rust-stemmers`, `unicode-segmentation`, `whatlang`, `axum`, `tokio`, `rayon`, `blake3`, `pulldown-cmark`, `ammonia`, `redb`, `fjall`, `strsim` | nothing to do |
| ✅ vendored C | `zstd` (vendors libzstd), `rusqlite` with the `bundled` feature | builds with MSVC build tools, no system libs |
| ❌ C++ / system lib | **ICU4C** via `tantivy-analysis-contrib`, `rocksdb` | keg-only on macOS, vcpkg on Windows, two toolchains to keep in sync |

### This reverses O-1: no ICU

[decisions.md](decisions.md) open question O-1 asked whether to use ICU4C for word segmentation
or a pure-Rust segmenter. **Windows deployment decides it: pure Rust.**

The replacement, already described in [04](04-text-pipeline.md) as the fallback, is now the
plan: `unicode-segmentation`'s UAX#29 word boundaries plus a Bengali punctuation and conjunct
rule table. This costs little, because Bengali is space-separated — ICU's hard-won value is in
scriptio continua languages like Thai and Chinese, which are not in scope. What you lose is
ICU's locale tables; what you gain is a build that works identically on two operating systems
with no system libraries at all, and a segmenter whose behaviour you can read.

Keep the golden tokenization snapshots from [04](04-text-pipeline.md) as the safety net: they
are what prove the pure-Rust segmenter matches what you want on real Bangla text.

## Index portability: build on the Mac, serve on Windows

The build/serve split in [02](02-architecture.md) was designed for scale. It pays off here
immediately:

```
Mac (dev, small tiers)                 Windows (prod, full corpus)
  ingest 10/20/30/50 GB tiers            ingest the full corpus natively
  build gen-N on NVMe                    build gen-N on the SSD, staged
  force-merge to 1–2 segments/shard       force-merge before serving
  test, eval, tune                        serve read-only
         │
         └──── optionally copy a sealed generation ────▶
```

Tantivy index files are platform-independent in practice (both targets are little-endian, the
format carries no native pointer sizes), so a generation built on the Mac can be copied to the
PC and served. **Do not take that on trust — make it a gate:** build a 10k-document index on the
Mac, copy it to Windows, run the same 40 smoke queries on both, and assert identical result IDs
and scores. That test is cheap, runs in CI's artefact-passing step, and turns a plausible
assumption into a verified one. Record the result in [decisions.md](decisions.md).

Transfer mechanics:

- Packfiles are **append-only and immutable**, so only *new* packs ever need copying — a property
  worth protecting, because it turns a 40 GB transfer into an incremental one.
- Use `robocopy /MIR /J` on the Windows side or `rsync -a --partial` over the LAN. Gigabit
  Ethernet runs ~100 MB/s, so a 40 GB generation takes roughly 7 minutes; the SATA HDD's
  ~150 MB/s sequential write is not the bottleneck.
- Copy into `index/gen-N+1/`, verify with `onubik doctor --generation N+1`, then flip `CURRENT`.
  Never copy into the live generation's directory.

## Windows setup sheet

Verified reachable 2026-11-29.

### Toolchain (install once, in this order)

| What | Where | Why |
|------|-------|-----|
| Visual Studio Build Tools, "Desktop development with C++" workload | https://visualstudio.microsoft.com/visual-cpp-build-tools/ | the MSVC linker and the headers `cc`-built crates (`zstd`, `rusqlite`) need. Install this **before** rustup |
| rustup → `x86_64-pc-windows-msvc` | https://rustup.rs | the toolchain |
| Git for Windows | https://git-scm.com/download/win | with `core.longpaths` enabled, see below |
| NSSM (optional) | https://nssm.cc/download | runs `onubik serve` as a Windows service; `sc.exe` or Task Scheduler also work |
| aria2 (optional) | https://github.com/aria2/aria2/releases | resumable, parallel dataset downloads — worth it for a 24 GB dump |

Do **not** install Docker Desktop for this. WSL2's VM would take 2–4 GB of the 8 GB you need
for page cache.

### Windows configuration (each line is a real problem avoided)

```powershell
# 1. Defender will scan every file an index build writes. This is the single biggest
#    build-throughput win on Windows, and the direct analogue of the Spotlight problem on macOS.
Add-MpPreference -ExclusionPath "D:\onubik"
Add-MpPreference -ExclusionPath "C:\src\onubik-search\target"
Add-MpPreference -ExclusionProcess "onubik.exe"

# 2. Stop Windows Search from indexing your search index.
#    Control Panel → Indexing Options → Modify → untick the data folder.

# 3. Long path support (Tantivy + nested generation/shard/segment paths exceed 260 chars).
New-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" `
  -Name LongPathsEnabled -Value 1 -PropertyType DWORD -Force
git config --global core.longpaths true

# 4. Never let the HDD spin down. A spun-down drive adds 5–10 s to the first cache-view click.
powercfg /change disk-timeout-ac 0
powercfg /setactive SCHEME_MIN          # high performance: no CPU downclocking mid-benchmark

# 5. NTFS metadata noise on the data volume (fewer writes during builds).
fsutil behavior set disable8dot3 1
fsutil behavior set disablelastaccess 1

# 6. Firewall, only if you want to reach the UI from another machine on the LAN.
New-NetFirewallRule -DisplayName "Onubik" -Direction Inbound -LocalPort 8080 `
  -Protocol TCP -Action Allow
```

### Repo hygiene for two operating systems

- `.gitattributes` with `* text=auto eol=lf`. Without it, CRLF checkout silently breaks every
  `insta` golden snapshot and every byte-offset test in [04](04-text-pipeline.md). This bites
  early and is confusing when it does.
- All paths through `Path`/`PathBuf`. Never concatenate with `/`. Never assume a case-sensitive
  filesystem — NTFS is case-insensitive, APFS usually is too, so two fixtures differing only in
  case will collide.
- `CURRENT` is a **file** containing a generation name, never a symlink or junction. Rust's
  `fs::rename` replaces an existing *file* atomically on Windows, but fails on a directory whose
  destination exists — so the file-based manifest in [02](02-architecture.md) is the portable
  design, and a directory symlink would not have been.
- No POSIX permissions, no `fork`, no signals beyond Ctrl-C. Shutdown handling via
  `tokio::signal::ctrl_c` works on both.

## Windows runtime gotchas

1. **You cannot delete a file while it is memory-mapped on Windows.** This is the real difference
   from Unix, where an unlinked file simply persists until the last handle closes. Consequence:
   when a generation is retired, its segment files cannot be removed until every searcher has
   dropped its mmap. Tantivy's garbage collection retries, so the files linger rather than
   failing — but **the disk headroom rule in [01](01-scope-and-constraints.md) must assume a
   retired generation is still on disk.** Plan the generation swap to close old searchers
   explicitly, and have `onubik doctor` report undeleted retired files as a warning.
2. **Benchmarks do not transfer between the two machines.** Different ISA, different SIMD paths
   in Tantivy's bitpacking, different storage. Record the machine identifier in every `eval_run`
   row and never compare an M2 number to a Zen number. The Mac's job is correctness and relative
   improvement; the PC's job is the absolute numbers you publish.
3. **8 GB on Windows is less usable than 8 GB on macOS.** The OS baseline is higher and the page
   cache is what you are fighting for. Serve with the browser closed, and measure RSS plus
   available memory, not just RSS.
4. **Antivirus on the query path.** Even with exclusions set, verify them: `Get-MpPreference |
   Select -Expand ExclusionPath`. A silently dropped exclusion looks exactly like a mysterious
   latency regression.
5. **`fsync` is `FlushFileBuffers`**, and SQLite durability on NTFS differs from APFS. Acceptable
   here — the catalog is rebuildable from packfiles — but do not claim durability you have not
   tested.

## CI

A two-target matrix from Phase 0, not later:

| Job | Runner | What it proves |
|-----|--------|----------------|
| test | `macos-latest` | dev machine stays green |
| test | `windows-latest` | **the deployment target stays green** — path handling, CRLF, mmap, vendored C builds |
| clippy + fmt + `cargo deny` | ubuntu | cheap and fast |
| index portability | build on macOS, artefact → open on Windows | the Mac→PC copy path is real |

The Windows job is the one that matters. A cross-platform Rust project that is only ever tested
on one platform is a cross-platform project in aspiration.

## Why not Docker?

The reasonable instinct: run a Linux container, get `apt install libicu-dev`, and copy one image
to the Windows box. It is the right instinct in most projects and the wrong one here, for three
separate reasons.

### 1. On Windows, Docker is a virtual machine, and RAM is the thing you cannot spare

Docker Desktop on Windows runs Linux containers inside a WSL2 virtual machine. Containers on
*native Linux* are nearly free — namespaces and cgroups, no hypervisor — but there is no Linux
kernel on this box, so one has to be virtualised.

WSL2 claims up to roughly half the host's RAM by default, and Docker Desktop's own services add
more on the Windows side. On 8 GB that is 3–4 GB gone before the engine starts.

This is not a general-purpose overhead complaint. [01](01-scope-and-constraints.md) establishes
that **page cache is the only defence this design has against storage latency**, because the
index is several times larger than RAM. Available cache would fall from roughly 6.5 GB to
roughly 2.5–3 GB — so an index of ~30 GB goes from about 20% resident to about 9%. The major
page-fault rate on the hot path rises accordingly, and p95 on cold terms follows it.

Then it gets worse, because the workload is mmap: a page fault in a VM is serviced by the guest
kernel, through a virtual disk file, by the host. And the same file pages get cached **twice** —
once by the Linux guest, once by Windows caching the backing VHDX — so some of the RAM you have
left is spent storing the same bytes two times. An mmap-heavy index larger than RAM is close to
the worst possible workload to virtualise.

### 2. Container filesystem I/O would undo the SSD decision

If the index lives on the Windows filesystem and the container reaches it through a bind mount
(`/mnt/c`), every read crosses a translation layer. It is dramatically slower for small random
reads and metadata, and mmap over it is not something to build a latency budget on. The whole
point of D-15 was to get the index onto fast storage with direct access.

Keeping the data inside the WSL2 ext4 virtual disk is much faster — but then a ~60 GB index lives
inside a VHDX file that grows and never shrinks, on the same SSD, behind an extra indirection,
and is awkward to back up, inspect or copy out. You would have taken the one clean thing about
this deployment and wrapped it in a virtual disk.

### 3. Docker would not actually solve the transfer problem

The transfer problem here is 40–60 GB of index and packfiles. That never belongs in an image;
it is copied with `robocopy`/`rsync` either way (and incrementally, since packs are immutable).
What Docker would ship is the binary — and **a release Rust binary is already a single
statically linked file of some tens of megabytes with no runtime, no interpreter and no shared
libraries to resolve.**

Docker exists largely to solve dynamic linking, runtime versions and system-dependency hell.
Rust solved that by static linking. Containerising a static binary to move it between two
machines is paying a VM's RAM tax for a `scp`.

### What to do instead

- **Ship a single binary.** Build it in CI (`windows-latest`) or natively, download the `.exe`,
  run it as a service with NSSM or `sc.exe`. That *is* the easy transfer.
- **Keep the no-C++ rule** (D-17). It is what makes the single-binary story possible — and note
  that it costs almost nothing: the only thing being given up is ICU4C, whose decisive advantage
  is segmenting Thai and Chinese (D-16). Spending 3–4 GB of page cache to obtain a dependency
  you do not need is a bad trade in both directions.
- **Use containers for reproducibility where they are free:** CI jobs, dataset conversion, or
  a future Linux host.

### When this reverses

If the engine ever moves to a Linux server or VPS, containerise it immediately — there is no VM,
the overhead is a rounding error, and it is the correct way to deploy. By then the pure-Rust
segmenter will already be working and tested, so there is no reason to go back to ICU even when
`apt` makes it easy. That is the useful asymmetry: the portable choice stays correct on Linux,
while the ICU choice would have stayed painful on Windows.

## What does not change

Most of the plan, which is the point of having designed it this way:

- The storage layout, the catalog schema and the Tantivy schema are identical
  ([03](03-data-model.md)).
- The text pipeline is identical — and now *more* portable, since ICU is gone
  ([04](04-text-pipeline.md)).
- Spelling, ranking, evaluation, cache view: unchanged
  ([05](05-spell-and-suggest.md), [06](06-relevance-and-eval.md), [07](07-cache-view.md)).
- The scaling path is unchanged; object storage would replace the SSD tier, not the design
  ([08](08-scaling-path.md)).
- The latency budget is unchanged *because* the index stays on the SSD. Had it gone on the HDD,
  the whole budget would have needed rewriting.

## Dev tiers on the Mac

You asked to test at 10 / 20 / 30 / 50 GB on the Mac before the full run on the PC. Make the
tiers **deterministic subsets of the same corpus**, not different corpora:

```
tier = hash(doc_id) % 1000 < cutoff
```

so a `t10` index is a true random sample of the `t100` corpus. Then bytes-per-document from
`t10` extrapolates honestly to the full run, and an nDCG difference between tiers means
something (a corpus-size effect) rather than being an artefact of two unrelated samples. Every
`eval_run` row records its tier.

Suggested progression: `t10` for iteration speed, `t30` for the Phase 3 measurement gate, `t50`
as the Mac ceiling, full corpus on the PC.

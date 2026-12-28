# L5/L6 — the replay-package follow-up inventory (measured proposal, RETURNED FOR RATIFICATION)

> **ADOPTION NOTE (the bigzip handoff's D4 ruling, 2026-12-20 — the
> owner-adopted directive; implemented by LANE B on
> `ee/replay-reliability`):** L5(a) (the 16 MiB report ceiling, the
> one-handle shape) and L6(a) (the streaming digest — bit-identical,
> NO acceptance change, no cap) landed: `REPORT_MAX_BYTES` +
> `SchemaRefusal::ReportOverCeiling` + `read_report_bounded` +
> `write_report_bounded` (replay_report.rs) and `stream_asset_digest`
> (replay_report.rs). The acceptance change the ceiling carries (a
> valid 16,790,733-byte whitespace-expanded report passed before) is
> recorded in DECISIONS — never silent. L6(b)/(c) (the asset caps)
> stay DEFERRED by the ruling (existing admissible sizes kept); the
> duplicate-tick grammar sub-item (§2.3) is RESOLVED by the ruling
> (exact writer spellings own; aliases preserved; ambiguity detected
> at the doors).
>
> **Later AliasFlood reconciliation (also 2026-12-20):** dir(b) did
> not remain a 64 **owned-name** bound. #334 shipped a bound of 64
> **total loose-parsable names, including canonical names**, before
> the owner adopted it later that day; the adoption discloses that
> sequence. Decisions are owned flood → alias flood → ambiguity;
> inspection counts the full directory and retains at most 65 per
> list. Record and cleanup perform their own full walks and are not
> bounded by the inspection rule. See DECISIONS “DESKTOP-WAVE-2-RECORDS”
> §1 and PROGRAM-REGISTER “Session bounds (wave-3)”.

**Original status (frozen proposal): NO LIMIT IMPOSED at the proposal tree.**

This document is the L5/L6 follow-up
inventory the ratified restore-limits decision (D2-F-24, 2026-12-18) left as
its own duty: "the full-report reads, the asset reads, and the checkpoint-dir
growth — measured proposals before new numbers." It is delivered under the
owner's 2026-12-19 overnight handoff §4 (the C4 charter): measure report
ingestion and asset digest reads in `replay_report.rs` plus directory
enumeration and sorting in `replay_checkpoint.rs`, with report lengths, asset
sizes, asset counts, valid checkpoint names, and unrelated entries varied
INDEPENDENTLY, including missing, malformed, truncated, and growing inputs;
record bytes, peak memory, cold and warm latency, and scaling; **return the
proposal BEFORE imposing any limit.** No number below is enforced anywhere;
every candidate is the owner's to ratify. L1, L2, the anchor checks, and the
compaction behavior are untouched, and **no accepted package is silently
capped** — every refusal the eventual limits add is typed and names its
evidence.

The measurement battery is permanent (in-tree, `#[cfg(test)]`, additive):
`crates/engine-slice/src/replay_report.rs`'s tests mod (the report-ingestion
ladder, the padded-report witness, the asset-digest ladder with whole-file
coverage teeth, the failure-class floor, the seek repeated-work bridge) and
`crates/engine-slice/src/replay_checkpoint.rs`'s tests mod (the listing
ladder, the flatness observation). The RED commit `aa7c1435` holds the same
observed unbounded shapes as FAILING candidate-bound assertions — the teeth
the ratified limits would satisfy, re-derivable at that commit (the run
retained at `~/.local/state/opencode/replayl5-evidence/red-at-base.log`:
5 passed / 3 failed, exit 101, single-threaded).

## 1. The inventory (what grows, and where)

| Surface | The seam | What grows today | The bound that exists today |
| --- | --- | --- | --- |
| Report ingestion | `load_and_admit` → `std::fs::read_to_string(report.txt)` (`replay_report.rs:1228`) then the strict linear parse | the whole file, read and held before ANY decision; `total_ticks` is bounded by remaining LINES (M1) but a LINE may be arbitrarily long; rows are `56 + digits(t)` B each | none at the read; the M1 guard bounds the tick-table claim by line count before `Vec::with_capacity` |
| Asset digest reads | the admission-3 loop (`replay_report.rs:1320`): per manifest row, a per-component symlink walk then `std::fs::read` of the whole file + the hand-rolled SHA-256 | per-asset bytes (whole file, resident for the digest) and asset count (one read+hash per manifest row) | none — neither per-file size, nor count, nor total bytes |
| Checkpoint directory | `retained_checkpoints` (`replay_checkpoint.rs:160`): `read_dir` over EVERY entry, the ownership predicate per name, collect + `sort_unstable` | total directory population, INCLUDING unrelated foreign entries (enumeration and name-parse are O(entries); the sort is O(owned · log owned)) | the retention bound prunes what the RECORDER writes (5), but a package directory can carry any population; foreign entries are (correctly) never touched, only walked |

The seek surface (`verify_seek`) re-runs ALL THREE per call: the whole
admission (report read + parse + every asset digest) plus a fresh directory
enumeration, before any anchor is touched. This is the C2 timeline's
repeated-work inventory (§2.4).

## 2. Measured today (commands + logs in §6; the pod's conditions in §2.5)

### 2.1 Report ingestion (report lengths varied INDEPENDENTLY — one 64 KiB asset fixed)

| Ticks | Report bytes (closed form, asserted) | Cold | Warm median | Warm per row |
| ---: | ---: | ---: | ---: | ---: |
| 210 | 12,800 | 5.43 ms | 4.53 ms | 21.6 µs |
| 2,100 | 125,413 | 8.13 ms | 8.20 ms | 3.90 µs |
| 21,000 | 1,270,416 | 44.4 ms | 45.7 ms | 2.18 µs |
| 42,000 (grown in place) | 2,535,058 | 83.6 ms | — | — |

The canonical record itself (210 ticks, one asset) is **13,540 B** — the
platform-uniform figure the D2-F-24 census measured (probe4). The row closed
form is `56 + digits(t)` B exactly (asserted by the battery against the file
on disk at every rung). The 210-rung's flat ~4.5 ms baseline is the ASSET
digest cost (§2.2), not the report: at canonical scale, admission is
asset-dominated. The growing input is read whole at whatever length is
present (43 → 84 ms at 21k → 42k rows, linear). The padded report: a valid
210-row report + an 8 MiB trailing line refuses TYPED (`Malformed`, the
"lines past the tick table" class, naming line 222) — but only AFTER the
whole 8,401,414 B file was read (the RED at 64 MiB measured the peak's rise
at 67,584 KiB under its single-threaded conditions; see §2.5 for the peak
statistic's honesty limits). Failure classes (asserted, the compatibility
floor): missing report = io `NotFound`; a malformed mid-table row = typed
`Malformed` naming the line and field; a truncated table = the M1 count
guard refusing the total-ticks CLAIM (line 8, before any row parse or tick
reservation); a non-UTF-8 report = the read's own `InvalidData`.

### 2.2 Asset digest reads (sizes and counts varied INDEPENDENTLY — the report byte-identical across size rungs, asserted)

| One asset, size | Cold | Warm median | Warm per MiB |
| ---: | ---: | ---: | ---: |
| 64 KiB | 5.00 ms | 4.95 ms | 79.2 ms |
| 1 MiB | 66.5 ms | 66.5 ms | 66.5 ms |
| 8 MiB | 568.7 ms | 536.0 ms | 67.0 ms |
| 32 MiB | 2.20 s | 2.16 s | 67.6 ms |
| 80 MiB | 5.33 s | 5.40 s | 67.5 ms |

| Count × 4 KiB | Warm median | Warm per asset |
| ---: | ---: | ---: |
| 1 | 757 µs | 757 µs |
| 16 | 5.13 ms | 321 µs |
| 256 | 75.2 ms | 294 µs |

**No cap exists**: the 80 MiB asset (past the PRCOOK02-consistent candidate)
is read, hashed (~5.4 s — the hand-rolled SHA-256's ~15.5 MiB/s), and
ADMITTED. Whole-file coverage is PROVEN deterministically: flipping the LAST
byte of an 8 MiB asset refuses the typed `Asset` verdict carrying the flipped
bytes' own digest — a partial or truncated read could not see the final byte.
Missing, unreadable (a directory standing where the file belongs), and
digest-mismatched assets each refuse typed (`Missing` / `Unreadable` /
`Digest`), asserted exactly.

### 2.3 Checkpoint directory enumeration + sorting (valid names and unrelated entries varied INDEPENDENTLY)

| Valid owned names | Foreign entries | Cold | Warm median |
| ---: | ---: | ---: | ---: |
| 5 | 0 | 220 µs | 23.7 µs |
| 5 | 2,000 | 1.52 ms | 1.45 ms |
| 2,000 | 0 | 2.84 ms | 2.68 ms |
| 2,000 | 2,000 | 4.29 ms | 4.10 ms |

The flatness observation: **+2,000 foreign entries costs 59–64× the empty
directory** (24.5 µs → 1.47 ms warm) — the enumeration walks every entry the
directory carries (the O(unrelated) shape, AGENTS priority 3). Marginal cost
≈ 0.7 µs per entry. The sorted selection is asserted at every rung (exactly
the created ticks, ascending, foreign never selected); malformed names
(`checkpoint-x.bin`, `checkpoint-1.txt`, `CHECKPOINT-2.BIN`,
`checkpoint-.bin`, `checkpoint.bin`, `checkpoint-3.bin.bak`) are not
engine-owned; a missing directory is the empty listing; the reset removes
every owned name (including a stale boundary) and preserves every foreign
file and directory (the finding-C law, re-proven beside the ladder).

**The duplicate-tick ambiguity (observed, never resolved here):** the name
grammar accepts leading zeros — `checkpoint-7.bin` AND `checkpoint-007.bin`
both enumerate tick 7, and the listing carries the tick twice. The recorder
never writes this shape; a hostile or hand-edited directory can. A grammar
tightening is format-adjacent and returns for its own owner decision.
*(RESOLVED by the D4 ruling — see the adoption note above: exact writer
spellings own discovery/seek/cleanup; the alias forms are preserved, never
deleted; a duplicate tick is detected typed at the doors and never silently
resolved.)*

### 2.4 The seek's repeated package work (the C2 bridge)

| Seek (target 200, canonical package) | Warm median |
| --- | ---: |
| genuine package (13.5 KB report, 2.9 KB asset, 5 checkpoints) | 3.76 ms |
| + 2,000 foreign checkpoint entries | 5.16 ms |
| synthetic package, one 64 KiB asset | 4.52 ms |
| synthetic package, one 32 MiB asset | **2.07 s** |

Every `verify_seek` re-reads the report, re-parses it, re-hashes EVERY
asset, and re-walks the checkpoint directory before any anchor is touched.
The asset re-hash dominates by orders of magnitude at large assets. Any
timeline UI that seeks per keystroke multiplies this whole admission per
step — the C2 design must admit a package ONCE per session and reuse the
admitted `Report` (the read-only posture makes that safe; §4's C2 plan).

### 2.5 Measurement conditions (the honesty floor)

Linux pod, debug test binary, `--test-threads=1`, no sibling cargo observed
during the retained runs. **Cold** = first call in the process on a freshly
written + `sync_all`'d file; **warm** = the median of the following repeats
(7 below 1 MiB, 3 through 32 MiB, 1 past it — SCOPE, the pr321 review's
LOW-1 fold: this exact repeat policy is the ASSET-SIZE ladder's alone; the
ingestion + seek-synth legs use fixed counts — print-only statistics,
nothing gated). The pod cannot force a
page-cache or dentry-cache eviction — cold is first-touch, not disk-cold
(disclosed). **VmHWM is printed, never pinned** (the E2 residency law), and
a dedicated probe (`vm-hwm-probe.rs`/.log, retained) shows this pod's
VmHWM does NOT reliably observe `read_to_string` buffer residency (an 8 MiB
and a 64 MiB read left it unmoved in one shape, moved in another): the
whole-file-read evidence therefore rests on the deterministic teeth (the
flipped-last-byte coverage proof, the source mechanics of `read_to_string`
and `fs::read`), the timing scaling, and the RED's own measured failure —
not on the peak statistic. Timings are this pod's correctness-class
observations (the lavapipe-class labeling), never owner-hardware
performance claims.

## 3. The proposal (options with trades; every number a CANDIDATE for ratification)

### L5 — the report door

* **(a) RECOMMENDED — the L2 one-handle shape at the report door.** Open
  `report.txt` once; the HANDLE's own metadata decides a byte ceiling
  BEFORE any content is read (a padded or bloated report refuses typed
  without reading or holding its bytes). Candidate ceiling **16 MiB**
  (≈ 250,000 tick rows ≈ 1,200× the canonical record; the largest
  session-class artifact in the control plane is 4.26 MB). The refusal is
  a new additive `SchemaRefusal` variant naming `len` and `max` — the
  failure-class floor (§2.1) pins every existing class unchanged. This is
  exactly the shape already RATIFIED for the checkpoint files (L2's
  bounded read, the rebound landing) — the consistency argument is the
  strongest reason to prefer it. RED teeth: `aa7c1435`'s
  `l5_candidate_the_padded_report_read_is_ceiling_bounded` (the 64 MiB
  pad read whole before the typed refusal).
* (b) A row-count ceiling alone — REJECTED as weaker: the M1 guard already
  bounds the tick CLAIM by line count, but a LINE may be arbitrarily long
  (the 8 MiB pad line); only a byte ceiling decided at the handle bounds
  the READ.
* (c) Status quo + this document's measured disclosure — always available;
  costs nothing, buys nothing at the door.

### L6 — the asset door

* **(a) RECOMMENDED FIRST — streaming digest, no cap at all.** Feed the
  hand-rolled SHA-256 in fixed chunks (e.g. 1 MiB) instead of
  `fs::read`-ing each asset whole: the digest VALUE is bit-identical (the
  same byte stream), so **no accepted package changes** — this removes the
  whole-file residency (the 80 MiB asset's resident buffer) without any
  acceptance change, honoring the directive's "do NOT silently cap
  accepted packages." Cost: a streaming form beside
  `engine_core::sha256::digest` (hand-rolled, dependency-free — the
  engine's own SHA discipline). It does NOT bound the LATENCY (~67 ms/MiB
  is the digest cost itself) — only the residency.
* (b) A per-file cap, candidate **64 MiB** (PRCOOK02-consistent), decided
  from the file's own metadata before the read, typed `Asset`-class
  refusal naming size and cap. RED teeth: `aa7c1435`'s
  `l6_candidate_an_oversize_asset_refuses_before_the_read` (the 80 MiB
  asset read, hashed, and admitted at the base). Trade: this DOES refuse
  packages the base accepts — exactly the acceptance change the owner
  must ratify explicitly (never silently).
* (c) A TOTAL manifest budget (count × bytes, e.g. 256 MiB) — the desktop
  review's own reasoning applies: "a per-file cap cannot bound the full
  live working set" (256 × 64 MiB = 16 GiB of reads). A total budget is
  the only bound on the COUNT dimension (the 294 µs/asset marginal cost
  and the O(count) manifest rows ride the same ladder). Returns for
  ratification together with (b) if the owner wants bounded admission
  latency, not just bounded residency.
* The duplicate-asset-name and symlink-walk behaviors are untouched by
  every option (the lexical-then-structural guard order stays).

### The checkpoint directory

* (a) The enumeration cost over UNRELATED entries is the OS `read_dir`
  contract — foreign entries are not the engine's to refuse (the reset
  law); the walk stays O(entries), DOCUMENTED (§2.3's measured 0.7 µs per
  entry; a hostile 10⁶-entry directory costs ~0.7 s per listing).
* **(b) RECOMMENDED — bound ENGINE-OWNED names**, candidate 64 (12× the
  retention bound 5): a directory whose owned-name population exceeds it
  refuses typed at the seek/listing door (a hostile owned-name flood
  cannot force the sort or the ambiguity surface). RED teeth: the
  flatness candidate at `aa7c1435` (the ≤3× bound failing at 59–64×).
* (c) The duplicate-tick grammar (leading zeros) — FORMAT-ADJACENT: its
  own owner decision, never folded into a limits landing (§2.3's
  observation is the evidence).
* The C2 timeline consumer caches the listing per package-open (§4) — the
  repeated-walk cost multiplies per seek today.

## 4. The implementation plan (POST-RATIFICATION ONLY — no code in this landing)

*(The ratification arrived with the bigzip D4 ruling — L5(a), L6(a) and
dir(b) are implemented on `ee/replay-reliability` (LANE B); the table below
is the plan as returned, kept as the record.)*

| Item | Seam | The shape | RED-first witnesses |
| --- | --- | --- | --- |
| L5(a) | `load_and_admit`'s read | one handle, metadata-decided ceiling, typed additive refusal before content | the padded-report matrix (at/over the ceiling, one byte over, the refusal's class-and-session unchanged) |
| L6(a) | the admission-3 loop | chunk-fed SHA-256 (bit-identical digest, `engine_core` streaming form); whole-file coverage teeth re-proven on the flipped last byte | the residency witness (peak no longer rises with asset size) + the digest-identity battery (every accepted package's verdict unchanged, byte-identical) |
| L6(b)/(c) | the same loop | metadata-decided per-file cap and/or total budget, typed refusals | the oversize matrix (at/over, the typed class, nothing under the cap refused) |
| dir(b) | `retained_checkpoints` | owned-name bound, typed refusal past it | the owned-flood matrix (at/over, foreign untouched, the reset law) |
| C2 (the consumer) | the timeline session | admit once per package-open; reuse the `Report`, the digests, and the listing; re-walk only on explicit re-open | the repeated-work measurement re-run (the per-seek admission share collapses to the anchor+replay cost) |

Compatibility law for every item: L1, L2, the anchor checks, and the
compaction behavior untouched; the failure-class floor (§2.1/§2.2's
asserted classes) stays green class-for-class; no accepted package silently
capped — every new refusal typed, naming its evidence, and ratification
precedes enforcement.

## 5. The measured compatibility argument

This landing itself changes ZERO production bytes (the battery and this
document only). The batteries that pin the ruled numbers (L1's 124 B, L2's
`342 + 26·boundary`, the retention/cadence pair, the anchor validation, the
compaction controls) ran green at this tree (§6); the count lease below is
the only surface that moved.

## 6. Evidence index

All logs at `~/.local/state/opencode/replayl5-evidence/`:

* `red-at-base.log` — the RED run at `aa7c1435` (5 passed / 3 failed, exit
  101, single-threaded; the three candidate failures carry their measured
  evidence in the panic messages).
* `battery-at-head.log` — the head battery run (7 passed / 0 failed; every
  table row in §2 re-derivable from it).
* `vm-hwm-probe.rs` / `vm-hwm-probe.log` — the peak-statistic honesty probe
  (§2.5).

The commands (at the lane worktree, `CARGO_TARGET_DIR=/tmp/opencode/target-replayl5`,
`CARGO_BUILD_JOBS=4`):

```sh
cargo test -p engine-slice --lib -- a_padded the_report_ingestion \
  the_asset_digest the_inventory_failure the_seek_repeats \
  the_checkpoint_listing the_listing_cost --nocapture --test-threads=1
# the RED re-derivation (a detached checkout of the RED commit):
git worktree add /tmp/rev-rl5-red aa7c1435
cd /tmp/rev-rl5-red && CARGO_TARGET_DIR=/tmp/opencode/target-replayl5 \
  cargo test -p engine-slice --lib -- l5_candidate l6_candidate candidate_the \
  the_report_ingestion the_asset_digest the_inventory_failure \
  the_seek_repeats the_checkpoint_listing --nocapture --test-threads=1
```

(exit 0 at the head; exit 101 at the RED with exactly the three candidate
failures — both retained verbatim in the two logs above.)

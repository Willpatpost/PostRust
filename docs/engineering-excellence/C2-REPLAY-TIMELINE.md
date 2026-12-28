# C2 — the read-only replay timeline (design + integration plan, RETURNED BEFORE BROAD LIVE UI WORK)

> **ADOPTION NOTE (the bigzip handoff's D5 ruling, 2026-12-20 — the
> owner-adopted directive; implemented by LANE B on
> `ee/replay-reliability`):** §7.1's session seam is ADOPTED — the
> production `ReplaySession` (shared read-only, one admission per
> open, the generation identity exposed) and the batch CLI land in
> `replay_checkpoint.rs` / `main.rs`; §7's owner-gated list is
> discharged for the session, the CLI batch form, and the keyboard
> timeline (the CLI-driven, capture-shaped door). The live editor-hub
> wiring (§7.3) remains the FUTURE integration the design describes —
> the captures and machine-checkable state are for the desktop review
> that precedes it. The rest of this document is the frozen design
> record the implementation stands on.

**Original status (frozen design): DESIGN + DISPOSABLE PROTOTYPE — no live UI work, no production
surface at the proposal tree.** This document delivers the owner's 2026-12-19 overnight handoff
§4's second Replay row: "design a read-only timeline over the same seek and
divergence results exposed to agents; a focused interaction mockup or
disposable prototype; keyboard controls, current/requested tick, checkpoint
markers, visible progress, cancellation, first divergence; measure cold
versus warm seeks; identify repeated package work; verify scrubbing leaves
the project UNCHANGED; return the design + integration plan BEFORE broad
live UI work." Everything below is either documentation or `#[cfg(test)]`
prototype code (`replay_checkpoint.rs`'s tests mod — the `TimelineMockup`);
the production seams it proposes are owner-gated (§7). The desktop review's
own framing is the product statement: "A shared seek command, cancellation
and a visible first-divergence marker give agents and people the same
answer."

## 1. What the timeline is

A read-only scrubber over ONE replay package: the same
`--replay-seek`-verifiable record a second operator or an agent picks up,
presented as a timeline strip with the retained checkpoint boundaries as
markers, the current and requested ticks, the visible progress of an
in-flight seek, a cancellable request model, and — when the package
diverges — a first-divergence marker with its state domains. It WRITES
NOTHING: the underlying `verify_seek` surface only reads the package
(report, assets, checkpoints) and replays in memory; the timeline adds a
controller over it, never a writer beside it. The scrubbing proof (§5)
pins this byte-for-byte.

## 2. The model (the mockup's state machine — witnessed in-tree)

```text
TimelineMockup {
    total: u64,                   // the report's own tick count
    markers: Vec<u64>,            // the retained boundaries, cached at open
    current: u64,                 // the last COMPLETED seek's position
    requested: Option<u64>,       // the pending (or superseded) target
    last_seek: Option<SeekVerdict>,  // the real door's last answer
    divergence: Option<(u64, Vec<String>)>,  // the pinned first divergence
}
```

The controller drives the REAL door (`verify_seek`) — zero duplication of
the seek logic in the interaction path: people and agents receive the same
verdicts, byte for byte (the CLI's exit codes and lines are the contract
both share). The strip renders deterministically from the state:

```text
0···············|···············|·······c·······|···············|···············|210
                90              120     119      150             180             210
```

markers `|`, the current position `c`, the requested target `r`, the
first divergence `X` (the divergence dominates — §4).

## 3. The keyboard controls (each witnessed in the battery)

| Key | Semantics | The witness |
| --- | --- | --- |
| `→` / `←` | step one tick from the CURRENT position (clamped to `[1, total]`) | the four-step walk to 5, the step-back from 210 to 209 |
| `Shift+→` | hop to the NEXT retained marker (the total if none remains) | the 5 → 90 marker hop |
| `Home` / `End` | tick 1 / the report's total | the below-window anchor at 0 (`from_checkpoint == 0`), the 210 seek |
| `Goto n` | request tick `n` (refused targets leave the position standing) | the out-of-range 211 refusing typed, 209 unchanged |
| `Esc` | CANCEL the pending request — never the completed position | the cancelled 180, the position standing at 119 |

**Cancellation semantics (the scrubbing law):** a new request SUPERSEDES
any pending one (the controller coalesces — a scrub never queues), and
`Esc` clears the pending request without touching the completed position.
In the prototype the seek is synchronous (the canonical package's seek is
~1–2 ms warm); the live seam's cancellation is the same law plus a cancel
flag checked per replay batch in the session (§6) — a cancelled in-flight
seek yields NO verdict (never a partial Match), the strip keeps its `c`.

## 4. The first-divergence law

When the door reports `Execution`, the controller pins the marker at the
verdict's `first_tick`, carries the verdict's lines for display (the
divergence's state domains — trace / dynamics / driver-look), and **never
advances the current position past the marker**: the rows after a
divergence are the record's claims, not verified truth. Every later
request inside the divergent anchor's window reports AT the marker (the
witnessed 100 and 119 seeks both answering 90). The recorded trade:
targets anchored at HONEST boundaries verify their own windows
independently (a corrupt checkpoint-90 does not make checkpoint-120's
window unverifiable) — the timeline shows both truths: the pinned marker
for the package's first divergence, and per-window verdicts as sought.
The conservative display law (the marker bounds the position) is the
shipped choice: an operator scrubbing a divergent package is investigating
the divergence, not browsing past it.

## 5. The read-only law (scrubbing leaves the project UNCHANGED)

The witnessed proof: a full scrub — every tick 1..=210 through BOTH doors,
plus the refused out-of-range targets — leaves the package
**byte-identical** (every file's SHA-256 + the file set, before vs after,
asserted). No writer exists on the path; the proof pins it permanently
(the battery re-runs it on every tree).

## 6. Cold vs warm seeks + the repeated package work (the C2 measurements)

The C4 inventory established the repeated-work fact: **every `verify_seek`
re-runs the whole admission** (the report read + parse + every asset
digest) and re-walks the checkpoint directory — 3.76 ms warm on the
canonical package, **2.07 s at a 32 MiB asset** (the asset re-hash
dominates by orders of magnitude). The C2 controller measurements
(`c2-battery.log`, the same pod conditions as C4's — cold = first-touch,
warm = median of seven, correctness-class):

| Measurement | The real door (admission per seek) | The session-cache prototype |
| --- | ---: | ---: |
| cold sweep, all 210 targets | 494 ms | 353 ms |
| warm median, the 4 seek classes (45 / 90 / 119 / 210) | 1.77 ms | 1.09 ms |

The session-cache prototype (admit ONCE at open, then seek per target over
the cached `Report`) answers **IDENTICALLY at every target** — asserted
byte-for-byte on the Match path (all 210) AND the Execution path (the
doctored-anchor targets 90/91/100/119) — the anti-drift pin that keeps the
prototype honest to the surface it prototypes. At the canonical scale the
cache saves ~38% per warm seek; at large assets it saves ~99.8% (the
admission IS the seek). **This is the design's one proposed production
seam (§7): a `ReplaySession` that admits once per package open** — it
composes with the L5/L6 proposal rather than competing: the cache makes
the admission cost once-per-open, the ratified caps bound what that one
admission may read.

## 7. The integration plan (owner-gated; nothing here lands without ratification)

1. **The session seam** (the proposed production surface): a
   `ReplaySession` type — `open(root) → admission + markers (once)` then
   `seek(target) → SeekVerdict` over the cached report, the cached
   listing, and the anchor+replay loop the prototype mirrors; the
   cancellation flag checked per replay batch. The prototype's
   `cached_seek` is the disposable specification of it (test-only today).
   OWNER-GATED: a new public surface in `replay_checkpoint.rs` is a
   production change — the reviewable landing converts the prototype into
   the type with the verdict-equality battery as its acceptance test
   (already in-tree).
2. **The agent door already exists**: `--replay-seek` (the CLI) — the
   timeline changes NOTHING for agents; the session seam can later serve
   the CLI too (one flag: batch-verify multiple targets per admission).
3. **The human door (the live UI)**: the strip + keyboard map render in
   the editor's presentation layer (the hub's key routing; the mockup's
   `render()` is the layout's specification). NO live UI work is
   chartered here — the mockup is the interaction contract the live work
   will implement. The listing-cache interplay (the marker set refreshing
   on re-open, never mid-scrub) rides the session seam.
4. **The measurements to carry forward**: the live UI's seek budget is
   the session-cached class (~1 ms canonical; asset-size-bound until
   L6(a)'s streaming digest lands, then IO-bound); the scrub's request
   rate needs no throttling under the coalescing law (one in-flight seek
   at a time by construction).
5. **The owner-gated list** (never a lane's convenience): the
   `ReplaySession` production surface; any live UI work; the CLI batch
   form; the L5/L6 caps this design composes with (their own proposal
   document).

## 8. Evidence index

All at `~/.local/state/opencode/replayl5-evidence/`:

* `c2-battery.log` — the three C2 witnesses (the interaction script, the
  scrub + measurements, the divergence marker + anti-drift pins), green,
  `--nocapture --test-threads=1`.
* `battery-at-head.log` / `g1-measured-at-head.log` / `red-at-base.log` —
  the C4 inventory this design builds on (the repeated-work facts).

The command (at the lane worktree, `CARGO_TARGET_DIR=/tmp/opencode/target-replayl5`,
`CARGO_BUILD_JOBS=4`):

```sh
cargo test -p engine-slice --lib -- the_timeline_mockup scrubbing_leaves \
  the_first_divergence --nocapture --test-threads=1
```

(exit 0; the C2 measurement rows print verbatim as quoted in §6.)

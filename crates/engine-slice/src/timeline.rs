//! LANE B (the bigzip handoff's D5 ruling) — the keyboard-accessible
//! replay timeline on the ONE verdict path.
//!
//! This module is the production form of the C2 design's controller
//! (`docs/engineering-excellence/C2-REPLAY-TIMELINE.md` — the design +
//! disposable prototype the D5 ruling authorized): a read-only
//! scrubber over ONE replay package, driven by a [`ReplaySession`]
//! (the shared read-only session — one admission per open), so the
//! timeline and the agent CLI ride the SAME verdict path and answer
//! byte for byte. It WRITES NOTHING: the session only reads the
//! package (report, assets, checkpoints) and replays in memory; the
//! controller adds a state machine over it, never a writer beside it
//! (the scrubbing law pins this byte-for-byte).
//!
//! ## The controller laws (the D5 ruling, item 5 — each one witnessed)
//!
//! * **Length from the report** — the timeline's total is the
//!   session's report-derived tick count; the markers are the
//!   retained boundaries within the report's range. The controller
//!   never infers length from the markers or the last verdict (the
//!   prototype's `TOTAL_TICKS` constant is gone by construction).
//! * **Current-90 must not hide a failure at 91 in the same cell** —
//!   the divergence marker paints LAST and DOMINATES the shared cell
//!   ([`TimelineController::render`]).
//! * **A matching window at 120 cannot advance verified progress
//!   through known failure 91** — a Match advances the displayed
//!   position and the verified frontier only up to the pinned first
//!   divergence's boundary (the marker bounds the position — the C2
//!   design's shipped choice).
//! * **A WINDOW is not a PREFIX** (Lane-R, the review's replay-accuracy
//!   finding): a completed Match vouches for its WINDOW — the anchor
//!   row's validation plus every replayed row ([`TimelineController::
//!   window`]) — which is NOT the claim that the history is verified
//!   from tick 1. The verified field is the CONTIGUOUS verified
//!   PREFIX: it advances to a Match's end only when that Match's
//!   window touches the prefix (a checkpoint jump vouches for its
//!   boundary point alone; the report's own tick-0 snapshot anchors
//!   the one seek shape that vouches from tick 1). The first jump to
//!   120 over a package broken at 91 therefore reports
//!   `displayed=120 verified=0 window=120-120` — the window is the
//!   honest evidence, the prefix stays where evidence ends. The
//!   distinction rides the machine-checkable state and the printed
//!   state line; the bounded window seek itself is untouched.
//! * **A later failure at 121 must retain 91** — the first divergence
//!   is the package's answer; a later one never overwrites it (the
//!   earliest is kept, with its carried lines).
//! * **Out-of-range and `u64::MAX` refuse BEFORE layout** — the
//!   request door ([`TimelineController::press`]) validates every
//!   target against the report's own range and carries precise
//!   refusal text; the layout never sees a rejected request (no
//!   arithmetic runs on it — the prototype's overflow panic is gone
//!   by construction).
//! * **In-flight cancellation** — the session's cancellable seek is
//!   consulted at the request door and per replay batch; a cancelled
//!   in-flight seek yields NO verdict (never a partial Match) and the
//!   strip keeps its position. **Late completions** are discarded by
//!   the request generation (a superseded or cancelled request's
//!   verdict never moves the position). **Rapid direction changes**
//!   coalesce to the last request (a scrub never queues).
//! * **Zero package writes** — the whole interaction surface reads
//!   only (the scrubbing law's battery pins it byte-for-byte).
//!
//! ## The state (requested / displayed / verified / window distinguished)
//!
//! The controller's state machine separates the four tick notions:
//! **requested** (the pending target — `None` when idle or cancelled),
//! **displayed** (the last completed seek's position — the strip's
//! cursor; it steps backward like any position), **verified** (the
//! CONTIGUOUS verified PREFIX — the furthest tick `P` such that every
//! row `1..=P` was vouched by completed Matches whose windows chained
//! from tick 1; it advances ONLY with that evidence, and a pinned
//! first divergence caps it), and **window** (the last completed
//! Match's vouched row range — the anchor validation's boundary plus
//! the replayed rows; `None` when the last completed seek refused or
//! diverged). A refused request leaves the displayed position
//! standing; a cancelled request yields no verdict at all.
//!
//! ## Determinism discipline
//!
//! The state machine is a pure function of the key script and the
//! session's answers: fixed render width (the fixed-size capture
//! law), no clocks, no paths, no random values; two runs of the same
//! script over the same package produce byte-identical output (the
//! integration battery pins it).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::replay_checkpoint::{ReplaySession, SeekVerdict};

/// The strip's fixed width (the fixed-size capture law — the C2
/// design's layout specification; every render is exactly this many
/// characters).
pub const STRIP_WIDTH: usize = 71;

/// One keypress (the keyboard map — the C2 design's vocabulary; the
/// production controller's whole input surface).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineKey {
    /// Step one tick forward from the displayed position (clamped).
    StepForward,
    /// Step one tick back from the displayed position (clamped).
    StepBack,
    /// Hop to the next retained marker (the total if none remains).
    NextMarker,
    /// Tick 1 (the report's own first tick).
    Home,
    /// The report's total.
    End,
    /// Request a specific tick (refused out of range, BEFORE layout).
    Goto(u64),
    /// Cancel the pending request — never the completed position.
    Cancel,
}

/// The timeline controller (the D5 ruling's state machine over the
/// shared session — the C2 design's model, production form). Its
/// state separates requested / displayed / verified (the module doc);
/// its render is fixed-width; its every law is witnessed in the test
/// module below.
pub struct TimelineController {
    session: ReplaySession,
    /// The report's own tick count — length from the REPORT (the
    /// ruling's law; never the markers', never the last verdict's).
    total: u64,
    /// The readable markers — the SERVING SURFACE's boundaries, taken
    /// as the session hands them: the serving layer has already
    /// dropped every beyond-horizon name at open (Lane-R's stale
    /// law, one structure at every door), so the marker set IS the
    /// served set by construction and no second filter runs here.
    markers: Vec<u64>,
    /// The displayed position (the last completed seek's position).
    current: u64,
    /// The pending (or superseded) target.
    requested: Option<u64>,
    /// The CONTIGUOUS verified PREFIX (every row `1..=verified`
    /// vouched by completed Matches whose windows chained from tick 1
    /// — advances only with that evidence, capped by the first
    /// divergence).
    verified: u64,
    /// The last completed Match's vouched WINDOW (start row..=end
    /// row — the anchor validation's boundary plus the replayed
    /// rows); `None` when the last completed seek refused or
    /// diverged (a cancelled or superseded seek leaves it standing —
    /// it produced no verdict).
    window: Option<(u64, u64)>,
    /// The pinned first divergence (the EARLIEST — a later failure
    /// never overwrites it) + the verdict lines carried for display.
    divergence: Option<(u64, Vec<String>)>,
    /// The last press's precise refusal text (the pre-layout law's
    /// witness; `None` after an accepted press).
    refusal: Option<String>,
    /// The real door's last answer (the carried verdict).
    last_verdict: Option<SeekVerdict>,
    /// The request generation (the late-completion law: a verdict
    /// from a superseded or cancelled request is discarded).
    request_generation: u64,
    /// The in-flight cancellation flag (a hub key thread or a script
    /// sets it; the replay loop's cancellation hook reads it —
    /// checked at the request door and per replay batch).
    cancellation: Arc<AtomicBool>,
}

impl TimelineController {
    /// Opens the timeline over a session: the length and the markers
    /// come from the session's report-derived state (the ruling's
    /// length law); the displayed position starts at 0 (the open
    /// state — nothing verified yet).
    pub fn open(session: ReplaySession) -> Self {
        let total = session.total_ticks();
        // The markers ARE the serving surface: the session's listing
        // is already report-scoped (the serving layer's horizon
        // mint — Lane-R's stale law), so the timeline takes it as
        // handed rather than re-deriving the horizon.
        let markers = session.boundaries().to_vec();
        TimelineController {
            session,
            total,
            markers,
            current: 0,
            requested: None,
            verified: 0,
            window: None,
            divergence: None,
            refusal: None,
            last_verdict: None,
            request_generation: 0,
            cancellation: Arc::new(AtomicBool::new(false)),
        }
    }

    /// The report's own tick count (length from the report).
    #[must_use]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The readable markers (the serving surface as the session hands
    /// it: the retained boundaries within the report's own horizon,
    /// ascending).
    #[must_use]
    pub fn markers(&self) -> &[u64] {
        &self.markers
    }

    /// The generation identity (delegated to the session — the
    /// machine-checkable state carries it).
    #[must_use]
    pub fn generation_hex(&self) -> &str {
        self.session.generation_hex()
    }

    /// The displayed position (the last completed seek's position).
    #[must_use]
    pub fn displayed(&self) -> u64 {
        self.current
    }

    /// The verified CONTIGUOUS PREFIX (the furthest tick such that
    /// every row from tick 1 up to it has been vouched by chained
    /// completed Matches — see the WINDOW-is-not-a-PREFIX law).
    #[must_use]
    pub fn verified(&self) -> u64 {
        self.verified
    }

    /// The last completed Match's vouched WINDOW (start row..=end
    /// row): the anchor validation's boundary plus every replayed
    /// row — from a tick-0 snapshot anchor this is `1..=target` (the
    /// whole-run vouch); from a checkpoint anchor it is
    /// `boundary..=target` (a point vouch at an exact-boundary jump,
    /// where no tick was replayed). This is the machine-readable
    /// WINDOW/PREFIX distinction: `verified()` states how far the
    /// CONTIGUOUS evidence reaches; `window()` states what the last
    /// Match actually vouched.
    #[must_use]
    pub fn window(&self) -> Option<(u64, u64)> {
        self.window
    }

    /// The pending target (`None` when idle or cancelled).
    #[must_use]
    pub fn requested(&self) -> Option<u64> {
        self.requested
    }

    /// The pinned first divergence (the earliest — a later failure
    /// never overwrites it).
    #[must_use]
    pub fn divergence(&self) -> Option<(u64, Vec<String>)> {
        self.divergence.clone()
    }

    /// The last press's precise refusal text.
    #[must_use]
    pub fn refusal(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    /// The real door's last answer (the carried verdict).
    #[must_use]
    pub fn last_verdict(&self) -> Option<&SeekVerdict> {
        self.last_verdict.as_ref()
    }

    /// Signals the in-flight cancellation (the flag the replay
    /// loop's cancellation hook reads — set from a hub key thread or
    /// a script; the NEXT run observes it at the request door, and a
    /// run in flight observes it per replay batch).
    pub fn request_cancellation(&self) {
        self.cancellation.store(true, Ordering::Relaxed);
    }

    /// Applies one keypress (the controller law): a new request
    /// SUPERSEDES any pending one (coalescing — a scrub never
    /// queues), `Cancel` clears the pending request without touching
    /// the completed position, and every target is validated against
    /// the report's own range BEFORE layout (the pre-layout law:
    /// out-of-range and `u64::MAX` refuse with precise text; no
    /// arithmetic ever runs on a rejected request).
    pub fn press(&mut self, key: TimelineKey) {
        self.request_generation += 1;
        let requested = match key {
            TimelineKey::StepForward => Some(self.current.saturating_add(1).min(self.total)),
            TimelineKey::StepBack => Some(self.current.saturating_sub(1).max(1)),
            TimelineKey::NextMarker => self
                .markers
                .iter()
                .copied()
                .find(|&marker| marker > self.current)
                .or(Some(self.total)),
            TimelineKey::Home => Some(1),
            TimelineKey::End => Some(self.total),
            TimelineKey::Goto(tick) => Some(tick),
            TimelineKey::Cancel => None,
        };
        // THE PRE-LAYOUT GATE (the ruling's law): every target is
        // validated against the report's own range HERE — a rejected
        // request never reaches the render (no arithmetic runs on
        // it: the comparison alone decides, `u64::MAX` included).
        match requested {
            Some(target) if target == 0 || target > self.total => {
                self.refusal = Some(format!(
                    "goto {target} is outside the report's ticks 1..={}",
                    self.total
                ));
                self.requested = None;
            }
            Some(target) => {
                self.refusal = None;
                self.requested = Some(target);
            }
            None => {
                // Cancel: the pending request clears; the completed
                // position stands.
                self.refusal = None;
                self.requested = None;
            }
        }
    }

    /// Runs the pending request through the shared session (the ONE
    /// verdict path — the same door the agent CLI drives), applying
    /// the controller law to the answer:
    ///
    /// * `Match` — the displayed position advances to the target,
    ///   capped by the pinned first divergence (a matching window
    ///   cannot advance past a known failure); the vouched window
    ///   becomes the Match's (anchor boundary..=target, from tick 1
    ///   for a snapshot anchor), and the verified PREFIX rises to the
    ///   target only when that window touches the prefix (evidence
    ///   only — a checkpoint jump vouches for its point alone).
    /// * `Execution` — the first divergence pins at the EARLIEST tick
    ///   ever reported (a later failure never overwrites it); the
    ///   displayed position and the verified prefix never pass it, and
    ///   no window stands.
    /// * A refused target (`Target` / `Admission` / `Checkpoint`) —
    ///   the completed position stands; no window stands.
    /// * Cancellation (the in-flight flag) — NO verdict: the position
    ///   stands (never a partial Match).
    /// * A LATE completion (the request generation moved under it —
    ///   a superseded or cancelled request) — discarded; the state is
    ///   untouched.
    pub fn run_pending(&mut self) {
        let Some(target) = self.requested else {
            return;
        };
        let generation = self.request_generation;
        let cancellation = self.cancellation.clone();
        let outcome = self
            .session
            .seek_cancellable(target, move |_| cancellation.load(Ordering::Relaxed));
        // The late-completion law: a verdict from a superseded or
        // cancelled request never moves the state.
        if generation != self.request_generation {
            self.cancellation.store(false, Ordering::Relaxed);
            return;
        }
        let verdict = match outcome {
            Ok(Some(verdict)) => verdict,
            // The in-flight cancellation: NO verdict — the strip
            // keeps its position.
            Ok(None) => {
                self.requested = None;
                self.cancellation.store(false, Ordering::Relaxed);
                return;
            }
            Err(error) => {
                // The session's replayed open-time failure (the
                // door-parity class): the refusal text carries it;
                // the position stands.
                self.refusal = Some(format!(
                    "the held generation's checkpoint read failed: {error}"
                ));
                self.requested = None;
                self.cancellation.store(false, Ordering::Relaxed);
                return;
            }
        };
        self.last_verdict = Some(verdict.clone());
        match &verdict {
            SeekVerdict::Match {
                sought_tick,
                from_checkpoint,
                ..
            } => {
                // THE WINDOW (the honest vouch): a Match validates the
                // anchor row at `from_checkpoint` plus every replayed
                // row to the target; a tick-0 snapshot anchor carries
                // no boundary row of its own, so its vouch starts at
                // tick 1.
                let window_start = (*from_checkpoint).max(1);
                let window_end = *sought_tick;
                self.window = Some((window_start, window_end));
                let cap = self
                    .divergence
                    .as_ref()
                    .map_or(u64::MAX, |(tick, _)| tick.saturating_sub(1));
                // The displayed position: the seek's landing, capped
                // by the pinned first divergence (a matching window
                // cannot advance past a known failure).
                self.current = window_end.min(cap);
                // THE PREFIX ADVANCES ONLY WITH EVIDENCE: the
                // contiguous run 1..=verified grows to the window's
                // end only when the window TOUCHES the run (an
                // exact-boundary checkpoint jump vouches for its
                // point alone — the gap it skipped is not evidence);
                // the cap holds, so the prefix never crosses a known
                // failure either.
                if window_start <= self.verified.saturating_add(1) {
                    self.verified = self.verified.max(window_end.min(cap));
                }
            }
            SeekVerdict::Execution { first_tick, .. } => {
                let first = *first_tick;
                // THE FIRST-DIVERGENCE LAW: the EARLIEST tick is the
                // package's answer — a later failure never
                // overwrites it (its lines ride the carried verdict);
                // the marker bounds the position and the prefix.
                let keep = self.divergence.as_ref().is_none_or(|entry| first < entry.0);
                if keep {
                    self.divergence = Some((first, verdict.output_lines()));
                }
                let cap = first.saturating_sub(1);
                self.current = self.current.min(cap);
                self.verified = self.verified.min(cap);
                // A divergence vouches nothing: no window stands.
                self.window = None;
            }
            SeekVerdict::Target { .. }
            | SeekVerdict::Admission(_)
            | SeekVerdict::Checkpoint { .. } => {
                // The refused request leaves the completed position
                // standing (the read-only surface's own refusal) and
                // vouches no window.
                self.window = None;
            }
        }
        self.requested = None;
        self.cancellation.store(false, Ordering::Relaxed);
    }

    /// Renders the timeline strip (the fixed-size visible surface):
    /// markers `|`, the pending target `r`, the displayed position
    /// `c`, the first divergence `X` — painted LAST, so the divergence
    /// DOMINATES a shared cell (current-90 never hides a failure at
    /// 91 in the same cell). Exactly [`STRIP_WIDTH`] characters,
    /// always.
    #[must_use]
    pub fn render(&self) -> String {
        let total = self.total.max(1);
        let width = (STRIP_WIDTH - 1) as u128;
        let at = |tick: u64| {
            ((tick as u128) * width / (total as u128))
                .min(width)
                .min((STRIP_WIDTH - 1) as u128) as usize
        };
        let mut cells = vec![b'.'; STRIP_WIDTH];
        for &marker in &self.markers {
            cells[at(marker)] = b'|';
        }
        if let Some(requested) = self.requested {
            cells[at(requested)] = b'r';
        }
        if self.current > 0 {
            cells[at(self.current)] = b'c';
        }
        // THE DIVERGENCE MARKER PAINTS LAST (the ruling's first law):
        // it dominates the shared cell — the failure stays visible
        // beside the position it bounds.
        if let Some((tick, _)) = self.divergence {
            cells[at(tick)] = b'X';
        }
        cells.into_iter().map(char::from).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// One scratch root per witness (the batteries' convention).
    fn fresh_dir(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("replay-timeline-{label}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// Records the canonical package and opens a controller over it.
    fn canonical_controller(label: &str) -> (PathBuf, TimelineController) {
        let root = fresh_dir(label);
        crate::replay_report::record_canonical_package(&root).unwrap();
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        (root, TimelineController::open(session))
    }

    /// Doctors one tick row's dynamics digest (a valid 16-hex word,
    /// the wrong value): the replay diverges at that tick.
    fn doctor_report_tick_dynamics(root: &Path, tick: u64) {
        let text = std::fs::read_to_string(root.join(crate::replay_report::REPORT_FILE)).unwrap();
        let needle = format!("tick: {tick} ");
        let mut out = String::with_capacity(text.len());
        let mut doctored = false;
        for line in text.lines() {
            if !doctored && line.starts_with(&needle) {
                doctored = true;
                let trace = line
                    .split(" trace=")
                    .nth(1)
                    .and_then(|rest| rest.split(" dynamics=").next())
                    .expect("the tick row carries its fields");
                out.push_str(&format!(
                    "tick: {tick} trace={trace} dynamics=0000000000000000\n"
                ));
            } else {
                out.push_str(line);
                out.push('\n');
            }
        }
        assert!(doctored, "the tick {tick} row was found");
        std::fs::write(root.join(crate::replay_report::REPORT_FILE), out.as_bytes()).unwrap();
    }

    /// THE LENGTH LAW: the timeline's length comes from the REPORT
    /// (the ruling's clause — the prototype's `TOTAL_TICKS` constant
    /// is gone by construction): a synthetic 45-tick package opens a
    /// timeline of 45, with no markers (the recorder's cadence
    /// boundaries do not exist for it).
    #[test]
    fn the_timeline_length_comes_from_the_report() {
        let root = fresh_dir("length-law");
        // The synthetic package: 45 ticks, one real asset, the
        // build's genuine stamps (the admission's floor).
        let asset_bytes = b"timeline-law asset".to_vec();
        std::fs::create_dir_all(root.join("inputs").join("probe")).unwrap();
        std::fs::write(
            root.join("inputs").join("probe").join("asset.bin"),
            &asset_bytes,
        )
        .unwrap();
        let asset_hex: String = engine_core::sha256::digest(&asset_bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut report = String::new();
        report.push_str("postrust-replay-report\n");
        report.push_str(&format!(
            "format: {}\nbuild: engine-slice/{}\nrevision: commit={} tree={} provenance={}\ncadence: scripted hz=60\n",
            crate::replay_report::REPORT_FORMAT_VERSION,
            env!("CARGO_PKG_VERSION"),
            env!("S7_GIT_COMMIT"),
            env!("S7_GIT_DIRTY"),
            env!("S7_GIT_PROVENANCE"),
        ));
        report.push_str(&format!(
            "trace-algo: {}\ndynamics-algo: {}\ntotal-ticks: 45\n",
            crate::replay_report::TRACE_ALGO,
            crate::replay_report::DYNAMICS_ALGO,
        ));
        report.push_str(&format!("asset: probe/asset.bin sha256={asset_hex}\n"));
        report.push_str("snapshot: crate-translation 00000000 00000000 00000000\n");
        report.push_str("segment: ticks=45 forward=1 strafe=0 jump=0 sprint=0 look-yaw=00000000 look-pitch=00000000\n");
        for tick in 1..=45u64 {
            report.push_str(&format!(
                "tick: {tick} trace=0123456789abcdef dynamics=fedcba9876543210\n"
            ));
        }
        std::fs::write(
            root.join(crate::replay_report::REPORT_FILE),
            report.as_bytes(),
        )
        .unwrap();

        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the synthetic package admits");
        let mut controller = TimelineController::open(session);
        assert_eq!(controller.total(), 45, "the length is the REPORT's own");
        assert!(
            controller.markers().is_empty(),
            "no retained boundaries for it"
        );
        // The request door validates against the REPORT's range —
        // 46 refuses, 45 stands (the pre-layout law, the report's
        // own bound).
        controller.press(TimelineKey::Goto(46));
        assert!(controller.requested().is_none());
        assert!(controller.refusal().unwrap().contains("1..=45"));
        controller.press(TimelineKey::Goto(45));
        assert_eq!(controller.requested(), Some(45));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE RENDER LAWS: fixed width always; the divergence marker
    /// DOMINATES a shared cell (current-90 never hides a failure at
    /// 91 — the ruling's first law).
    #[test]
    fn the_render_is_fixed_width_and_the_divergence_dominates() {
        let root = fresh_dir("render-law");
        crate::replay_report::record_canonical_package(&root).unwrap();
        // The doctoring PRECEDES the open: the session holds the
        // admitted generation (zero disk contact after open — the D5
        // ruling's own law), so the divergence is part of the
        // generation the timeline scrubs.
        doctor_report_tick_dynamics(&root, 91);
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        let mut controller = TimelineController::open(session);
        assert_eq!(controller.render().chars().count(), STRIP_WIDTH);
        controller.press(TimelineKey::Goto(90));
        controller.run_pending();
        assert_eq!(controller.displayed(), 90);
        assert!(
            controller.render().contains('c'),
            "the position renders while no divergence is known"
        );
        controller.press(TimelineKey::Goto(91));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Execution { first_tick: 91, .. })
        ));
        let strip = controller.render();
        assert_eq!(strip.chars().count(), STRIP_WIDTH, "fixed width");
        // Ticks 90 and 91 share a cell at this width — the divergence
        // marker DOMINATES the shared cell (the ruling's law: the
        // failure stays visible; the design's "divergence dominates"
        // trade). The position is carried by the machine-checkable
        // state (displayed()), never by overwriting the failure.
        assert!(
            strip.contains('X'),
            "the failure at 91 stays visible: {strip}"
        );
        assert_eq!(
            controller.displayed(),
            90,
            "the state carries the position beside the marker"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE POSITION LAWS (the ruling's items 2 and 3): a matching
    /// window at 120 cannot advance past known failure 91; a later
    /// failure at 121 retains 91.
    #[test]
    fn the_matching_window_cannot_advance_past_the_known_failure() {
        let root = fresh_dir("window-law");
        crate::replay_report::record_canonical_package(&root).unwrap();
        // The doctoring PRECEDES the open (the session holds the
        // admitted generation — zero disk contact after open); the
        // LAW's sequence is the interaction's: the failure at 91 is
        // known BEFORE the 120 window and the 121 failure run.
        doctor_report_tick_dynamics(&root, 91);
        doctor_report_tick_dynamics(&root, 121);
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        let mut controller = TimelineController::open(session);
        controller.press(TimelineKey::Goto(90));
        controller.run_pending();
        assert_eq!(controller.window(), Some((90, 90)));
        assert_eq!(controller.verified(), 0, "a point jump vouches no prefix");
        controller.press(TimelineKey::Goto(91));
        controller.run_pending();
        assert_eq!(controller.divergence().map(|(tick, _)| tick), Some(91));
        assert_eq!(controller.displayed(), 90);
        assert_eq!(controller.window(), None, "a divergence vouches no window");
        // The honest 120 window matches — but the known failure
        // stands: neither position nor prefix crosses it, and the
        // Match's vouch is its point window, not a prefix claim.
        controller.press(TimelineKey::Goto(120));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Match { .. })
        ));
        assert_eq!(controller.displayed(), 90, "the marker bounds the position");
        assert_eq!(
            controller.window(),
            Some((120, 120)),
            "the exact-boundary jump vouches its boundary point"
        );
        assert_eq!(controller.verified(), 0, "the prefix never crosses it");
        // The later failure at 121 retains 91 (the earliest stands).
        controller.press(TimelineKey::Goto(121));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Execution {
                first_tick: 121,
                ..
            })
        ));
        assert_eq!(
            controller.divergence().map(|(tick, _)| tick),
            Some(91),
            "the FIRST divergence is retained"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE PRE-LAYOUT LAW (the ruling's item 4): out-of-range and
    /// `u64::MAX` refuse at the REQUEST door with precise text; the
    /// render never sees them (no arithmetic runs on a rejected
    /// request — the prototype's overflow panic is gone by
    /// construction).
    #[test]
    fn the_out_of_range_and_u64_max_requests_refuse_before_layout() {
        let (_root, mut controller) = canonical_controller("pre-layout");
        controller.press(TimelineKey::Goto(u64::MAX));
        assert!(controller.requested().is_none(), "u64::MAX refuses");
        let refusal = controller.refusal().unwrap();
        assert!(
            refusal.contains("18446744073709551615") && refusal.contains("1..=210"),
            "the refusal is precise: {refusal}"
        );
        let strip = controller.render();
        assert_eq!(strip.chars().count(), STRIP_WIDTH, "fixed width");
        assert!(!strip.contains('r'), "a rejected request never renders");
        controller.press(TimelineKey::Goto(211));
        assert!(controller.requested().is_none(), "211 refuses");
        assert!(controller.refusal().unwrap().contains("1..=210"));
        controller.press(TimelineKey::End);
        assert_eq!(controller.requested(), Some(210), "the total stands");
        assert!(
            controller.refusal().is_none(),
            "an accepted press clears the refusal"
        );
    }

    /// THE STATE DISTINCTION (the ruling's B6 clause, extended by the
    /// WINDOW/PREFIX law): requested / displayed / verified / window
    /// are four distinct notions — a checkpoint-window Match advances
    /// displayed and the window but NOT the prefix (the gap it skipped
    /// is no evidence); the snapshot-anchored seek vouches from tick 1
    /// and a window that touches the prefix then advances it; StepBack
    /// moves displayed backward while the prefix stands; Cancel clears
    /// requested without touching any of them.
    #[test]
    fn the_state_distinguishes_requested_displayed_and_verified() {
        let (_root, mut controller) = canonical_controller("state-law");
        // A Match to 119 (anchor 90): displayed 119, window 90-119 —
        // but the prefix stands at 0 (6..=89 was never replayed).
        controller.press(TimelineKey::Goto(119));
        assert_eq!(controller.requested(), Some(119));
        controller.run_pending();
        assert_eq!(controller.requested(), None, "the request consumed");
        assert_eq!(controller.displayed(), 119);
        assert_eq!(controller.window(), Some((90, 119)));
        assert_eq!(
            controller.verified(),
            0,
            "a window with a gap vouches no prefix"
        );
        // The snapshot-anchored seek to 89 replays every row from 1:
        // the prefix rises to 89 (the window is 1-89 — it touches 0).
        controller.press(TimelineKey::Goto(89));
        controller.run_pending();
        assert_eq!(controller.window(), Some((1, 89)));
        assert_eq!(
            controller.verified(),
            89,
            "the contiguous replay IS evidence"
        );
        // The 119 window again now TOUCHES the prefix (90 <= 89+1):
        // the prefix advances on that evidence.
        controller.press(TimelineKey::Goto(119));
        controller.run_pending();
        assert_eq!(
            controller.verified(),
            119,
            "the touching window advances it"
        );
        // StepBack: displayed steps back; the prefix stands (it is
        // evidence, not a position).
        controller.press(TimelineKey::StepBack);
        controller.run_pending();
        assert_eq!(controller.displayed(), 118);
        assert_eq!(controller.verified(), 119, "the prefix is not a position");
        // Cancel: requested clears; everything else stands.
        controller.press(TimelineKey::Goto(180));
        controller.press(TimelineKey::Cancel);
        assert!(controller.requested().is_none());
        controller.run_pending();
        assert_eq!(
            controller.displayed(),
            118,
            "the cancelled request never ran"
        );
        assert_eq!(controller.verified(), 119);
        assert_eq!(
            controller.window(),
            Some((90, 118)),
            "no verdict, no new window (the StepBack Match's stands)"
        );
    }

    /// THE 120-VS-91 WITNESS (Lane-R's named review case, 120-FIRST
    /// order): a FIRST jump to 120 over a package broken at 91 matches
    /// — the checkpoint window at 120 is valid — but the state must
    /// report it as a WINDOW, never as verified continuous history.
    /// Pre-fix this sequence reported `displayed=120 verified=120
    /// divergence=-`; now `displayed=120 verified=0 window=120-120`
    /// and the machine-readable `verified()` stays where the evidence
    /// ends while the later failure at 91 caps the position.
    #[test]
    fn the_first_jump_to_120_reports_a_window_not_a_prefix() {
        let root = fresh_dir("witness-120-first");
        crate::replay_report::record_canonical_package(&root).unwrap();
        doctor_report_tick_dynamics(&root, 91);
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        let mut controller = TimelineController::open(session);
        // The first jump to 120: the exact-boundary checkpoint seek
        // re-VALIDATES tick 120's row (and its continuation state) — a
        // point vouch. The mismatching row 91 sits in the gap it
        // skipped, so the prefix claim is 0, not 120.
        controller.press(TimelineKey::Goto(120));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Match {
                sought_tick: 120,
                replayed_ticks: 0,
                ..
            })
        ));
        assert_eq!(
            controller.displayed(),
            120,
            "the position is the seek's landing"
        );
        assert_eq!(
            controller.window(),
            Some((120, 120)),
            "the vouch is the boundary point"
        );
        assert_eq!(
            controller.verified(),
            0,
            "the misleading 120-prefix claim is gone"
        );
        assert_eq!(controller.divergence(), None, "nothing has touched 91 yet");
        // The second order: 91 reveals the failure — the earliest
        // divergence pins, the position caps behind it, and the
        // prefix (already honest at 0) stays capped.
        controller.press(TimelineKey::Goto(91));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Execution { first_tick: 91, .. })
        ));
        assert_eq!(controller.divergence().map(|(tick, _)| tick), Some(91));
        assert_eq!(controller.displayed(), 90);
        assert_eq!(controller.verified(), 0);
        assert_eq!(controller.window(), None, "the divergence vouches nothing");
        // Back to 120: the window still matches (the review's "the
        // report stayed unchanged during the queries" — a real
        // window), but position and prefix stand capped behind 91.
        controller.press(TimelineKey::Goto(120));
        controller.run_pending();
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Match {
                sought_tick: 120,
                ..
            })
        ));
        assert_eq!(
            controller.displayed(),
            90,
            "the known failure bounds the position"
        );
        assert_eq!(controller.verified(), 0, "and the prefix");
        assert_eq!(
            controller.window(),
            Some((120, 120)),
            "the window's evidence stands"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE PREFIX-EVIDENCE LAW: the contiguous prefix chains ONLY
    /// through touching windows — checkpoint-only jumps (exact
    /// boundaries, zero replayed ticks) advance it when they touch,
    /// leave it standing when they skip, and a backward step never
    /// lowers it (it is evidence, not position).
    #[test]
    fn the_prefix_advances_only_with_contiguous_evidence() {
        let (_root, mut controller) = canonical_controller("prefix-evidence");
        // Checkpoint-only jumps with gaps: windows without prefix.
        controller.press(TimelineKey::Goto(90));
        controller.run_pending();
        assert_eq!(controller.window(), Some((90, 90)));
        assert_eq!(controller.verified(), 0);
        controller.press(TimelineKey::Goto(210));
        controller.run_pending();
        assert_eq!(
            controller.window(),
            Some((210, 210)),
            "a distant point jump"
        );
        assert_eq!(controller.verified(), 0, "still no contiguous evidence");
        // The snapshot replay 1..=89 is evidence from tick 1.
        controller.press(TimelineKey::Goto(89));
        controller.run_pending();
        assert_eq!(controller.window(), Some((1, 89)));
        assert_eq!(controller.verified(), 89);
        // 90 touches 89+1: the point vouch extends the chain by one.
        controller.press(TimelineKey::Goto(90));
        controller.run_pending();
        assert_eq!(controller.verified(), 90);
        // The window 90-119 starts ON the prefix: it chains to 119.
        controller.press(TimelineKey::Goto(119));
        controller.run_pending();
        assert_eq!(controller.window(), Some((90, 119)));
        assert_eq!(controller.verified(), 119);
        // StepForward to 120: the exact-boundary point vouch at 120
        // touches 119+1 — the chain holds across a checkpoint-only
        // jump with no gap.
        controller.press(TimelineKey::StepForward);
        controller.run_pending();
        assert_eq!(controller.window(), Some((120, 120)));
        assert_eq!(controller.verified(), 120);
        // A jump to 210 skips the gap 121..=209: the point vouch
        // stands alone; the prefix holds at 120.
        controller.press(TimelineKey::Goto(210));
        controller.run_pending();
        assert_eq!(controller.window(), Some((210, 210)));
        assert_eq!(controller.verified(), 120, "skipped rows are not evidence");
        // Backtracking: displayed steps back; the prefix is evidence
        // already gathered — a backward position never lowers it.
        controller.press(TimelineKey::StepBack);
        controller.run_pending();
        assert_eq!(controller.displayed(), 209);
        assert_eq!(controller.window(), Some((180, 209)));
        assert_eq!(
            controller.verified(),
            120,
            "the prefix stands on backtracking"
        );
    }

    /// THE COALESCING LAW (preserved from the design): rapid direction
    /// changes supersede — only the LAST request runs; Esc cancels the
    /// pending request, never the completed position.
    #[test]
    fn the_rapid_direction_changes_coalesce_to_the_last_request() {
        let (_root, mut controller) = canonical_controller("coalescing");
        controller.press(TimelineKey::Goto(100));
        controller.run_pending();
        assert_eq!(controller.displayed(), 100);
        for _ in 0..5 {
            controller.press(TimelineKey::StepForward);
            controller.press(TimelineKey::StepBack);
        }
        controller.run_pending();
        assert_eq!(controller.displayed(), 99, "the last direction wins");
        assert!(matches!(
            controller.last_verdict(),
            Some(SeekVerdict::Match {
                sought_tick: 99,
                ..
            })
        ));
    }

    /// THE IN-FLIGHT CANCELLATION LAW (the ruling's item 5): the
    /// cancellation flag yields NO verdict — the position stands (the
    /// session-level mid-replay cancellation rides the same hook; the
    /// session battery pins the threshold form). The flag is consumed
    /// by the run it cancels (the next run starts uncancelled).
    #[test]
    fn the_in_flight_cancellation_yields_no_verdict() {
        let (_root, mut controller) = canonical_controller("cancel-law");
        controller.press(TimelineKey::Goto(100));
        controller.run_pending();
        assert_eq!(controller.displayed(), 100);
        let verdict_before = controller.last_verdict().cloned();
        let window_before = controller.window();
        controller.press(TimelineKey::Goto(180));
        controller.request_cancellation();
        controller.run_pending();
        assert!(controller.requested().is_none(), "the request consumed");
        assert_eq!(controller.displayed(), 100, "the position stands");
        assert_eq!(
            controller.window(),
            window_before,
            "a cancelled seek produces no verdict and no new window"
        );
        assert_eq!(
            controller.last_verdict(),
            verdict_before.as_ref(),
            "NO new verdict — never a partial Match"
        );
        // The flag was consumed: the next run answers.
        controller.run_pending(); // nothing pending — no-op
        controller.press(TimelineKey::Goto(180));
        controller.run_pending();
        assert_eq!(
            controller.displayed(),
            180,
            "the next run starts uncancelled"
        );
    }

    /// THE KEYBOARD MAP'S WHOLE SCRIPT (the design's interaction
    /// contract, over the production controller): Home, the step walk,
    /// the marker hop, the coalesced scrub, Esc, End, StepBack, the
    /// refusal — each step's state asserted (the C2 battery's script,
    /// carried onto the production surface).
    #[test]
    fn the_timeline_drives_the_real_seek_surface() {
        let (root, mut controller) = canonical_controller("interaction");
        assert_eq!(controller.markers(), &[90, 120, 150, 180, 210]);
        assert_eq!(controller.total(), 210);

        // Home: tick 1 (the snapshot anchors — below every boundary).
        controller.press(TimelineKey::Home);
        controller.run_pending();
        assert_eq!(controller.displayed(), 1);
        match controller.last_verdict() {
            Some(SeekVerdict::Match {
                from_checkpoint,
                replayed_ticks,
                ..
            }) => {
                assert_eq!(*from_checkpoint, 0);
                assert_eq!(*replayed_ticks, 1);
            }
            other => panic!("the home seek matches (got {other:?})"),
        }

        // The step walk to 5, then the marker hop to 90.
        for _ in 0..4 {
            controller.press(TimelineKey::StepForward);
            controller.run_pending();
        }
        assert_eq!(controller.displayed(), 5);
        controller.press(TimelineKey::NextMarker);
        controller.run_pending();
        assert_eq!(controller.displayed(), 90, "the marker hop lands on 90");

        // The coalesced scrub: three requests, only the LAST runs.
        controller.press(TimelineKey::Goto(100));
        controller.press(TimelineKey::Goto(110));
        controller.press(TimelineKey::Goto(119));
        controller.run_pending();
        assert_eq!(controller.displayed(), 119);
        match controller.last_verdict() {
            Some(SeekVerdict::Match {
                from_checkpoint,
                replayed_ticks,
                ..
            }) => {
                assert_eq!(*from_checkpoint, 90);
                assert_eq!(*replayed_ticks, 29, "the visible progress");
            }
            other => panic!("the scrub seek matches (got {other:?})"),
        }

        // Esc cancels the PENDING request; the completed position stands.
        controller.press(TimelineKey::Goto(180));
        controller.press(TimelineKey::Cancel);
        assert!(controller.requested().is_none());
        controller.run_pending();
        assert_eq!(controller.displayed(), 119);

        // The strip: markers, position; no pending marker; no
        // divergence on the honest package.
        let strip = controller.render();
        assert!(strip.contains('c'));
        assert!(!strip.contains('r'));
        assert_eq!(strip.matches('|').count(), 5);
        assert!(!strip.contains('X'));

        // End, then StepBack.
        controller.press(TimelineKey::End);
        controller.run_pending();
        assert_eq!(controller.displayed(), 210);
        controller.press(TimelineKey::StepBack);
        controller.run_pending();
        assert_eq!(controller.displayed(), 209);

        // The out-of-range refusal leaves the position standing.
        controller.press(TimelineKey::Goto(211));
        controller.run_pending();
        assert!(
            matches!(
                controller.last_verdict(),
                Some(SeekVerdict::Target { requested: 211, .. })
            ) || controller.refusal().is_some()
        );
        assert_eq!(
            controller.displayed(),
            209,
            "the refusal never moves the position"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE READ-ONLY LAW over the controller surface (the scrubbing
    /// law, extended to the production controller): a full scripted
    /// scrub — every tick through the keyboard map, plus the refused
    /// targets — leaves the package BYTE-IDENTICAL (every file's
    /// digest + the file set, before vs after).
    #[test]
    fn scrubbing_through_the_controller_leaves_the_package_unchanged() {
        fn tree_digest(root: &std::path::Path) -> Vec<(PathBuf, String)> {
            fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
                let mut entries: Vec<_> = std::fs::read_dir(dir)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .collect();
                entries.sort();
                for path in entries {
                    if path.is_dir() {
                        walk(&path, out);
                    } else {
                        out.push(path);
                    }
                }
            }
            let mut files = Vec::new();
            walk(root, &mut files);
            files
                .into_iter()
                .map(|path| {
                    let bytes = std::fs::read(&path).unwrap();
                    (
                        path.strip_prefix(root).unwrap().to_owned(),
                        engine_core::sha256::digest(&bytes)
                            .iter()
                            .map(|byte| format!("{byte:02x}"))
                            .collect::<String>(),
                    )
                })
                .collect()
        }
        let (root, mut controller) = canonical_controller("scrub-law");
        let before = tree_digest(&root);
        assert_eq!(before.len(), 7, "the canonical package's seven files");
        // The full scrub: every tick, the boundaries, the refused
        // targets — through the controller's whole surface.
        for target in 1..=210u64 {
            controller.press(TimelineKey::Goto(target));
            controller.run_pending();
        }
        for refused in [0u64, 211, u64::MAX] {
            controller.press(TimelineKey::Goto(refused));
            controller.run_pending();
        }
        let after = tree_digest(&root);
        assert_eq!(
            before, after,
            "the full scrub leaves every file byte-identical (the read-only law)"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

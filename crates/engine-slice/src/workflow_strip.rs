//! WS (the wave-3 desktop handoff's "Human and agent workflow") — the
//! keyboard-operable workflow strip as a VIEW/INPUT layer over the ONE
//! session.
//!
//! The brief: keep the CLI (the agent/CLI contract is untouched — this
//! strip is ADDITIVE for humans, zero behavior change to any existing
//! stdin path); prototype a keyboard-operable, readable strip over the
//! SAME session with explicit focus, requested/displayed state, proven
//! ranges, first failure, cancellation and late-completion handling;
//! return fixed-size captures, a deterministic key script, and the
//! corresponding machine-readable state.
//!
//! The strip is a view, never a second state-holder: it WRAPS a
//! [`TimelineController`] (which owns the shared
//! [`ReplaySession`](crate::replay_checkpoint::ReplaySession) —
//! one admission per open, the same verdict path the agent CLI rides)
//! and adds exactly the human-facing surfaces the design laws left
//! invisible: an always-visible FOCUS, an event ledger that SURFACES
//! the controller's existing cancellation / coalescing / first-failure
//! semantics by observing its public state (never re-implementing the
//! laws), a fixed-size capture, and a machine-readable JSON panel of
//! the SAME state the strip displays. It writes nothing: no package
//! bytes, no renderer bytes, no device — pure CPU text, deterministic
//! like the controller it rides (no clocks, no paths, no random
//! values; the battery pins the double-run identity and the
//! read-only law).
//!
//! ## What the view adds (and what it only renders)
//!
//! * **Focus (explicit, always visible).** Two regions — `timeline`
//!   (the scrub keys) and `events` (the ledger browser). `tab` moves
//!   focus; a key aimed at the unfocused region REFUSES visibly
//!   (a `route-refusal` event — focus is real routing, not a label).
//!   The focus names the region every capture line reads against.
//! * **Requested vs displayed vs proven ranges.** The controller
//!   already separates requested / displayed / verified / window (the
//!   WINDOW-is-not-a-PREFIX law); the capture renders all four — the
//!   state line carries the numbers, the proven track paints the
//!   contiguous verified prefix `=`, the last Match's vouched window
//!   `~`, the markers `|`, the displayed cursor `c`, the pending
//!   request `r`, and the first divergence `X` (painted LAST, so the
//!   failure dominates its cell — the D5 law, same cell mapping as
//!   [`crate::timeline::TimelineController::render`]).
//! * **First failure, cancellation, late completions VISIBLE.** The
//!   controller's laws already pin the first divergence (earliest
//!   wins, later ones retained), the in-flight cancellation (NO
//!   verdict, position holds), and the generation-gated late-answer
//!   discard (a superseded or cancelled request's verdict never moves
//!   the state — pinned by the timeline battery; in the synchronous
//!   script form the same law is observable as COALESCING: only the
//!   last request ever runs). The strip's ledger turns each of those
//!   state transitions into a named, bounded, displayed event —
//!   surfaced, never re-implemented.
//!
//! ## The fixed-size capture law
//!
//! Every capture is exactly [`CAPTURE_LINES`] lines of exactly
//! [`STRIP_WIDTH`] characters (the controller's own strip width — the
//! one geometry): focus
//! line, state line, proven track, event line. Longer content
//! truncates with a literal `...`; shorter pads with spaces — the
//! block's byte size is CONSTANT at every deterministic point of the
//! script (the fixed-size capture form the D5 door established for
//! the single strip line, extended to the panel).
//!
//! ## The deterministic key script
//!
//! [`KEY_SCRIPT`] is the named, reproducible script (a plain stdin
//! line per key — any agent can re-run it through
//! `engine-slice --workflow-strip <package-dir>`). The battery drives
//! it end to end and pins the double-run byte identity, the fixed
//! capture size at every point, the visible semantics, and the
//! package's digest invariance.

use std::collections::VecDeque;

use crate::replay_checkpoint::SeekVerdict;
use crate::timeline::{STRIP_WIDTH, TimelineController, TimelineKey};

/// The capture's fixed line count (focus / state / proven track /
/// event). The capture block is always this many lines.
pub const CAPTURE_LINES: usize = 4;

/// The event ledger's bound (the fixed-size law's memory half: the
/// panel carries at most this many trailing events, the oldest
/// dropped first; the running total stays visible).
pub const LEDGER_LIMIT: usize = 8;

/// The event detail's character bound (the capture line and the JSON
/// panel both carry details; longer text truncates with a literal
/// `...` — deterministic in every renderer).
pub const DETAIL_LIMIT: usize = 60;

/// The named deterministic key script (the deliverable): the exact
/// key sequence that drives the captures — one key per stdin line,
/// reproducible by any agent against a canonical package doctored at
/// ticks 91 and 121 (the session-bounds witness shape: the first
/// failure and a later one). It exercises every
/// surface: the route refusal under the wrong focus, the snapshot
/// seek, the checkpoint window at 120, the first-failure pin at 91,
/// the capped re-seek, the retained later failure at 121, the
/// pre-layout refusal at 300, the coalescing scrub, the Esc cancel,
/// the in-flight cancellation, the focus switch with the ledger
/// walk, and the door's unknown-key refusal.
pub const KEY_SCRIPT: &str = "up\nhome\nend\ngoto 120\ngoto 91\ngoto 120\ngoto 121\ngoto 300\nscrub 100\nscrub 110\nrun\nscrub 150\nesc\ncancel-run 200\ntab\nup\ndown\ntab\nfwd\nbogus\n";

/// The strip's keyboard map (the view's whole input surface, one
/// stdin line per key): the timeline controller's keys plus the
/// strip's own routing (`tab`, `up`, `down`), the deferred request
/// (`scrub`, run later by `run` — the coalescing demo the synchronous
/// door cannot otherwise show), and the scripted in-flight
/// cancellation (`cancel-run`: arm the controller's cancellation
/// flag, then run — the SAME session hook the hub key thread sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripKey {
    /// Move focus to the other region (timeline ↔ events).
    Tab,
    /// Scroll the ledger selection up (events region).
    Up,
    /// Scroll the ledger selection down (events region).
    Down,
    /// Run the pending request now (timeline region; the deferred
    /// half of the coalescing demo).
    Run,
    /// Request a tick WITHOUT running it (timeline region) — a
    /// pending request survives this keypress; a later request
    /// supersedes it (the coalescing/late-answer family, visible).
    Defer(u64),
    /// Request a tick and arm the in-flight cancellation before the
    /// run (timeline region) — the session's cancellable seek answers
    /// with NO verdict and the strip keeps its position.
    CancelRun(u64),
    /// One of the controller's own keys (fwd/back/marker/home/end/
    /// esc/goto — press and run, the synchronous door's law).
    Timeline(TimelineKey),
}

/// Parses one strip key line. Unknown lines refuse precisely (the
/// door's refusal is visible and the script continues — the timeline
/// door's discipline, kept).
///
/// # Errors
///
/// Returns the precise refusal text for an unknown or malformed key.
pub fn parse_strip_key(line: &str) -> Result<StripKey, String> {
    use StripKey::Timeline;
    match line {
        "tab" => Ok(StripKey::Tab),
        "up" => Ok(StripKey::Up),
        "down" => Ok(StripKey::Down),
        "run" => Ok(StripKey::Run),
        "fwd" => Ok(Timeline(TimelineKey::StepForward)),
        "back" => Ok(Timeline(TimelineKey::StepBack)),
        "marker" => Ok(Timeline(TimelineKey::NextMarker)),
        "home" => Ok(Timeline(TimelineKey::Home)),
        "end" => Ok(Timeline(TimelineKey::End)),
        "esc" => Ok(Timeline(TimelineKey::Cancel)),
        _ => {
            let (verb, rest) = line
                .split_once(' ')
                .ok_or_else(|| format!("unknown key {line:?}"))?;
            let tick = rest
                .parse::<u64>()
                .map_err(|_| format!("{verb} requires a tick number (got {rest})"))?;
            match verb {
                "goto" => Ok(Timeline(TimelineKey::Goto(tick))),
                "scrub" => Ok(StripKey::Defer(tick)),
                "cancel-run" => Ok(StripKey::CancelRun(tick)),
                _ => Err(format!("unknown key {line:?}")),
            }
        }
    }
}

/// The strip's focus: which region the keys act on (explicit,
/// always visible in every capture and the panel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// The scrub surface (the controller's keys, `scrub`, `run`,
    /// `cancel-run`).
    Timeline,
    /// The event ledger (up/down over the recorded events).
    Events,
}

impl Focus {
    /// The focus's machine-readable name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Focus::Timeline => "timeline",
            Focus::Events => "events",
        }
    }
}

/// One ledger entry: the event's absolute sequence, its kind (a
/// stable machine-readable name), and its bounded detail.
#[derive(Debug, Clone)]
pub struct StripEvent {
    /// The event's absolute sequence (the ledger is bounded, the
    /// sequence is not).
    pub seq: u64,
    /// The stable event kind (`focus`, `match`, `first-failure`,
    /// `failure-retained`, `failure-held`, `cancelled`,
    /// `cancelled-in-flight`, `coalesced`, `deferred`, `refusal`,
    /// `target-refused`, `admission-refused`, `checkpoint-refused`,
    /// `seek-error`, `route-refusal`, `unknown-key`, `run-idle`).
    pub kind: &'static str,
    /// The bounded, rendered detail (≤ [`DETAIL_LIMIT`] characters).
    pub detail: String,
}

/// The observed controller facts a press/run turn may change (the
/// ledger observes; it never re-derives — verified/position moves are
/// carried by the named Match/failure events beside the state line).
struct Snapshot {
    requested: Option<u64>,
    displayed: u64,
    window: Option<(u64, u64)>,
    divergence: Option<u64>,
    refusal: Option<String>,
    verdict: Option<SeekVerdict>,
}

impl Snapshot {
    fn of(controller: &TimelineController) -> Self {
        Snapshot {
            requested: controller.requested(),
            displayed: controller.displayed(),
            window: controller.window(),
            divergence: controller.divergence().map(|(tick, _)| tick),
            refusal: controller.refusal().map(str::to_owned),
            verdict: controller.last_verdict().cloned(),
        }
    }
}

/// The workflow strip: the view/input layer over ONE
/// [`TimelineController`] (which owns the ONE shared session). Its
/// own state is VIEW state only — focus, the event ledger, the
/// ledger selection, the script sequence, and the armed
/// cancellation's target — never a duplicate of the session's.
pub struct WorkflowStrip {
    controller: TimelineController,
    focus: Focus,
    /// The handled script lines (the capture/panel sequence).
    seq: u64,
    /// The last handled key line (the panel echoes it).
    last_key: String,
    ledger: VecDeque<StripEvent>,
    event_total: u64,
    /// The ledger selection (only meaningful with events focus and a
    /// non-empty ledger; clamped on every access).
    selection: usize,
    /// The armed `cancel-run` target (the in-flight cancellation is
    /// armed between the press and the run of one key).
    armed: Option<u64>,
}

impl WorkflowStrip {
    /// Wraps an open controller (the session is already admitted —
    /// the door mints the session exactly as the timeline door does
    /// and hands it here; the strip never opens anything itself).
    #[must_use]
    pub fn open(controller: TimelineController) -> Self {
        WorkflowStrip {
            controller,
            focus: Focus::Timeline,
            seq: 0,
            last_key: String::new(),
            ledger: VecDeque::new(),
            event_total: 0,
            selection: 0,
            armed: None,
        }
    }

    /// The focused region (always visible, never implicit).
    #[must_use]
    pub fn focus(&self) -> Focus {
        self.focus
    }

    /// The handled-line sequence (the capture/panel sequence number).
    #[must_use]
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// The recorded ledger (oldest first, bounded by
    /// [`LEDGER_LIMIT`]).
    #[must_use]
    pub fn events(&self) -> &VecDeque<StripEvent> {
        &self.ledger
    }

    /// The underlying controller (read-only access for the door's
    /// banner fields; the view keeps sole write access to it).
    #[must_use]
    pub fn controller(&self) -> &TimelineController {
        &self.controller
    }

    /// Handles one script line (the door's whole per-key body):
    /// echoes the key, applies it, answers with the fixed-size
    /// capture block, the machine-readable state panel, and — when
    /// the session's verdict is not a Match — the verdict's own
    /// output lines (the operator reads the failure detail, never a
    /// paraphrase). Deterministic: the same script over the same
    /// package produces byte-identical lines (the battery pins it).
    pub fn handle_line(&mut self, line: &str) -> Vec<String> {
        self.seq += 1;
        self.last_key = line.to_owned();
        let mut out = vec![format!("workflow-strip: key {line}")];
        match parse_strip_key(line) {
            Ok(key) => self.press(key),
            Err(refusal) => {
                self.record("unknown-key", format!("door refusal: {refusal}"));
                out.push(format!("workflow-strip: refusal: {refusal}"));
            }
        }
        for capture in self.capture() {
            out.push(format!("workflow-strip: capture |{capture}|"));
        }
        out.push(format!("workflow-strip: state {}", self.state_json()));
        if let Some(verdict) = self
            .controller
            .last_verdict()
            .filter(|verdict| !matches!(verdict, SeekVerdict::Match { .. }))
        {
            for detail in verdict.output_lines() {
                out.push(format!("workflow-verify: {detail}"));
            }
        }
        out
    }

    /// Applies one key (the view's routing law): the focus decides
    /// which region receives the key — a key aimed at the unfocused
    /// region refuses visibly and the controller never sees it.
    pub fn press(&mut self, key: StripKey) {
        match key {
            StripKey::Tab => {
                self.focus = match self.focus {
                    Focus::Timeline => Focus::Events,
                    Focus::Events => Focus::Timeline,
                };
                self.selection = 0;
                self.record("focus", format!("focus={}", self.focus.name()));
            }
            StripKey::Up | StripKey::Down if self.focus == Focus::Timeline => {
                self.record(
                    "route-refusal",
                    format!(
                        "key `{}` needs focus=events (tab)",
                        if key == StripKey::Up { "up" } else { "down" }
                    ),
                );
            }
            StripKey::Up | StripKey::Down => {
                if self.ledger.is_empty() {
                    self.record("route-refusal", "no events recorded yet".to_owned());
                } else {
                    let last = self.ledger.len() - 1;
                    self.selection = if key == StripKey::Up {
                        self.selection.saturating_sub(1)
                    } else {
                        (self.selection + 1).min(last)
                    };
                }
            }
            StripKey::Run if self.focus == Focus::Events => {
                self.record(
                    "route-refusal",
                    "key `run` needs focus=timeline (tab)".to_owned(),
                );
            }
            StripKey::Run => {
                if self.controller.requested().is_none() {
                    self.record("run-idle", "nothing pending".to_owned());
                } else {
                    let before = Snapshot::of(&self.controller);
                    self.run_observed(&before);
                }
            }
            StripKey::Defer(tick) if self.focus == Focus::Events => {
                self.record(
                    "route-refusal",
                    format!("key `scrub {tick}` needs focus=timeline (tab)"),
                );
            }
            StripKey::Defer(tick) => {
                let before = Snapshot::of(&self.controller);
                self.controller.press(TimelineKey::Goto(tick));
                let refusal = self.controller.refusal();
                if refusal.is_some() && refusal != before.refusal.as_deref() {
                    let text = refusal.unwrap_or_default().to_owned();
                    self.record("refusal", text);
                } else if self.controller.requested() == Some(tick) {
                    if let Some(dropped) = before.requested {
                        self.record(
                            "coalesced",
                            format!("dropped={dropped} pending={tick} (only the last request runs; a late answer for a superseded request is discarded by generation)"),
                        );
                    } else {
                        self.record("deferred", format!("target={tick} (run pending)"));
                    }
                }
            }
            StripKey::CancelRun(tick) if self.focus == Focus::Events => {
                self.record(
                    "route-refusal",
                    format!("key `cancel-run {tick}` needs focus=timeline (tab)"),
                );
            }
            StripKey::CancelRun(tick) => {
                let before = Snapshot::of(&self.controller);
                self.controller.press(TimelineKey::Goto(tick));
                let refusal = self.controller.refusal();
                if refusal.is_some() && refusal != before.refusal.as_deref() {
                    let text = refusal.unwrap_or_default().to_owned();
                    self.record("refusal", text);
                } else {
                    // Arm the SAME cancellation hook the hub key
                    // thread sets, then run: the session answers with
                    // no verdict and the position holds.
                    self.controller.request_cancellation();
                    self.armed = Some(tick);
                    self.run_observed(&before);
                }
            }
            StripKey::Timeline(timeline_key) if self.focus == Focus::Events => {
                self.record(
                    "route-refusal",
                    format!("timeline key needs focus=timeline (tab): {timeline_key:?}"),
                );
            }
            StripKey::Timeline(timeline_key) => {
                let before = Snapshot::of(&self.controller);
                self.controller.press(timeline_key);
                let refusal = self.controller.refusal();
                if refusal.is_some() && refusal != before.refusal.as_deref() {
                    let text = refusal.unwrap_or_default().to_owned();
                    self.record("refusal", text);
                    return;
                }
                if timeline_key == TimelineKey::Cancel {
                    match before.requested {
                        Some(pending) => self.record(
                            "cancelled",
                            format!("requested={pending} cleared (position holds)"),
                        ),
                        None => {
                            self.record("cancelled", "no pending request".to_owned());
                        }
                    }
                    return;
                }
                if let Some(dropped) = before.requested {
                    let running = self
                        .controller
                        .requested()
                        .map_or_else(|| "none".to_owned(), |tick| tick.to_string());
                    self.record(
                        "coalesced",
                        format!("dropped={dropped} running={running} (only the last request runs; a late answer for a superseded request is discarded by generation)"),
                    );
                }
                self.run_observed(&before);
            }
        }
    }

    /// Runs the pending request (the ONE verdict path) and records
    /// what the controller's public state shows: the Match and its
    /// window, the first failure's pin, a later failure's retention,
    /// a re-confirmed failure, the typed refusals, and the armed
    /// in-flight cancellation's NO-verdict answer. Observation only:
    /// every law is the controller's; this only names its effects.
    fn run_observed(&mut self, before: &Snapshot) {
        let armed = self.armed.take();
        self.controller.run_pending();
        let after = Snapshot::of(&self.controller);
        if let Some(target) = armed
            && after.verdict == before.verdict
        {
            self.record(
                "cancelled-in-flight",
                format!(
                    "target={target}: no verdict, displayed={} held",
                    after.displayed
                ),
            );
            self.record_refusal_change(before, &after);
            return;
        }
        if after.verdict != before.verdict {
            match &after.verdict {
                Some(SeekVerdict::Match {
                    sought_tick,
                    from_checkpoint,
                    replayed_ticks,
                    ..
                }) => {
                    let window = after.window.map_or_else(
                        || "none".to_owned(),
                        |(start, end)| format!("{start}-{end}"),
                    );
                    self.record(
                        "match",
                        format!("target={sought_tick} anchor={from_checkpoint} replayed={replayed_ticks} window={window}"),
                    )
                }
                Some(SeekVerdict::Execution { first_tick, .. }) => match before.divergence {
                    None => self.record(
                        "first-failure",
                        format!("tick={first_tick} pinned (position and prefix bounded behind it)"),
                    ),
                    Some(pinned) if *first_tick == pinned => self.record(
                        "failure-held",
                        format!("tick={first_tick} re-confirmed (the earliest stands)"),
                    ),
                    Some(pinned) => self.record(
                        "failure-retained",
                        format!("tick={first_tick} later — first={pinned} retained"),
                    ),
                },
                Some(SeekVerdict::Target { requested, total }) => self.record(
                    "target-refused",
                    format!("requested={requested} total={total}"),
                ),
                Some(SeekVerdict::Admission(_) | SeekVerdict::Checkpoint { .. }) => {
                    let kind = if matches!(after.verdict, Some(SeekVerdict::Admission(_))) {
                        "admission-refused"
                    } else {
                        "checkpoint-refused"
                    };
                    let detail = after.verdict.as_ref().map_or_else(String::new, |verdict| {
                        verdict.output_lines().first().cloned().unwrap_or_default()
                    });
                    self.record(kind, detail);
                }
                None => {}
            }
        }
        self.record_refusal_change(before, &after);
    }

    /// Records the controller's refusal field when it appeared or
    /// changed during a turn (the pre-layout gate and the session's
    /// replayed-open failure both surface through it).
    fn record_refusal_change(&mut self, before: &Snapshot, after: &Snapshot) {
        if after.refusal.is_some() && after.refusal != before.refusal {
            let kind = if after.refusal.as_deref().is_some_and(|text| {
                text.starts_with("the held generation's checkpoint read failed")
            }) {
                "seek-error"
            } else {
                "refusal"
            };
            self.record(kind, after.refusal.clone().unwrap_or_default());
        }
    }

    /// Records one event (bounded ledger, unbounded sequence).
    fn record(&mut self, kind: &'static str, detail: String) {
        self.event_total += 1;
        let detail: String = if detail.chars().count() > DETAIL_LIMIT {
            let cut: String = detail.chars().take(DETAIL_LIMIT - 3).collect();
            format!("{cut}...")
        } else {
            detail
        };
        self.ledger.push_back(StripEvent {
            seq: self.event_total,
            kind,
            detail,
        });
        if self.ledger.len() > LEDGER_LIMIT {
            self.ledger.pop_front();
        }
    }

    /// The fixed-size capture: [`CAPTURE_LINES`] lines of exactly
    /// [`STRIP_WIDTH`] characters at every point (focus line, state
    /// line, proven track, event line).
    #[must_use]
    pub fn capture(&self) -> [String; CAPTURE_LINES] {
        [
            self.fit(self.focus_line()),
            self.fit(self.state_line()),
            self.track_line(),
            self.fit(self.event_line()),
        ]
    }

    fn focus_line(&self) -> String {
        let other = match self.focus {
            Focus::Timeline => "events",
            Focus::Events => "timeline",
        };
        format!(
            "focus={} (tab:{other}) total={} markers={} gen={}",
            self.focus.name(),
            self.controller.total(),
            self.controller.markers().len(),
            self.controller.generation_hex(),
        )
    }

    fn state_line(&self) -> String {
        let requested = match self.controller.requested() {
            Some(target) => target.to_string(),
            None => "-".to_owned(),
        };
        let window = match self.controller.window() {
            Some((start, end)) => format!("{start}-{end}"),
            None => "-".to_owned(),
        };
        let failure = match self.controller.divergence() {
            Some((tick, _)) => tick.to_string(),
            None => "-".to_owned(),
        };
        let verdict = match self.controller.last_verdict() {
            Some(verdict) => verdict.exit_code().to_string(),
            None => "-".to_owned(),
        };
        let displayed = self.controller.displayed();
        format!(
            "req={requested} displayed={displayed} verified={} window={window} fail={failure} verdict={verdict}",
            self.controller.verified(),
        )
    }

    /// The proven track: the verified PREFIX `=`, the last Match's
    /// WINDOW `~`, markers `|`, the pending request `r`, the
    /// displayed cursor `c`, and the first divergence `X` painted
    /// LAST (the D5 dominance law; the same tick→cell mapping as the
    /// controller's own strip render — a view of one geometry, not a
    /// second one).
    fn track_line(&self) -> String {
        let total = self.controller.total().max(1);
        let width = (STRIP_WIDTH - 1) as u128;
        let at = |tick: u64| {
            ((tick as u128) * width / (total as u128))
                .min(width)
                .min((STRIP_WIDTH - 1) as u128) as usize
        };
        let mut cells = vec![b'.'; STRIP_WIDTH];
        if let Some((start, end)) = self.controller.window() {
            for cell in cells.iter_mut().take(at(end) + 1).skip(at(start)) {
                *cell = b'~';
            }
        }
        if self.controller.verified() > 0 {
            for cell in cells
                .iter_mut()
                .take(at(self.controller.verified()) + 1)
                .skip(1)
            {
                *cell = b'=';
            }
        }
        for &marker in self.controller.markers() {
            cells[at(marker)] = b'|';
        }
        if let Some(requested) = self.controller.requested() {
            cells[at(requested)] = b'r';
        }
        if self.controller.displayed() > 0 {
            cells[at(self.controller.displayed())] = b'c';
        }
        if let Some((tick, _)) = self.controller.divergence() {
            cells[at(tick)] = b'X';
        }
        cells.into_iter().map(char::from).collect()
    }

    fn event_line(&self) -> String {
        match (self.focus, self.ledger.back(), self.ledger.len()) {
            (Focus::Events, Some(_), len) => {
                let index = self.selection.min(len - 1);
                let event = &self.ledger[index];
                format!(
                    "ev {}/{} [{}] {} (up/down)",
                    event.seq, self.event_total, event.kind, event.detail
                )
            }
            (Focus::Events, None, _) => "events: none recorded (tab)".to_owned(),
            (Focus::Timeline, Some(event), _) => {
                format!("last [{}] {} (tab:events)", event.kind, event.detail)
            }
            (Focus::Timeline, None, _) => "no events yet (tab:events)".to_owned(),
        }
    }

    /// Pads or truncates one line to exactly [`STRIP_WIDTH`]
    /// characters (the fixed-size capture law; truncation marks
    /// itself with a literal `...`).
    fn fit(&self, mut line: String) -> String {
        if line.chars().count() > STRIP_WIDTH {
            let cut: String = line.chars().take(STRIP_WIDTH - 3).collect();
            line = format!("{cut}...");
        }
        while line.chars().count() < STRIP_WIDTH {
            line.push(' ');
        }
        line
    }

    /// The machine-readable state panel: the SAME state the strip
    /// displays, parsed — fixed key order, integers and strings and
    /// nulls, no floats, deterministic byte for byte. The door prints
    /// it beside every capture so a checker never parses the human
    /// lines.
    #[must_use]
    pub fn state_json(&self) -> String {
        let mut out = String::from("{");
        out.push_str(&format!("\"seq\":{}", self.seq));
        out.push_str(&format!(",\"key\":\"{}\"", json_escape(&self.last_key)));
        out.push_str(&format!(",\"focus\":\"{}\"", self.focus.name()));
        out.push_str(&format!(",\"total\":{}", self.controller.total()));
        out.push_str(&format!(
            ",\"generation\":\"{}\"",
            self.controller.generation_hex()
        ));
        out.push_str(&format!(
            ",\"markers\":[{}]",
            self.controller
                .markers()
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ));
        out.push_str(&match self.controller.requested() {
            Some(target) => format!(",\"requested\":{target}"),
            None => ",\"requested\":null".to_owned(),
        });
        out.push_str(&format!(",\"displayed\":{}", self.controller.displayed()));
        let verified = self.controller.verified();
        out.push_str(&format!(",\"verified\":{verified}"));
        out.push_str(&match self.controller.window() {
            Some((start, end)) => format!(",\"window\":[{start},{end}]"),
            None => ",\"window\":null".to_owned(),
        });
        out.push_str(",\"proven\":{");
        out.push_str(&if verified > 0 {
            format!("\"verified_prefix\":[1,{verified}]")
        } else {
            "\"verified_prefix\":null".to_owned()
        });
        out.push_str(&match self.controller.window() {
            Some((start, end)) => format!(",\"last_window\":[{start},{end}]"),
            None => ",\"last_window\":null".to_owned(),
        });
        out.push('}');
        match self.controller.divergence() {
            Some((tick, lines)) => {
                out.push_str(&format!(",\"first_failure\":{tick}"));
                let kept: Vec<String> = lines
                    .iter()
                    .take(2)
                    .map(|line| format!("\"{}\"", json_escape(line)))
                    .collect();
                out.push_str(&format!(",\"first_failure_lines\":[{}]", kept.join(",")));
            }
            None => out.push_str(",\"first_failure\":null,\"first_failure_lines\":[]"),
        }
        match self.controller.last_verdict() {
            Some(verdict) => {
                let name = match verdict {
                    SeekVerdict::Match { .. } => "match",
                    SeekVerdict::Admission(_) => "admission",
                    SeekVerdict::Checkpoint { .. } => "checkpoint",
                    SeekVerdict::Target { .. } => "target",
                    SeekVerdict::Execution { .. } => "execution",
                };
                out.push_str(&format!(",\"verdict\":\"{name}\""));
                out.push_str(&format!(",\"verdict_exit\":{}", verdict.exit_code()));
            }
            None => out.push_str(",\"verdict\":null,\"verdict_exit\":null"),
        }
        out.push_str(&match self.controller.refusal() {
            Some(text) => format!(",\"refusal\":\"{}\"", json_escape(text)),
            None => ",\"refusal\":null".to_owned(),
        });
        out.push_str(&format!(",\"event_total\":{}", self.event_total));
        out.push_str(&format!(
            ",\"event_selection\":{}",
            if self.ledger.is_empty() {
                0
            } else {
                self.selection.min(self.ledger.len() - 1)
            }
        ));
        let events: Vec<String> = self
            .ledger
            .iter()
            .map(|event| {
                format!(
                    "{{\"seq\":{},\"kind\":\"{}\",\"detail\":\"{}\"}}",
                    event.seq,
                    event.kind,
                    json_escape(&event.detail)
                )
            })
            .collect();
        out.push_str(&format!(",\"events\":[{}]}}", events.join(",")));
        out
    }
}

/// Escapes a string for the JSON panel (the panel's only
/// string-writing door): quotes and backslashes escape, control
/// characters become spaces (the refusal texts carry `{:?}` quotes;
/// the panel stays parseable and deterministic).
fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// One scratch root per witness (the batteries' convention).
    fn fresh_dir(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("workflow-strip-{label}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// Doctors one tick row's dynamics digest (the same witness shape
    /// the timeline battery uses: the package diverges at that tick).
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

    /// The session-bounds witness package: canonical, broken at 91,
    /// with the later failure at 121 (the timeline battery's shape —
    /// the first-failure retention law needs both breaks present).
    fn diverged_strip(label: &str) -> (PathBuf, WorkflowStrip) {
        let root = fresh_dir(label);
        crate::replay_report::record_canonical_package(&root).unwrap();
        doctor_report_tick_dynamics(&root, 91);
        doctor_report_tick_dynamics(&root, 121);
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package admits");
        (root, WorkflowStrip::open(TimelineController::open(session)))
    }

    /// Runs the named key script and returns the full transcript.
    fn run_script(strip: &mut WorkflowStrip) -> String {
        let mut transcript = String::new();
        for line in KEY_SCRIPT.lines() {
            for out in strip.handle_line(line) {
                transcript.push_str(&out);
                transcript.push('\n');
            }
        }
        transcript
    }

    /// THE FIXED-SIZE CAPTURE LAW: at EVERY point of the named
    /// script, every capture is exactly CAPTURE_LINES lines of
    /// exactly STRIP_WIDTH characters (the block's byte size is
    /// constant through refusals, divergence, focus switches, and
    /// cancellations alike).
    #[test]
    fn the_capture_is_fixed_size_at_every_script_point() {
        let (root, mut strip) = diverged_strip("capture-size");
        for line in KEY_SCRIPT.lines() {
            let out = strip.handle_line(line);
            let captures: Vec<&str> = out
                .iter()
                .filter_map(|l| l.strip_prefix("workflow-strip: capture |"))
                .map(|l| l.strip_suffix('|').expect("the capture line is bracketed"))
                .collect();
            assert_eq!(
                captures.len(),
                CAPTURE_LINES,
                "every answer carries the block"
            );
            for capture in captures {
                assert_eq!(
                    capture.chars().count(),
                    STRIP_WIDTH,
                    "fixed-size capture: {capture:?}"
                );
            }
            assert!(
                out.iter().any(|l| l.starts_with("workflow-strip: state {")),
                "every answer carries the state panel"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE DETERMINISTIC KEY SCRIPT: two runs of the named script
    /// over the same package produce a byte-identical transcript
    /// (the fixed-size captures, the panels, and the event ledger all
    /// included — the replay-as-product law at the strip surface).
    #[test]
    fn the_key_script_transcript_is_byte_identical_on_the_double_run() {
        let (root, mut first) = diverged_strip("double-run");
        let first = run_script(&mut first);
        let session = crate::replay_checkpoint::ReplaySession::open(&root)
            .unwrap()
            .expect("the package still admits");
        let mut second = WorkflowStrip::open(TimelineController::open(session));
        let second = run_script(&mut second);
        assert_eq!(first, second, "the script run is deterministic");
        assert!(
            first.contains("workflow-strip: capture |"),
            "the transcript carries the fixed-size captures"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE FOCUS LAW: the focus is always visible (every capture's
    /// first line names it), `tab` moves it, and a key aimed at the
    /// unfocused region refuses visibly WITHOUT reaching the
    /// controller (focus is real routing, not a label).
    #[test]
    fn the_focus_is_visible_and_routes_the_keys() {
        let (root, mut strip) = diverged_strip("focus-law");
        assert_eq!(strip.focus(), Focus::Timeline);
        // A timeline key under timeline focus works (the first
        // capture line names the focus, always).
        let out = strip.handle_line("home");
        assert!(out.iter().any(|l| l.contains("focus=timeline")));
        assert_eq!(strip.controller().displayed(), 1);
        // Tab into the events region: the focus line follows.
        strip.handle_line("tab");
        assert_eq!(strip.focus(), Focus::Events);
        let out = strip.handle_line("end");
        assert!(out.iter().any(|l| l.contains("focus=events")));
        assert_eq!(
            strip.controller().displayed(),
            1,
            "the controller never saw `end`"
        );
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "route-refusal"),
            "the route refusal is visible"
        );
        // Up/down answer to the events region.
        let before_selection = strip.selection;
        strip.handle_line("down");
        assert_ne!(
            strip.selection, before_selection,
            "the ledger walks under events focus"
        );
        strip.handle_line("tab");
        strip.handle_line("end");
        assert_eq!(strip.controller().displayed(), 210, "the key acts again");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE FIRST-FAILURE SURFACE: the pin at 91 is visible in the
    /// state line, the proven track (`X` dominates its cell), the
    /// panel, and the ledger; the later failure at 121 RETAINS 91
    /// with its own named event; the position caps behind the pin.
    #[test]
    fn the_first_failure_is_pinned_retained_and_visible() {
        let (root, mut strip) = diverged_strip("failure-visible");
        strip.handle_line("home");
        strip.handle_line("end");
        strip.handle_line("goto 91");
        let line = strip.capture()[1].trim_end().to_owned();
        assert!(
            line.contains("fail=91"),
            "the state line names the failure: {line}"
        );
        assert!(
            strip.capture()[2].contains('X'),
            "the track paints the failure"
        );
        let panel = strip.state_json();
        assert!(panel.contains("\"first_failure\":91"));
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "first-failure" && event.detail.contains("tick=91")),
            "the pin is a named event"
        );
        assert_eq!(
            strip.controller().displayed(),
            90,
            "the position caps behind it"
        );
        strip.handle_line("goto 121");
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "failure-retained"
                    && event.detail.contains("tick=121")
                    && event.detail.contains("first=91")),
            "the later failure retains the first, visibly"
        );
        assert_eq!(
            strip.controller().divergence().map(|(tick, _)| tick),
            Some(91)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE CANCELLATION AND LATE-ANSWER SURFACE: Esc clears the
    /// pending request (named event, position holds); the armed
    /// in-flight cancellation answers with NO verdict (named event,
    /// the verdict field never moves); the coalescing scrub names the
    /// dropped request — the generation law's synchronous face (the
    /// late-answer discard itself is the controller's, pinned by the
    /// timeline battery).
    #[test]
    fn the_cancellation_and_late_answers_are_visible() {
        let (root, mut strip) = diverged_strip("cancel-visible");
        strip.handle_line("home");
        strip.handle_line("scrub 100");
        strip.handle_line("scrub 110");
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "coalesced" && event.detail.contains("dropped=100")),
            "the dropped request is named"
        );
        assert_eq!(
            strip.controller().requested(),
            Some(110),
            "only the last stands"
        );
        strip.handle_line("run");
        strip.handle_line("scrub 150");
        strip.handle_line("esc");
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "cancelled" && event.detail.contains("requested=150")),
            "the Esc cancel is named"
        );
        let displayed = strip.controller().displayed();
        let verdict_before = strip.controller().last_verdict().cloned();
        strip.handle_line("cancel-run 200");
        assert!(
            strip
                .events()
                .iter()
                .any(|event| event.kind == "cancelled-in-flight"
                    && event.detail.contains("target=200")),
            "the in-flight cancellation is named"
        );
        assert_eq!(
            strip.controller().displayed(),
            displayed,
            "the position held"
        );
        assert_eq!(
            strip.controller().last_verdict().cloned(),
            verdict_before,
            "NO new verdict — never a partial Match"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE MACHINE-READABLE PANEL: fixed key order; the parsed state
    /// (every field equals the accessors, not the rendered lines);
    /// the proven ranges separated (verified prefix vs last window);
    /// the refusal quotes escaped. Parsed, not rendered.
    #[test]
    fn the_json_panel_carries_the_parsed_state() {
        let (root, mut strip) = diverged_strip("panel-law");
        strip.handle_line("home");
        strip.handle_line("goto 91");
        strip.handle_line("goto 120");
        let panel = strip.state_json();
        // Fixed order (the checker's contract): the fields arrive in
        // this order, exactly once.
        let order = [
            "\"seq\":",
            "\"key\":",
            "\"focus\":",
            "\"total\":",
            "\"generation\":",
            "\"markers\":",
            "\"requested\":",
            "\"displayed\":",
            "\"verified\":",
            "\"window\":",
            "\"proven\":",
            "\"first_failure\":",
            "\"verdict\":",
            "\"refusal\":",
            "\"event_total\":",
            "\"events\":",
        ];
        let mut cursor = 0usize;
        for field in order {
            let at = panel
                .find(field)
                .unwrap_or_else(|| panic!("{field} is in the panel: {panel}"));
            assert!(
                at > cursor,
                "{field} arrives after its predecessor: {panel}"
            );
            cursor = at;
        }
        // Parsed state, matching the accessors.
        assert!(
            panel.contains("\"displayed\":90"),
            "the cap is the number: {panel}"
        );
        assert!(panel.contains("\"window\":[120,120]"));
        assert!(
            panel.contains("\"verified_prefix\":[1,1]"),
            "the prefix is 1 (home's contiguous vouch)"
        );
        assert!(panel.contains("\"last_window\":[120,120]"));
        assert!(panel.contains("\"first_failure\":91"));
        assert!(panel.contains("\"verdict\":\"match\""));
        // The window/prefix separation is THE proven-range fact: a
        // point window never claims the prefix across the failure.
        assert!(panel.contains("\"verified\":1"));
        // Quotes escape (the unknown-key echo carries {:?} quotes).
        strip.handle_line("bogus");
        let panel = strip.state_json();
        assert!(
            panel.contains("\\\"bogus\\\""),
            "the quote escapes: {panel}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// THE READ-ONLY LAW over the strip surface: the full named
    /// script — requests, refusals, divergence, cancels, focus
    /// walks — leaves every package file BYTE-IDENTICAL (the view
    /// holds no writer).
    #[test]
    fn the_script_leaves_the_package_byte_identical() {
        fn tree_digest(root: &Path) -> Vec<(PathBuf, String)> {
            fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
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
        let (root, mut strip) = diverged_strip("read-only");
        let before = tree_digest(&root);
        run_script(&mut strip);
        assert_eq!(
            before,
            tree_digest(&root),
            "the strip's whole surface leaves every file byte-identical"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

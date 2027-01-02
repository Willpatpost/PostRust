//! Input-intent state machine: SDL3 events in, intents out.
//!
//! Stage 1 represents input as **intent only** — WASD movement axes,
//! mouse-look deltas, key/button edges, focus transitions, resize, and
//! quit. There is no gameplay movement, collision, camera physics, or
//! character controller here (Stage 1 authorization, exclusions).
//!
//! The state machine is deliberately **event-driven and self-owned**: it
//! never queries SDL's internal keyboard or mouse device state. This is
//! what makes synthetic-event tests meaningful — pushing an event into the
//! pump dispatches through this exact path — while honoring the Stage 1
//! authorization's warning that event injection verifies dispatch, not
//! physical hardware input.
//!
//! Focus-loss discipline: on `WindowEvent::FocusLost` every held key is
//! cleared and unconsumed mouse deltas are discarded, so stuck keys and
//! stale look deltas cannot survive a focus change; fresh input is
//! required after focus is regained. Queued presses and relative motion
//! cannot rebuild intent while unfocused or minimized. Releases, absolute
//! pointer positions and mapped repeat counts remain observable.
//!
//! Key-identity contract: the intent surface is keyed by `Keycode` —
//! SDL's layout-mapped virtual key. Key events carrying only a
//! scancode (`keycode: None`, a key with no layout mapping) have no
//! intent identity and are silently dropped — presses, releases, and
//! repeats alike (CA-23: the repeat counter is a mapped-key count,
//! symmetric with the mapped-only press/release edge lists);
//! scancode-level (physical-key, layout-independent) input is out of
//! scope.
//!
//! M2 desktop-editing extension (EDITOR-ROADMAP.md, the M2 section):
//! four intents the hub's panels, the viewport, and the translation
//! gizmo need, in this module's event-driven self-owned shape —
//!
//! - **Absolute pointer position** ([`InputSnapshot::pointer_position`]):
//!   every positioned event (motion and button) carries SDL's window
//!   coordinates, held across polls. Never clamped — a drag beyond
//!   the viewport keeps honest coordinates. The shell reports; the
//!   consumer converts to renderer pixels through its own
//!   extent/logical ratio (the hub's `button_at` precedent).
//! - **Text entry** ([`InputSnapshot::text_input`]): SDL text-input
//!   events accumulate in event order and drain per poll. Beside the
//!   hub's raw-event path (which keeps exact key/text interleaving),
//!   not a replacement for it.
//! - **Focus ownership** ([`FocusOwner`]): which consumer owns
//!   keyboard/text input at this moment — an explicit, exclusive,
//!   transferable, consumer-minted token. The shell arbitrates
//!   ownership; it never interprets the owner. A gizmo drag and a
//!   text field never fight: only the current owner can hold the one
//!   pending interaction, and displacing an owner abandons it.
//! - **Cancellation** ([`InputSnapshot::cancelled`]): one explicit
//!   cancel edge, delivered exactly once per aborted interaction —
//!   a fresh Esc press, window focus loss, minimization, or focus
//!   transfer/release. Focus loss and minimization additionally
//!   discard the batch's pending text, exactly as they already
//!   discard unconsumed look deltas (nothing in flight survives a
//!   focus change). The raw Esc press still lands in
//!   `keys_pressed` (the hub's Esc-as-Back consumes the raw edge;
//!   the cancel edge is additional, never a replacement).

use std::collections::HashSet;

use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::Keycode;
use sdl3::mouse::MouseButton;

/// The M2 focus-ownership token: which consumer owns keyboard and
/// text input at this moment.
///
/// Ownership is EXCLUSIVE (one slot — the shell arbitrates, never
/// interprets: the id is opaque, minted by the consumer's own
/// constants) and TRANSFERABLE ([`InputState::set_focus_owner`]
/// displaces the previous owner, abandoning its pending interaction
/// with exactly one [`InputSnapshot::cancelled`] edge). Window focus
/// loss and minimization clear ownership entirely — fresh ownership
/// is required after focus is regained, mirroring the held-key
/// discipline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusOwner {
    id: u32,
}

impl FocusOwner {
    /// Mints one consumer identity. The shell never reads the id
    /// back; two consumers collide only by minting the same
    /// constant, which is theirs to keep distinct.
    pub const fn new(id: u32) -> Self {
        FocusOwner { id }
    }
}

/// One positioned pointer transition in event order (FA-18). The
/// SDL event stream's order is preserved so an editor can replay a
/// press/move/release sequence identically whether SDL delivered it
/// in one poll or many. Every positioned edge carries the focus
/// owner AT ITS EVENT POSITION — a press before a same-poll focus
/// loss was made under the old owner, and a press after it under
/// the new one, exactly as if the events had arrived in separate
/// polls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEdge {
    /// The pointer moved to a window position.
    Motion {
        position: (f32, f32),
        focus_owner: Option<FocusOwner>,
    },
    /// A mouse button went down at a window position.
    Press {
        button: MouseButton,
        position: (f32, f32),
        focus_owner: Option<FocusOwner>,
    },
    /// A mouse button came up at a window position.
    Release {
        button: MouseButton,
        position: (f32, f32),
        focus_owner: Option<FocusOwner>,
    },
    /// Window focus ownership was cleared at this point in the
    /// stream (focus loss or minimization). The editor uses it to
    /// judge later presses by the owner the hub re-establishes
    /// after the poll rather than by the cleared slot — the same
    /// owner a later poll would carry.
    FocusLost,
    /// An abort cause occurred at this point in the stream (a fresh
    /// Esc press, focus loss, minimization, or a focus
    /// transfer/release) while a real or PROSPECTIVE interaction was
    /// live — including the press that this same poll's edit replay
    /// will turn into a drag. The edge's POSITION in the ordered
    /// stream is what makes a cancel-before-release and a
    /// release-before-cancel different, deterministic outcomes, and
    /// its presence even before the shell's pending slot is armed
    /// is what makes Press+Esc in one poll equal to Press | Esc in
    /// two.
    Cancel,
}

/// One poll's worth of input intents.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputSnapshot {
    /// WASD forward axis: +1 while W is held, -1 while S is held.
    pub move_forward: i8,
    /// WASD strafe axis: +1 while D is held, -1 while A is held.
    pub move_strafe: i8,
    /// Mouse-look delta accumulated since the previous snapshot. Collected
    /// only while relative mouse capture is on; discarded on focus loss so
    /// stale deltas never carry across frames.
    pub look_delta: (f32, f32),
    /// Keys that transitioned to pressed in this snapshot.
    pub keys_pressed: Vec<Keycode>,
    /// Keys that transitioned to released in this snapshot.
    pub keys_released: Vec<Keycode>,
    /// Key-repeat events of layout-mapped keys observed in this
    /// snapshot. Repeats are counted, never reported as fresh
    /// presses; a keycode-less (scancode-only) repeat carries no
    /// intent identity and is dropped like every other
    /// keycode-less event (CA-23).
    pub key_repeats: u32,
    /// Mouse buttons pressed in this snapshot.
    pub mouse_pressed: Vec<MouseButton>,
    /// Mouse buttons released in this snapshot.
    pub mouse_released: Vec<MouseButton>,
    /// The poll's positioned pointer edges and cancellation markers
    /// in SDL EVENT ORDER (FA-18). `mouse_pressed`/`mouse_released`
    /// stay the unordered per-button intent lists every existing
    /// consumer reads; this ordered stream is the editor's
    /// partition-independent gesture input (press, move, release,
    /// and a cancel where it actually occurred).
    pub input_edges: Vec<InputEdge>,
    /// Window resize reported in this snapshot. SDL delivers
    /// `Resized` in POINTS (the window's logical size; the pixel
    /// twin is `PixelSizeChanged`, unhandled here by design): the
    /// shell never opts into high-DPI (no
    /// `SDL_WINDOW_ALLOW_HIGHDPI` on the window it builds), so
    /// points EQUAL pixels in every configuration this shell can
    /// create — the measured ground the M2 hub's points/pixels
    /// ratio witness records (SHELL-06, nov29audit). The pixel
    /// event becomes load-bearing only if high-DPI is ever opted
    /// in; handling it then is the documented follow-up.
    pub resized: Option<(u32, u32)>,
    /// Focus regained in this snapshot.
    pub focus_gained: bool,
    /// Focus lost in this snapshot (held keys were cleared).
    pub focus_lost: bool,
    /// Window minimized in this snapshot (held keys were cleared).
    /// Per-poll NOTIFICATION edge: it fires on the poll that drained
    /// a `Minimized` event and is cleared after — an edge-pair alone
    /// cannot tell a caller whether the window is STILL minimized.
    pub minimized: bool,
    /// Window restored from minimization in this snapshot (the same
    /// per-poll notification shape as [`Self::minimized`]).
    pub restored: bool,
    /// The window's CURRENT minimized state – the final window
    /// event's word in event order, CARRIED ACROSS POLLS (E2,
    /// project review): one `Minimized` event followed by any number
    /// of empty polls still reads minimized here, until a `Restored`
    /// event arrives. This is the presentation decision's reading
    /// (the demo loops' rendering/camera-time gate); the
    /// `minimized`/`restored` edges above remain the notification
    /// surface for callers that need to know a transition happened
    /// (the input clearing, diagnostics).
    pub window_minimized: bool,
    /// The pointer's absolute window position — the LAST positioned
    /// event's coordinates (motion and button events alike),
    /// CARRIED ACROSS POLLS like [`Self::window_minimized`]: the
    /// gizmo's hover and drag hit-testing read it every frame, not
    /// only on the events' own frame. `None` until the first
    /// positioned event. Never clamped to the window — a drag beyond
    /// the viewport keeps honest coordinates. The values are SDL's
    /// window coordinates verbatim; converting them to renderer
    /// pixels is the consumer's extent/logical ratio (the hub's
    /// `button_at` precedent — the shell reports, the panel
    /// converts). Focus loss does NOT clear it: the OS cursor is
    /// still where it is; only held keys, look deltas, text, and
    /// focus ownership require fresh input after a focus change.
    pub pointer_position: Option<(f32, f32)>,
    /// Text entered in this poll's events, in event order (SDL
    /// text-input events; empty when none). Drains per poll. The M2
    /// panels' text intent, beside the hub's raw-event path —
    /// consumers needing exact key/text interleaving keep reading
    /// `Event::TextInput` through the pump's observe callback.
    /// Discarded on focus loss and minimization together with the
    /// unconsumed look deltas.
    pub text_input: String,
    /// The consumer that currently owns keyboard/text input (M2
    /// focus ownership) — CARRIED across polls, cleared by focus
    /// loss and minimization. Compare against the consumer's own
    /// minted [`FocusOwner`] constant.
    pub focus_owner: Option<FocusOwner>,
    /// The focus owner the EMBEDDING APPLICATION re-established
    /// after this poll (the editor hub's project-screen re-assert).
    /// The shell itself leaves this `None`; the hub fills it for
    /// the edit replay so a press after a same-poll focus reset is
    /// judged by the owner it will actually run under, exactly as
    /// if the press had arrived in a later poll. `None` means "use
    /// [`Self::focus_owner`]" (the direct-test and non-editor
    /// shape).
    pub focus_owner_after_poll: Option<FocusOwner>,
    /// The focus owner's one pending interaction (the gizmo's drag,
    /// the path field's entry) — at most one, so a drag and a text
    /// field never fight. Cleared by commit
    /// ([`InputState::end_interaction`]) or by any cancellation
    /// cause.
    pub pending_interaction: Option<FocusOwner>,
    /// A pending interaction — or a same-poll PROSPECTIVE drag (a
    /// press the editor will replay into a drag after the poll) —
    /// was aborted by a fresh Esc press, window focus loss,
    /// minimization, or focus transfer/release. An EDGE, delivered
    /// exactly once per abort: true on the poll that drained the
    /// aborting cause, false on the polls after it. The abort never
    /// removes the raw causes from their own intent fields
    /// (`keys_pressed` still carries the Esc press; `focus_lost`
    /// still carries the focus loss).
    pub cancelled: bool,
    /// A quit was requested (window close or SDL quit); sticky once set.
    pub quit_requested: bool,
}

/// Event-driven input state.
pub struct InputState {
    /// Held-key set — membership only, never iterated: snapshot ordering
    /// comes from the order-preserving event `Vec`s, so this unordered
    /// collection cannot reach determinism-sensitive output.
    keys_held: HashSet<Keycode>,
    relative_capture: bool,
    look_delta: (f32, f32),
    keys_pressed: Vec<Keycode>,
    keys_released: Vec<Keycode>,
    key_repeats: u32,
    mouse_pressed: Vec<MouseButton>,
    mouse_released: Vec<MouseButton>,
    input_edges: Vec<InputEdge>,
    /// SDL points (== pixels while the shell builds no high-DPI
    /// window — see [`InputSnapshot::resized`] for the contract).
    resized: Option<(u32, u32)>,
    // Persistent across polls. Unlike the two edge flags this records
    // which focus event came last, even partway through a batch.
    window_unfocused: bool,
    focus_gained: bool,
    focus_lost: bool,
    minimized: bool,
    restored: bool,
    /// The window's persistent minimized state (E2, project review):
    /// NOT cleared at poll — it survives empty polls and holds the
    /// FINAL window event's word in event order (a minimize followed
    /// by a restore in one batch ends the batch restored).
    window_minimized: bool,
    /// The pointer's absolute window position — carried across polls
    /// (see [`InputSnapshot::pointer_position`]).
    pointer_position: Option<(f32, f32)>,
    /// Text accumulated from this poll's text-input events, in event
    /// order; taken at poll.
    text_input: String,
    /// The current keyboard/text focus owner (M2 focus ownership);
    /// carried across polls, cleared by focus loss/minimization.
    focus_owner: Option<FocusOwner>,
    /// The owner the embedding application re-establishes after a
    /// focus reset (the editor hub's project-screen re-assert). The
    /// shell records it on edges that follow a reset so a one-poll
    /// stream matches the later poll that carries the re-asserted
    /// owner. `None` for non-editor consumers.
    focus_restore_owner: Option<FocusOwner>,
    /// Whether a focus reset has occurred and the embedding
    /// application has not re-asserted an owner yet.
    focus_restore_pending: bool,
    /// The focus owner's one pending interaction; carried across
    /// polls, cleared by commit or cancellation.
    pending_interaction: Option<FocusOwner>,
    /// Whether the embedding editor's per-event draggability replay
    /// determined that the latest press would begin a drag (the
    /// hub sets it through [`Self::set_prospective_drag`]; the
    /// shell itself never infers it — it has no scene or camera).
    /// The shell's `pending_interaction` slot is armed only AFTER
    /// the poll (the hub applies the edit machine's drive), so a
    /// cancel cause in the SAME poll must still be able to abort
    /// this prospective interaction. Cleared by the poll, a
    /// release, a cancel, a successful `begin_interaction`, or the
    /// editor's next per-event update.
    prospective_interaction: bool,
    /// A pending interaction was aborted this poll — an edge,
    /// cleared at poll.
    cancelled: bool,
    quit_requested: bool,
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

impl InputState {
    pub fn new() -> Self {
        InputState {
            keys_held: HashSet::new(),
            relative_capture: false,
            look_delta: (0.0, 0.0),
            keys_pressed: Vec::new(),
            keys_released: Vec::new(),
            key_repeats: 0,
            mouse_pressed: Vec::new(),
            mouse_released: Vec::new(),
            input_edges: Vec::new(),
            resized: None,
            window_unfocused: false,
            focus_gained: false,
            focus_lost: false,
            minimized: false,
            restored: false,
            window_minimized: false,
            pointer_position: None,
            text_input: String::new(),
            focus_owner: None,
            focus_restore_owner: None,
            focus_restore_pending: false,
            pending_interaction: None,
            prospective_interaction: false,
            cancelled: false,
            quit_requested: false,
        }
    }

    pub fn is_held(&self, key: Keycode) -> bool {
        self.keys_held.contains(&key)
    }

    /// The current keyboard/text focus owner, if any (M2 focus
    /// ownership).
    pub fn focus_owner(&self) -> Option<FocusOwner> {
        self.focus_owner
    }

    /// The owner the embedding application re-establishes after a
    /// focus reset (the editor's project-screen re-assert). Edges
    /// recorded after a reset carry this owner, so a one-poll stream
    /// matches the later poll that follows the re-assert. The shell
    /// itself never sets it; non-editor consumers leave it `None`.
    pub fn set_focus_restore_owner(&mut self, owner: Option<FocusOwner>) {
        self.focus_restore_owner = owner;
    }

    /// The ordered edges accumulated so far in this poll (the
    /// editor's per-event draggability replay reads the newly
    /// appended suffix after each event).
    pub fn input_edges(&self) -> &[InputEdge] {
        &self.input_edges
    }

    /// The focus owner recorded on an edge at the current event
    /// position: the re-assert owner while a reset is pending (the
    /// owner a later poll would carry), otherwise the live owner.
    fn recorded_focus_owner(&self) -> Option<FocusOwner> {
        if self.focus_restore_pending {
            self.focus_restore_owner
        } else {
            self.focus_owner
        }
    }

    /// Sets the prospective-drag state the embedding editor's
    /// per-event replay just computed for the latest press (FA-18).
    /// The shell cannot know the editor's ray/scene; the editor owns
    /// the decision, and this keeps a same-poll cancel cause exactly
    /// as informed as a later poll's real pending slot.
    pub fn set_prospective_drag(&mut self, armed: bool) {
        self.prospective_interaction = armed;
    }

    /// Sets the keyboard/text focus owner — exclusive and
    /// transferable (M2 focus ownership).
    ///
    /// Transferring to a DIFFERENT owner, or releasing with `None`,
    /// abandons the previous owner's pending interaction: exactly
    /// one [`InputSnapshot::cancelled`] edge fires on the next
    /// snapshot (a displaced drag or entry never silently survives
    /// its owner losing focus). Re-asserting the CURRENT owner
    /// changes nothing — an owner may confirm its own continued
    /// ownership without cancelling its own pending entry.
    pub fn set_focus_owner(&mut self, owner: Option<FocusOwner>) {
        if owner == self.focus_owner {
            return;
        }
        self.cancel_pending();
        self.focus_owner = owner;
        self.focus_restore_pending = false;
    }

    /// The current focus owner marks its interaction PENDING (M2):
    /// the gizmo's drag begins, the text field begins an edit.
    /// Succeeds only for the CURRENT focus owner with nothing
    /// already pending — one interaction at a time is the
    /// never-fight guarantee, and only an owner can hold it.
    pub fn begin_interaction(&mut self, owner: FocusOwner) -> bool {
        if self.focus_owner == Some(owner) && self.pending_interaction.is_none() {
            self.pending_interaction = Some(owner);
            // The real pending slot now owns the interaction the
            // press made prospective.
            self.prospective_interaction = false;
            true
        } else {
            false
        }
    }

    /// The current owner ends its pending interaction as COMMITTED
    /// (M2): the drag's button-up, the entry's confirm — no cancel
    /// edge. Succeeds only for the owner of the pending interaction;
    /// a stale owner's end is ignored (its interaction was already
    /// cancelled at the transfer that displaced it).
    pub fn end_interaction(&mut self, owner: FocusOwner) -> bool {
        if self.pending_interaction == Some(owner) {
            self.pending_interaction = None;
            true
        } else {
            false
        }
    }

    /// Aborts the pending interaction (or the prospective drag a
    /// same-poll press will create): exactly one
    /// [`InputSnapshot::cancelled`] edge on the poll that drains the
    /// aborting cause. A second cause in the same poll finds nothing
    /// pending — the edge cannot double-fire. The ordered Cancel
    /// marker is emitted only when there was something to abort, so
    /// an ordinary Esc with no interaction stays marker-free.
    fn cancel_pending(&mut self) {
        let pending = self.pending_interaction.take().is_some();
        let prospective = std::mem::take(&mut self.prospective_interaction);
        if pending || prospective {
            self.cancelled = true;
            // FA-18: the cancellation joins the ordered edge stream
            // at the point it happened, so a release before a focus
            // loss stays a commit while a release after it stays a
            // cancelled drag — regardless of poll partitioning. The
            // prospective arm covers the press whose drag the hub
            // has not begun yet (it applies the drive after the
            // poll), which is exactly the same-poll case.
            self.input_edges.push(InputEdge::Cancel);
        }
    }

    /// Whether look deltas are currently collected (the shell mirrors this
    /// in SDL's window relative-mouse mode).
    pub fn relative_capture(&self) -> bool {
        self.relative_capture
    }

    pub fn set_relative_capture(&mut self, on: bool) {
        self.relative_capture = on;
    }

    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    /// Processes one SDL event into the accumulators.
    pub fn process(&mut self, event: &Event) {
        let active = !self.window_unfocused && !self.window_minimized;
        match event {
            Event::Quit { .. } => self.quit_requested = true,
            Event::Window { win_event, .. } => self.process_window(*win_event),
            // CA-23 (the doc/code alignment): the key-identity
            // contract governs repeats too. The match arm binds
            // `keycode: Some(key)` FIRST — a keycode-less
            // (scancode-only) event has no intent identity and falls
            // to the catch-all below, dropped whole, including its
            // repeats; the pre-fix shape incremented the repeat
            // counter before the keycode check, counting
            // identity-less events the module doc promises to
            // silently drop. Repeats are a MAPPED-KEY count,
            // symmetric with the mapped-only
            // `keys_pressed`/`keys_released` edges.
            Event::KeyDown {
                keycode: Some(key),
                repeat,
                ..
            } => {
                if *repeat {
                    self.key_repeats += 1;
                } else if active && self.keys_held.insert(*key) {
                    self.keys_pressed.push(*key);
                    // M2 cancellation: a fresh Esc PRESS aborts the
                    // pending interaction (repeats are not presses —
                    // the repeat counter above is their only intent).
                    // Tied to the press EDGE, so the edge cannot
                    // double-fire; the raw press still lands in
                    // `keys_pressed` beside it.
                    if *key == Keycode::Escape {
                        self.cancel_pending();
                    }
                }
            }
            Event::KeyUp { keycode, .. } => {
                if let Some(key) = keycode
                    && self.keys_held.remove(key)
                {
                    self.keys_released.push(*key);
                }
            }
            Event::MouseMotion {
                x, y, xrel, yrel, ..
            } => {
                // M2 absolute position: tracks EVERY motion (the
                // gizmo's hover and drag hit-testing read it whether
                // or not relative capture is on); the look-delta
                // accumulation stays capture-gated.
                self.pointer_position = Some((*x, *y));
                self.input_edges.push(InputEdge::Motion {
                    position: (*x, *y),
                    focus_owner: self.recorded_focus_owner(),
                });
                if active && self.relative_capture {
                    self.look_delta.0 += *xrel;
                    self.look_delta.1 += *yrel;
                }
            }
            // M2 text entry: accumulates in event order, drains at
            // poll, and is discarded whole by focus loss/minimization
            // together with the stale look deltas.
            Event::TextInput { text, .. } => self.text_input.push_str(text),
            Event::MouseButtonDown {
                mouse_btn, x, y, ..
            } => {
                self.pointer_position = Some((*x, *y));
                self.mouse_pressed.push(*mouse_btn);
                self.input_edges.push(InputEdge::Press {
                    button: *mouse_btn,
                    position: (*x, *y),
                    focus_owner: self.recorded_focus_owner(),
                });
            }
            Event::MouseButtonUp {
                mouse_btn, x, y, ..
            } => {
                self.pointer_position = Some((*x, *y));
                self.mouse_released.push(*mouse_btn);
                self.input_edges.push(InputEdge::Release {
                    button: *mouse_btn,
                    position: (*x, *y),
                    focus_owner: self.recorded_focus_owner(),
                });
                if *mouse_btn == MouseButton::Left {
                    self.prospective_interaction = false;
                }
            }
            _ => {}
        }
    }

    fn process_window(&mut self, win_event: WindowEvent) {
        match win_event {
            WindowEvent::CloseRequested => self.quit_requested = true,
            WindowEvent::Resized(width, height) => {
                // SDL points — equal to pixels in every window this
                // shell builds (no high-DPI opt-in; the
                // [`InputSnapshot::resized`] contract).
                self.resized = Some((width.max(0) as u32, height.max(0) as u32));
            }
            WindowEvent::FocusGained => {
                self.window_unfocused = false;
                self.focus_gained = true;
            }
            WindowEvent::FocusLost => {
                self.window_unfocused = true;
                self.focus_lost = true;
                // Anti-stuck-key and stale-delta discipline: nothing held
                // before a focus loss survives it.
                self.keys_held.clear();
                self.look_delta = (0.0, 0.0);
                // M2: focus loss also abandons the in-flight desktop
                // editing state — the pending interaction cancels
                // (exactly one edge), ownership returns to nobody
                // (fresh input required after regain, mirroring held
                // keys), and text typed earlier in this same batch is
                // discarded with the stale deltas. The pointer
                // position survives: the OS cursor is still where it
                // is. The ordered FocusLost marker records the reset's
                // event position for the editor's post-poll focus
                // re-assert.
                self.input_edges.push(InputEdge::FocusLost);
                self.cancel_pending();
                self.focus_owner = None;
                self.focus_restore_pending = true;
                self.text_input.clear();
            }
            WindowEvent::Minimized => {
                self.minimized = true;
                // The persistent state (E2): the window IS minimized
                // from this event's position in event order until a
                // restore arrives — carried across empty polls, so a
                // later poll with no window events still reports the
                // window the demos must not present for.
                self.window_minimized = true;
                // A minimized window receives no input; apply the same
                // anti-stuck-key discipline as focus loss (Stage 2),
                // extended to the M2 editing state for the same
                // reason — an in-flight drag or entry cannot survive
                // a window that no longer takes input.
                self.keys_held.clear();
                self.look_delta = (0.0, 0.0);
                self.input_edges.push(InputEdge::FocusLost);
                self.cancel_pending();
                self.focus_owner = None;
                self.focus_restore_pending = true;
                self.text_input.clear();
            }
            WindowEvent::Restored => {
                self.restored = true;
                // The persistent state follows event order: a restore
                // after a minimize in the same batch ends the batch
                // restored (and a lone restore while already restored
                // changes nothing).
                self.window_minimized = false;
            }
            _ => {}
        }
    }

    /// The shell calls this between polls, before dispatching the next batch.
    /// Each drained edge list can then grow directly in the caller's storage.
    pub(crate) fn reuse_edge_buffers(&mut self, previous: &mut InputSnapshot) {
        fn reuse<T>(drained: &mut Vec<T>, previous: &mut Vec<T>) {
            debug_assert!(drained.is_empty());
            previous.clear();
            std::mem::swap(drained, previous);
        }

        reuse(&mut self.keys_pressed, &mut previous.keys_pressed);
        reuse(&mut self.keys_released, &mut previous.keys_released);
        reuse(&mut self.mouse_pressed, &mut previous.mouse_pressed);
        reuse(&mut self.mouse_released, &mut previous.mouse_released);
        reuse(&mut self.input_edges, &mut previous.input_edges);
        // The text buffer rides the same reuse discipline: the drained
        // accumulator (empty since the last poll took it) swaps with
        // the previous snapshot's buffer, so a steady typing cadence
        // stops allocating once the frame's text fits the retained
        // capacity.
        debug_assert!(self.text_input.is_empty());
        previous.text_input.clear();
        std::mem::swap(&mut self.text_input, &mut previous.text_input);
    }

    /// Drains the accumulators into a snapshot for this frame.
    pub fn poll(&mut self) -> InputSnapshot {
        let move_forward = i8::from(self.keys_held.contains(&Keycode::W))
            - i8::from(self.keys_held.contains(&Keycode::S));
        let move_strafe = i8::from(self.keys_held.contains(&Keycode::D))
            - i8::from(self.keys_held.contains(&Keycode::A));
        let snapshot = InputSnapshot {
            move_forward,
            move_strafe,
            look_delta: self.look_delta,
            keys_pressed: std::mem::take(&mut self.keys_pressed),
            keys_released: std::mem::take(&mut self.keys_released),
            key_repeats: self.key_repeats,
            mouse_pressed: std::mem::take(&mut self.mouse_pressed),
            mouse_released: std::mem::take(&mut self.mouse_released),
            input_edges: std::mem::take(&mut self.input_edges),
            resized: self.resized,
            focus_gained: self.focus_gained,
            focus_lost: self.focus_lost,
            minimized: self.minimized,
            restored: self.restored,
            // The persistent window state (E2): copied, never cleared —
            // it holds the final window event's word across empty
            // polls, so the presentation decision reads the window,
            // not the transition.
            window_minimized: self.window_minimized,
            // The M2 carried state: position, ownership, and the
            // pending interaction persist across empty polls (the
            // same reading as `window_minimized`); text and the
            // cancel edge are per-poll intents.
            pointer_position: self.pointer_position,
            text_input: std::mem::take(&mut self.text_input),
            focus_owner: self.focus_owner,
            focus_owner_after_poll: None,
            pending_interaction: self.pending_interaction,
            cancelled: self.cancelled,
            quit_requested: self.quit_requested,
        };
        self.look_delta = (0.0, 0.0);
        self.key_repeats = 0;
        self.resized = None;
        self.focus_gained = false;
        self.focus_lost = false;
        self.minimized = false;
        self.restored = false;
        self.cancelled = false;
        // The prospective press belongs to this poll's edit replay;
        // if the consumer did not arm a real pending interaction, it
        // must not leak into a later poll's cancel accounting.
        self.prospective_interaction = false;
        snapshot
    }
}

/// One relative-pointer capture transition for an embedding consumer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTransition {
    /// The requested capture state did not change.
    Unchanged,
    /// Relative-pointer capture was requested.
    Captured,
    /// Relative-pointer capture was released.
    Released,
}

/// Capture state shared by input consumers that need explicit focus transitions.
///
/// The caller supplies the final focused state for the current event batch, so
/// opposite focus events in one batch cannot be reordered by this type.
#[derive(Debug, Clone, Copy)]
pub struct RelativeCapture {
    focused: bool,
    captured: bool,
}

impl Default for RelativeCapture {
    fn default() -> Self {
        Self {
            focused: true,
            captured: false,
        }
    }
}

impl RelativeCapture {
    /// Computes the next transition from the consumer's active state, the final
    /// focused state for this event batch, and the persistent minimized state.
    /// Capture is requested only while active, focused, and not minimized.
    pub fn update(
        &mut self,
        active: bool,
        focused: bool,
        snapshot: &InputSnapshot,
    ) -> CaptureTransition {
        self.focused = focused;
        let requested = active && focused && !snapshot.window_minimized;
        if requested == self.captured {
            return CaptureTransition::Unchanged;
        }
        self.captured = requested;
        if requested {
            CaptureTransition::Captured
        } else {
            CaptureTransition::Released
        }
    }

    /// The final focused state supplied to the most recent update.
    pub const fn focused(&self) -> bool {
        self.focused
    }

    /// The currently requested relative-pointer capture state.
    pub const fn captured(&self) -> bool {
        self.captured
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl3::keyboard::{Mod, Scancode};
    use sdl3::mouse::MouseState;

    /// The M2 focus-ownership witnesses' two consumer identities —
    /// exactly the roadmap's pair (the viewport that owns the gizmo
    /// drag, the path entry's text field). Consumer-minted constants
    /// prove the token is opaque to the shell: the shell arbitrates
    /// ownership, never interprets it.
    const VIEWPORT: FocusOwner = FocusOwner::new(1);
    const PATH_FIELD: FocusOwner = FocusOwner::new(2);

    fn key_down(key: Keycode, repeat: bool) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(key),
            scancode: Some(match key {
                Keycode::Escape => Scancode::Escape,
                Keycode::W => Scancode::W,
                _ => Scancode::Unknown,
            }),
            keymod: Mod::empty(),
            repeat,
            which: 0,
            raw: 0,
        }
    }

    fn key_up(key: Keycode) -> Event {
        Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(key),
            scancode: Some(match key {
                Keycode::Escape => Scancode::Escape,
                Keycode::W => Scancode::W,
                _ => Scancode::Unknown,
            }),
            keymod: Mod::empty(),
            repeat: false,
            which: 0,
            raw: 0,
        }
    }

    fn text_event(text: &str) -> Event {
        Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: text.to_owned(),
        }
    }

    fn motion_at(x: f32, y: f32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mousestate: MouseState::from_sdl_state(0),
            x,
            y,
            xrel: 0.0,
            yrel: 0.0,
        }
    }

    fn button_down_at(x: f32, y: f32) -> Event {
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }

    fn button_up_at(x: f32, y: f32) -> Event {
        Event::MouseButtonUp {
            timestamp: 0,
            window_id: 0,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }

    fn window(win_event: WindowEvent) -> Event {
        Event::Window {
            timestamp: 0,
            window_id: 0,
            win_event,
        }
    }

    /// CA-23 — the repeat count follows the key-identity contract:
    /// one MAPPED repeat counts; one UNMAPPED (keycode-less) repeat
    /// is dropped whole — no counter movement, no press — exactly
    /// like an ordinary unmapped press. The pre-fix shape incremented
    /// the repeat counter BEFORE the keycode check, so the
    /// scancode-only repeat was counted while the module doc promised
    /// keycode-less events are "silently dropped"; this test fails on
    /// that pre-fix shape (the second poll would read
    /// `key_repeats: 1`).
    ///
    /// Driven through the identical production `process` branch
    /// rather than SDL's event queue: the sdl3 wrapper's queue
    /// conversion refuses `keycode: None` (`to_ll` returns None for a
    /// keyboard event without a keycode), so a keycode-less KeyDown
    /// cannot be synthesized through the pump at all — real hardware
    /// delivers such events for keys with no layout mapping, which is
    /// exactly the shape the contract covers.
    #[test]
    fn repeat_counting_follows_the_key_identity_contract() {
        let key_down = |keycode: Option<Keycode>, repeat: bool| Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode,
            scancode: Some(Scancode::W),
            keymod: Mod::empty(),
            repeat,
            which: 0,
            raw: 0,
        };
        let mut state = InputState::new();

        // One mapped press, then one mapped repeat — each in its own
        // snapshot, the pump cadence.
        state.process(&key_down(Some(Keycode::W), false));
        let snapshot = state.poll();
        assert_eq!(snapshot.keys_pressed, vec![Keycode::W], "the press lands");
        state.process(&key_down(Some(Keycode::W), true));
        let snapshot = state.poll();
        assert_eq!(snapshot.key_repeats, 1, "a mapped repeat counts");
        assert!(snapshot.keys_pressed.is_empty(), "a repeat is not a press");
        assert_eq!(snapshot.move_forward, 1, "the key remains held");

        // One unmapped repeat (keycode-less — the audit's witness
        // shape): no intent identity, dropped whole before the
        // counter.
        state.process(&key_down(None, true));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.key_repeats, 0,
            "a keycode-less repeat is silently dropped"
        );
        assert!(snapshot.keys_pressed.is_empty());

        // One ordinary unmapped press: equally invisible — no
        // counter, no edge, and the mapped key's held state is
        // untouched.
        state.process(&key_down(None, false));
        let snapshot = state.poll();
        assert_eq!(snapshot.key_repeats, 0);
        assert!(snapshot.keys_pressed.is_empty());
        assert!(state.is_held(Keycode::W));
        assert_eq!(
            snapshot.move_forward, 1,
            "the keycode-less events changed nothing observable"
        );
    }

    /// M2 text entry: SDL text-input events accumulate into the
    /// snapshot in event order and drain per poll — the shell's
    /// text-intent surface beside the hub's raw-event path (extend,
    /// not duplicate: the hub keeps exact key/text interleaving
    /// through `frame_into_with_events`; this field serves the M2
    /// panels that read the frame's text as one intent).
    ///
    /// Driven through the identical production `process` branch:
    /// the sdl3 wrapper's queue conversion refuses `TextInput`
    /// (`to_ll`'s catch-all returns `None`), so the shape cannot be
    /// synthesized through SDL's event queue at all — the CA-23
    /// precedent for unwrappable events.
    #[test]
    fn text_input_accumulates_in_event_order_and_drains_per_poll() {
        let mut state = InputState::new();
        assert_eq!(
            state.poll().pointer_position,
            None,
            "no positioned event has arrived yet"
        );
        state.process(&text_event("Caf"));
        state.process(&text_event("é"));
        let snapshot = state.poll();
        assert_eq!(snapshot.text_input, "Café", "event order is preserved");
        let snapshot = state.poll();
        assert_eq!(snapshot.text_input, "", "text drains per poll");
    }

    /// M2 focus ownership: EXCLUSIVE (one owner; a non-owner cannot
    /// begin the pending interaction — a gizmo drag and a text field
    /// never fight) and TRANSFERABLE (setting a new owner displaces
    /// the old one, abandoning its pending interaction with exactly
    /// one `cancelled` edge). A stale owner's `end_interaction` is
    /// ignored — its interaction was already cancelled at the
    /// transfer; the CURRENT owner's `end_interaction` commits (the
    /// pending interaction ends with NO cancel edge).
    #[test]
    fn focus_ownership_is_exclusive_and_transferable() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(PATH_FIELD));
        assert_eq!(state.focus_owner(), Some(PATH_FIELD));
        assert!(
            !state.begin_interaction(VIEWPORT),
            "a non-owner cannot begin the pending interaction"
        );
        assert!(state.begin_interaction(PATH_FIELD));
        assert!(
            !state.begin_interaction(PATH_FIELD),
            "one pending interaction at a time"
        );
        let snapshot = state.poll();
        assert_eq!(snapshot.focus_owner, Some(PATH_FIELD));
        assert_eq!(snapshot.pending_interaction, Some(PATH_FIELD));

        // Transfer: the viewport takes focus; the path field's
        // pending entry is abandoned — one cancel edge, nothing
        // pending, and the stale owner's end is refused.
        state.set_focus_owner(Some(VIEWPORT));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.focus_owner,
            Some(VIEWPORT),
            "ownership transferred"
        );
        assert_eq!(snapshot.pending_interaction, None);
        assert!(snapshot.cancelled, "the displaced entry is cancelled");
        assert!(
            !state.end_interaction(PATH_FIELD),
            "a stale owner's end is ignored"
        );

        // Commit: the current owner ends its own interaction with no
        // cancel edge.
        assert!(state.begin_interaction(VIEWPORT));
        assert!(state.end_interaction(VIEWPORT));
        let snapshot = state.poll();
        assert_eq!(snapshot.pending_interaction, None);
        assert!(!snapshot.cancelled, "a commit is not a cancellation");
    }

    /// M2 cancellation: a fresh Esc PRESS aborts the pending
    /// interaction — the edge fires exactly once (the following
    /// empty poll reads false) and the raw Esc press still lands in
    /// `keys_pressed` (the hub's Esc-as-Back consumes the raw edge;
    /// the cancel edge is additional, never a replacement). An Esc
    /// with nothing pending is no cancellation, and a repeat is not
    /// a press: a repeat Esc does not cancel.
    #[test]
    fn esc_cancels_a_pending_interaction_exactly_once() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        assert!(state.begin_interaction(VIEWPORT));
        state.process(&key_down(Keycode::Escape, false));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.keys_pressed,
            vec![Keycode::Escape],
            "the raw edge is preserved beside the cancel edge"
        );
        assert!(snapshot.cancelled, "Esc aborts the pending interaction");
        assert_eq!(snapshot.pending_interaction, None);
        let snapshot = state.poll();
        assert!(
            !snapshot.cancelled,
            "the cancel edge is delivered exactly once"
        );

        // Esc with nothing pending: an ordinary key press, no edge.
        state.process(&key_up(Keycode::Escape));
        state.process(&key_down(Keycode::Escape, false));
        let snapshot = state.poll();
        assert!(
            !snapshot.cancelled,
            "no pending interaction, no cancellation"
        );

        // A repeat is not a press: it cannot cancel.
        assert!(state.begin_interaction(VIEWPORT));
        state.process(&key_down(Keycode::Escape, true));
        let snapshot = state.poll();
        assert_eq!(snapshot.key_repeats, 1);
        assert!(!snapshot.cancelled, "a repeat Esc is not a cancel gesture");
        assert_eq!(snapshot.pending_interaction, Some(VIEWPORT));
    }

    /// M2 cancellation + the focus-loss discipline extended to text:
    /// focus loss during a pending text entry cancels it — the
    /// session's cancel edge fires, ownership returns to nobody
    /// (fresh input required after regain, mirroring held keys), and
    /// text typed earlier in the SAME batch is discarded with the
    /// stale look deltas (nothing in flight survives a focus
    /// change). CPU-side simulation of the rig's physical
    /// focus-loss leg.
    #[test]
    fn focus_loss_cancels_a_pending_text_entry_and_discards_its_batch() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(PATH_FIELD));
        assert!(state.begin_interaction(PATH_FIELD));
        state.process(&text_event("Caf"));
        state.process(&window(WindowEvent::FocusLost));
        let snapshot = state.poll();
        assert!(snapshot.focus_lost);
        assert_eq!(
            snapshot.text_input, "",
            "pending text is discarded with the stale deltas"
        );
        assert!(snapshot.cancelled, "the pending entry is cancelled");
        assert_eq!(snapshot.focus_owner, None, "ownership returns to nobody");
        assert_eq!(snapshot.pending_interaction, None);
        let snapshot = state.poll();
        assert!(!snapshot.cancelled, "the edge is delivered exactly once");
    }

    /// M2 cancellation, the gizmo drag: the pointer's absolute
    /// position tracks every positioned event through the drag
    /// (motion AND button events), focus loss MID-DRAG cancels
    /// cleanly (one edge, nothing pending, no owner), and the
    /// position itself SURVIVES the focus loss — the OS cursor is
    /// still where it is; only held keys, look deltas, text, and
    /// ownership require fresh input. CPU-side simulation of the
    /// rig's physical mid-drag focus-loss leg.
    #[test]
    fn focus_loss_mid_drag_cancels_cleanly_while_the_position_survives() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        assert!(state.begin_interaction(VIEWPORT));
        state.process(&button_down_at(17.0, 24.0));
        state.process(&motion_at(31.5, 40.0));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.pointer_position,
            Some((31.5, 40.0)),
            "motion carries the drag position"
        );
        assert_eq!(snapshot.pending_interaction, Some(VIEWPORT));

        state.process(&motion_at(-40.0, 512.0));
        state.process(&window(WindowEvent::FocusLost));
        let snapshot = state.poll();
        assert!(snapshot.cancelled, "focus loss mid-drag cancels the drag");
        assert_eq!(snapshot.pending_interaction, None);
        assert_eq!(snapshot.focus_owner, None);
        assert_eq!(
            snapshot.pointer_position,
            Some((-40.0, 512.0)),
            "the position survives the focus loss"
        );

        // After the cancel, a fresh owner can begin a fresh drag —
        // the fresh-input rule the held-key discipline established.
        state.set_focus_owner(Some(VIEWPORT));
        assert!(state.begin_interaction(VIEWPORT));
        let snapshot = state.poll();
        assert_eq!(snapshot.pending_interaction, Some(VIEWPORT));
        assert!(!snapshot.cancelled);
    }

    /// M2 cancellation + the Stage-2 minimize discipline: a
    /// minimized window receives no input, so minimization cancels a
    /// pending interaction exactly like focus loss (the existing
    /// anti-stuck-key symmetry, extended to the editing state).
    #[test]
    fn minimization_cancels_a_pending_interaction_like_focus_loss() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        assert!(state.begin_interaction(VIEWPORT));
        state.process(&text_event("x"));
        state.process(&window(WindowEvent::Minimized));
        let snapshot = state.poll();
        assert!(snapshot.minimized);
        assert!(
            snapshot.cancelled,
            "minimization cancels the pending interaction"
        );
        assert_eq!(snapshot.text_input, "", "the batch's text is discarded");
        assert_eq!(snapshot.focus_owner, None);
        assert_eq!(snapshot.pending_interaction, None);
    }

    /// FA-18: the ordered positioned edge stream preserves SDL event
    /// order across presses, motions and releases — the input the
    /// editor needs to replay one gesture identically whatever the
    /// poll partition. The legacy per-button vectors stay beside it.
    #[test]
    fn input_edges_preserve_positioned_event_order() {
        let mut state = InputState::new();
        state.process(&button_down_at(10.0, 20.0));
        state.process(&motion_at(11.0, 21.0));
        state.process(&button_up_at(12.0, 22.0));
        state.process(&button_down_at(13.0, 23.0));
        state.process(&button_up_at(14.0, 24.0));
        let snapshot = state.poll();
        assert_eq!(
            snapshot.input_edges,
            vec![
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (10.0, 20.0),
                    focus_owner: None,
                },
                InputEdge::Motion {
                    position: (11.0, 21.0),
                    focus_owner: None,
                },
                InputEdge::Release {
                    button: MouseButton::Left,
                    position: (12.0, 22.0),
                    focus_owner: None,
                },
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (13.0, 23.0),
                    focus_owner: None,
                },
                InputEdge::Release {
                    button: MouseButton::Left,
                    position: (14.0, 24.0),
                    focus_owner: None,
                },
            ]
        );
        assert_eq!(
            snapshot.mouse_pressed,
            vec![MouseButton::Left, MouseButton::Left]
        );
        assert_eq!(
            snapshot.mouse_released,
            vec![MouseButton::Left, MouseButton::Left]
        );
        assert!(
            state.poll().input_edges.is_empty(),
            "the ordered stream drains per poll"
        );
    }

    /// FA-18: a cancellation occupies its TRUE position in the
    /// ordered stream — a release after focus loss is not a commit,
    /// and a release before it is. The per-poll `cancelled` flag
    /// stays exactly as before.
    #[test]
    fn a_cancel_edge_keeps_its_position_in_the_ordered_stream() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        assert!(state.begin_interaction(VIEWPORT));
        state.process(&button_down_at(10.0, 20.0));
        state.process(&motion_at(11.0, 21.0));
        state.process(&window(WindowEvent::FocusLost));
        state.process(&button_up_at(12.0, 22.0));
        let snapshot = state.poll();
        assert!(snapshot.cancelled, "focus loss raised the cancel edge");
        assert_eq!(
            snapshot.input_edges,
            vec![
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (10.0, 20.0),
                    focus_owner: Some(VIEWPORT),
                },
                InputEdge::Motion {
                    position: (11.0, 21.0),
                    focus_owner: Some(VIEWPORT),
                },
                InputEdge::FocusLost,
                InputEdge::Cancel,
                InputEdge::Release {
                    button: MouseButton::Left,
                    position: (12.0, 22.0),
                    focus_owner: None,
                },
            ],
            "the cancel sits between the motion and the release"
        );
    }

    /// FA-18 blocker (a), shell half: a press is PROSPECTIVE — the
    /// hub arms the pending slot only after the poll — so an Esc
    /// later in the SAME poll must still emit the ordered Cancel
    /// marker and the `cancelled` edge. (The split-poll twin is the
    /// existing pending-interaction cancel test.)
    #[test]
    fn a_same_poll_press_is_prospectively_cancelled() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        state.process(&button_down_at(10.0, 20.0));
        // The editor's per-event replay arms this when the press
        // would begin a drag (the shell cannot ray-test).
        state.set_prospective_drag(true);
        state.process(&key_down(Keycode::Escape, false));
        let snapshot = state.poll();
        assert!(
            snapshot.cancelled,
            "the same-poll Esc aborted the prospective drag"
        );
        assert_eq!(
            snapshot.input_edges,
            vec![
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (10.0, 20.0),
                    focus_owner: Some(VIEWPORT),
                },
                InputEdge::Cancel,
            ],
            "the cancel marker sits after the press it aborts"
        );
    }

    /// FA-18 blocker (b), shell half: the release ends the
    /// prospective interaction, so a LATER focus loss in the same
    /// poll is not a cancel — while the release itself keeps the
    /// focus owner that was live at its event position.
    #[test]
    fn a_release_before_same_poll_focus_loss_is_not_a_cancel() {
        let mut state = InputState::new();
        state.set_focus_owner(Some(VIEWPORT));
        state.process(&button_down_at(10.0, 20.0));
        state.set_prospective_drag(true);
        state.process(&button_up_at(12.0, 22.0));
        state.process(&window(WindowEvent::FocusLost));
        let snapshot = state.poll();
        assert!(
            !snapshot.cancelled,
            "the release already ended the interaction"
        );
        assert_eq!(
            snapshot.input_edges,
            vec![
                InputEdge::Press {
                    button: MouseButton::Left,
                    position: (10.0, 20.0),
                    focus_owner: Some(VIEWPORT),
                },
                InputEdge::Release {
                    button: MouseButton::Left,
                    position: (12.0, 22.0),
                    focus_owner: Some(VIEWPORT),
                },
                InputEdge::FocusLost,
            ],
            "the release kept its event-position focus owner"
        );
    }
}

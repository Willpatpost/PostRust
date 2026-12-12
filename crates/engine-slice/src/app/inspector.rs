//! The M3 inspector (EDITOR-ROADMAP M3): numeric transform fields
//! for the outliner's selected object.
//!
//! WHAT THIS MODULE OWNS: the numeric entry state — which axis is
//! being edited and its editable draft. Pure decision-layer code
//! like [`super::edit`]: no window, no renderer, no wall clock.
//! The field GEOMETRY lives in [`super::hub::view`] beside the
//! buttons' rects; this module never learns positions, only
//! decisions.
//!
//! THE NEVER-FIGHT CONTRACT (the m2b arbitration, the brief's
//! binding line): a text field and a gizmo drag never fight. An
//! active entry owns the keyboard — the hub suspends button
//! shortcuts, undo/redo, and the path fields while it is live (an
//! `S` typed into a field must not Save) — and the shell's
//! [`FocusOwner`] token carries it: the entry takes ownership from
//! the viewport when it begins, holds the ONE pending interaction
//! (so Esc, focus loss, and minimization cancel it with exactly one
//! m2b edge), and returns ownership at commit or cancel.
//!
//! THE COMMIT RULES: Enter commits the draft through the SAME
//! operation a completed drag commits (the owner's M3 ruling —
//! numeric edits and gizmo drags route through one op type): the
//! hub parses the draft, applies the value through the edit
//! machine's restore seam, and mints the op `{object id, field:
//! Translation, before, after}` on the op-stack. INVALID numeric
//! input gives the author a CORRECTION PATH and leaves the viewport
//! usable: the commit refuses (the error line names the field), the
//! entry stays live with the draft, and the last valid value holds
//! — never authoring state a store could not hold (the edit
//! machine's finiteness-guard style: `ProjectService::move_object` refuses
//! non-finite translations, so the field refuses them first). Esc
//! and a click away cancel the entry (the draft discards — never a
//! surprise commit).
//!
//! THE PARENT ENTRY (the wave-1a schema ladder, step 3): the
//! panel's FIRST non-f32 field — the selected object's parent as an
//! id-entry, its own row and draft shape beside the numeric fields
//! (never a fourth transform group: the value is a `u64` object id
//! or the empty form, which means detach-to-root `None`). The draft
//! admits decimal digits only; the commit routes through
//! [`ProjectService::set_object_parent`] on the SELECTED object —
//! the service's own bit-exact no-op law owns the equal-value
//! decision (the field never pre-suppresses: a v1-head equal-value
//! set is a REAL revision, the required first upgrade), and a typed
//! refusal — dangling, self, cycle — surfaces in the panel's error
//! line exactly as a transform refusal does (the step-2 precedent).
//! The same never-fight and click-away laws hold: one live entry
//! owns the keyboard, and a group switch or a press outside the
//! field discards the draft.
//!
//! PLAYER CONFIGURATION IS NOT EXPOSED HERE AT M3 (the roadmap's
//! own line requires only that the pitch-limit fix precede it; it
//! landed first — see `engine-core`'s `PITCH_LIMIT_VERTICAL`).

use engine_shell::{FocusOwner, Keycode};

/// The inspector's focus-ownership identity — the m2b token's next
/// consumer after the viewport (1, `super::edit`) and the path
/// field (2, the m2b witness pair). The shell never reads the id
/// back; no other consumer mints 3.
pub(super) const INSPECTOR: FocusOwner = FocusOwner::new(3);

/// The axes a field names, in error lines.
pub(super) const AXIS_NAMES: [&str; 3] = ["X", "Y", "Z"];

/// The transform group one inspector entry edits (the wave-1a
/// schema ladder, step 2): the panel's three numeric fields address
/// the selected object's translation, rotation, or scale — the
/// group the panel's selector row chooses. The TRANSLATION group
/// keeps the M3 working-edit flow (the same operation a completed
/// drag commits — the owner's ruling); the step-2 groups commit
/// through the service's value ops directly, the journaled seam
/// the CLI's `move` already drives (there is no scale/rotation
/// drag, so there is no working state to hold: the value is
/// durable the moment it commits, and the dirty flag — the
/// translation's own working-vs-saved derivation — never lies
/// about it).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TransformGroup {
    /// The object's translation — the gizmo-dragged field (the M3
    /// flow: working state, the dirty flag, the Save gesture).
    #[default]
    Translation,
    /// The object's Euler-angle rotation (radians) — the rotation
    /// section's value.
    Rotation,
    /// The object's per-axis scale — the scale section's value.
    Scale,
}

/// The draft's insert cap: a numeric literal an author needs is a
/// dozen characters; 32 admits any honest one and bounds the field
/// (a seed from a displayed f32 can run longer — the display width
/// is itself an f32 property — but inserts past the cap refuse).
const DRAFT_LIMIT: usize = 32;

/// The axis value as field text: `Display`'s shortest round-trip
/// form, so an untouched seed commits back to the EXACT bits it
/// showed (the numeric edit's bit-identity property, pinned by the
/// battery below).
pub(super) fn format_axis(value: f32) -> String {
    format!("{value}")
}

/// The draft's commit parse: a finite f32 or `None` — the empty
/// draft, garbage, and the non-finite spellings (`nan`, `inf`) all
/// refuse (never author state a store could hold).
fn parse_axis(text: &str) -> Option<f32> {
    let value: f32 = text.trim().parse().ok()?;
    value.is_finite().then_some(value)
}

/// The field one inspector entry edits: one axis of the selected
/// transform group's triple (the numeric fields), or the parent
/// id-entry (the ladder's step 3 — the panel's first non-f32
/// field, a `u64` draft whose empty form means the root).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryKind {
    Axis(usize),
    Parent,
}

/// One entry in flight: the field it edits and its editable draft.
struct Entry {
    kind: EntryKind,
    draft: NumberField,
}

/// An editable numeric draft — the hub path field's mechanics under
/// the numeric contract (the length cap and the refusal messages
/// differ; the caret, select-all, and deletion behavior is the same
/// authoring surface).
#[derive(Default)]
struct NumberField {
    value: String,
    caret: usize,
    select_all: bool,
}

impl NumberField {
    fn insert(&mut self, text: &str) -> Result<(), &'static str> {
        let retained = if self.select_all { 0 } else { self.value.len() };
        if text.chars().any(char::is_control) {
            return Err("Enter one number on a single line.");
        }
        if retained.saturating_add(text.len()) > DRAFT_LIMIT {
            return Err("The number is too long.");
        }
        if self.select_all {
            self.value.clear();
            self.caret = 0;
            self.select_all = false;
        }
        self.value.insert_str(self.caret, text);
        self.caret += text.len();
        Ok(())
    }

    fn previous(&self) -> usize {
        self.value[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(start, _)| start)
    }

    fn next(&self) -> usize {
        self.caret
            + self.value[self.caret..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn delete(&mut self, backwards: bool) {
        if self.select_all {
            self.value.clear();
            self.caret = 0;
            self.select_all = false;
        } else if backwards {
            let start = self.previous();
            self.value.replace_range(start..self.caret, "");
            self.caret = start;
        } else {
            self.value.replace_range(self.caret..self.next(), "");
        }
    }

    fn move_caret(&mut self, key: Keycode) {
        self.caret = match key {
            Keycode::Left if !self.select_all => self.previous(),
            Keycode::Right if !self.select_all => self.next(),
            Keycode::Left | Keycode::Home => 0,
            _ => self.value.len(),
        };
        self.select_all = false;
    }
}

/// The inspector's entry state: `None` when no field is being
/// edited (the viewport owns the keyboard), one entry when a field
/// is live. The panel's selected transform group (the ladder's
/// step 2) rides beside it: the group names WHICH triple the three
/// fields address, and an entry belongs to the group that was
/// selected when it began (a group switch ends the entry — the
/// click-away rule, the draft discards).
#[derive(Default)]
pub(super) struct Inspector {
    entry: Option<Entry>,
    group: TransformGroup,
}

impl Inspector {
    pub(super) fn new() -> Self {
        Self {
            entry: None,
            group: TransformGroup::Translation,
        }
    }

    /// Whether a numeric entry owns the keyboard (the never-fight
    /// rule: the hub's key routing, button shortcuts, and undo/redo
    /// suspend while true).
    pub(super) fn is_active(&self) -> bool {
        self.entry.is_some()
    }

    /// The selected transform group — which triple the panel's
    /// three fields address (the selector row's choice; the commit
    /// routes by it).
    pub(super) fn group(&self) -> TransformGroup {
        self.group
    }

    /// Selects the transform group (the selector row's press). A
    /// live entry does NOT survive the switch — the draft discards
    /// under the click-away rule, exactly as a press anywhere else
    /// outside the active field ends it.
    pub(super) fn select_group(&mut self, group: TransformGroup) {
        self.entry = None;
        self.group = group;
    }

    /// Whether the active entry is one of the numeric fields' —
    /// THIS axis's entry (the view's active-field highlight and
    /// the press decision's keep-test; the parent entry highlights
    /// its own row and names no axis — neither field kind reads
    /// the other, so a live parent entry can never reach the axis
    /// access).
    pub(super) fn is_axis_active(&self, axis: usize) -> bool {
        matches!(&self.entry, Some(Entry {
            kind: EntryKind::Axis(active),
            ..
        }) if *active == axis)
    }

    /// The active entry's axis (0 = X, 1 = Y, 2 = Z) — the numeric
    /// fields' entries only (the parent entry names no axis; its
    /// commit routes by id, not by axis).
    pub(super) fn axis(&self) -> usize {
        match &self
            .entry
            .as_ref()
            .expect("an active entry names its field")
            .kind
        {
            EntryKind::Axis(axis) => *axis,
            EntryKind::Parent => panic!("the parent entry names no axis"),
        }
    }

    /// The active entry's draft text (the view's field rendering).
    pub(super) fn draft(&self) -> &str {
        &self
            .entry
            .as_ref()
            .expect("an active entry carries its draft")
            .draft
            .value
    }

    /// Whether the active entry's draft is fully selected (the
    /// view hides the caret while it is).
    pub(super) fn select_all(&self) -> bool {
        self.entry
            .as_ref()
            .expect("an active entry carries its draft")
            .draft
            .select_all
    }

    /// The active draft's caret position in CHARACTERS (the view's
    /// caret rendering clamps it to the field's clip).
    pub(super) fn caret_chars(&self) -> usize {
        let entry = self
            .entry
            .as_ref()
            .expect("an active entry carries its draft");
        entry.draft.value[..entry.draft.caret].chars().count()
    }

    /// Begins editing one axis: the draft SEEDS from the axis's
    /// current value in the selected group's triple, fully selected
    /// so typing replaces it — the untouched seed commits back to
    /// the exact bits it showed (the caller supplies the group's
    /// current value: the working translation for the translation
    /// group, the durable rotation/scale for the step-2 groups).
    pub(super) fn begin(&mut self, axis: usize, values: [f32; 3]) {
        self.entry = Some(Entry {
            kind: EntryKind::Axis(axis),
            draft: NumberField {
                value: format_axis(values[axis]),
                caret: 0,
                select_all: true,
            },
        });
    }

    /// Begins editing the parent id-entry (the ladder's step 3):
    /// the draft SEEDS from the selected object's DURABLE parent —
    /// the empty form for a root (`None`, the root's display form),
    /// the decimal id otherwise — fully selected so typing replaces
    /// it. The untouched seed commits back to the exact value it
    /// showed (`""` → `None`, the id → the id); the field never
    /// pre-suppresses an equal-value commit (the service's no-op
    /// law owns that decision).
    pub(super) fn begin_parent(&mut self, parent: Option<u64>) {
        self.entry = Some(Entry {
            kind: EntryKind::Parent,
            draft: NumberField {
                value: parent.map(|id| id.to_string()).unwrap_or_default(),
                caret: 0,
                select_all: true,
            },
        });
    }

    /// Whether the active entry is the parent id-entry (the commit
    /// routes by id through the service's parent value op, not by
    /// axis through the numeric groups).
    pub(super) fn parent_active(&self) -> bool {
        self.entry
            .as_ref()
            .is_some_and(|entry| entry.kind == EntryKind::Parent)
    }

    /// Text into the active draft (the hub's text routing; the
    /// refusal surfaces in the hub's error line). The parent entry
    /// admits DECIMAL DIGITS only — an id draft, never a signed or
    /// fractional form (the empty draft is legal: it means the
    /// root).
    pub(super) fn type_text(&mut self, text: &str) -> Result<(), &'static str> {
        let entry = self
            .entry
            .as_mut()
            .expect("an active entry carries its draft");
        if entry.kind == EntryKind::Parent
            && !text.chars().all(|character| character.is_ascii_digit())
        {
            return Err("Enter the parent's ID digits, or leave it empty for a root.");
        }
        entry.draft.insert(text)
    }

    /// Deletes at the active draft's caret (Backspace backwards).
    pub(super) fn delete(&mut self, backwards: bool) {
        self.entry
            .as_mut()
            .expect("an active entry carries its draft")
            .draft
            .delete(backwards);
    }

    /// Moves the active draft's caret.
    pub(super) fn move_caret(&mut self, key: Keycode) {
        self.entry
            .as_mut()
            .expect("an active entry carries its draft")
            .draft
            .move_caret(key);
    }

    /// Selects the whole active draft (Ctrl+A — typing replaces).
    pub(super) fn select_whole_draft(&mut self) {
        self.entry
            .as_mut()
            .expect("an active entry carries its draft")
            .draft
            .select_all = true;
    }

    /// The commit parse: the draft's finite f32, or `None` when
    /// invalid — the correction path: the entry STAYS live and the
    /// last valid value holds (the caller surfaces the error). The
    /// numeric fields' entries only; the parent entry commits
    /// through [`Self::commit_parent`].
    pub(super) fn commit_value(&self) -> Option<f32> {
        let entry = self
            .entry
            .as_ref()
            .expect("an active entry carries its draft");
        match entry.kind {
            EntryKind::Axis(_) => parse_axis(&entry.draft.value),
            EntryKind::Parent => panic!("the parent entry commits by id, not by axis"),
        }
    }

    /// The parent entry's commit parse: `Some(None)` for the EMPTY
    /// draft (detach-to-root), `Some(Some(id))` for a decimal id
    /// the `u64` domain holds, or `None` when invalid — the same
    /// correction path as the numeric fields (the entry stays
    /// live; the last valid value holds). Only the digits gate and
    /// the `u64` domain can refuse: the insert gate already keeps
    /// every non-digit form out of the draft, so an invalid draft
    /// is an id past `u64::MAX` (the cap admits up to
    /// [`DRAFT_LIMIT`] digits; the domain holds 20).
    pub(super) fn commit_parent(&self) -> Option<Option<u64>> {
        let entry = self
            .entry
            .as_ref()
            .expect("an active entry carries its draft");
        match entry.kind {
            EntryKind::Parent => {
                let draft = entry.draft.value.trim();
                if draft.is_empty() {
                    Some(None)
                } else {
                    draft.parse::<u64>().ok().map(Some)
                }
            }
            EntryKind::Axis(_) => panic!("a numeric entry commits by axis, not by id"),
        }
    }

    /// Ends the entry (a commit or a cancel — the draft is gone and
    /// the keyboard returns to the viewport).
    pub(super) fn end(&mut self) {
        self.entry = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M3 WITNESS (the numeric edit's bit identity): the entry
    /// seeds from the axis's current value in `Display`'s
    /// shortest-round-trip form, so committing the UNTOUCHED seed
    /// reproduces the EXACT bits — including drag-produced values
    /// no human would type — and a typed decimal commits to the
    /// parsed value.
    #[test]
    fn an_untouched_seed_commits_back_to_the_exact_bits() {
        let translations: [[f32; 3]; 4] = [
            [0.0; 3],
            [1.25, 0.0, -1.5],
            [1.249_999_9, 0.0, -1.499_999_9],
            [-3.402_823_5e38, 0.0, 3.402_823_5e38],
        ];
        for translation in translations {
            for axis in 0..3 {
                let mut inspector = Inspector::new();
                assert!(!inspector.is_active());
                inspector.begin(axis, translation);
                assert!(inspector.is_active());
                assert_eq!(inspector.axis(), axis);
                assert_eq!(
                    inspector.draft(),
                    format_axis(translation[axis]),
                    "the seed shows the axis's current value"
                );
                assert!(
                    inspector.select_all(),
                    "the seed is fully selected so typing replaces it"
                );
                let value = inspector
                    .commit_value()
                    .expect("the untouched seed is a valid number");
                assert_eq!(
                    value.to_bits(),
                    translation[axis].to_bits(),
                    "the seed commits back to the exact bits it showed"
                );
                inspector.end();
                assert!(!inspector.is_active());
            }
        }
        // A typed decimal commits to the parsed value.
        let mut inspector = Inspector::new();
        inspector.begin(0, [0.0; 3]);
        inspector.type_text("2.5").unwrap();
        assert_eq!(inspector.commit_value(), Some(2.5));
    }

    /// M3 WITNESS (the correction path, the roadmap's exit line):
    /// INVALID numeric input refuses the commit and leaves the
    /// author a correction path with the viewport usable — the
    /// entry stays live, the draft keeps the author's text, further
    /// typing works, and a corrected draft commits. The empty
    /// draft, garbage, and the non-finite spellings (`nan`, `inf`)
    /// all refuse: never author state a store could not hold.
    #[test]
    fn invalid_input_refuses_the_commit_and_leaves_the_correction_path() {
        for invalid in ["", "abc", "nan", "inf", "-inf", "1e400", "0.0.1"] {
            let mut inspector = Inspector::new();
            inspector.begin(1, [1.25, 0.0, -1.5]);
            inspector.type_text(invalid).unwrap();
            assert!(
                inspector.commit_value().is_none(),
                "{invalid:?} must refuse the commit"
            );
            assert!(
                inspector.is_active(),
                "{invalid:?} leaves the entry live (the correction path)"
            );
            // The correction path: the author replaces the invalid
            // draft wholesale and a valid value commits.
            inspector.select_whole_draft();
            inspector.type_text("2.5").unwrap();
            assert_eq!(
                inspector.commit_value(),
                Some(2.5),
                "the corrected draft commits"
            );
        }
    }

    /// M3 WITNESS (the field mechanics): the draft edits like the
    /// hub's path field — select-all replacement, caret deletion
    /// both directions, caret motion, control characters and
    /// over-cap inserts refuse with the numeric messages.
    #[test]
    fn the_draft_edits_like_a_field_under_the_numeric_contract() {
        let mut inspector = Inspector::new();
        inspector.begin(2, [0.0, 0.0, -1.5]);
        // Typing replaces the fully selected seed.
        inspector.type_text("12").unwrap();
        assert_eq!(inspector.draft(), "12");
        // Caret deletion both directions.
        inspector.move_caret(Keycode::Home);
        inspector.delete(false);
        assert_eq!(
            inspector.draft(),
            "2",
            "delete forward removes the first digit"
        );
        inspector.type_text("9").unwrap();
        assert_eq!(inspector.draft(), "92");
        inspector.move_caret(Keycode::End);
        inspector.delete(true);
        assert_eq!(inspector.draft(), "9", "backspace removes the last digit");
        // Control characters refuse.
        assert!(inspector.type_text("\u{7}").is_err());
        assert_eq!(inspector.draft(), "9", "a refused insert changes nothing");
        // The cap refuses beyond 32 retained characters — the
        // select-all replacement resets the retained length, so a
        // full replacement of exactly 32 admits and 40 refuses.
        inspector.select_whole_draft();
        inspector.type_text(&"1".repeat(40)).unwrap_err();
        assert_eq!(inspector.draft(), "9", "the over-cap insert refuses whole");
        inspector.select_whole_draft();
        inspector.type_text(&"1".repeat(DRAFT_LIMIT)).unwrap();
        assert_eq!(
            inspector.draft().len(),
            DRAFT_LIMIT,
            "the cap admits exactly 32"
        );
    }

    /// WITNESS (the ladder's step 2 — the group selector): the
    /// panel's fields address the SELECTED group's triple: the
    /// default group is the translation (the M3 flow unchanged),
    /// a selector press switches the group, an entry seeds from
    /// whichever triple the caller names (the hub passes the
    /// selected group's current value), and a group switch ENDS a
    /// live entry — the click-away rule, the draft discards, never
    /// a surprise commit.
    #[test]
    fn the_group_selector_switches_the_triple_the_fields_address() {
        let mut inspector = Inspector::new();
        assert_eq!(
            inspector.group(),
            TransformGroup::Translation,
            "the panel starts on the translation — the M3 flow unchanged"
        );
        // The translation entry seeds from the working triple.
        inspector.begin(1, [1.25, 0.0, -1.5]);
        assert_eq!(inspector.draft(), "0");
        inspector.end();
        // The rotation group: an entry seeds from the rotation
        // triple the caller names (the durable value).
        inspector.select_group(TransformGroup::Rotation);
        assert_eq!(inspector.group(), TransformGroup::Rotation);
        inspector.begin(0, [90.0, 0.0, 0.0]);
        assert_eq!(inspector.draft(), "90");
        // A group switch mid-entry discards the draft (the
        // click-away rule) — the entry is gone and the keyboard
        // returns to the viewport.
        inspector.select_group(TransformGroup::Scale);
        assert!(
            !inspector.is_active(),
            "the group switch ends the live entry — the draft discards"
        );
        assert_eq!(inspector.group(), TransformGroup::Scale);
        inspector.begin(2, [1.0, 1.0, 2.5]);
        assert_eq!(inspector.draft(), "2.5");
        assert_eq!(
            inspector.commit_value(),
            Some(2.5),
            "the untouched seed commits back to the exact bits it showed"
        );
        inspector.end();
        // Switching back re-selects; nothing else changed.
        inspector.select_group(TransformGroup::Translation);
        assert_eq!(inspector.group(), TransformGroup::Translation);
        assert!(!inspector.is_active());
    }

    /// WITNESS (the ladder's step 3 — the parent id-entry's seed
    /// and commit): the draft seeds from the selected object's
    /// DURABLE parent — the empty form for a root, the decimal id
    /// otherwise — fully selected so typing replaces it, and the
    /// UNTOUCHED seed commits back to the exact value it showed
    /// (never a surprise: an id re-typed as text commits to the
    /// same id, and the root's empty form commits to `None`, the
    /// detach).
    #[test]
    fn the_parent_entry_seeds_from_the_durable_edge_and_commits_by_id() {
        // A parented object: the seed shows the durable id.
        let mut inspector = Inspector::new();
        inspector.begin_parent(Some(7));
        assert!(inspector.is_active());
        assert!(inspector.parent_active());
        assert_eq!(
            inspector.draft(),
            "7",
            "the seed shows the durable parent id"
        );
        assert!(inspector.select_all(), "the seed is fully selected");
        assert_eq!(
            inspector.commit_parent(),
            Some(Some(7)),
            "the untouched seed commits back to the id it showed"
        );
        inspector.end();
        // A root: the seed's empty form is the root's display form.
        inspector.begin_parent(None);
        assert_eq!(inspector.draft(), "", "the root's display form is empty");
        assert_eq!(
            inspector.commit_parent(),
            Some(None),
            "the untouched seed commits back to the root (the detach form)"
        );
        inspector.end();
        // A typed id commits to the parsed value, and typing over
        // the selected seed replaces it wholesale.
        inspector.begin_parent(Some(7));
        inspector.type_text("12").unwrap();
        assert_eq!(inspector.draft(), "12");
        assert_eq!(inspector.commit_parent(), Some(Some(12)));
        inspector.end();
        assert!(!inspector.is_active());
    }

    /// WITNESS (the parent draft's digits-only law): the id-entry
    /// admits DECIMAL DIGITS alone — a signed, fractional, spaced,
    /// or mixed form refuses WHOLE (never a partial insert) — and
    /// the EMPTY draft is legal (it means the root). The numeric
    /// fields' entry keeps its own parse (a parent entry and an
    /// axis entry never share a commit route).
    #[test]
    fn the_parent_draft_admits_digits_only_and_empty_means_root() {
        for refused in ["-3", "+3", "3.5", "3 4", "12a", "a", "id 7", "٣"] {
            let mut inspector = Inspector::new();
            inspector.begin_parent(Some(7));
            assert!(
                inspector.type_text(refused).is_err(),
                "{refused:?} must refuse the parent insert"
            );
            assert_eq!(
                inspector.draft(),
                "7",
                "{refused:?} refuses whole — the draft is unchanged"
            );
            assert!(
                inspector.parent_active(),
                "{refused:?} leaves the entry live (the correction path)"
            );
            inspector.end();
        }
        // Digits admit — including a multi-character paste-shaped
        // insert — and the empty draft is the root's legal form.
        let mut inspector = Inspector::new();
        inspector.begin_parent(None);
        inspector.type_text("123").unwrap();
        assert_eq!(inspector.draft(), "123");
        assert_eq!(inspector.commit_parent(), Some(Some(123)));
        // Delete to empty: the root's form, legal to commit.
        inspector.select_whole_draft();
        inspector.delete(true);
        assert_eq!(inspector.draft(), "");
        assert_eq!(inspector.commit_parent(), Some(None));
        // The numeric entry on the same panel keeps its own parse.
        inspector.end();
        inspector.begin(0, [2.5, 0.0, 0.0]);
        assert!(!inspector.parent_active());
        assert_eq!(inspector.commit_value(), Some(2.5));
    }

    /// WITNESS (the parent entry's correction path and click-away
    /// law): an id PAST the `u64` domain refuses the commit and
    /// leaves the entry live with the draft (the author corrects
    /// it — the same path a garbage numeric draft takes), and a
    /// GROUP-SWITCH press discards the parent draft exactly as it
    /// discards a numeric one (never a surprise commit).
    #[test]
    fn an_invalid_parent_draft_refuses_and_the_click_away_discards() {
        // Past u64::MAX (20 digits) but inside the draft cap (32):
        // the digits gate admits the draft, the u64 domain refuses
        // the commit.
        let mut inspector = Inspector::new();
        inspector.begin_parent(None);
        inspector.type_text("9999999999999999999999999").unwrap();
        assert_eq!(
            inspector.commit_parent(),
            None,
            "an id past the u64 domain refuses the commit"
        );
        assert!(
            inspector.parent_active(),
            "the refused commit leaves the entry live (the correction path)"
        );
        // The correction path: replace the draft wholesale and a
        // valid id commits.
        inspector.select_whole_draft();
        inspector.type_text("4").unwrap();
        assert_eq!(inspector.commit_parent(), Some(Some(4)));
        inspector.end();
        // The click-away rule: a group switch mid-entry discards
        // the parent draft (the entry is gone, the keyboard returns
        // to the viewport, nothing committed).
        inspector.begin_parent(Some(7));
        inspector.type_text("9").unwrap();
        inspector.select_group(TransformGroup::Scale);
        assert!(
            !inspector.is_active(),
            "the group switch ends the live parent entry — the draft discards"
        );
    }
}

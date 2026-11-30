//! The encounter's combat HUD. Pixel geometry is rebuilt only when the visible readout changes.
use std::fmt::Write;
use std::time::Duration;

use engine_core::{WeaponId, adversary::AdversaryState};
use engine_renderer::overlay::{AtlasText, OverlayVertex, push_rect_px};

use crate::encounter_demo::{EncounterDemo, EncounterPhase};
use crate::encounter_events::{PresentationEvent, RayImpact};

const PAPER: [f32; 4] = [0.90, 0.96, 0.97, 1.0];
const INK: [f32; 4] = [0.028, 0.043, 0.057, 0.92];
const CYAN: [f32; 4] = [0.23, 0.91, 0.94, 1.0];
const AMBER: [f32; 4] = [1.0, 0.64, 0.19, 1.0];
const HIT: [f32; 4] = [1.0, 0.32, 0.40, 1.0];
const MUTED: [f32; 4] = [0.28, 0.36, 0.41, 1.0];

#[derive(Default)]
pub(crate) struct CombatHud {
    hit: Duration,
    blocked: Duration,
    hurt: Duration,
    switched: Duration,
    last: Option<Readout>,
    scale_multiplier: Option<f32>,
    reset_label: Option<String>,
    targets: Vec<(f32, AdversaryState)>,
    text: String,
    atlas_text: AtlasText,
    pub vertices: Vec<OverlayVertex>,
}

#[derive(PartialEq)]
struct Readout {
    extent: (u32, u32),
    phase: EncounterPhase,
    health: (f32, f32),
    weapon: WeaponId,
    ready: bool,
    hit: bool,
    blocked: bool,
    hurt: bool,
    switched: bool,
}

impl CombatHud {
    pub fn set_scale_multiplier(&mut self, scale: f32) {
        self.scale_multiplier = Some(scale);
        self.last = None;
    }

    pub fn set_reset_label(&mut self, label: String) {
        self.reset_label = Some(label.to_ascii_uppercase());
        self.last = None;
    }

    pub fn advance(&mut self, dt: Duration) {
        for timer in [
            &mut self.hit,
            &mut self.blocked,
            &mut self.hurt,
            &mut self.switched,
        ] {
            *timer = timer.saturating_sub(dt);
        }
    }

    pub fn observe(&mut self, event: &PresentationEvent, age: Duration) {
        let remaining = |ms| Duration::from_millis(ms).saturating_sub(age);
        match event {
            PresentationEvent::RoundStarted => self.advance(Duration::MAX),
            PresentationEvent::PlayerDamaged => self.hurt = remaining(470),
            PresentationEvent::Switched(_) => self.switched = remaining(400),
            PresentationEvent::Fired(volley) => {
                self.hit = Duration::ZERO;
                self.blocked = Duration::ZERO;
                for ray in &volley.rays {
                    match ray.impact {
                        RayImpact::Adversary { damaged: true, .. } => self.hit = remaining(230),
                        RayImpact::Cover | RayImpact::Dormant { .. } => {
                            self.blocked = remaining(190)
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    pub fn build(&mut self, demo: &EncounterDemo, extent: (u32, u32)) {
        let player = demo.encounter.player;
        let key = Readout {
            extent,
            phase: demo.encounter.phase,
            health: (player.current, player.maximum),
            weapon: demo.arsenal.selected(),
            ready: demo.weapon_ready(),
            hit: !self.hit.is_zero(),
            blocked: !self.blocked.is_zero(),
            hurt: !self.hurt.is_zero(),
            switched: !self.switched.is_zero(),
        };
        let world = demo.spine.world();
        let targets = (0..world.count()).map(|i| {
            let a = world.adversary(i);
            // SLICE-10: a zero maximum is legal engine-core state
            // (`health_full(0.0)` — born defeated); the fraction
            // divides by the GUARDED maximum so it stays finite
            // (0/anything → 0: the empty bar) instead of NaN.
            (
                (a.health.current / a.health.maximum.max(f32::MIN_POSITIVE)).clamp(0., 1.),
                a.state,
            )
        });
        if self.last.as_ref() == Some(&key) && self.targets.iter().copied().eq(targets.clone()) {
            return;
        }
        self.targets.clear();
        self.targets.extend(targets);
        self.vertices.clear();
        let (w, h) = (extent.0 as f32, extent.1 as f32);
        if w < 1. || h < 1. {
            self.last = None;
            return;
        }
        let scale = ((h / 480.).clamp(0.75, 2.) * self.scale_multiplier.unwrap_or(1.0))
            .min(w / 275.)
            .min(h / 100.);
        let mut canvas = Canvas {
            vertices: &mut self.vertices,
            atlas_text: &mut self.atlas_text,
            extent,
            scale,
        };
        let w = w / scale;
        let h = h / scale;
        let cx = w * 0.5;
        let cy = h * 0.5;
        let accent = match key.weapon {
            WeaponId::Precision => CYAN,
            WeaponId::Spread => AMBER,
        };
        if !key.phase.is_terminal() {
            let gap = if key.weapon == WeaponId::Spread {
                8.
            } else {
                4.
            };
            for (x, y, dx, dy) in [
                (-gap - 4., -0.5, 4., 1.),
                (gap, -0.5, 4., 1.),
                (-0.5, -gap - 4., 1., 4.),
                (-0.5, gap, 1., 4.),
            ] {
                canvas.rect(cx + x - 0.7, cy + y - 0.7, dx + 1.4, dy + 1.4, INK);
                canvas.rect(
                    cx + x,
                    cy + y,
                    dx,
                    dy,
                    if key.ready { PAPER } else { AMBER },
                );
            }
            if key.hit {
                for sx in [-1., 1.] {
                    for sy in [-1., 1.] {
                        for i in 0..4 {
                            let d = 5. + i as f32;
                            canvas.rect(cx + sx * d - 0.8, cy + sy * d - 0.8, 1.6, 1.6, HIT);
                        }
                    }
                }
            }
            if key.blocked {
                canvas.rect(cx - 26., cy - 27., 52., 12., INK);
                canvas.text(cx - 22., cy - 25., "COVER", AMBER);
            }
        }
        canvas.rect(8., h - 48., 103., 40., INK);
        canvas.rect(8., h - 48., 2., 40., if key.hurt { HIT } else { CYAN });
        self.text.clear();
        let _ = write!(self.text, "HP {:.0}/{:.0}", key.health.0, key.health.1);
        canvas.text(15., h - 44., &self.text, if key.hurt { HIT } else { PAPER });
        canvas.rect(15., h - 34., 89., 3., MUTED);
        // SLICE-10: the same guard on the player bar — a zero-max
        // player draws the empty bar (width 0), never a NaN width the
        // overlay would silently drop.
        canvas.rect(
            15.,
            h - 34.,
            89. * (key.health.0 / key.health.1.max(f32::MIN_POSITIVE)).clamp(0., 1.),
            3.,
            if key.hurt { HIT } else { CYAN },
        );
        // One segment per roster slot in spawn order. Dormant and defeated units
        // retain their slots so activation and defeat do not move the others.
        canvas.text(15., h - 28., "HOSTILES", PAPER);
        let slot = 89. / self.targets.len().max(1) as f32;
        for (i, (hp, state)) in self.targets.iter().enumerate() {
            let x = 15. + i as f32 * slot;
            let width = (slot - 2.).max(0.);
            canvas.rect(x, h - 16., width, 4., MUTED);
            canvas.rect(
                x,
                h - 16.,
                width * hp,
                4.,
                match state {
                    AdversaryState::Dormant => [0.59, 0.64, 0.70, 1.],
                    _ => HIT,
                },
            );
        }
        canvas.rect(w - 122., h - 39., 114., 31., INK);
        canvas.rect(w - 122., h - 39., 2., 31., accent);
        let name = match key.weapon {
            WeaponId::Precision => "01 PRECISION",
            WeaponId::Spread => "02 SPREAD",
        };
        canvas.text(w - 115., h - 34., name, accent);
        let status = if key.phase.is_terminal() {
            "ROUND OVER"
        } else if key.phase == EncounterPhase::Dormant {
            "STANDBY"
        } else if key.switched && key.ready {
            "EQUIPPED"
        } else if key.ready {
            "READY"
        } else {
            "COOLING"
        };
        canvas.text(w - 115., h - 19., status, PAPER);
        if key.hurt && !key.phase.is_terminal() {
            canvas.rect(cx - 31., cy - 46., 62., 13., INK);
            canvas.text(cx - 26., cy - 43., "DAMAGE", HIT);
        }
        let message = match key.phase {
            EncounterPhase::Dormant => Some(("CROSS THE LINE", PAPER)),
            EncounterPhase::Won { .. } => Some(("VICTORY", CYAN)),
            EncounterPhase::Lost { .. } => Some(("DEFEAT", HIT)),
            EncounterPhase::Active => None,
        };
        if let Some((label, color)) = message {
            let label = if key.phase.is_terminal() {
                self.text.clear();
                let reset = self.reset_label.as_deref().unwrap_or("R");
                let _ = write!(self.text, "{label}  [{reset}] RESET");
                self.text.as_str()
            } else {
                label
            };
            let ideal_width = label.chars().count() as f32 * 9. + 12.;
            let width = ideal_width.min(w);
            let fit = width / ideal_width;
            let x = cx - width * 0.5;
            let y = h * 0.72;
            canvas.rect(x, y, width, 18., INK);
            canvas.atlas_text.push_text_px(
                canvas.vertices,
                extent,
                [(x + 6. * fit) * scale, (y + 5.) * scale],
                scale * fit,
                label,
                color,
            );
        }
        self.last = Some(key);
    }
}

struct Canvas<'a> {
    vertices: &'a mut Vec<OverlayVertex>,
    atlas_text: &'a mut AtlasText,
    extent: (u32, u32),
    scale: f32,
}
impl Canvas<'_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let s = self.scale;
        push_rect_px(
            self.vertices,
            self.extent,
            [x * s, y * s, w * s, h * s],
            color,
        );
    }
    fn text(&mut self, x: f32, y: f32, text: &str, color: [f32; 4]) {
        let s = self.scale;
        self.atlas_text
            .push_text_px(self.vertices, self.extent, [x * s, y * s], s, text, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encounter_demo::encounter_single_config;

    /// SLICE-10's witness: a zero-maximum health config is LEGAL
    /// engine-core state (`health_full(0.0)` — the born-defeated
    /// combatant, combat.rs's own contract), so the HUD's health
    /// fractions must stay finite there: `0.0 / 0.0` is NaN, and a
    /// NaN fraction both lands in the HUD's cached `targets` readout
    /// (where NaN != NaN also defeats the visible-readout cache —
    /// every frame rebuilds) and propagates into NaN bar widths
    /// (which the overlay's positive-width guard then silently
    /// drops: the segment fill vanishes instead of rendering).
    #[test]
    fn zero_maximum_health_keeps_every_bar_fraction_finite() {
        let mut config = encounter_single_config();
        config.player_hp = 0.0;
        config.adversary_hp = 0.0;
        let demo = EncounterDemo::new_with_config(config);
        let mut hud = CombatHud::default();
        hud.build(&demo, (640, 480));
        assert!(
            !hud.targets.is_empty(),
            "the zero-max adversaries are on the HUD's roster (born defeated, still drawn)"
        );
        assert!(
            hud.targets.iter().all(|(hp, _)| hp.is_finite()),
            "a zero-max adversary must never cache a NaN health fraction"
        );
        assert!(
            hud.vertices
                .iter()
                .flat_map(|vertex| vertex.pos.iter().chain(vertex.uv.iter()))
                .all(|value| value.is_finite()),
            "a zero-max health config must never produce NaN bar geometry"
        );
    }
}

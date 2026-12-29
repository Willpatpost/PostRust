//! A project-bound replay of a fixed interaction. Legacy report and
//! checkpoint formats keep their reference-room semantics.
use super::ProjectService;
use engine_animation::{gltf_skin::SkinEvalScratch, pack_pose_bytes, rest_pose_block};
use engine_core::MoveIntent;
use engine_persist::hash::hash_object;
use std::fmt::Write;

impl ProjectService {
    /// The version binds the input script. The header identifies the
    /// exact saved scene (including all asset identities) and selection.
    pub fn pusher_replay(&self, crate_id: u64) -> Result<String, String> {
        let mut session = self.derive_saved_play_for_object(crate_id)?;
        if session.pusher.is_none() {
            return Err("assign a player collider to the Pusher first".into());
        }
        let scene = hash_object(&self.document().encode());
        let mut report = format!(
            "postrust/pusher-replay/1 scene={scene} crate={crate_id} hz={} forward=90 idle=60\n",
            crate::player_demo::DEMO_TICK_HZ
        );
        let mut scratch = SkinEvalScratch::new(engine_animation::HUMANOID_JOINTS);
        let mut block = rest_pose_block();
        for tick in 1..=150 {
            session.run_scripted(1, |t| MoveIntent {
                forward: i8::from(t < 90),
                ..Default::default()
            });
            let actor = session
                .pusher
                .as_ref()
                .expect("the checked session retains the player");
            actor.pose(tick, &mut scratch, &mut block)?;
            writeln!(
                report,
                "{tick} player={} dynamics={} palette={} impacts={}",
                session.fingerprint_hex(),
                crate::replay_report::dynamics_digest(&session),
                hash_object(&pack_pose_bytes(&block)),
                actor.impacts
            )
            .unwrap();
        }
        Ok(report)
    }
}

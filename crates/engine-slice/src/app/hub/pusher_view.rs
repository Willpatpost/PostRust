//! One resident NPC proxy, driven by the exact clip that checked Play read.
use super::ProjectScreen;
use crate::app::{ProjectService, SceneObject};
use engine_animation::{
    gltf_skin::{PoseBlock, SkinEvalScratch},
    rest_pose_block,
};
use engine_renderer::{
    FrameSubmission, ProxyPopulation,
    proxy_instances::{InstanceTransform, ProxyInstance},
    shadows::NpcOccluder,
};

pub(super) fn ready_pose(
    service: &ProjectService,
    object: &SceneObject,
) -> Result<PoseBlock, String> {
    let skin = service.check_art(object)?.ok_or("missing Pusher skin")?;
    let mut block = rest_pose_block();
    skin.evaluate_block_into(
        0.,
        &mut SkinEvalScratch::new(skin.joint_count()),
        &mut block,
    )
    .map_err(|e| e.to_string())?;
    Ok(block)
}

pub(super) struct Figure {
    instance: ProxyInstance,
    block: PoseBlock,
}
impl Figure {
    pub(super) fn for_screen(
        state: &ProjectScreen,
        scratch: &mut SkinEvalScratch,
    ) -> Result<Option<Self>, String> {
        let (pos, yaw, block) = if let Some(play) = state.play.as_ref() {
            let Some(actor) = play.pusher.as_ref().filter(|_| play.third_person()) else {
                return Ok(None);
            };
            let mut block = rest_pose_block();
            actor.pose(play.dynamics().tick(), scratch, &mut block)?;
            let player = play.presented();
            (player.position, player.yaw, block)
        } else {
            let Some((id, pose)) = &state.composition.player else {
                return Ok(None);
            };
            let pos = state
                .current_translation(*id)
                .ok_or("missing Pusher placement")?;
            (pos, 0., *pose)
        };
        // Authored forward is +Z. Zero player yaw looks toward -Z.
        let turn = 32768u16.wrapping_add((yaw * (65536. / std::f32::consts::TAU)) as i32 as u16);
        Ok(Some(Self {
            instance: ProxyInstance {
                transform: InstanceTransform {
                    pos,
                    turn,
                    scale: 1.,
                },
                tint: [0.9, 0.7, 0.6],
                alpha: 1.,
                pose_index: 0,
            },
            block,
        }))
    }

    pub(super) fn submit<'a>(&'a self, frame: &mut FrameSubmission<'a>) {
        let scene = frame.scene.as_mut().expect("a Pusher belongs to a room");
        let blocks = std::slice::from_ref(&self.block);
        if let Some(shadows) = &mut scene.shadows {
            let (min, max) = NpcOccluder::new(&self.instance, blocks).world_bounds;
            for axis in 0..3 {
                shadows.bounds.min[axis] = shadows.bounds.min[axis].min(min[axis]);
                shadows.bounds.max[axis] = shadows.bounds.max[axis].max(max[axis]);
            }
        }
        scene.population = Some(ProxyPopulation {
            npc: std::slice::from_ref(&self.instance),
            npc_poses: blocks,
            npc_material: 1,
            vehicle: &[],
            vehicle_material: 0,
            rain: &[],
            rain_material: 0,
            instance_generation: 0,
            pose_generation: 0,
        });
    }
}

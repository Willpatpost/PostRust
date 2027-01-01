//! Instance-local collision assignments and the one playable skin.
//! The asset table carries the explicit choice through save and backup.
use super::{
    AssetKind, AssetRef, PlayGeometry, ProjectService, ServiceError, ServiceResult, play::RoomGoal,
    scene::PlayAssets,
};
use crate::admitted_skin::{check_pusher_mesh, decode_skin_source, pusher_mesh, pusher_skeleton};
use engine_animation::gltf_skin::{PoseBlock, SkinAsset, SkinEvalScratch};
use engine_core::dynamics::{ContactOther, DynamicsWorld};

pub(super) const SINGLE_PLAYER: &str = "only one Pusher may be placed in the room";

fn collider(geometry: PlayGeometry) -> ServiceResult<Vec<u8>> {
    let mut encoded = engine_core::Encoder::new();
    encoded.write_str("postrust/play-collider/1");
    encoded.write_u8(match geometry {
        PlayGeometry::StaticMesh => 0,  // bottom-centred unit box
        PlayGeometry::SkinnedMesh => 1, // the character controller
        PlayGeometry::Box => return Err("select imported artwork to assign a collider".into()),
    });
    Ok(encoded.into_bytes())
}

fn check_collider_identity(id: u64, reference: &AssetRef, expected: &[u8]) -> ServiceResult<()> {
    if reference.hash != engine_persist::hash::hash_object(expected) {
        return Err(format!("object {id} has an incompatible collider").into());
    }
    Ok(())
}

impl ProjectService {
    /// Assign the explicit player controller or a static unit box to art.
    /// No collision is inferred from triangle geometry.
    pub fn assign_collider(&mut self, id: u64) -> ServiceResult<()> {
        self.ensure_writable()?;
        let object = self.object_with(id).ok_or("unknown collider target")?;
        let assets = object.play_assets(self.document());
        let geometry = assets.geometry;
        let bytes = collider(geometry)?;
        if geometry == PlayGeometry::SkinnedMesh {
            self.require_single_player(id)?;
        }
        self.check_art(&assets)?;
        if let Some(reference) = assets.instance_collider()? {
            check_collider_identity(id, reference, &bytes)?;
        }
        // Registration verifies an existing file or republishes a missing
        // one. Only an identical reference can take the repair path.
        let reference = self
            .register_asset(AssetKind::Collider, bytes)
            .map_err(|e| e.to_string())?
            .reference;
        self.attach_asset(id, reference)
    }

    /// Import into an empty art slot. Repeating the same import is idempotent.
    #[cfg(feature = "presentation")]
    pub fn import_pusher(&mut self, id: u64, source: &[u8]) -> ServiceResult<()> {
        self.ensure_writable()?;
        let skin = super::gltf::import_pusher(source).map_err(|e| e.to_string())?;
        let bytes = crate::admitted_skin::encode_skin_source(&skin);
        let hash = engine_persist::hash::hash_object(&bytes);
        let object = self.object_with(id).ok_or("unknown Pusher target")?;
        if object.definition.is_some()
            || object.assets.iter().any(|r| match r.kind {
                AssetKind::StaticMesh => true,
                AssetKind::SkinnedMesh => r.hash != hash,
                _ => false,
            })
        {
            return Err("import the Pusher onto an independent box without other artwork".into());
        }
        self.require_single_player(id)?;
        if let Some(reference) = object.play_assets(self.document()).instance_collider()? {
            check_collider_identity(id, reference, &collider(PlayGeometry::SkinnedMesh)?)?;
        }
        let reference = self
            .register_asset(AssetKind::SkinnedMesh, bytes)
            .map_err(|e| e.to_string())?
            .reference;
        self.attach_asset(id, reference)
    }

    fn require_single_player(&self, id: u64) -> ServiceResult<()> {
        if self
            .objects()
            .iter()
            .any(|o| o.id != id && o.play_geometry(self.document()) == PlayGeometry::SkinnedMesh)
        {
            return Err(SINGLE_PLAYER.into());
        }
        Ok(())
    }

    /// A collider must belong to the instance, match the effective
    /// geometry and have the expected bytes in the project's store.
    pub(super) fn checked_player_skin(
        &self,
        assets: &PlayAssets<'_>,
    ) -> ServiceResult<Option<SkinAsset>> {
        let Some(reference) = assets.instance_collider()? else {
            return Ok(None);
        };
        let bytes = collider(assets.geometry)?;
        check_collider_identity(assets.object.id, reference, &bytes)?;
        if self.read_asset(reference).map_err(|e| e.to_string())? != bytes {
            return Err(format!("object {} has an incompatible collider", assets.object.id).into());
        }
        self.check_art(assets)
    }

    fn check_art(&self, assets: &PlayAssets<'_>) -> ServiceResult<Option<SkinAsset>> {
        let reference = assets.mesh()?;
        if reference.kind == AssetKind::StaticMesh {
            self.verify_asset(reference).map_err(|e| e.to_string())?;
            return Ok(None);
        }
        self.load_skin(reference).map(Some)
    }

    pub(super) fn load_skin(&self, reference: &AssetRef) -> ServiceResult<SkinAsset> {
        let bytes = self.read_asset(reference).map_err(|e| e.to_string())?;
        let skin = decode_skin_source(&bytes).map_err(|e| e.to_string())?;
        check_pusher_mesh(skin.mesh(), &pusher_mesh())?;
        if skin.skeleton() != &pusher_skeleton()
            || skin
                .clip()
                .keyframes()
                .iter()
                .flat_map(|k| &k.pose)
                .any(|p| {
                    p.delta_pos.iter().any(|x| x.abs() > 0.5)
                        || p.delta_turns[1..] != [0, 0]
                        || p.delta_turns[0].unsigned_abs() > 16384
                })
        {
            return Err(ServiceError::Refusal(
                "unsupported Pusher rig or pose limits".into(),
            ));
        }
        Ok(skin)
    }
}

pub(super) struct Pusher {
    pub skin: SkinAsset,
    pub start: RoomGoal,
    contact: bool,
    animation_start: Option<u64>,
    pub impacts: u64,
}
impl Pusher {
    pub fn new(skin: SkinAsset, feet: [f32; 3]) -> ServiceResult<Self> {
        let start = RoomGoal::at(feet[0], feet[2])?;
        if feet[1] != 0. {
            return Err("place the Pusher on the floor".into());
        }
        Ok(Self {
            skin,
            start,
            contact: false,
            animation_start: None,
            impacts: 0,
        })
    }
    // A sustained push generates one impact. Refresh on every authoritative
    // tick so a catch-up frame can't skip a contact or replay a held cue.
    pub fn observe(&mut self, world: &DynamicsWorld) {
        let mut touching = false;
        let mut impulse = false;
        for contact in world.contacts() {
            if contact.other == ContactOther::Pusher(0) && contact.axis != 1 {
                touching = true;
                impulse |= contact.j_n > 0.;
            }
        }
        if impulse && !self.contact {
            self.impacts += 1;
            self.animation_start = Some(world.tick());
        }
        self.contact = touching && (self.contact || impulse);
    }
    pub fn pose(
        &self,
        tick: u64,
        scratch: &mut SkinEvalScratch,
        block: &mut PoseBlock,
    ) -> Result<(), String> {
        let elapsed = self.animation_start.map_or(0, |t| tick.saturating_sub(t));
        let seconds = elapsed as f32 / crate::movement::MOVEMENT_HZ as f32;
        let time = if self.contact || seconds < self.skin.clip().duration() {
            seconds
        } else {
            0.
        };
        self.skin
            .evaluate_block_into(time, scratch, block)
            .map_err(|e| e.to_string())
    }
}

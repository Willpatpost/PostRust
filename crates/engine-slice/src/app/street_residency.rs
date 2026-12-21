//! R4 (owner ruling, bounded single-scene prototype): the SLICE-SIDE
//! residency policy — which texture identities a departure RETAINS in
//! residency versus RELEASES. The renderer stays a mechanism: its
//! content-addressed surface ([`engine_renderer::residency`]) re-binds
//! whatever identity is resident and re-uploads whatever is not; THIS
//! module is the policy half that decides the split from the scene's
//! own texture table — no project storage, no renderer state, pure
//! CPU (the E10 discipline's presentation-gated sibling: like
//! `gltf`, it exists only where the renderer does).
//!
//! The policy law (the ruling's shape): THE ROW STAYS RESIDENT — a
//! departure releases only the identities EXCLUSIVE to the departed
//! lots; an identity shared by a departed lot and a retained lot
//! stays resident (the remaining lots still draw it). The mechanism's
//! own reference counting carries the device-side consequence
//! (the last referencing generation's retirement evicts the exclusive
//! bytes; the shared bytes ride on); the policy names the split so a
//! consumer (or a battery's counter panel) can state the expectation
//! INDEPENDENTLY of the device — an identity the policy says retained
//! reads ZERO upload growth on the panel, and an identity the policy
//! says evicted reads exactly one re-upload when it returns.

use engine_renderer::TextureAsset;
use engine_renderer::residency::TextureIdentity;
use engine_renderer::textures::texture_identity_for_asset;

/// The retention split one departure implies: the identities that stay
/// resident (the retained lots' textures, first-occurrence order) and
/// the identities the departure releases (exclusive to the departed
/// lots, first-occurrence order). Both lists are deduplicated and
/// deterministically ordered — the same inputs always yield the same
/// split (the panel-comparison law).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionSplit {
    /// Identities that stay resident across the departure.
    pub retained: Vec<TextureIdentity>,
    /// Identities exclusive to the departed lots (released at the old
    /// generation's retirement; a return re-uploads them exactly once).
    pub evicted: Vec<TextureIdentity>,
}

/// Computes the departure's retention split over one composition's
/// texture table: `slots_per_lot` textures per lot (the product row's
/// eight-surface order), `excluded_lots` the departing lots. The
/// `slots_per_lot == 0` guard keeps the function total (every texture
/// reads as lot 0 — the guard never fires in any real composition).
pub fn departure_retention(
    textures: &[TextureAsset],
    slots_per_lot: usize,
    excluded_lots: &[usize],
) -> RetentionSplit {
    let lot_of = |index: usize| -> usize {
        // The zero-slot guard keeps the function total (a real
        // composition never has zero surfaces per lot — the guard
        // reads every texture as lot 0).
        index.checked_div(slots_per_lot).unwrap_or(0)
    };
    let mut retained: Vec<TextureIdentity> = Vec::new();
    for (index, asset) in textures.iter().enumerate() {
        if excluded_lots.contains(&lot_of(index)) {
            continue;
        }
        let identity = texture_identity_for_asset(asset);
        if !retained.contains(&identity) {
            retained.push(identity);
        }
    }
    let mut evicted: Vec<TextureIdentity> = Vec::new();
    for (index, asset) in textures.iter().enumerate() {
        if !excluded_lots.contains(&lot_of(index)) {
            continue;
        }
        let identity = texture_identity_for_asset(asset);
        if retained.contains(&identity) {
            continue;
        }
        if !evicted.contains(&identity) {
            evicted.push(identity);
        }
    }
    RetentionSplit { retained, evicted }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_renderer::TextureExtent;
    use engine_renderer::textures::TextureRole;

    /// One deterministic 4x4 RGBA8 swatch (the identity oracle's
    /// generator-sufficient extent — the tight-packing law).
    fn swatch(seed: u8) -> TextureAsset {
        TextureAsset {
            bytes: vec![seed; 4 * 4 * 4],
            extent: TextureExtent {
                width: 4,
                height: 4,
                bytes_per_texel: 4,
            },
            role: TextureRole::WorldMaterial,
            cooked: None,
        }
    }

    #[test]
    fn a_departure_retains_the_shared_identities_and_releases_only_its_own() {
        // Two lots, two surfaces each: the STRUCTURE swatch shared by
        // both lots; lot 0's and lot 1's UNIQUE faces.
        let shared = swatch(7);
        let textures = vec![
            shared.clone(), // lot 0 structure
            swatch(11),     // lot 0 unique
            shared.clone(), // lot 1 structure (the SAME identity)
            swatch(23),     // lot 1 unique
        ];
        let split = departure_retention(&textures, 2, &[1]);
        // The row stays resident: the shared identity and lot 0's
        // unique face remain; only lot 1's exclusive face leaves.
        assert_eq!(split.retained.len(), 2);
        assert_eq!(split.evicted.len(), 1);
        assert_eq!(split.evicted[0], texture_identity_for_asset(&textures[3]));
        assert!(
            split
                .retained
                .contains(&texture_identity_for_asset(&shared))
        );
        assert!(
            split
                .retained
                .contains(&texture_identity_for_asset(&textures[1]))
        );
    }

    #[test]
    fn the_split_is_deterministic_and_order_stable() {
        let textures = vec![swatch(7), swatch(11), swatch(7), swatch(23)];
        let first = departure_retention(&textures, 2, &[1]);
        let second = departure_retention(&textures, 2, &[1]);
        assert_eq!(first, second);
        // An empty exclusion retains everything unique and evicts
        // nothing (three identities: the shared swatch + two uniques).
        let whole = departure_retention(&textures, 2, &[]);
        assert_eq!(whole.retained.len(), 3);
        assert!(whole.evicted.is_empty());
        // An empty composition is the empty split (total, no panic).
        let empty = departure_retention(&[], 2, &[0]);
        assert!(empty.retained.is_empty() && empty.evicted.is_empty());
    }

    #[test]
    fn a_shared_identity_survives_when_every_but_one_user_departs() {
        // The shared identity's LAST retained user keeps it resident;
        // depart that lot too and the identity leaves with it.
        let shared = swatch(7);
        let textures = vec![shared.clone(), swatch(11), shared.clone(), swatch(23)];
        let one_left = departure_retention(&textures, 2, &[1, 0]);
        assert!(one_left.retained.is_empty());
        // Every identity leaves with its last user: the shared one and
        // both uniques.
        assert_eq!(one_left.evicted.len(), 3);
    }
}

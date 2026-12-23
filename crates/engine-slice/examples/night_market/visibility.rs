//! Cold authoring and retained culling checks use both actual market cameras.
use crate::{Look, SIZE, camera, rain};
use engine_renderer::{
    SceneProgram,
    planar::mirrored_view_projection,
    scene_culling::{FrustumPlanes, PlanBuffers, plan_visible_ranges, vertex_invocation_count},
};
use std::num::NonZeroU32;

fn packed() -> SceneProgram {
    Look::parse(&[
        "--marquee".into(),
        "--indexed".into(),
        "--compact-road".into(),
        "--rain".into(),
    ])
    .unwrap()
    .0
    .fixture()
}

#[test]
fn partitions_cover_original_fetches_and_refuse_damaged_indices_atomically() {
    let mut scene = packed();
    for limit in [256, 513, u32::MAX] {
        scene
            .partition_indexed_draws(NonZeroU32::new(limit).unwrap())
            .unwrap();
        scene.validate().unwrap();
        let geometry = scene.indexed.as_ref().unwrap();
        let mut at = 0;
        for group in &geometry.groups {
            assert_eq!(group.range.start, at);
            assert!(!group.range.is_empty());
            assert!((group.range.end - at) / 3 <= limit);
            assert!(
                geometry
                    .draws
                    .iter()
                    .any(|span| span.start <= at && span.end >= group.range.end)
            );
            for i in group.range.clone() {
                let vertex = scene.mesh.vertices[geometry.stream.index(i) as usize];
                for axis in 0..3 {
                    assert!(
                        (group.bounds.min[axis]..=group.bounds.max[axis])
                            .contains(&vertex.pos[axis])
                    );
                }
            }
            at = group.range.end;
        }
        assert_eq!(at, geometry.stream.len());
    }
    let prior = scene.indexed.as_ref().unwrap().groups.clone();
    let engine_renderer::IndexStream::U32(indices) = &mut scene.indexed.as_mut().unwrap().stream
    else {
        panic!("expected wide indices")
    };
    indices[0] = u32::MAX;
    assert!(scene.partition_indexed_draws(NonZeroU32::MIN).is_err());
    assert_eq!(scene.indexed.as_ref().unwrap().groups, prior);
    let mut flat = crate::market::program(false);
    assert!(flat.partition_indexed_draws(NonZeroU32::MIN).is_err());
    assert!(flat.indexed.is_none());
}

#[test]
fn retained_plans_measure_both_views_and_coalesce_the_visible_spans() {
    let mut scene = packed();
    let plane = scene.ground.as_ref().unwrap().receiver_plane_y;
    for limit in [64, 256, 1024] {
        scene
            .partition_indexed_draws(NonZeroU32::new(limit).unwrap())
            .unwrap();
        let geometry = scene.indexed.as_ref().unwrap();
        let views = [
            rain::ARRIVAL,
            rain::CROSSING,
            rain::COMMUTE,
            rain::ARCADE,
            rain::cinema::PREMIERE,
            rain::cinema::MATINEE,
            rain::counter::HACHI,
            rain::counter::MISO,
        ];
        let mut scratch = PlanBuffers::default();
        let mut sweep = || {
            let mut elements = [0u64; 2];
            let mut draws = [0usize; 2];
            for view in views {
                let vp = camera(SIZE, view).view_proj;
                for (i, matrix) in [vp, mirrored_view_projection(&vp, plane)]
                    .into_iter()
                    .enumerate()
                {
                    let frustum = FrustumPlanes::from_view_proj(&matrix);
                    let visible = plan_visible_ranges(
                        &mut scratch,
                        &geometry.groups,
                        &geometry.draws,
                        &frustum,
                    );
                    let submitted = vertex_invocation_count(visible.merged);
                    let lit: u64 = visible
                        .lit
                        .iter()
                        .map(|(_, s)| u64::from(s.end - s.start))
                        .sum();
                    assert_eq!(lit, submitted);
                    assert!(visible.merged.windows(2).all(|w| w[0].end < w[1].start));
                    elements[i] += submitted;
                    draws[i] += visible.lit.len();
                }
            }
            (elements, draws)
        };
        let (elements, draws) = sweep();
        let (events, _, _) =
            crate::test_allocations::measure(4, || assert_eq!(sweep(), (elements, draws)));
        assert_eq!(events, 0);
        let total = u64::from(geometry.stream.len()) * views.len() as u64;
        assert!(elements.iter().all(|&n| n > 0 && n < total));
        println!(
            "limit={limit} groups={} total_per_view_set={total} kept={elements:?} material_ranges={draws:?}",
            geometry.groups.len()
        );
    }
}

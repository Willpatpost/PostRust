//! Exercise the renderer packing boundary against the actual market scenes.
use super::{market, rain};
use engine_renderer::{IndexStream, LitVertex, SceneProgram};

fn bits(v: &LitVertex) -> [u32; 8] {
    let [x, y, z] = v.pos;
    let [a, b, c] = v.normal;
    [x, y, z, a, b, c, v.uv[0], v.uv[1]].map(f32::to_bits)
}

fn prove(mut scene: SceneProgram) -> SceneProgram {
    let flat = scene.mesh.clone();
    scene.admit().unwrap();
    assert!(scene.pack_quad_runs().unwrap());
    scene.admit().unwrap();
    let live = scene.indexed.as_ref().unwrap();
    assert_eq!(live.draws, flat.draws);
    assert_eq!(live.stream.len() as usize, flat.vertices.len());
    assert!(
        size_of_val(scene.mesh.vertices.as_slice()) as u64 + live.stream.byte_len()
            < size_of_val(flat.vertices.as_slice()) as u64
    );
    for (range, span) in live.draws.iter().zip(&scene.mesh.draws) {
        for i in range.clone() {
            let j = live.stream.index(i);
            assert!(span.contains(&j));
            assert_eq!(
                bits(&flat.vertices[i as usize]),
                bits(&scene.mesh.vertices[j as usize])
            );
        }
    }
    assert!(!scene.pack_quad_runs().unwrap());
    scene
}

#[test]
fn both_streets_expand_exactly_including_reflection_and_receiver_ranges() {
    prove(market::program(false));
    for shops in [false, true] {
        let scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        let plan = scene.ground.clone().unwrap();
        let packed = prove(scene);
        assert_eq!(packed.ground.as_ref().unwrap(), &plan);
    }
}

fn row(count: usize) -> SceneProgram {
    let mut s = market::program(false);
    s.ground = None;
    s.materials.truncate(1);
    let quad = s.mesh.vertices[..6].to_vec();
    s.mesh.vertices = quad.repeat(count);
    s.mesh.draws = std::iter::once(0..s.mesh.vertices.len() as u32).collect();
    s
}

#[test]
fn width_tracks_packed_count_and_never_truncates_an_index() {
    let narrow = prove(row(16384));
    let wide = prove(row(16385));
    assert_eq!(narrow.mesh.vertices.len(), 65536);
    assert_eq!(wide.mesh.vertices.len(), 65540);
    assert!(matches!(
        narrow.indexed.unwrap().stream,
        IndexStream::U16(_)
    ));
    assert!(matches!(wide.indexed.unwrap().stream, IndexStream::U32(_)));
}

#[test]
fn skip_split_pairs_and_empty_draws_preserve_seams_and_refuse_bad_ranges() {
    let mut s = row(10);
    s.materials.resize(3, s.materials[0].clone());
    s.mesh.draws = vec![0..3, 3..3, 3..60];
    s.mesh.vertices[9].normal[0] = -0.0;
    s.mesh.vertices[6].normal[0] = 0.0;
    s.mesh.vertices[16].uv[0] += 0.01;
    let packed = prove(s);
    assert_eq!(packed.mesh.draws, vec![0..3, 3..3, 3..46]);
    let mut single = row(1);
    single.mesh.vertices[3].uv[0] += 0.01;
    assert!(!single.pack_quad_runs().unwrap());
    assert!(single.indexed.is_none());
    single.mesh.draws[0].end = 9;
    assert!(single.pack_quad_runs().is_err());
    assert!(single.indexed.is_none());
    assert_eq!(single.mesh.vertices.len(), 6);
}

#[test]
fn validation_scratch_depends_on_draws_and_rejects_the_same_bad_input() {
    use crate::test_allocations::{measure, measure_peak};
    let mut scenes = [row(1), row(16384), row(16385)];
    let mut baseline = None;
    for scene in &mut scenes {
        assert!(scene.pack_quad_runs().unwrap());
        let (_, peak) = measure_peak(|| scene.validate().unwrap());
        let (events, bytes, _) = measure(1, || scene.validate().unwrap());
        println!(
            "vertices={} events={events} allocated={bytes} peak={peak}",
            scene.mesh.vertices.len()
        );
        let cost = (events, bytes, peak);
        assert_eq!(
            *baseline.get_or_insert(cost),
            cost,
            "no index payload copies"
        );
        let original = scene.admit().unwrap();
        let indices = &mut scene.indexed.as_mut().unwrap().stream;
        match indices {
            IndexStream::U16(v) => v.pop().map(u32::from),
            IndexStream::U32(v) => v.pop(),
        }
        .unwrap();
        let error = scene.validate().unwrap_err().to_string();
        assert_eq!(error, scene.admit().unwrap_err().to_string());
        assert_eq!(
            original.draw_stream_len(),
            scene.indexed.as_ref().unwrap().stream.len() + 1
        );
    }
    let mut scene = rain::dress(
        market::program(true),
        rain::Road::Compact,
        Some(rain::counter::Kit::embedded()),
    );
    assert!(scene.pack_quad_runs().unwrap());
    let (_, peak) = measure_peak(|| scene.validate().unwrap());
    let (events, _, _) = measure(1, || scene.validate().unwrap());
    assert_eq!(
        events,
        baseline.unwrap().0,
        "no per-reflection diagnostic allocations"
    );
    let (snapshot, owned) = measure_peak(|| scene.admit().unwrap());
    println!("shops validation_peak={peak} owned_peak={owned}");
    assert!(peak < scene.indexed.as_ref().unwrap().stream.byte_len() as i64);
    assert!(
        owned
            >= scene
                .textures
                .iter()
                .map(|t| t.bytes.len() as i64)
                .sum::<i64>()
    );
    scene.textures[0].bytes.pop();
    assert_eq!(
        scene.validate().unwrap_err().to_string(),
        scene.admit().unwrap_err().to_string()
    );
    assert_eq!(
        snapshot.textures[0].bytes.len(),
        scene.textures[0].bytes.len() + 1
    );
}

/// Excludes source construction and cloning from both timers. The general
/// indexer only builds buffers, the pair path also updates the draw tables.
#[test]
#[ignore = "release measurement, run alone with --nocapture"]
fn measure_geometry_build() {
    use std::{hint::black_box, time::Instant};
    for shops in [false, true] {
        let scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        let mut pair = Vec::new();
        let mut general = Vec::new();
        for trial in 0..105 {
            for packed in [trial % 2 == 0, trial % 2 != 0] {
                let mut input = scene.clone();
                let start = Instant::now();
                let (elapsed, vertices, stream) = if packed {
                    assert!(black_box(&mut input).pack_quad_runs().unwrap());
                    (
                        start.elapsed(),
                        input.mesh.vertices,
                        input.indexed.unwrap().stream,
                    )
                } else {
                    let (vertices, stream) = engine_renderer::lit_mesh::indexed_from_flat(
                        black_box(&input.mesh.vertices),
                    );
                    (start.elapsed(), vertices, stream)
                };
                if trial == 0 {
                    assert!(
                        stream
                            .expand_against(&vertices, 0..stream.len())
                            .iter()
                            .map(bits)
                            .eq(scene.mesh.vertices.iter().map(bits))
                    );
                    println!(
                        "shops={shops} pairs={packed} buffer_bytes={}",
                        size_of_val(vertices.as_slice()) as u64 + stream.byte_len()
                    );
                }
                if trial >= 5 {
                    let timings = if packed { &mut pair } else { &mut general };
                    timings.push(elapsed.as_micros());
                }
            }
        }
        for (name, mut samples) in [("pairs", pair), ("general", general)] {
            samples.sort_unstable();
            println!(
                "shops={shops} {name} p50_us={} p99_us={}",
                samples[49], samples[98]
            );
        }
    }
}

#[test]
#[ignore = "release measurement, run alone with --nocapture"]
fn measure_scene_validation() {
    use crate::test_allocations::measure_peak;
    for shops in [false, true] {
        let mut scene = rain::dress(
            market::program(shops),
            rain::Road::Compact,
            shops.then(rain::counter::Kit::embedded),
        );
        assert!(scene.pack_quad_runs().unwrap());
        let validate = || std::hint::black_box(&scene).validate().unwrap();
        let (_, peak) = measure_peak(validate);
        let mut samples = Vec::with_capacity(100);
        for i in 0..105 {
            let start = std::time::Instant::now();
            validate();
            if i >= 5 {
                samples.push(start.elapsed().as_micros());
            }
        }
        samples.sort_unstable();
        println!(
            "shops={shops} validation peak={peak} p50_us={} p99_us={}",
            samples[49], samples[98]
        );
    }
}

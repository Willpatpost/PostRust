//! Test-only geometry representation, containment, and scaling oracles.
//!
//! The decoded-input oracles are independent of the production indexer. All
//! expansion comparisons use vertex bits, so signed zero, normal splits, and
//! UV seams cannot disappear behind `PartialEq`. Timing never includes decoded
//! input creation; lifecycle peaks include decode, conversion, admission, and
//! teardown. No representation is promoted by this file.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::time::Instant;

use engine_renderer::lit_scene::Material;
use engine_renderer::resource_growth::{attach_staging_total, reserve_capacity_for_attach};
use engine_renderer::scene_culling::{
    FrustumPlanes, PlanBuffers, aabb_intersects_frustum, plan_visible_ranges,
};
use engine_renderer::textures::{TextureRole, plan_texture_upload};
use engine_renderer::{
    GroundPlan, IndexStream, IndexedGeometry, LitVertex, PrimitiveGroup, SceneBounds, SceneMesh,
    SceneProgram, TextureAsset, TextureExtent,
};

#[derive(Clone, Copy, Default)]
struct AllocationWindow {
    enabled: bool,
    live: i64,
    peak: i64,
    events: u64,
    bytes: u64,
}

thread_local! {
    static WINDOW: Cell<AllocationWindow> = const { Cell::new(AllocationWindow {
        enabled: false,
        live: 0,
        peak: 0,
        events: 0,
        bytes: 0,
    }) };
}

fn charge(size: usize) {
    WINDOW.with(|window| {
        let mut state = window.get();
        if state.enabled {
            state.events += 1;
            state.bytes += size as u64;
            state.live += size as i64;
            state.peak = state.peak.max(state.live);
            window.set(state);
        }
    });
}

fn discharge(size: usize) {
    WINDOW.with(|window| {
        let mut state = window.get();
        if state.enabled {
            state.live -= size as i64;
            window.set(state);
        }
    });
}

struct CountingAllocator;

// SAFETY: every operation forwards its original arguments to `System`; the
// counter-state updates use only const-initialized thread-local `Cell`s and
// cannot allocate or reenter the allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    // SAFETY: forwarded unchanged to the system allocator.
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.alloc(layout) }
    }

    // SAFETY: forwarded unchanged to the system allocator.
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.alloc_zeroed(layout) }
    }

    // SAFETY: forwarded unchanged to the system allocator. Charging the new
    // block before discharging the old one conservatively includes a moving
    // realloc's old+new overlap in the peak.
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        charge(new_size);
        discharge(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    // SAFETY: forwarded unchanged to the system allocator.
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        discharge(layout.size());
        // SAFETY: forwarded unchanged to the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

struct WindowGuard;

impl Drop for WindowGuard {
    fn drop(&mut self) {
        WINDOW.with(|window| {
            let mut state = window.get();
            state.enabled = false;
            window.set(state);
        });
    }
}

struct Measured<T> {
    value: T,
    peak: i64,
    events: u64,
    bytes: u64,
    live_end: i64,
}

/// One non-nested, current-thread allocation window. A panic still closes the
/// window through `WindowGuard`; failing reallocs are outside these fixtures.
fn measure<T>(probe: impl FnOnce() -> T) -> Measured<T> {
    WINDOW.with(|window| {
        window.set(AllocationWindow {
            enabled: true,
            ..AllocationWindow::default()
        });
    });
    let guard = WindowGuard;
    let value = probe();
    let state = WINDOW.with(Cell::get);
    drop(guard);
    Measured {
        value,
        peak: state.peak,
        events: state.events,
        bytes: state.bytes,
        live_end: state.live,
    }
}

fn bits(vertex: &LitVertex) -> [u32; 8] {
    let [x, y, z] = vertex.pos;
    let [a, b, c] = vertex.normal;
    [x, y, z, a, b, c, vertex.uv[0], vertex.uv[1]].map(f32::to_bits)
}

fn assert_same_vertex(actual: &LitVertex, expected: &LitVertex, position: u32) {
    assert_eq!(
        bits(actual),
        bits(expected),
        "vertex bits differ at stream position {position}: {actual:?} vs {expected:?}"
    );
}

fn assert_expanded(program: &SceneProgram, expected: &[LitVertex]) {
    match &program.indexed {
        None => {
            assert_eq!(program.mesh.vertices.len(), expected.len());
            for (position, (actual, expected)) in
                program.mesh.vertices.iter().zip(expected).enumerate()
            {
                assert_same_vertex(actual, expected, position as u32);
            }
        }
        Some(indexed) => {
            assert_eq!(indexed.stream.len() as usize, expected.len());
            for position in 0..indexed.stream.len() {
                let actual = &program.mesh.vertices[indexed.stream.index(position) as usize];
                assert_same_vertex(actual, &expected[position as usize], position);
            }
        }
    }
}

fn material() -> Material {
    Material {
        texture: 0,
        specular: [0.0; 3],
        shininess: 4,
    }
}

fn texture() -> TextureAsset {
    TextureAsset {
        bytes: vec![0x5a; 4],
        extent: TextureExtent {
            width: 1,
            height: 1,
            bytes_per_texel: 4,
        },
        role: TextureRole::PixelArt,
        cooked: None,
    }
}

fn bounds_of(vertices: impl IntoIterator<Item = LitVertex>) -> SceneBounds {
    let mut vertices = vertices.into_iter();
    let Some(first) = vertices.next() else {
        return SceneBounds {
            min: [0.0; 3],
            max: [0.0; 3],
        };
    };
    let mut bounds = SceneBounds {
        min: first.pos,
        max: first.pos,
    };
    for vertex in vertices {
        for axis in 0..3 {
            if vertex.pos[axis] < bounds.min[axis] {
                bounds.min[axis] = vertex.pos[axis];
            }
            if vertex.pos[axis] > bounds.max[axis] {
                bounds.max[axis] = vertex.pos[axis];
            }
        }
    }
    bounds
}

fn flat_program(
    vertices: Vec<LitVertex>,
    draws: Vec<Range<u32>>,
    materials: usize,
) -> SceneProgram {
    let bounds = bounds_of(vertices.iter().copied());
    SceneProgram {
        mesh: SceneMesh { vertices, draws },
        indexed: None,
        materials: (0..materials).map(|_| material()).collect(),
        textures: vec![texture()],
        bounds,
        ground: None,
    }
}

#[derive(Clone)]
struct Fixture {
    quads: Vec<[LitVertex; 4]>,
    tail: Vec<LitVertex>,
}

impl Fixture {
    fn grid(x: usize, y: usize, tail: bool) -> Self {
        let vertex = |x: usize, z: usize| LitVertex {
            pos: [x as f32, 0.0, z as f32],
            normal: [if (x + z).is_multiple_of(2) { -0.0 } else { 0.0 }, 1.0, 0.0],
            uv: [x as f32 / 4.0, z as f32 / 4.0],
        };
        let mut quads = Vec::with_capacity(x * y);
        for z in 0..y {
            for x in 0..x {
                quads.push([
                    vertex(x, z),
                    vertex(x + 1, z),
                    vertex(x + 1, z + 1),
                    vertex(x, z + 1),
                ]);
            }
        }
        let tail = tail.then(|| {
            vec![
                LitVertex {
                    pos: [-0.0, 2.0, 0.0],
                    normal: [0.0, -0.0, 1.0],
                    uv: [-0.0, 0.25],
                },
                LitVertex {
                    pos: [1.0, 2.0, 0.0],
                    normal: [0.0, -0.0, 1.0],
                    uv: [0.25, 0.25],
                },
                LitVertex {
                    pos: [0.0, 3.0, 0.0],
                    normal: [0.0, -0.0, 1.0],
                    uv: [0.0, 0.5],
                },
            ]
        });
        Self {
            quads,
            tail: tail.unwrap_or_default(),
        }
    }

    fn independent(quads: usize, tail: bool) -> Self {
        let vertex = |x: usize, y: usize| LitVertex {
            pos: [x as f32, y as f32, 0.0],
            normal: [if (x + y).is_multiple_of(2) { -0.0 } else { 0.0 }, 0.0, 1.0],
            uv: [x as f32 / 4.0, y as f32 / 4.0],
        };
        let mut corners = Vec::with_capacity(quads);
        for quad in 0..quads {
            let x = quad * 2;
            corners.push([
                vertex(x, 0),
                vertex(x + 1, 0),
                vertex(x + 1, 1),
                vertex(x, 1),
            ]);
        }
        let shared = Self::grid(0, 0, tail);
        Self {
            quads: corners,
            tail: shared.tail,
        }
    }

    fn flat_vertices(&self) -> Vec<LitVertex> {
        let mut vertices = Vec::with_capacity(self.quads.len() * 6 + self.tail.len());
        for quad in &self.quads {
            for index in [0, 1, 2, 0, 2, 3] {
                vertices.push(quad[index]);
            }
        }
        vertices.extend(self.tail.iter().copied());
        vertices
    }

    fn unique_count(&self) -> usize {
        let mut seen = std::collections::BTreeSet::new();
        for vertex in self.flat_vertices() {
            seen.insert(bits(&vertex));
        }
        seen.len()
    }
}

#[derive(Clone, Copy)]
enum Representation {
    Flat,
    Global,
    Pairs,
    Direct,
}

impl Representation {
    const ALL: [Self; 4] = [Self::Flat, Self::Global, Self::Pairs, Self::Direct];

    fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Global => "global",
            Self::Pairs => "pairs",
            Self::Direct => "direct",
        }
    }
}

enum Decoded {
    Flat(SceneProgram),
    Imported(Imported),
}

struct Imported {
    vertices: Vec<LitVertex>,
    stream: IndexStream,
    draws: Vec<Range<u32>>,
    materials: Vec<Material>,
    textures: Vec<TextureAsset>,
    bounds: SceneBounds,
    ground: Option<GroundPlan>,
}

enum IndexBuilder {
    Narrow(Vec<u16>),
    Wide(Vec<u32>),
}

impl IndexBuilder {
    fn push(&mut self, index: u32) {
        match self {
            Self::Narrow(indices) => indices.push(index.try_into().expect("narrow import domain")),
            Self::Wide(indices) => indices.push(index),
        }
    }

    fn finish(self) -> IndexStream {
        match self {
            Self::Narrow(indices) => IndexStream::U16(indices),
            Self::Wide(indices) => IndexStream::U32(indices),
        }
    }
}

/// Independent imported-stream decoder: first-use order comes from a sorted
/// bit-key map, not the production `HashMap` indexer. It never materializes
/// the six-vertex flat expansion.
fn decode_imported(fixture: &Fixture, wide: bool) -> Imported {
    let mut vertices = Vec::new();
    let mut lookup = BTreeMap::<[u32; 8], u32>::new();
    let mut indices = if wide {
        IndexBuilder::Wide(Vec::new())
    } else {
        IndexBuilder::Narrow(Vec::new())
    };
    let mut push = |vertex: LitVertex, vertices: &mut Vec<LitVertex>| {
        let key = bits(&vertex);
        let index = if let Some(&index) = lookup.get(&key) {
            index
        } else {
            let index = vertices.len() as u32;
            vertices.push(vertex);
            lookup.insert(key, index);
            index
        };
        indices.push(index);
    };
    for quad in &fixture.quads {
        for index in [0, 1, 2, 0, 2, 3] {
            push(quad[index], &mut vertices);
        }
    }
    for &vertex in &fixture.tail {
        push(vertex, &mut vertices);
    }
    let stream = indices.finish();
    let stream_len = stream.len();
    let bounds = bounds_of(vertices.iter().copied());
    Imported {
        vertices,
        stream,
        draws: std::iter::once(0..stream_len).collect::<Vec<_>>(),
        materials: vec![material()],
        textures: vec![texture()],
        bounds,
        ground: None,
    }
}

fn decode(representation: Representation, fixture: &Fixture) -> Decoded {
    match representation {
        Representation::Direct => {
            Decoded::Imported(decode_imported(fixture, fixture.unique_count() > 65_536))
        }
        _ => {
            let vertices = fixture.flat_vertices();
            let end = vertices.len() as u32;
            Decoded::Flat(flat_program(
                vertices,
                std::iter::once(0..end).collect::<Vec<_>>(),
                1,
            ))
        }
    }
}

fn vertex_spans_and_bounds(
    vertices: &[LitVertex],
    stream: &IndexStream,
    draws: &[Range<u32>],
) -> (Vec<Range<u32>>, Vec<Option<SceneBounds>>) {
    let mut spans = vec![0..0; draws.len()];
    let mut bounds = vec![None; draws.len()];
    for (material, draw) in draws.iter().enumerate() {
        let mut local_bounds: Option<SceneBounds> = None;
        for position in draw.clone() {
            let index = stream.index(position);
            let vertex = vertices[index as usize];
            let local = local_bounds.get_or_insert(SceneBounds {
                min: vertex.pos,
                max: vertex.pos,
            });
            for axis in 0..3 {
                if vertex.pos[axis] < local.min[axis] {
                    local.min[axis] = vertex.pos[axis];
                }
                if vertex.pos[axis] > local.max[axis] {
                    local.max[axis] = vertex.pos[axis];
                }
            }
            let span = &mut spans[material];
            if span.start == span.end {
                *span = index..index + 1;
            } else {
                span.start = span.start.min(index);
                span.end = span.end.max(index + 1);
            }
        }
        bounds[material] = local_bounds;
    }
    (spans, bounds)
}

/// Direct placement consumes the imported vertex/index buffers as-is. Only
/// renderer metadata is derived; there is no expansion or second indexer.
fn direct_program(imported: Imported) -> SceneProgram {
    let Imported {
        vertices,
        stream,
        draws,
        materials,
        textures,
        bounds,
        ground,
    } = imported;
    let (spans, primitive_bounds) = vertex_spans_and_bounds(&vertices, &stream, &draws);
    SceneProgram {
        mesh: SceneMesh {
            vertices,
            draws: spans,
        },
        indexed: Some(IndexedGeometry {
            stream,
            draws,
            primitive_bounds,
            groups: Vec::new(),
        }),
        materials,
        textures,
        bounds,
        ground,
    }
}

/// Global conversion uses the production exact-equality indexer, then derives
/// the same metadata through the independent walk above.
fn global_program(flat: SceneProgram) -> SceneProgram {
    let (vertices, stream) = engine_renderer::lit_mesh::indexed_from_flat(&flat.mesh.vertices);
    let draws = flat.mesh.draws.clone();
    let (spans, primitive_bounds) = vertex_spans_and_bounds(&vertices, &stream, &draws);
    SceneProgram {
        mesh: SceneMesh {
            vertices,
            draws: spans,
        },
        indexed: Some(IndexedGeometry {
            stream,
            draws,
            primitive_bounds,
            groups: Vec::new(),
        }),
        materials: flat.materials,
        textures: flat.textures,
        bounds: flat.bounds,
        ground: flat.ground,
    }
}

fn convert(representation: Representation, decoded: Decoded) -> SceneProgram {
    match (representation, decoded) {
        (Representation::Flat, Decoded::Flat(flat)) => flat,
        (Representation::Global, Decoded::Flat(flat)) => global_program(flat),
        (Representation::Pairs, Decoded::Flat(mut flat)) => {
            flat.pack_quad_runs().expect("valid flat draws");
            flat
        }
        (Representation::Direct, Decoded::Imported(imported)) => direct_program(imported),
        _ => panic!("representation and decoded input disagree"),
    }
}

fn vec_capacity<T>(_values: &[T], capacity: usize) -> u64 {
    capacity as u64 * size_of::<T>() as u64
}

fn stream_capacity(stream: &IndexStream) -> u64 {
    match stream {
        IndexStream::U16(indices) => vec_capacity(indices, indices.capacity()),
        IndexStream::U32(indices) => vec_capacity(indices, indices.capacity()),
    }
}

fn texture_capacity(textures: &[TextureAsset], capacity: usize) -> u64 {
    vec_capacity(textures, capacity)
        + textures
            .iter()
            .map(|asset| {
                asset.bytes.capacity() as u64
                    + asset.cooked.as_ref().map_or(0, |chain| {
                        vec_capacity(chain, chain.capacity())
                            + chain
                                .iter()
                                .map(|level| level.texels.capacity() as u64)
                                .sum::<u64>()
                    })
            })
            .sum::<u64>()
}

fn ground_capacity(ground: &Option<GroundPlan>) -> u64 {
    ground.as_ref().map_or(0, |ground| {
        vec_capacity(&ground.reflected, ground.reflected.capacity())
    })
}

fn program_capacity(program: &SceneProgram) -> u64 {
    let mut bytes = vec_capacity(&program.mesh.vertices, program.mesh.vertices.capacity())
        + vec_capacity(&program.mesh.draws, program.mesh.draws.capacity())
        + vec_capacity(&program.materials, program.materials.capacity())
        + texture_capacity(&program.textures, program.textures.capacity())
        + ground_capacity(&program.ground);
    if let Some(indexed) = &program.indexed {
        bytes += stream_capacity(&indexed.stream)
            + vec_capacity(&indexed.draws, indexed.draws.capacity())
            + vec_capacity(
                &indexed.primitive_bounds,
                indexed.primitive_bounds.capacity(),
            )
            + vec_capacity(&indexed.groups, indexed.groups.capacity());
    }
    bytes
}

fn decoded_capacity(decoded: &Decoded) -> u64 {
    match decoded {
        Decoded::Flat(program) => program_capacity(program),
        Decoded::Imported(imported) => {
            vec_capacity(&imported.vertices, imported.vertices.capacity())
                + stream_capacity(&imported.stream)
                + vec_capacity(&imported.draws, imported.draws.capacity())
                + vec_capacity(&imported.materials, imported.materials.capacity())
                + texture_capacity(&imported.textures, imported.textures.capacity())
                + ground_capacity(&imported.ground)
        }
    }
}

fn geometry_device_bytes(program: &SceneProgram) -> u64 {
    program.mesh.vertices.len() as u64 * size_of::<LitVertex>() as u64
        + program
            .indexed
            .as_ref()
            .map_or(0, |indexed| indexed.stream.byte_len())
}

/// The fixture's textures are all single-level and uncooked, so this is the
/// exact public `resident_device_bytes` sum without requesting an owned
/// snapshot inside the borrowed-validation peak window.
fn total_device_bytes(program: &SceneProgram) -> u64 {
    geometry_device_bytes(program)
        + program
            .textures
            .iter()
            .map(|asset| {
                let plan =
                    plan_texture_upload(asset.role, (asset.extent.width, asset.extent.height));
                assert_eq!(plan.mip_levels, 1);
                assert!(asset.cooked.is_none());
                asset.bytes.len() as u64
            })
            .sum::<u64>()
        + program.materials.len() as u64 * size_of::<[f32; 4]>() as u64
}

#[derive(Debug)]
struct Metrics {
    source_capacity: u64,
    retained_capacity: u64,
    admitted_capacity: u64,
    validate_peak: i64,
    owned_admit_peak: i64,
    validate_events: u64,
    owned_admit_events: u64,
    validate_allocated_bytes: u64,
    owned_admit_allocated_bytes: u64,
    triangles: u32,
    index_width: u64,
    geometry_device: u64,
    total_device: u64,
    staging_demand: u64,
    staging_capacity: u64,
}

fn admitted_capacity(program: &SceneProgram) -> (u64, u64) {
    let admitted = program.admit().expect("fixture admits");
    let mut bytes = vec_capacity(&admitted.primitives, admitted.primitives.capacity())
        + vec_capacity(&admitted.groups, admitted.groups.capacity())
        + vec_capacity(&admitted.materials, admitted.materials.capacity())
        + texture_capacity(&admitted.textures, admitted.textures.capacity())
        + ground_capacity(&admitted.ground);
    if let Some(stream) = &admitted.indices {
        bytes += stream_capacity(stream);
    }
    (bytes, admitted.resident_device_bytes())
}

fn measure_lifecycle(representation: Representation, fixture: &Fixture) -> Metrics {
    let expected = fixture.flat_vertices();
    let borrowed = measure(|| {
        let decoded = decode(representation, fixture);
        let source_capacity = decoded_capacity(&decoded);
        let program = convert(representation, decoded);
        assert_expanded(&program, &expected);
        let retained_capacity = program_capacity(&program);
        let geometry_device = geometry_device_bytes(&program);
        let total_device = total_device_bytes(&program);
        let staging_demand = attach_staging_total(geometry_device, &[]);
        let staging_capacity = reserve_capacity_for_attach(staging_demand);
        let triangles = program.indexed.as_ref().map_or_else(
            || program.mesh.vertices.len() as u32 / 3,
            |indexed| indexed.stream.len() / 3,
        );
        let index_width = program
            .indexed
            .as_ref()
            .map_or(0, |indexed| indexed.stream.width_bytes());
        program.validate().expect("borrowed admission");
        (
            source_capacity,
            retained_capacity,
            geometry_device,
            total_device,
            staging_demand,
            staging_capacity,
            triangles,
            index_width,
        )
    });
    assert_eq!(
        borrowed.live_end, 0,
        "borrowed teardown retains no window bytes"
    );
    let (
        source_capacity,
        retained_capacity,
        geometry_device,
        total_device,
        staging_demand,
        staging_capacity,
        triangles,
        index_width,
    ) = borrowed.value;

    let owned = measure(|| {
        let decoded = decode(representation, fixture);
        let program = convert(representation, decoded);
        assert_expanded(&program, &expected);
        let (capacity, device) = admitted_capacity(&program);
        assert_eq!(device, total_device_bytes(&program));
        capacity
    });
    assert_eq!(owned.live_end, 0, "owned teardown retains no window bytes");
    Metrics {
        source_capacity,
        retained_capacity,
        admitted_capacity: owned.value,
        validate_peak: borrowed.peak,
        owned_admit_peak: owned.peak,
        validate_events: borrowed.events,
        owned_admit_events: owned.events,
        validate_allocated_bytes: borrowed.bytes,
        owned_admit_allocated_bytes: owned.bytes,
        triangles,
        index_width,
        geometry_device,
        total_device,
        staging_demand,
        staging_capacity,
    }
}

fn print_metrics(fixture_name: &str, representation: Representation, metrics: &Metrics) {
    println!(
        "GEOMETRY_METRIC fixture={fixture_name} representation={} triangles={} index_width={} source_capacity={} retained_capacity={} admitted_capacity={} validate_peak={} owned_admit_peak={} validate_events={} owned_admit_events={} validate_allocated_bytes={} owned_admit_allocated_bytes={} geometry_device={} total_device={} staging_demand={} staging_capacity={}",
        representation.name(),
        metrics.triangles,
        metrics.index_width,
        metrics.source_capacity,
        metrics.retained_capacity,
        metrics.admitted_capacity,
        metrics.validate_peak,
        metrics.owned_admit_peak,
        metrics.validate_events,
        metrics.owned_admit_events,
        metrics.validate_allocated_bytes,
        metrics.owned_admit_allocated_bytes,
        metrics.geometry_device,
        metrics.total_device,
        metrics.staging_demand,
        metrics.staging_capacity,
    );
}

#[test]
fn representations_expand_byte_identically_and_report_lifecycle_costs() {
    for (name, fixture) in [
        ("grid", Fixture::grid(4, 3, false)),
        ("odd-triangle-tail", Fixture::grid(3, 2, true)),
        ("no-benefit", Fixture::grid(0, 0, true)),
        ("u16-boundary", Fixture::independent(16_384, false)),
        ("u32-boundary", Fixture::independent(16_385, false)),
    ] {
        for representation in Representation::ALL {
            let metrics = measure_lifecycle(representation, &fixture);
            assert_eq!(
                metrics.triangles as usize,
                fixture.flat_vertices().len() / 3
            );
            print_metrics(name, representation, &metrics);
            if name == "no-benefit" && matches!(representation, Representation::Pairs) {
                assert_eq!(metrics.index_width, 0, "pair packing declines a net loss");
                assert_eq!(metrics.geometry_device, metrics.total_device - 4 - 16);
            }
            if name == "u16-boundary" {
                assert_eq!(fixture.unique_count(), 65_536);
                if !matches!(representation, Representation::Flat) {
                    assert_eq!(metrics.index_width, 2);
                }
            }
            if name == "u32-boundary" {
                assert_eq!(fixture.unique_count(), 65_540);
                if !matches!(representation, Representation::Flat) {
                    assert_eq!(metrics.index_width, 4);
                }
            }
        }
    }
}

#[test]
fn first_use_signed_zero_normals_and_uv_seams_survive() {
    let fixture = Fixture::grid(2, 2, true);
    let expected = fixture.flat_vertices();
    let mut first_use = Vec::<LitVertex>::new();
    let mut seen = std::collections::BTreeSet::new();
    for &vertex in &expected {
        if seen.insert(bits(&vertex)) {
            first_use.push(vertex);
        }
    }
    assert!(expected.iter().any(|vertex| {
        vertex
            .pos
            .iter()
            .chain(vertex.normal.iter())
            .chain(vertex.uv.iter())
            .any(|value| *value == 0.0 && value.is_sign_negative())
    }));
    for representation in [
        Representation::Global,
        Representation::Pairs,
        Representation::Direct,
    ] {
        let program = convert(representation, decode(representation, &fixture));
        assert_expanded(&program, &expected);
        let actual: Vec<LitVertex> = match &program.indexed {
            Some(indexed) => {
                let mut unique = Vec::new();
                let mut seen = std::collections::BTreeSet::new();
                for position in 0..indexed.stream.len() {
                    let vertex = program.mesh.vertices[indexed.stream.index(position) as usize];
                    if seen.insert(bits(&vertex)) {
                        unique.push(vertex);
                    }
                }
                unique
            }
            None => program.mesh.vertices.clone(),
        };
        assert_eq!(actual.len(), first_use.len());
        for (position, (actual, expected)) in actual.iter().zip(&first_use).enumerate() {
            assert_same_vertex(actual, expected, position as u32);
        }
    }

    let mut seam = Fixture::grid(1, 1, false).flat_vertices();
    seam[3].uv[0] += 0.125;
    seam[3].normal[1] = -1.0;
    seam[4].normal[0] = -0.0;
    let end = seam.len() as u32;
    let flat = flat_program(seam.clone(), std::iter::once(0..end).collect::<Vec<_>>(), 1);
    let global = global_program(flat.clone());
    assert_expanded(&global, &seam);
    let mut pairs = flat.clone();
    assert!(!pairs.pack_quad_runs().expect("valid seam draws"));
    assert_expanded(&pairs, &seam);

    let fixture = Fixture::grid(1, 1, false);
    let mut imported = decode_imported(&fixture, false);
    // Rebuild the direct input from the actual seam oracle, independently of
    // the production indexer, while retaining first-use order.
    let mut vertices = Vec::new();
    let mut lookup = BTreeMap::new();
    let mut indices = Vec::new();
    for &vertex in &seam {
        let key = bits(&vertex);
        let index = *lookup.entry(key).or_insert_with(|| {
            let index = vertices.len() as u32;
            vertices.push(vertex);
            index
        });
        indices.push(index as u16);
    }
    imported.vertices = vertices;
    imported.stream = IndexStream::U16(indices);
    imported.draws = std::iter::once(0..end).collect::<Vec<_>>();
    let direct = direct_program(imported);
    assert_expanded(&direct, &seam);
}

#[test]
fn empty_odd_and_ragged_ranges_are_characterized() {
    let empty = flat_program(Vec::new(), std::iter::once(0..0).collect::<Vec<_>>(), 1);
    let mut empty_pairs = empty.clone();
    assert!(!empty_pairs.pack_quad_runs().expect("empty flat partition"));
    assert!(
        empty.validate().is_err(),
        "a whole empty scene still refuses"
    );
    let stream = IndexStream::U16(Vec::new());
    assert!(stream.expand_against(&[], 0..0).is_empty());

    let fixture = Fixture::grid(1, 1, true);
    let vertices = fixture.flat_vertices();
    let end = vertices.len() as u32;
    let flat = flat_program(vertices.clone(), vec![0..3, 3..3, 3..end], 3);
    let global = global_program(flat.clone());
    assert_expanded(&global, &vertices);
    assert_eq!(
        global.indexed.as_ref().unwrap().draws,
        vec![0..3, 3..3, 3..end]
    );
    let mut pairs = flat.clone();
    pairs.pack_quad_runs().expect("empty interior draw");
    assert_expanded(&pairs, &vertices);
    assert_eq!(pairs.mesh.draws[1], 3..3);

    let mut ragged = flat_program(vertices, vec![0..3, 3..3, 3..end + 1], 3);
    ragged.mesh.vertices.push(ragged.mesh.vertices[0]);
    let before = ragged.mesh.vertices.clone();
    assert!(ragged.pack_quad_runs().is_err());
    assert_eq!(ragged.mesh.vertices, before);
    assert!(ragged.indexed.is_none());
}

fn ortho_over(min: [f32; 3], max: [f32; 3]) -> [[f32; 4]; 4] {
    let center = |axis: usize| (min[axis] + max[axis]) / 2.0;
    let half = |axis: usize| ((max[axis] - min[axis]) / 2.0).max(1.0);
    let mut matrix = [[0.0f32; 4]; 4];
    matrix[0][0] = 1.0 / half(0);
    matrix[3][0] = -center(0) / half(0);
    matrix[1][1] = 1.0 / half(1);
    matrix[3][1] = -center(1) / half(1);
    matrix[2][2] = 1.0 / (2.0 * half(2));
    matrix[3][2] = -center(2) / (2.0 * half(2)) + 0.5;
    matrix[3][3] = 1.0;
    matrix
}

fn one_triangle_program() -> SceneProgram {
    let fixture = Fixture::grid(0, 0, true);
    direct_program(decode_imported(&fixture, false))
}

#[test]
fn finite_wrong_group_bounds_admit_and_can_cull_a_visible_triangle() {
    let mut program = one_triangle_program();
    let actual = program.indexed.as_ref().unwrap().primitive_bounds[0].unwrap();
    program
        .indexed
        .as_mut()
        .unwrap()
        .groups
        .push(PrimitiveGroup {
            range: 0..3,
            bounds: SceneBounds {
                min: [100.0; 3],
                max: [101.0; 3],
            },
        });
    program
        .validate()
        .expect("finite ordered bounds pass legacy admission");
    let indexed = program.indexed.as_ref().unwrap();
    let frustum =
        FrustumPlanes::from_view_proj(&ortho_over([-10.0, -10.0, -10.0], [10.0, 10.0, 10.0]));
    assert!(aabb_intersects_frustum(&actual, &frustum));
    assert!(!aabb_intersects_frustum(
        &indexed.groups[0].bounds,
        &frustum
    ));
    let mut scratch = PlanBuffers::default();
    let plan = plan_visible_ranges(&mut scratch, &indexed.groups, &indexed.draws, &frustum);
    assert!(
        plan.merged.is_empty(),
        "the visible triangle is silently culled"
    );
    assert!(plan.lit.is_empty());
    let error = program
        .validate_group_containment()
        .expect_err("strict opt-in containment refuses the finite wrong AABB")
        .to_string();
    assert!(error.contains("spatial group 0"), "{error}");
    assert!(error.contains("stream position"), "{error}");
    assert!(error.contains("axis"), "{error}");
}

#[test]
fn strict_group_containment_accepts_valid_and_flat_programs() {
    let mut program = one_triangle_program();
    let bounds = program.indexed.as_ref().unwrap().primitive_bounds[0].unwrap();
    program
        .indexed
        .as_mut()
        .unwrap()
        .groups
        .push(PrimitiveGroup {
            range: 0..3,
            bounds,
        });
    program
        .validate_group_containment()
        .expect("containing hand-authored bounds pass");
    program.indexed.as_mut().unwrap().groups.clear();
    program
        .validate_group_containment()
        .expect("no groups retains the no-culling default");

    let fixture = Fixture::grid(0, 0, true);
    let vertices = fixture.flat_vertices();
    let end = vertices.len() as u32;
    flat_program(vertices, std::iter::once(0..end).collect::<Vec<_>>(), 1)
        .validate_group_containment()
        .expect("a valid non-indexed program has no group bounds to check");
}

#[test]
fn strict_group_containment_is_an_opt_in_surface() {
    let model =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/scene_culling.rs"))
            .expect("read scene_culling.rs");
    assert!(
        model.contains("pub fn validate_group_containment("),
        "strict containment must be available without changing default admission"
    );
}

#[test]
fn tangent_bounds_survive_and_warm_plan_scratch_is_allocation_free() {
    let mut program = one_triangle_program();
    let bounds = program.indexed.as_ref().unwrap().primitive_bounds[0].unwrap();
    program
        .indexed
        .as_mut()
        .unwrap()
        .groups
        .push(PrimitiveGroup {
            range: 0..3,
            bounds,
        });
    let tangent = ortho_over(
        [bounds.max[0], -10.0, -10.0],
        [bounds.max[0] + 20.0, 10.0, 10.0],
    );
    let outside = bounds.max[0] + 0.01;
    let outside = ortho_over([outside, -10.0, -10.0], [outside + 20.0, 10.0, 10.0]);
    let inside = bounds.max[0].next_down();
    let inside = ortho_over([inside, -10.0, -10.0], [inside + 20.0, 10.0, 10.0]);
    let all = ortho_over([-10.0; 3], [10.0; 3]);
    for (name, matrix, expected) in [
        ("tangent", tangent, true),
        ("outside", outside, false),
        ("inside", inside, true),
    ] {
        let frustum = FrustumPlanes::from_view_proj(&matrix);
        let actual = aabb_intersects_frustum(&bounds, &frustum);
        println!(
            "GEOMETRY_TANGENT_CASE {name} actual={actual} planes={:?}",
            frustum.planes()
        );
        assert_eq!(actual, expected, "{name}");
    }
    let matrices = [tangent, outside, inside, all];
    let expected_spans = [1, 0, 1, 1];
    let mut scratch = PlanBuffers::default();
    for matrix in matrices {
        let frustum = FrustumPlanes::from_view_proj(&matrix);
        let indexed = program.indexed.as_ref().unwrap();
        let _ = plan_visible_ranges(&mut scratch, &indexed.groups, &indexed.draws, &frustum);
    }
    let measured = measure(|| {
        for (matrix, expected) in matrices.into_iter().zip(expected_spans) {
            let frustum = FrustumPlanes::from_view_proj(&matrix);
            let indexed = program.indexed.as_ref().unwrap();
            let plan = plan_visible_ranges(&mut scratch, &indexed.groups, &indexed.draws, &frustum);
            assert_eq!(plan.merged.len(), expected);
            for range in plan.merged {
                assert!(range.start.is_multiple_of(3));
                assert!(range.end.is_multiple_of(3));
            }
        }
    });
    assert_eq!(measured.events, 0);
    assert_eq!(measured.bytes, 0);
    assert_eq!(measured.live_end, 0);
}

fn matrix_row(matrix: &[[f32; 4]; 4], row: usize) -> [f32; 4] {
    [
        matrix[0][row],
        matrix[1][row],
        matrix[2][row],
        matrix[3][row],
    ]
}

fn row_magnitude(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].abs() + b[0].abs(),
        a[1].abs() + b[1].abs(),
        a[2].abs() + b[2].abs(),
        a[3].abs() + b[3].abs(),
    ]
}

/// Direct transcription of the archived base comparison at `5b3bdc9891`,
/// before the scale-aware allowance existed. This is the policy oracle for
/// indeterminate inputs; it is not a new cull-on-NaN rule.
fn archived_base_aabb_intersects(bounds: &SceneBounds, frustum: &FrustumPlanes) -> bool {
    for plane in frustum.planes() {
        let support = [
            if plane[0] >= 0.0 {
                bounds.max[0]
            } else {
                bounds.min[0]
            },
            if plane[1] >= 0.0 {
                bounds.max[1]
            } else {
                bounds.min[1]
            },
            if plane[2] >= 0.0 {
                bounds.max[2]
            } else {
                bounds.min[2]
            },
        ];
        let distance =
            plane[0] * support[0] + plane[1] * support[1] + plane[2] * support[2] + plane[3];
        if distance < 0.0 {
            return false;
        }
    }
    true
}

#[test]
fn finite_overflow_fallback_matches_documented_base_policy() {
    let mut matrix = [[0.0_f32; 4]; 4];
    // Exact reviewer values: -9.999998666165212e37 and 9.999999680285692e37.
    matrix[0][0] = f32::from_bits(0xfe96_7698);
    matrix[0][3] = f32::from_bits(0x7e96_7699);
    matrix[3][3] = 1.0;
    let bounds = SceneBounds {
        min: [-2.0e6, -1.0, -1.0],
        max: [-1.0e6, 1.0, 1.0],
    };
    assert!(matrix.iter().flatten().all(|value| value.is_finite()));
    assert!(
        bounds
            .min
            .iter()
            .chain(bounds.max.iter())
            .all(|value| value.is_finite())
    );
    let frustum = FrustumPlanes::from_view_proj(&matrix);
    println!("GEOMETRY_FINITE_CANCELLATION planes={:?}", frustum.planes());
    let base = archived_base_aabb_intersects(&bounds, &frustum);
    let candidate = aabb_intersects_frustum(&bounds, &frustum);
    println!("GEOMETRY_FINITE_CANCELLATION base={base} candidate={candidate}");
    assert!(
        !base,
        "the archived base culls the finite negative distance"
    );
    assert_eq!(
        candidate, base,
        "the fallback must restore the archived base-cull result"
    );

    // Isolate the fallback. At positive x the other five planes all retain,
    // while the left plane's two finite products cancel to one negative
    // ulp. The row scale overflows. Re-evaluating with a wide tolerance
    // would incorrectly turn this archived rejection into a draw.
    let x = 1.0e6;
    let rounded = (matrix[0][3] + matrix[0][0]) * x;
    assert!(rounded.is_finite() && rounded > 0.);
    matrix[3][3] = 0.;
    matrix[3][0] = -rounded.next_up();
    let point = SceneBounds {
        min: [x, 0., 0.],
        max: [x, 0., 0.],
    };
    let isolated = FrustumPlanes::from_view_proj(&matrix);
    assert!(!archived_base_aabb_intersects(&point, &isolated));
    assert!(!aabb_intersects_frustum(&point, &isolated));
    matrix[3][0] = -rounded;
    assert!(aabb_intersects_frustum(
        &point,
        &FrustumPlanes::from_view_proj(&matrix)
    ));

    // A second finite input overflows the rounded products themselves. The
    // last-resort decision must remain the archived sign test, not retain-all.
    let mut product_overflow = [[0.0_f32; 4]; 4];
    product_overflow[0][0] = 1.0e38;
    product_overflow[3][3] = 1.0;
    let product_bounds = SceneBounds {
        min: [1.0e38, -1.0, -1.0],
        max: [2.0e38, 1.0, 1.0],
    };
    assert!(
        product_overflow
            .iter()
            .flatten()
            .all(|value| value.is_finite())
    );
    assert!(
        product_bounds
            .min
            .iter()
            .chain(product_bounds.max.iter())
            .all(|value| value.is_finite())
    );
    let frustum = FrustumPlanes::from_view_proj(&product_overflow);
    println!("GEOMETRY_PRODUCT_OVERFLOW planes={:?}", frustum.planes());
    let base = archived_base_aabb_intersects(&product_bounds, &frustum);
    let candidate = aabb_intersects_frustum(&product_bounds, &frustum);
    println!("GEOMETRY_PRODUCT_OVERFLOW base={base} candidate={candidate}");
    assert!(!base, "the archived base culls the product-overflow case");
    assert_eq!(
        candidate, base,
        "product overflow must preserve the archived culling decision"
    );

    // Finite matrix entries can also produce an indeterminate NaN distance.
    // The archived base retains it; the candidate must preserve that policy
    // explicitly rather than introducing a silent cull-on-NaN change.
    let mut indeterminate = [[0.0_f32; 4]; 4];
    indeterminate[0][0] = f32::MAX;
    indeterminate[0][3] = f32::MAX;
    indeterminate[3][0] = f32::MAX;
    indeterminate[3][3] = f32::MAX;
    let indeterminate_bounds = SceneBounds {
        min: [-1.0, -1.0, -1.0],
        max: [-1.0, 1.0, 1.0],
    };
    assert!(
        indeterminate
            .iter()
            .flatten()
            .all(|value| value.is_finite())
    );
    let frustum = FrustumPlanes::from_view_proj(&indeterminate);
    println!("GEOMETRY_INDETERMINATE planes={:?}", frustum.planes());
    let base = archived_base_aabb_intersects(&indeterminate_bounds, &frustum);
    let candidate = aabb_intersects_frustum(&indeterminate_bounds, &frustum);
    println!("GEOMETRY_INDETERMINATE base={base} candidate={candidate}");
    assert!(base, "the archived base retains the indeterminate input");
    assert_eq!(
        candidate, base,
        "NaN must preserve the archived retain policy, not silently cull"
    );
}

#[test]
fn finite_allowance_stays_within_evaluation_ulps() {
    let matrix = [
        [0.0_f32, 1.0, -f32::from_bits(1), -1.0],
        [f32::from_bits(512), 0.0, 3.4028235e38, -1e-38],
        [0.0, 0.0, -3.4028235e38, 0.0],
        [1e-38, 1e30, 0.0, 1e30],
    ];
    let bounds = SceneBounds {
        min: [2000000.0, -1e38, -1000000.0],
        max: [3.4028235e38, 0.0, -1.0],
    };
    assert!(matrix.iter().flatten().all(|value| value.is_finite()));
    assert!(
        bounds
            .min
            .iter()
            .chain(bounds.max.iter())
            .all(|value| value.is_finite())
    );
    let frustum = FrustumPlanes::from_view_proj(&matrix);
    let plane = &frustum.planes()[3];
    let support = [
        if plane[0] >= 0.0 {
            bounds.max[0]
        } else {
            bounds.min[0]
        },
        if plane[1] >= 0.0 {
            bounds.max[1]
        } else {
            bounds.min[1]
        },
        if plane[2] >= 0.0 {
            bounds.max[2]
        } else {
            bounds.min[2]
        },
    ];
    let products = [
        plane[0] * support[0],
        plane[1] * support[1],
        plane[2] * support[2],
        plane[3],
    ];
    let distance = products[0] + products[1] + products[2] + products[3];
    let (right, up, depth, w) = (
        matrix_row(&matrix, 0),
        matrix_row(&matrix, 1),
        matrix_row(&matrix, 2),
        matrix_row(&matrix, 3),
    );
    let magnitudes = [
        row_magnitude(w, right),
        row_magnitude(w, right),
        row_magnitude(w, up),
        row_magnitude(w, up),
        row_magnitude(w, depth),
        row_magnitude(w, depth),
    ];
    let mut scale = 0.0f32;
    for axis in 0..4 {
        let coordinate = if axis < 3 { support[axis] } else { 1.0 };
        scale += products[axis].abs() + magnitudes[3][axis] * coordinate.abs();
    }
    let uncapped_allowance = 8.0 * f32::EPSILON * scale;
    let evaluation_magnitude = products
        .iter()
        .fold(distance.abs(), |magnitude, product| {
            magnitude.max(product.abs())
        })
        .max(1.0);
    let capped_allowance = uncapped_allowance.min(8.0 * f32::EPSILON * evaluation_magnitude);
    let base = archived_base_aabb_intersects(&bounds, &frustum);
    let candidate = aabb_intersects_frustum(&bounds, &frustum);
    println!(
        "GEOMETRY_TOP_PLANE index=3 coefficients={plane:?} support={support:?} products={products:?} distance={distance:?} distance_bits={:x} scale={scale:?} uncapped_allowance={uncapped_allowance:?} evaluation_magnitude={evaluation_magnitude:?} capped_allowance={capped_allowance:?} base={base} candidate={candidate} base_cull={} candidate_cull={}",
        distance.to_bits(),
        distance < 0.0,
        distance < -capped_allowance,
    );
    assert_eq!(plane, &[-2.0, -1e-38, 0.0, 0.0]);
    assert_eq!(support, [2000000.0, -1e38, -1.0]);
    assert_eq!(products[0], -4000000.0);
    assert_eq!(products[1], 0.9999999);
    assert_eq!(products[2].to_bits(), (-0.0f32).to_bits());
    assert_eq!(products[3], 0.0);
    assert_eq!(distance.to_bits(), 0xca74_23fc);
    assert_eq!(scale, 2e30);
    assert_eq!(uncapped_allowance, 1.9073487e24);
    assert_eq!(evaluation_magnitude, 4000000.0);
    assert!(uncapped_allowance > capped_allowance);
    assert!(capped_allowance > 0.0 && capped_allowance <= 4.0);
    assert!(distance < 0.0, "the archived base culls the top plane");
    assert!(
        distance < -capped_allowance,
        "the finite allowance must remain within a few evaluation ulps"
    );
    assert!(!base, "the archived base culls the whole frustum");
    assert_eq!(
        candidate, base,
        "the corrected candidate must match archived base outside tangency"
    );
}

#[test]
#[ignore = "release timing; decoded-input creation is outside every sample"]
fn measure_conversion_representations() {
    for (name, fixture) in [
        ("grid", Fixture::grid(16, 16, false)),
        ("odd-triangle-tail", Fixture::grid(3, 2, true)),
        ("no-benefit", Fixture::grid(0, 0, true)),
    ] {
        let expected = fixture.flat_vertices();
        for representation in Representation::ALL {
            let mut samples = Vec::with_capacity(105);
            for trial in 0..105 {
                // Decoded-input creation and the independent expected oracle
                // are both outside the conversion timer.
                let decoded = decode(representation, &fixture);
                let start = Instant::now();
                let program = convert(representation, std::hint::black_box(decoded));
                let elapsed = start.elapsed().as_nanos();
                assert_expanded(&program, &expected);
                if trial >= 5 {
                    samples.push(elapsed);
                    println!(
                        "GEOMETRY_TIME fixture={name} representation={} trial={} ns={elapsed}",
                        representation.name(),
                        trial - 5,
                    );
                }
            }
            samples.sort_unstable();
            println!(
                "GEOMETRY_TIME_SUMMARY fixture={name} representation={} samples={} p50_ns={} p99_ns={}",
                representation.name(),
                samples.len(),
                samples[49],
                samples[98],
            );
        }
    }
}

//! The first animated import path. The renderer owns a single resident NPC
//! mesh. Require that exact mesh and bind rig, then import the file's clip.
use super::{
    Container, ImportRefusal, MAX_SOURCE_BYTES, buffer,
    json::{
        Json, expect_array, expect_f64, expect_index, expect_object, expect_str, member,
        parse_json, refuse_unknown_members,
    },
    mesh::{ViewSpec, read_accessor, read_views},
    split_container,
};
use crate::admitted_skin::{pusher_mesh, pusher_skeleton};
use engine_animation::{
    HUMANOID_JOINTS as N, JointPose, SkinnedVertex,
    asset::{AssetKeyframe, ClipAsset, SkeletonAsset},
    gltf_skin::{MAX_SKIN_CLIP_KEYFRAMES, SkinAsset},
};

type Object = [(String, Json)];
type Result<T> = std::result::Result<T, ImportRefusal>;

fn invalid(why: &str) -> ImportRefusal {
    ImportRefusal::Subset(format!("Pusher glTF: {why}"))
}
fn require(ok: bool, why: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(why)) }
}
fn field<'a>(obj: &'a Object, key: &str) -> Result<&'a Json> {
    member(obj, key).ok_or_else(|| invalid(&format!("missing {key}")))
}
fn index(obj: &Object, key: &str) -> Result<usize> {
    expect_index(field(obj, key)?, key)
}
fn list<'a>(obj: &'a Object, key: &str) -> Result<&'a [Json]> {
    expect_array(field(obj, key)?, key)
}
fn object<'a>(value: &'a Json, keys: &[&str], name: &str) -> Result<&'a Object> {
    let obj = expect_object(value, name)?;
    refuse_unknown_members(obj, keys, name)?;
    Ok(obj)
}
fn one<'a>(obj: &'a Object, key: &str, keys: &[&str]) -> Result<&'a Object> {
    let [value] = list(obj, key)? else {
        return Err(invalid(&format!("expected one {key} entry")));
    };
    object(value, keys, key)
}
fn indices(values: &[Json], expected: &[usize]) -> Result<()> {
    require(values.len() == expected.len(), "unexpected node count")?;
    for (v, &id) in values.iter().zip(expected) {
        require(
            expect_index(v, "node")? == id,
            "incompatible node hierarchy or joint order",
        )?;
    }
    Ok(())
}

struct Streams<'a> {
    data: &'a [u8],
    accessors: &'a [Json],
    views: Vec<ViewSpec>,
    used: Vec<bool>,
    referenced: Vec<bool>,
}
impl<'a> Streams<'a> {
    fn rows(
        &mut self,
        role: &'static str,
        id: usize,
        count: usize,
        width: usize,
    ) -> Result<&'a [u8]> {
        let spec = read_accessor(
            self.accessors,
            &self.views,
            &mut self.used,
            &mut self.referenced,
            role,
            id,
            self.data,
        )?;
        require(
            spec.count == count && spec.element == width,
            &format!("{role} shape mismatch"),
        )?;
        Ok(&self.data[spec.data_at..spec.data_at + count * width])
    }
    fn floats<const C: usize>(
        &mut self,
        role: &'static str,
        id: usize,
        count: usize,
    ) -> Result<Vec<[f32; C]>> {
        let bytes = self.rows(role, id, count, 4 * C)?;
        let mut values = Vec::with_capacity(count);
        for row in bytes.chunks_exact(4 * C) {
            let v: [f32; C] = std::array::from_fn(|i| {
                f32::from_le_bytes(row[4 * i..4 * i + 4].try_into().unwrap())
            });
            require(
                v.iter().all(|n| n.is_finite()),
                "non-finite attribute or animation",
            )?;
            values.push(v);
        }
        Ok(values)
    }
}

fn rig(root: &Object, streams: &mut Streams<'_>) -> Result<SkeletonAsset> {
    let skeleton = pusher_skeleton();
    let nodes = list(root, "nodes")?;
    require(
        nodes.len() == N + 1 && index(root, "scene")? == 0,
        "expected one mesh and eleven joints",
    )?;
    indices(
        list(one(root, "scenes", &["nodes", "name"])?, "nodes")?,
        &[0, N],
    )?;
    let mesh = object(&nodes[N], &["mesh", "skin", "name"], "mesh node")?;
    require(
        index(mesh, "mesh")? == 0 && index(mesh, "skin")? == 0,
        "mesh or skin index",
    )?;
    for (i, joint) in skeleton.joints().iter().enumerate() {
        let node = object(&nodes[i], &["translation", "children", "name"], "joint")?;
        let children: Vec<_> = skeleton
            .joints()
            .iter()
            .enumerate()
            .filter_map(|(k, j)| (j.parent == Some(i)).then_some(k))
            .collect();
        let actual = member(node, "children")
            .map(|v| expect_array(v, "children"))
            .transpose()?
            .unwrap_or_default();
        indices(actual, &children)?;
        let parent = joint
            .parent
            .map(|p| skeleton.joints()[p].pivot)
            .unwrap_or_default();
        let local = list(node, "translation")?;
        require(local.len() == 3, "expected joint translation")?;
        for (axis, n) in local.iter().enumerate() {
            require(
                expect_f64(n, "translation")? as f32 == joint.pivot[axis] - parent[axis],
                "incompatible joint pivot",
            )?;
        }
    }
    let skin = one(
        root,
        "skins",
        &["joints", "inverseBindMatrices", "skeleton", "name"],
    )?;
    require(index(skin, "skeleton")? == 0, "skeleton root")?;
    indices(list(skin, "joints")?, &(0..N).collect::<Vec<_>>())?;
    let matrices = streams.floats::<16>(
        "inverseBindMatrices",
        index(skin, "inverseBindMatrices")?,
        N,
    )?;
    for (matrix, expected) in matrices.iter().zip(skeleton.inverse_binds()) {
        require(
            matrix.iter().eq(expected.iter().flatten()),
            "incompatible inverse binds",
        )?;
    }
    Ok(skeleton)
}

fn vertices(root: &Object, streams: &mut Streams<'_>) -> Result<Vec<SkinnedVertex>> {
    let mesh = one(root, "meshes", &["primitives", "name"])?;
    let primitive = one(mesh, "primitives", &["attributes", "mode"])?;
    if member(primitive, "mode").is_some() {
        require(index(primitive, "mode")? == 4, "expected triangles")?;
    }
    let attrs = object(
        field(primitive, "attributes")?,
        &["POSITION", "NORMAL", "TEXCOORD_0", "JOINTS_0", "WEIGHTS_0"],
        "attributes",
    )?;
    let expected = pusher_mesh();
    let count = expected.len();
    let pos = streams.floats::<3>("POSITION", index(attrs, "POSITION")?, count)?;
    let normal = streams.floats::<3>("NORMAL", index(attrs, "NORMAL")?, count)?;
    let uv = streams.floats::<2>("TEXCOORD_0", index(attrs, "TEXCOORD_0")?, count)?;
    let joints = streams.rows("JOINTS_0", index(attrs, "JOINTS_0")?, count, 4)?;
    let weights = streams.floats::<4>("WEIGHTS_0", index(attrs, "WEIGHTS_0")?, count)?;
    let mesh = (0..count)
        .map(|i| SkinnedVertex {
            pos: pos[i],
            normal: normal[i],
            uv: uv[i],
            weights: weights[i],
            joints: std::array::from_fn(|k| u32::from(joints[4 * i + k])),
        })
        .collect::<Vec<_>>();
    crate::admitted_skin::check_pusher_mesh(&mesh, &expected).map_err(invalid)?;
    Ok(mesh)
}

// Single-axis LINEAR quaternion channels map to signed pitch words. Find
// the nearest word by monotone half-angle sine, without host atan2/asin.
fn pitch([x, y, z, w]: [f32; 4]) -> Result<i16> {
    require(
        y == 0.
            && z == 0.
            && w > 0.
            && (x * x + w * w - 1.).abs() <= 1e-6
            && x.abs() <= std::f32::consts::FRAC_1_SQRT_2,
        "expected unit X rotation within a quarter turn",
    )?;
    let sine = |word: u16| {
        let (s, c) = engine_animation::sin_cos_turn(word / 2);
        if word.is_multiple_of(2) {
            s
        } else {
            s + c * (std::f32::consts::PI / 65536.)
        }
    };
    let mut lo = 0;
    let mut hi = 16384;
    while hi - lo > 1 {
        let mid = (hi + lo) / 2;
        if sine(mid) < x.abs() {
            lo = mid
        } else {
            hi = mid
        }
    }
    let word = if x.abs() - sine(lo) <= sine(hi) - x.abs() {
        lo
    } else {
        hi
    } as i16;
    Ok(if x < 0. { -word } else { word })
}

fn clip(root: &Object, streams: &mut Streams<'_>, skeleton: &SkeletonAsset) -> Result<ClipAsset> {
    let animation = one(root, "animations", &["channels", "samplers", "name"])?;
    let samplers = list(animation, "samplers")?;
    let channels = list(animation, "channels")?;
    require(
        (1..=2 * N).contains(&channels.len()) && channels.len() == samplers.len(),
        "expected one sampler per channel",
    )?;
    let mut seen = [[false; 2]; N];
    let mut timeline = None;
    let mut keys = Vec::new();
    for (i, c) in channels.iter().enumerate() {
        let channel = object(c, &["sampler", "target"], "channel")?;
        require(
            index(channel, "sampler")? == i,
            "samplers must follow channel order",
        )?;
        let target = object(field(channel, "target")?, &["node", "path"], "target")?;
        let joint = index(target, "node")?;
        let path = expect_str(field(target, "path")?, "path")?;
        require(
            joint < N && matches!(path, "translation" | "rotation"),
            "invalid joint or path",
        )?;
        let rotation = path == "rotation";
        require(
            !std::mem::replace(&mut seen[joint][usize::from(rotation)], true),
            "duplicate target",
        )?;
        let sampler = object(
            &samplers[i],
            &["input", "output", "interpolation"],
            "sampler",
        )?;
        if let Some(mode) = member(sampler, "interpolation") {
            require(
                expect_str(mode, "interpolation")? == "LINEAR",
                "only LINEAR interpolation is supported",
            )?;
        }
        let input = index(sampler, "input")?;
        if let Some(id) = timeline {
            require(input == id, "channels must share a timeline")?;
        } else {
            timeline = Some(input);
            let entry = streams
                .accessors
                .get(input)
                .ok_or_else(|| invalid("time accessor index"))?;
            let count = index(expect_object(entry, "time")?, "count")?;
            require(
                (3..=MAX_SKIN_CLIP_KEYFRAMES + 1).contains(&count),
                "loop key count",
            )?;
            for [time] in streams.floats::<1>("time", input, count)? {
                keys.push(AssetKeyframe {
                    time,
                    pose: vec![
                        JointPose {
                            delta_pos: [0.; 3],
                            delta_turns: [0; 3]
                        };
                        N
                    ],
                });
            }
        }
        let output = index(sampler, "output")?;
        if rotation {
            let values = streams.floats::<4>("rotation", output, keys.len())?;
            for (key, q) in keys.iter_mut().zip(values) {
                key.pose[joint].delta_turns[0] = pitch(q)?;
            }
        } else {
            let values = streams.floats::<3>("translation", output, keys.len())?;
            let j = skeleton.joints()[joint];
            let parent = j
                .parent
                .map(|p| skeleton.joints()[p].pivot)
                .unwrap_or_default();
            for (key, t) in keys.iter_mut().zip(values) {
                let delta: [f32; 3] = std::array::from_fn(|k| t[k] - (j.pivot[k] - parent[k]));
                require(
                    delta.iter().all(|x| x.abs() <= 0.5),
                    "translation exceeds half a metre",
                )?;
                key.pose[joint].delta_pos = delta;
            }
        }
    }
    let end = keys.pop().ok_or_else(|| invalid("empty timeline"))?;
    require(end.pose == keys[0].pose, "last pose must close the loop")?;
    ClipAsset::new(end.time, keys).map_err(|e| invalid(&format!("{e:?}")))
}

/// Import one embedded, non-indexed Pusher skin with one looping clip.
/// The static importer continues to reject skin and animation tables.
pub fn import_pusher(bytes: &[u8]) -> Result<SkinAsset> {
    require(bytes.len() <= MAX_SOURCE_BYTES as usize, "source too large")?;
    let container = split_container(bytes)?;
    let text = match container {
        Container::Text(t) | Container::Glb { json: t, .. } => t,
    };
    let json = parse_json(text).map_err(ImportRefusal::Json)?;
    let root = object(
        &json,
        &[
            "asset",
            "scene",
            "scenes",
            "nodes",
            "skins",
            "meshes",
            "animations",
            "buffers",
            "bufferViews",
            "accessors",
        ],
        "root",
    )?;
    let asset = object(field(root, "asset")?, &["version", "generator"], "asset")?;
    require(
        expect_str(field(asset, "version")?, "version")? == "2.0",
        "expected glTF 2.0",
    )?;
    let source = buffer::read(root, &container)?;
    let data = source.bytes();
    let accessors = list(root, "accessors")?;
    let views = read_views(root, data)?;
    let mut streams = Streams {
        data,
        accessors,
        used: vec![false; accessors.len()],
        referenced: vec![false; views.len()],
        views,
    };
    let skeleton = rig(root, &mut streams)?;
    let mesh = vertices(root, &mut streams)?;
    let clip = clip(root, &mut streams, &skeleton)?;
    require(
        streams.used.iter().chain(&streams.referenced).all(|&v| v),
        "unreferenced accessor or view",
    )?;
    SkinAsset::admit(skeleton, mesh, clip).map_err(|e| ImportRefusal::Admission(e.to_string()))
}

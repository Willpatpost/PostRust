//! Command-site witnesses for the crate-private recorded-draw counters.
//!
//! These are source-level branch witnesses, not a device matrix: they pin the
//! actual wrapper-to-observation edges and the recorder guards without
//! re-deriving counts from planner output. `geometry-recorder` owns frame
//! deltas, public mapping, device measurements, and byte-identity evidence.

fn source(relative: &str) -> String {
    let path = format!("{}/{relative}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {path}: {error}"))
}

fn compact(source: &str) -> String {
    source
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

fn region<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_index = source
        .find(start)
        .unwrap_or_else(|| panic!("missing region start {start:?}"));
    let body = &source[start_index..];
    let end_index = body
        .find(end)
        .unwrap_or_else(|| panic!("missing region end {end:?} after {start:?}"));
    &body[..end_index]
}

fn next_draw(code: &str) -> Option<(usize, usize)> {
    [".cmd_draw_indexed(", ".cmd_draw("]
        .into_iter()
        .filter_map(|token| {
            code.find(token)
                .map(|start| (start, start + token.len() - 1))
        })
        .min_by_key(|(start, _)| *start)
}

/// Assert that every direct draw wrapper in `source` is followed immediately
/// by exactly one note for `family`, with no additional note elsewhere in the
/// region. Parentheses are balanced so multiline wrapper arguments are ignored.
fn assert_draws_noted(source: &str, family: &str, expected: usize) {
    let code = compact(source);
    let suffix = format!(";ctx.note_recorded_draw(RecordedDrawFamily::{family});");
    let mut offset = 0;
    let mut draws = 0;
    while let Some((relative_start, relative_open)) = next_draw(&code[offset..]) {
        let start = offset + relative_start;
        let open = offset + relative_open;
        let mut depth = 0usize;
        let mut close = None;
        for (index, character) in code[open..].char_indices() {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + index);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close.unwrap_or_else(|| panic!("unclosed draw wrapper at byte {start}"));
        assert!(
            code[close + 1..].starts_with(&suffix),
            "draw at byte {start} is not followed immediately by {suffix:?}"
        );
        draws += 1;
        offset = close + 1;
    }
    assert_eq!(draws, expected, "direct draw-wrapper inventory");
    assert_eq!(
        code.matches("ctx.note_recorded_draw(").count(),
        expected,
        "every note belongs to an actual draw wrapper; no planner/proxy/extra note"
    );
}

#[test]
fn recorded_draw_context_is_a_copyable_single_family_counter() {
    let context = source("src/vulkan/context.rs");
    let code = compact(&context);
    assert!(code.contains(
        "#[derive(Debug,Default,Clone,Copy,PartialEq,Eq)]pub(crate)structRecordedDrawCounts{"
    ));
    for field in [
        "camera_static",
        "mirror_static",
        "shadow_static",
        "shadow_world",
        "post_fullscreen",
        "overlay",
    ] {
        assert!(code.contains(&format!("pub{field}:u64")), "missing {field}");
    }
    for family in [
        "CameraStatic",
        "MirrorStatic",
        "ShadowStatic",
        "ShadowWorld",
        "PostFullscreen",
        "Overlay",
    ] {
        assert!(
            code.contains(&format!("{family},")),
            "missing family {family}"
        );
    }
    assert!(code.contains("indirect_draws_issued:Cell<u64>"));
    assert!(code.contains("recorded_draw_counts:Cell<RecordedDrawCounts>"));
    assert!(code.contains("recorded_draw_counts:Cell::new(RecordedDrawCounts::default())"));

    let note = region(
        &context,
        "    pub(crate) fn note_recorded_draw(",
        "    pub(crate) fn recorded_draw_counts(",
    );
    let note = compact(note);
    for (family, field) in [
        ("CameraStatic", "camera_static"),
        ("MirrorStatic", "mirror_static"),
        ("ShadowStatic", "shadow_static"),
        ("ShadowWorld", "shadow_world"),
        ("PostFullscreen", "post_fullscreen"),
        ("Overlay", "overlay"),
    ] {
        assert!(
            note.contains(&format!("RecordedDrawFamily::{family}=>counts.{field}+=1,")),
            "{family} must increment only {field}"
        );
    }
    assert_eq!(note.matches("+=1").count(), 6);

    let reader = region(
        &context,
        "    pub(crate) fn recorded_draw_counts(",
        "    /// Attaches the scene's device-lifetime resources",
    );
    let reader = compact(reader);
    assert!(reader.contains("self.recorded_draw_counts.get()"));
    assert!(
        !reader.contains(".set("),
        "the snapshot is side-effect free"
    );
}

#[test]
fn camera_draws_are_counted_at_material_and_receiver_wrappers() {
    let corner = source("src/vulkan/passes/corner.rs");
    let draw = region(
        &corner,
        "    pub fn draw(",
        "    /// The scene's own per-material descriptor sets",
    );
    assert_draws_noted(draw, "CameraStatic", 2);
    let draw = compact(draw);
    assert!(draw.contains("for&(material,refrange)inlit{"));
    assert!(draw.contains("letSome(set)=sets.get(materialasusize)else{continue;};"));

    let reflection = source("src/vulkan/passes/reflection_draw.rs");
    let receiver = region(
        &reflection,
        "    pub(super) unsafe fn record_ground_redraw(",
        "    pub(super) fn destroy",
    );
    assert_draws_noted(receiver, "CameraStatic", 2);
    let receiver = compact(receiver);
    assert!(receiver.contains("receiver.end-receiver.start"));
    assert!(
        !receiver.contains("ifcount==0"),
        "an issued zero-count receiver command is still an issued command"
    );
}

#[test]
fn shadow_flat_and_merged_span_branches_count_only_static_draws() {
    let shadow = source("src/vulkan/passes/shadow_draw.rs");
    let depth = region(
        &shadow,
        "    pub(super) unsafe fn record_depth_pass(",
        "    fn record_world_depth(",
    );
    let world = region(
        &shadow,
        "    fn record_world_depth(",
        "    /// The shadowed-proxy state",
    );
    assert_draws_noted(world, "ShadowWorld", 1);
    assert!(depth.contains("self.record_world_depth("));
    assert_draws_noted(depth, "ShadowStatic", 4);
    let code = compact(depth);
    let match_visible = code.find("matchvisible{").expect("visibility match");
    let flat = code
        .find("None=>matchcorner.index_binding(){")
        .expect("flat whole-stream branch");
    let planned = code.find("Some(plan)=>{").expect("planned branch");
    let merged = code
        .find("forrangeinplan.merged{")
        .expect("merged-span loop");
    assert!(match_visible < flat && flat < planned && planned < merged);
    let empty_guard = code
        .find("ifcount==0{continue;}")
        .expect("empty-span guard");
    let planned_draw = code
        .find(".cmd_draw_indexed(cmd,count,1,range.start,0,0)")
        .expect("planned indexed draw");
    assert!(empty_guard < planned_draw);
    assert!(code.contains("shadowed_proxy.record_depth_casts("));
}

#[test]
fn mirror_counts_nonempty_merged_intersections_not_roles_or_receiver() {
    let reflection = source("src/vulkan/passes/reflection_draw.rs");
    let mirror = region(
        &reflection,
        "    pub(super) unsafe fn record_reflection_pass(",
        "    /// The barrier ordering",
    );
    assert_draws_noted(mirror, "MirrorStatic", 2);
    let code = compact(mirror);
    assert!(code.contains("for(position,role)inreflected.iter().enumerate(){"));
    assert!(code.contains("forspaninsurviving{"));
    assert!(code.contains("letstart=role.range.start.max(span.start);"));
    assert!(code.contains("letend=role.range.end.min(span.end);"));
    let empty_guard = code
        .find("ifcount==0{continue;}")
        .expect("empty-intersection guard");
    let draw = code
        .find(".cmd_draw_indexed(cmd,count,1,start,0,0)")
        .expect("intersection indexed draw");
    assert!(empty_guard < draw);
}

#[test]
fn post_on_off_and_fullscreen_count_follow_actual_recorder_entry() {
    let post = source("src/vulkan/passes/post_draw.rs");
    let record = region(
        &post,
        "    pub(super) unsafe fn record(",
        "    pub(super) fn destroy",
    );
    // Two textual sites execute as four commands: three loop iterations plus
    // the final composite. The HDR scene recorder has its own family sites.
    assert_draws_noted(record, "PostFullscreen", 2);
    let code = compact(record);
    let bright = code.find("self.bright_pipeline").expect("bright pass");
    let blur_h = code.find("self.blur_h_pipeline").expect("horizontal blur");
    let blur_v = code.find("self.blur_v_pipeline").expect("vertical blur");
    let loop_draw = code.find(".cmd_draw(cmd,3,1,0,0)").expect("bloom draw");
    assert!(bright < blur_h && blur_h < blur_v && blur_v < loop_draw);
    assert!(code.contains("for(pipeline,set,framebuffer)inpasses{"));

    let frame = compact(&source("src/vulkan/frame/record.rs"));
    let condition = frame
        .find("ifplan.uses.post&&letSome(post_state)=&pipes.post{")
        .expect("post-on branch");
    let call = frame
        .find("post_state.record(ctx,pipes,command,&inputs)")
        .expect("post recorder call");
    let otherwise = frame[call..]
        .find("}else{")
        .map(|index| call + index)
        .expect("post-off main-pass branch");
    assert!(condition < call && call < otherwise);
    assert_eq!(
        frame
            .matches("post_state.record(ctx,pipes,command,&inputs)")
            .count(),
        1,
        "the post-off else branch has no post recorder call"
    );
}

#[test]
fn excluded_dynamic_proxy_skinned_sky_and_indirect_paths_stay_uncounted() {
    for path in [
        "src/vulkan/passes/scene_record.rs",
        "src/vulkan/passes/proxy_draw.rs",
        "src/vulkan/passes/skinned_draw.rs",
        "src/vulkan/passes/sky_draw.rs",
        "../engine-slice/examples/night_market/rig.rs",
    ] {
        assert!(
            !source(path).contains("note_recorded_draw"),
            "excluded path {path} must not increment recorded families"
        );
    }

    let frame = source("src/vulkan/frame/record.rs");
    let dynamic = region(&frame, "fn record_region_dynamic_layers(", "/// Phase 7");
    assert!(!dynamic.contains("note_recorded_draw"));
    let frame = compact(&frame);
    for family in ["MirrorStatic", "ShadowStatic", "PostFullscreen"] {
        assert!(
            !frame.contains(&format!("note_recorded_draw(RecordedDrawFamily::{family})")),
            "frame/record.rs owns only direct camera-static and overlay sites"
        );
    }

    for path in [
        "src/vulkan/passes/proxy_draw.rs",
        "src/vulkan/passes/skinned_draw.rs",
    ] {
        assert!(
            source(path).contains("indirect_draws_issued"),
            "the existing indirect counter keeps its separate meaning in {path}"
        );
    }
}

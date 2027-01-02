//! Run one skin readback test directly on the process main thread.
//! SDL's Cocoa window driver cannot start on a libtest worker.
#[cfg(not(test))]
#[path = "../tests/render_skin_admission.rs"]
mod checks;
// This shared battery also contains libtest-only imports and helpers.
#[cfg(not(test))]
#[allow(dead_code, unused_imports)]
#[path = "../tests/render_shadows.rs"]
mod shadow_checks;

#[cfg(not(test))]
fn main() {
    let check = match std::env::args().collect::<Vec<_>>().as_slice() {
        [_, leg] if leg == "populated-shadow" => {
            shadow_checks::run_populated_shadow_map_matches_the_raycaster();
            return;
        }
        [_, leg] if leg == "color" => checks::pusher_color_output_matches_the_cpu_oracle_on_device,
        [_, leg] if leg == "shadow" => {
            checks::pusher_shadow_output_matches_the_cpu_raycaster_on_device
        }
        #[cfg(all(feature = "sqlite", feature = "test-support"))]
        [_, leg, project, output] if leg == "room" => {
            engine_slice::app::check_pusher_room(project.as_ref(), output.as_ref())
                .expect("Pusher room check");
            return;
        }
        _ => {
            eprintln!(
                "usage: pusher_device color|shadow|populated-shadow; \
                 with sqlite and test-support: room <project> <new-directory>"
            );
            std::process::exit(2);
        }
    };
    checks::the_renderer_palette_bytes_match_the_cpu_pose_digest();
    checks::the_device_fixture_discriminates_cpu_side();
    check();
}

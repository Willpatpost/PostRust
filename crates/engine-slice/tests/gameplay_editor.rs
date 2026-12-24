//! Silent enabling witnesses for relative capture and authored-project continuity.
//!
//! These use public ProjectService/PlaySession APIs only. They do not drive the
//! private hub, open a renderer, or construct an audio device, and they are not
//! evidence that authored-hub capture integration is complete.
#![cfg(all(feature = "presentation", feature = "sqlite"))]

use std::time::Duration;

use engine_core::MoveIntent;
use engine_shell::InputSnapshot;
use engine_shell::input::{CaptureTransition, RelativeCapture};
use engine_slice::app::ProjectService;
use engine_slice::app::play::PlayPhase;

mod common;

fn forward() -> MoveIntent {
    MoveIntent {
        forward: 1,
        ..MoveIntent::default()
    }
}

#[test]
fn authored_project_capture_pause_step_resume_stop_undo_and_reopen() {
    let root = common::temp_root("gameplay-editor-workflow");
    let project = root.join("project");
    let mut service = ProjectService::create(&project).expect("create authored project");
    let born = service.document().encode();
    let id = service.object().id;
    let born_translation = service.object().translation;
    let edited = [0.25, 0.0, -0.5];
    service.move_object(id, edited).expect("journal the edit");
    let authored_before_play = service.document().encode();
    assert_ne!(
        authored_before_play, born,
        "the witness edits real authored bytes"
    );

    let mut play = service.derive_play_instance(edited);
    assert_eq!(play.phase(), PlayPhase::Running);
    assert_eq!(play.readout().tick, 0);
    let mut capture = RelativeCapture::default();
    let idle = InputSnapshot::default();

    assert_eq!(
        capture.update(true, true, &idle),
        CaptureTransition::Captured
    );
    assert!(capture.captured());

    let lost = InputSnapshot {
        focus_lost: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        capture.update(true, false, &lost),
        CaptureTransition::Released
    );
    assert!(!capture.focused() && !capture.captured());
    assert_eq!(
        capture.update(true, false, &idle),
        CaptureTransition::Unchanged,
        "an empty unfocused poll cannot recapture"
    );

    let gained = InputSnapshot {
        focus_gained: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        capture.update(true, true, &gained),
        CaptureTransition::Captured
    );

    play.pause();
    assert_eq!(play.phase(), PlayPhase::Paused);
    assert_eq!(
        capture.update(false, true, &idle),
        CaptureTransition::Released,
        "pause releases capture"
    );
    let frozen = play.readout();
    let _ = play.frame(Duration::from_millis(16), forward());
    assert_eq!(play.readout(), frozen, "paused frames advance nothing");
    assert_eq!(
        capture.update(false, true, &idle),
        CaptureTransition::Unchanged,
        "paused frames keep capture released"
    );

    play.request_step();
    let _ = play.frame(Duration::ZERO, forward());
    assert_eq!(play.readout().tick, frozen.tick + 1, "exactly one step");
    assert_eq!(play.phase(), PlayPhase::Paused);
    assert_eq!(
        capture.update(false, true, &idle),
        CaptureTransition::Unchanged,
        "the paused step keeps capture released"
    );

    play.pause();
    assert_eq!(play.phase(), PlayPhase::Running);
    assert_eq!(
        capture.update(true, true, &idle),
        CaptureTransition::Captured,
        "resume recaptures while focused"
    );

    let minimized = InputSnapshot {
        minimized: true,
        window_minimized: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        capture.update(true, true, &minimized),
        CaptureTransition::Released
    );
    let still_minimized = InputSnapshot {
        window_minimized: true,
        ..InputSnapshot::default()
    };
    assert_eq!(
        capture.update(true, true, &still_minimized),
        CaptureTransition::Unchanged,
        "persistent minimization cannot recapture"
    );
    let restored = InputSnapshot {
        restored: true,
        window_minimized: false,
        ..InputSnapshot::default()
    };
    assert_eq!(
        capture.update(true, true, &restored),
        CaptureTransition::Captured
    );

    drop(play);
    assert_eq!(
        capture.update(false, true, &idle),
        CaptureTransition::Released,
        "stop releases capture"
    );
    assert_eq!(
        service.document().encode(),
        authored_before_play,
        "Play leaves authored bytes unchanged"
    );

    let outcome = service.undo().expect("undo the authored edit");
    assert!(outcome.applied);
    assert_eq!(
        service.document().encode(),
        born,
        "undo restores born bytes"
    );
    assert_eq!(
        service.object().translation.map(f32::to_bits),
        born_translation.map(f32::to_bits)
    );
    service.close().expect("close authored project");

    let reopened = ProjectService::open(&project).expect("reopen authored project");
    assert_eq!(
        reopened.document().encode(),
        born,
        "reopen preserves the undone authored bytes"
    );
    assert_eq!(
        reopened.object().translation.map(f32::to_bits),
        born_translation.map(f32::to_bits)
    );
    reopened.close().expect("close reopened project");
    std::fs::remove_dir_all(root).expect("remove disposable project");
}

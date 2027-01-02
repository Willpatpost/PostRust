//! Common campaign startup. Start the collector before measuring open.
//! The caller records mode metadata before the first recovery sample.

use super::{DemoOptions, LaunchReport, PersistDemo};
use crate::sim::SimConfig;
use crate::soak_evidence::{EvidenceCollector, EvidenceRecord, PersistenceKind, PersistenceSample};
use crate::soak_scenario::STAGE6_SCENARIO_SEED;
use std::time::Instant;

pub(super) fn open(
    options: &DemoOptions,
    metadata: impl FnOnce(&EvidenceCollector),
) -> Result<(PersistDemo, LaunchReport), String> {
    let collector = match options.evidence.clone() {
        Some(config) => Some(
            EvidenceCollector::start(config)
                .map_err(|error| format!("start the evidence collector: {error}"))?,
        ),
        None => None,
    };
    if let Some(evidence) = &collector
        && options.evidence_fail_writes
    {
        evidence.fault_control().set_fail_writes(true);
    }
    let timing = SimConfig::default();
    let open_start = Instant::now();
    let (mut demo, launch) = match PersistDemo::open_or_recover(&options.campaign_dir, timing) {
        Ok(opened) => opened,
        Err(error) => {
            return Err(match collector {
                Some(evidence) => evidence.finish_after_error(error),
                None => error,
            });
        }
    };
    if let Some(evidence) = collector {
        metadata(&evidence);
        evidence.produce(EvidenceRecord::Persistence(PersistenceSample {
            kind: PersistenceKind::Recovery,
            wall_offset_ms: evidence.wall_offset_ms(),
            tick: demo.start_tick(),
            latency_ms: Some(open_start.elapsed().as_secs_f64() * 1000.0),
            outcome: if launch.founded {
                "founded+anchor".into()
            } else {
                "recovered".into()
            },
            revision: launch.anchor_revision.map(|revision| revision.to_string()),
        }));
        demo.attach_evidence(evidence);
    }
    demo.emit_founding_transitions();
    Ok((demo, launch))
}

/// Use the binary's build stamp, independent of the runtime checkout.
pub(super) fn record_build_and_scenario(evidence: &EvidenceCollector, options: &DemoOptions) {
    evidence.note_metadata("git_commit", env!("S7_GIT_COMMIT"));
    evidence.note_metadata("git_dirty", env!("S7_GIT_DIRTY"));
    evidence.note_metadata("git_provenance", env!("S7_GIT_PROVENANCE"));
    if let Some(id) = options.scenario {
        evidence.note_metadata("scenario", id.as_str());
        evidence.note_metadata(
            "scenario_seed",
            &options
                .scenario_seed
                .unwrap_or(STAGE6_SCENARIO_SEED)
                .to_string(),
        );
    }
}

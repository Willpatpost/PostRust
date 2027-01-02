//! Scripted SQLite project commands. Parse the whole request before opening a writer.

use super::{Command, parse_u64};
use engine_core::navigation::RouteError;
use engine_slice::app::play::{PlaySession, RoomGoal};
use engine_slice::app::{AssetKind, AssetRef, PlayGeometry, ProjectService, SceneObject};
use engine_slice::soak_scenario::value_after;
use std::fmt::Write;
use std::path::Path;

pub(super) enum Action {
    New,
    #[cfg(feature = "presentation")]
    ImportPusher {
        id: u64,
        source: std::path::PathBuf,
    },
    Collider {
        id: u64,
    },
    PusherReplay {
        id: u64,
        report: std::path::PathBuf,
        verify: bool,
    },
    Open,
    Objects,
    AddBox {
        name: String,
        translation: [f32; 3],
    },
    Move {
        id: u64,
        translation: [f32; 3],
    },
    BindSign {
        id: u64,
        sign: AssetRef,
    },
    Route {
        goal: RoomGoal,
        held: Option<u64>,
    },
    ActiveSign {
        id: u64,
    },
}

fn coordinate(text: &str) -> Result<f32, String> {
    text.parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| format!("expected a finite translation coordinate, got {text:?}"))
}

pub(super) fn parse(args: &[String]) -> Result<Command, String> {
    if args.first().is_none_or(|flag| flag != "--app") {
        return Err("usage: --app must precede the project command".to_owned());
    }
    if args.len() == 1 {
        #[cfg(feature = "presentation")]
        return Ok(Command::AppHub);
        #[cfg(not(feature = "presentation"))]
        return Err(super::presentation_refusal("--app"));
    }
    let verb = args[1].as_str();
    let root = value_after(&format!("--app {verb}"), args, 1)?;
    let action = match (verb, &args[3..]) {
        #[cfg(feature = "presentation")]
        ("import-pusher", [id, source]) => Action::ImportPusher {
            id: parse_u64("object ID", id)?,
            source: source.into(),
        },
        ("collider", [id]) => Action::Collider { id: parse_u64("object ID", id)? },
        ("pusher-record", [id, report]) => Action::PusherReplay {
            id: parse_u64("crate ID", id)?,
            report: report.into(),
            verify: false,
        },
        ("pusher-verify", [id, report]) => Action::PusherReplay {
            id: parse_u64("crate ID", id)?,
            report: report.into(),
            verify: true,
        },
        ("new", []) => Action::New,
        ("open", []) => Action::Open,
        ("objects", []) => Action::Objects,
        ("add-box", [_, x, y, z]) => Action::AddBox {
            name: value_after("--app add-box name", args, 2)?.to_owned(),
            translation: [coordinate(x)?, coordinate(y)?, coordinate(z)?],
        },
        ("move", [id, x, y, z]) => Action::Move {
            id: parse_u64("object ID", id)?,
            translation: [coordinate(x)?, coordinate(y)?, coordinate(z)?],
        },
        ("route", [x, z, tail @ ..]) if tail.len() <= 1 => {
            let coord = |text: &str| {
                text.parse::<f32>()
                    .map_err(|_| "expected a quarter-metre coordinate".to_owned())
            };
            let goal = RoomGoal::at(coord(x)?, coord(z)?)?;
            let held = tail.first().map(|id| parse_u64("object ID", id)).transpose()?;
            Action::Route { goal, held }
        }
        ("bind-sign", [id, hex]) => {
            let id = parse_u64("object ID", id)?;
            let hash = engine_persist::hash::Hash::from_hex(hex)
                .ok_or_else(|| format!("expected a 64-hex-digit sign identity, got {hex:?}"))?;
            let sign = AssetRef { kind: AssetKind::CookedTexture, hash };
            Action::BindSign { id, sign }
        }
        ("active-sign", [id]) => Action::ActiveSign { id: parse_u64("object ID", id)? },
        _ => return Err("usage: --app [new|open|objects|add-box|move|bind-sign|active-sign|route|import-pusher|collider|pusher-record|pusher-verify] <directory> ... (see --help)".to_owned()),
    };
    Ok(Command::AppProject {
        action,
        root: root.into(),
    })
}

/// Preserve the lifecycle commands' first-object summary and legacy scale warning.
fn first_object_line(project: &ProjectService, status: &str) -> String {
    let Some(object) = project.objects().first() else {
        return format!(
            "{status} project {:?} at {} (tick {})\nempty scene",
            project.name(),
            project.root().display(),
            project.clock_tick()
        );
    };
    // TRS-EXP item 3: the condition exposed to the CLI — a
    // document carrying a zero scale axis (a legacy state the
    // history route can legitimately return to) appends the
    // warning line naming the repair path.
    let zero_scaled = project
        .document()
        .objects()
        .iter()
        .filter(|object| object.scale.contains(&0.0))
        .count();
    let warning = if zero_scaled == 0 {
        String::new()
    } else {
        format!(
            "\nwarning: {zero_scaled} object(s) carry a zero scale axis (a legacy \
             state) — repair with a nonzero scale"
        )
    };
    format!(
        "{status} project {:?} at {} (tick {})\nobject {} {:?} at {:?}{warning}",
        project.name(),
        project.root().display(),
        project.clock_tick(),
        object.id,
        object.name,
        object.translation,
    )
}

fn object_with(project: &ProjectService, id: u64) -> Result<&SceneObject, String> {
    project
        .object_with(id)
        .ok_or_else(|| format!("the scene has no object with ID {id}"))
}

fn write_object(out: &mut String, project: &ProjectService, object: &SceneObject) {
    let geometry = match object.play_geometry(project.document()) {
        PlayGeometry::Box => "box",
        PlayGeometry::StaticMesh => "static_mesh",
        PlayGeometry::SkinnedMesh => "skinned_mesh",
    };
    write!(out, r#"{{"id":{},"name":""#, object.id).unwrap();
    engine_slice::json_string::escape_into(out, &object.name);
    out.push_str(r#"","parent":"#);
    match object.parent {
        Some(id) => write!(out, "{id}").unwrap(),
        None => out.push_str("null"),
    }
    // The document admits only finite local components. A composed
    // position could overflow, so inspection reports the stored values.
    for (key, [x, y, z]) in [
        ("translation", object.translation),
        ("rotation", object.rotation),
        ("scale", object.scale),
    ] {
        write!(out, r#","{key}":[{x},{y},{z}]"#).unwrap();
    }
    if object
        .assets
        .iter()
        .any(|asset| asset.kind == AssetKind::Collider)
    {
        out.push_str(r#","collider_assigned":true"#);
    }
    write!(out, r#","geometry":"{geometry}"}}"#).unwrap();
}

fn route_json(session: &PlaySession, goal: RoomGoal) -> Result<String, String> {
    match session.route_from_spawn(goal) {
        Ok(path) => {
            let mut json = String::from(r#"{"reachable":true,"path":["#);
            for (index, [x, z]) in path.into_iter().enumerate() {
                if index != 0 {
                    json.push(',');
                }
                write!(json, "[{x},{z}]").unwrap();
            }
            json.push_str("]}");
            Ok(json)
        }
        Err(error) => {
            let reason = match error {
                RouteError::StartBlocked => "start_blocked",
                RouteError::GoalBlocked => "goal_blocked",
                RouteError::Disconnected => "disconnected",
                other => return Err(format!("invalid route query {other:?}")),
            };
            Ok(format!(r#"{{"reachable":false,"reason":"{reason}"}}"#))
        }
    }
}

/// Close on refusal as well as success, before emitting any report.
fn with_project<T>(
    mut project: ProjectService,
    operation: impl FnOnce(&mut ProjectService) -> Result<T, String>,
) -> Result<T, String> {
    let result = operation(&mut project);
    project.close()?;
    result
}

pub(super) fn run(action: Action, root: &Path) -> Result<String, String> {
    match action {
        #[cfg(feature = "presentation")]
        Action::ImportPusher { id, source } => {
            let bytes = engine_slice::app::gltf::read_source(&source).map_err(|e| e.to_string())?;
            with_project(ProjectService::open(root)?, |project| {
                project.import_pusher(id, &bytes)?;
                Ok(format!("imported Pusher on object {id}"))
            })
        }
        Action::Collider { id } => with_project(ProjectService::open(root)?, |project| {
            project.assign_collider(id)?;
            Ok(format!("assigned collider to object {id}"))
        }),
        Action::PusherReplay { id, report, verify } => {
            let record = with_project(ProjectService::open(root)?, |project| {
                project.pusher_replay(id)
            })?;
            if verify {
                let file = std::fs::File::open(report).map_err(|e| e.to_string())?;
                use std::io::Read;
                let mut expected = Vec::new();
                file.take(record.len() as u64 + 1)
                    .read_to_end(&mut expected)
                    .map_err(|e| e.to_string())?;
                if expected != record.as_bytes() {
                    let tick = expected
                        .iter()
                        .zip(record.as_bytes())
                        .take_while(|(a, b)| a == b)
                        .filter(|(a, _)| **a == b'\n')
                        .count();
                    return Err(format!("Pusher replay mismatch at tick {tick}"));
                }
                Ok("Pusher replay matched".into())
            } else {
                use std::io::Write;
                let mut file = std::fs::File::create_new(report).map_err(|e| e.to_string())?;
                file.write_all(record.as_bytes())
                    .and_then(|()| file.sync_all())
                    .map_err(|e| e.to_string())?;
                Ok("Pusher replay recorded".into())
            }
        }
        Action::New => with_project(ProjectService::create(root)?, |project| {
            Ok(first_object_line(project, "created"))
        }),
        Action::Open => with_project(ProjectService::open(root)?, |project| {
            Ok(first_object_line(project, "opened"))
        }),
        Action::Route { goal, held } => {
            let session = with_project(ProjectService::open(root)?, |project| {
                Ok(match held {
                    Some(id) => project.derive_saved_play_for_object(id)?,
                    None => project.derive_saved_play_instance_checked()?,
                })
            })?;
            route_json(&session, goal)
        }
        Action::Objects => with_project(ProjectService::open(root)?, |project| {
            let mut json = String::from("[");
            for (index, object) in project.objects().iter().enumerate() {
                if index != 0 {
                    json.push(',');
                }
                write_object(&mut json, project, object);
            }
            json.push(']');
            Ok(json)
        }),
        Action::AddBox { name, translation } => {
            with_project(ProjectService::open(root)?, |project| {
                let id = project.create_object(name, translation)?;
                let mut json = String::new();
                write_object(&mut json, project, object_with(project, id)?);
                Ok(json)
            })
        }
        Action::Move { id, translation } => with_project(ProjectService::open(root)?, |project| {
            project.move_object(id, translation)?;
            let object = object_with(project, id)?;
            Ok(format!(
                "saved project {:?} at {} (tick {})\nobject {} {:?} at {:?}",
                project.name(),
                project.root().display(),
                project.clock_tick(),
                object.id,
                object.name,
                object.translation,
            ))
        }),
        Action::BindSign { id, sign } => with_project(ProjectService::open(root)?, |project| {
            let definition = project.bind_sign(id, sign)?;
            let object = object_with(project, id)?;
            Ok(format!(
                "saved project {:?} at {} (tick {})\nobject {} {:?} bound sign {} through definition {}",
                project.name(),
                project.root().display(),
                project.clock_tick(),
                object.id,
                object.name,
                sign.hash.hex(),
                definition,
            ))
        }),
        Action::ActiveSign { id } => with_project(ProjectService::open(root)?, |project| {
            object_with(project, id)?;
            Ok(match project.active_sign(id) {
                Some((definition, sign)) => format!(
                    r#"{{"object":{id},"active":true,"definition":{definition},"sign":"{}"}}"#,
                    sign.hash.hex()
                ),
                None => format!(r#"{{"object":{id},"active":false}}"#),
            })
        }),
    }
}

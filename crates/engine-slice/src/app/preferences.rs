//! Per-user editor settings, independent of project and simulation state.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::gizmo::GizmoMode;

const FILE_NAME: &str = "preferences.bin";
const LOCK_NAME: &str = "preferences.lock";
const TEMP_NAME: &str = "preferences.tmp";
/// The v1 wire header (the pre-GIZMO-2 format: the directory, the
/// encoding tag, and the recents alone). Files carrying it still
/// decode — the snap steps read as their defaults (the ladder's
/// OFF rungs) — and every save rewrites the v2 form below.
const HEADER_V1: &[u8] = b"postrust/editor-preferences/\x01";
/// The v2 wire header (GIZMO-2): the v1 fields followed by the
/// three snap steps (little-endian f32: the translation grid in
/// world units, the rotation step in DEGREES — the human-authored
/// preference unit; the machine converts — and the scale step).
const HEADER_V2: &[u8] = b"postrust/editor-preferences/\x02";
const MAX_RECENT: usize = 12;
const MAX_PATH_BYTES: usize = 64 * 1024;
const MAX_FILE_BYTES: usize = HEADER_V2.len() + 2 + (MAX_RECENT + 1) * (4 + MAX_PATH_BYTES) + 12;

#[cfg(unix)]
const NATIVE_ENCODING: u8 = b'U';
#[cfg(windows)]
const NATIVE_ENCODING: u8 = b'W';

/// The gizmo snap ladders (GIZMO-2 — the Comma/Period keys' steps):
/// each mode's DETERMINISTIC step sequence, the OFF rung (0.0)
/// first, exact f32 constants. The translation grid is measured in
/// world units along the constraint; the rotation step in DEGREES
/// (the quantization consumes radians — the conversion is one
/// exact multiply); the scale step in factor units.
pub const TRANSLATION_SNAP_LADDER: [f32; 7] = [0.0, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0];
pub const ROTATION_SNAP_LADDER: [f32; 7] = [0.0, 5.0, 10.0, 15.0, 30.0, 45.0, 90.0];
pub const SCALE_SNAP_LADDER: [f32; 5] = [0.0, 0.125, 0.25, 0.5, 1.0];

/// The mode's ladder's next rung from `current` (the Comma/Period
/// cycle): a bit-equal rung matches by index (a foreign value — a
/// hand-edited file — reads as the OFF rung; Period climbs to the
/// ladder's first step, Comma wraps to its top), and the cycle
/// wraps circularly. Deterministic: exact constants, no arithmetic.
pub fn next_snap_step(mode: GizmoMode, current: f32, up: bool) -> f32 {
    let ladder: &[f32] = match mode {
        GizmoMode::Translate => &TRANSLATION_SNAP_LADDER,
        GizmoMode::Rotate => &ROTATION_SNAP_LADDER,
        GizmoMode::Scale => &SCALE_SNAP_LADDER,
    };
    let index = ladder
        .iter()
        .position(|step| step.to_bits() == current.to_bits())
        .unwrap_or(0);
    let next = if up {
        index + 1
    } else {
        index + ladder.len() - 1
    } % ladder.len();
    ladder[next]
}

#[derive(Debug, Default, PartialEq)]
pub struct Preferences {
    project_directory: Option<PathBuf>,
    recent_projects: Vec<PathBuf>,
    /// GIZMO-2: the gizmo snap steps (0.0 = the mode's snap is off
    /// — the default, matching the pre-Phase-2 raw drags).
    snap_translation: f32,
    snap_rotation_degrees: f32,
    snap_scale: f32,
}

impl Preferences {
    /// The preferred starting directory for the editor's New project action.
    pub fn project_directory(&self) -> Option<&Path> {
        self.project_directory.as_deref()
    }

    /// Roots in most-recent-first order. A root may have since moved or disappeared.
    pub fn recent_projects(&self) -> &[PathBuf] {
        &self.recent_projects
    }

    /// The translation snap step (world units; 0 = off).
    pub fn snap_translation(&self) -> f32 {
        self.snap_translation
    }

    /// The rotation snap step (degrees; 0 = off).
    pub fn snap_rotation(&self) -> f32 {
        self.snap_rotation_degrees
    }

    /// The scale snap step (factor units; 0 = off).
    pub fn snap_scale(&self) -> f32 {
        self.snap_scale
    }
}

pub struct PreferencesStore {
    directory: PathBuf,
}

impl PreferencesStore {
    #[cfg(test)]
    pub(super) fn in_directory(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// Uses the platform's per-user application settings directory.
    pub fn local() -> io::Result<Self> {
        Ok(Self {
            directory: local_settings_directory()?,
        })
    }

    /// Loads an atomic snapshot. The first launch has no settings file.
    pub fn load(&self) -> io::Result<Preferences> {
        let file = match File::open(self.directory.join(FILE_NAME)) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Preferences::default());
            }
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_FILE_BYTES {
            return Err(invalid_data(
                "editor preferences file exceeds its size limit",
            ));
        }
        decode(&bytes)
    }

    /// Sets an existing directory or clears the preference with None.
    pub fn set_project_directory(&self, directory: Option<&Path>) -> io::Result<Preferences> {
        let directory = directory.map(canonical_directory).transpose()?;
        self.update(move |preferences| preferences.project_directory = directory)
    }

    /// Records a project root after the caller successfully creates or opens it.
    pub fn record_opened_project(&self, root: &Path) -> io::Result<Preferences> {
        let root = canonical_directory(root)?;
        self.update(|preferences| {
            preferences.recent_projects.retain(|path| path != &root);
            preferences.recent_projects.insert(0, root);
            preferences.recent_projects.truncate(MAX_RECENT);
        })
    }

    /// GIZMO-2: sets one mode's snap step (the Comma/Period cycle's
    /// persistence — the ladder's own rungs are the only values the
    /// cycle writes; the store refuses nothing here, the caller's
    /// ladder owns the values).
    pub fn set_snap_step(&self, mode: GizmoMode, step: f32) -> io::Result<Preferences> {
        self.update(|preferences| match mode {
            GizmoMode::Translate => preferences.snap_translation = step,
            GizmoMode::Rotate => preferences.snap_rotation_degrees = step,
            GizmoMode::Scale => preferences.snap_scale = step,
        })
    }

    /// Removes a stored root. The path need not still exist.
    pub fn forget_recent_project(&self, stored_root: &Path) -> io::Result<Preferences> {
        self.update(|preferences| {
            preferences
                .recent_projects
                .retain(|path| path != stored_root);
        })
    }

    fn update(&self, edit: impl FnOnce(&mut Preferences)) -> io::Result<Preferences> {
        fs::create_dir_all(&self.directory)?;
        // Keep this file at a stable path. Removing it after unlocking could
        // let different instances wait on different handles.
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join(LOCK_NAME))?;
        lock.lock()?;
        let mut preferences = self.load()?;
        edit(&mut preferences);
        self.publish(&encode(&preferences)?)?;
        Ok(preferences)
    }

    fn publish(&self, bytes: &[u8]) -> io::Result<()> {
        let tmp = self.directory.join(TEMP_NAME);
        // The update lock excludes peers from this staging path. An editor
        // killed before rename may have left an unpublished file here.
        match fs::remove_file(&tmp) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let mut file = File::create_new(&tmp)?;
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let published = written.and_then(|()| fs::rename(&tmp, self.directory.join(FILE_NAME)));
        if published.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        published
    }
}

fn local_settings_directory() -> io::Result<PathBuf> {
    fn absolute_env(name: &str) -> Option<PathBuf> {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }

    #[cfg(windows)]
    let directory = absolute_env("LOCALAPPDATA").map(|path| path.join("PostRust"));
    #[cfg(target_os = "macos")]
    let directory =
        absolute_env("HOME").map(|path| path.join("Library/Application Support/PostRust"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let directory = absolute_env("XDG_CONFIG_HOME")
        .or_else(|| absolute_env("HOME").map(|path| path.join(".config")))
        .map(|path| path.join("postrust"));

    directory.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "user settings directory is unavailable",
        )
    })
}

fn canonical_directory(path: &Path) -> io::Result<PathBuf> {
    let canonical = path.canonicalize()?;
    if !canonical.metadata()?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            "expected a directory",
        ));
    }
    Ok(canonical)
}

// Wire format: versioned header, native encoding tag, optional directory,
// then a one-byte recent count followed by that many paths. A path is a
// little-endian u32 byte count and its native bytes. Zero denotes absence.
// The v2 form appends the three snap steps (little-endian f32).
fn encode(preferences: &Preferences) -> io::Result<Vec<u8>> {
    let mut bytes = HEADER_V2.to_vec();
    bytes.push(NATIVE_ENCODING);
    write_path(&mut bytes, preferences.project_directory.as_deref())?;
    bytes.push(preferences.recent_projects.len() as u8);
    for path in &preferences.recent_projects {
        write_path(&mut bytes, Some(path))?;
    }
    for step in [
        preferences.snap_translation,
        preferences.snap_rotation_degrees,
        preferences.snap_scale,
    ] {
        bytes.extend_from_slice(&step.to_le_bytes());
    }
    Ok(bytes)
}

fn write_path(output: &mut Vec<u8>, path: Option<&Path>) -> io::Result<()> {
    let bytes = path.map(encode_native_path).unwrap_or_default();
    if bytes.len() > MAX_PATH_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "editor preferences path exceeds its size limit",
        ));
    }
    output.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    output.extend_from_slice(&bytes);
    Ok(())
}

fn decode(bytes: &[u8]) -> io::Result<Preferences> {
    // The versioned header: v2 carries the snap steps; v1 (the
    // pre-GIZMO-2 form) still decodes with the steps at their
    // defaults (the ladder's OFF rungs) — backward compatible, and
    // the next save upgrades the file.
    let (remaining, version) = if let Some(rest) = bytes.strip_prefix(HEADER_V2) {
        (rest, 2)
    } else if let Some(rest) = bytes.strip_prefix(HEADER_V1) {
        (rest, 1)
    } else {
        return Err(invalid_data("unsupported editor preferences file version"));
    };
    let mut remaining = remaining;
    if take(&mut remaining, 1)?[0] != NATIVE_ENCODING {
        return Err(invalid_data(
            "editor preferences use a foreign path encoding",
        ));
    }
    let project_directory = read_path(&mut remaining)?;
    let recent_count = usize::from(take(&mut remaining, 1)?[0]);
    if recent_count > MAX_RECENT {
        return Err(invalid_data("too many recent projects"));
    }
    let mut recent_projects = Vec::with_capacity(recent_count);
    for _ in 0..recent_count {
        let path = read_path(&mut remaining)?
            .ok_or_else(|| invalid_data("recent project path is missing"))?;
        if recent_projects.contains(&path) {
            return Err(invalid_data("duplicate recent project path"));
        }
        recent_projects.push(path);
    }
    let (snap_translation, snap_rotation_degrees, snap_scale) = if version == 2 {
        let step = |remaining: &mut &[u8]| {
            let mut raw = [0; 4];
            raw.copy_from_slice(take(remaining, 4)?);
            let step = f32::from_le_bytes(raw);
            // The admission: a stored step is finite and non-negative
            // (the ladder's own domain — a negative or non-finite step
            // is corruption, refused typed).
            if !step.is_finite() || step < 0.0 {
                return Err(invalid_data("invalid editor snap step"));
            }
            Ok(step)
        };
        (
            step(&mut remaining)?,
            step(&mut remaining)?,
            step(&mut remaining)?,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    if !remaining.is_empty() {
        return Err(invalid_data("unexpected bytes after editor preferences"));
    }
    Ok(Preferences {
        project_directory,
        recent_projects,
        snap_translation,
        snap_rotation_degrees,
        snap_scale,
    })
}

fn read_path(bytes: &mut &[u8]) -> io::Result<Option<PathBuf>> {
    let mut length = [0; 4];
    length.copy_from_slice(take(bytes, 4)?);
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 {
        return Ok(None);
    }
    if length > MAX_PATH_BYTES {
        return Err(invalid_data(
            "editor preferences path exceeds its size limit",
        ));
    }
    let path = decode_native_path(take(bytes, length)?)?;
    if !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(invalid_data("invalid editor preferences path"));
    }
    Ok(Some(path))
}

fn take<'a>(bytes: &mut &'a [u8], length: usize) -> io::Result<&'a [u8]> {
    let (prefix, rest) = bytes
        .split_at_checked(length)
        .ok_or_else(|| invalid_data("truncated editor preferences"))?;
    *bytes = rest;
    Ok(prefix)
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(unix)]
fn encode_native_path(path: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;

    path.as_os_str().as_bytes().to_owned()
}

#[cfg(unix)]
fn decode_native_path(bytes: &[u8]) -> io::Result<PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    Ok(PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
}

#[cfg(windows)]
fn encode_native_path(path: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;

    path.as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect()
}

#[cfg(windows)]
fn decode_native_path(bytes: &[u8]) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;

    let (units, remaining) = bytes.as_chunks::<2>();
    if !remaining.is_empty() {
        return Err(invalid_data("truncated Windows path in editor preferences"));
    }
    let wide: Vec<_> = units.iter().copied().map(u16::from_le_bytes).collect();
    Ok(PathBuf::from(std::ffi::OsString::from_wide(&wide)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Barrier};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The monotonic per-process scratch counter — the same
    /// coarse-clock collision fix as the hub's `scratch_root` (PR
    /// #85's macOS flake: parallel threads drawing the same
    /// nanosecond). The counter makes same-process collisions
    /// impossible.
    static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "postrust-preferences-{label}-{}-{seq}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn store(&self) -> PreferencesStore {
            PreferencesStore {
                directory: self.0.join("settings"),
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn native_paths_round_trip_without_unicode_conversion() {
        #[cfg(unix)]
        let root = {
            use std::os::unix::ffi::OsStrExt;
            PathBuf::from(std::ffi::OsStr::from_bytes(b"/projects/native-\xff"))
        };
        #[cfg(windows)]
        let root = {
            use std::os::windows::ffi::OsStringExt;
            let mut units: Vec<_> = "C:\\projects\\native-".encode_utf16().collect();
            units.extend([0xd800, 0x0061, 0xdc00]);
            PathBuf::from(std::ffi::OsString::from_wide(&units))
        };

        let settings = Preferences {
            project_directory: Some(root.clone()),
            recent_projects: vec![root],
            ..Default::default()
        };
        assert_eq!(decode(&encode(&settings).unwrap()).unwrap(), settings);
    }

    /// GIZMO-2: the snap steps round-trip through the v2 wire form,
    /// a v1 file (the pre-Phase-2 bytes) decodes with the OFF
    /// defaults and upgrades to v2 on the next write, the ladder
    /// cycle is deterministic (including the wraps and the foreign
    /// value's OFF reading), the store persists a cycled step, and
    /// a corrupt step refuses typed without replacing the file.
    #[test]
    fn the_snap_steps_round_trip_upgrade_and_refuse_corruption() {
        let scratch = Scratch::new("snap");
        let store = scratch.store();
        // The v2 round trip.
        let stepped = Preferences {
            project_directory: None,
            recent_projects: Vec::new(),
            snap_translation: 0.5,
            snap_rotation_degrees: 15.0,
            snap_scale: 0.25,
        };
        assert_eq!(decode(&encode(&stepped).unwrap()).unwrap(), stepped);
        // The v1 form decodes with the OFF defaults (backward
        // compatible): the pre-GIZMO-2 bytes a user already carries.
        let v1_bytes = {
            let mut bytes = HEADER_V1.to_vec();
            bytes.push(NATIVE_ENCODING);
            write_path(&mut bytes, None).unwrap();
            bytes.push(0);
            bytes
        };
        assert_eq!(
            decode(&v1_bytes).unwrap(),
            Preferences {
                project_directory: None,
                recent_projects: Vec::new(),
                snap_translation: 0.0,
                snap_rotation_degrees: 0.0,
                snap_scale: 0.0,
            }
        );
        // The store persists a cycled step and upgrades the file:
        // the reload carries it, and the bytes now carry the v2
        // header.
        let current = store.set_snap_step(GizmoMode::Translate, 0.5).unwrap();
        assert_eq!(current.snap_translation(), 0.5);
        assert_eq!(scratch.store().load().unwrap().snap_translation(), 0.5);
        let raw = fs::read(store.directory.join(FILE_NAME)).unwrap();
        assert!(raw.starts_with(HEADER_V2), "the save upgraded the v1 form");
        // The ladder cycle: OFF climbs to the first rung, the top
        // wraps to OFF, Comma from OFF wraps to the top, and a
        // foreign value (a hand-edited file) reads as OFF.
        assert_eq!(next_snap_step(GizmoMode::Translate, 0.0, true), 0.125);
        assert_eq!(next_snap_step(GizmoMode::Translate, 4.0, true), 0.0);
        assert_eq!(next_snap_step(GizmoMode::Translate, 0.0, false), 4.0);
        assert_eq!(next_snap_step(GizmoMode::Translate, 0.3, true), 0.125);
        assert_eq!(next_snap_step(GizmoMode::Rotate, 0.0, true), 5.0);
        assert_eq!(next_snap_step(GizmoMode::Scale, 0.0, true), 0.125);
        // A corrupt step refuses typed (NaN and negative), the file
        // untouched.
        fs::create_dir_all(&store.directory).unwrap();
        let path = store.directory.join(FILE_NAME);
        let corrupt = {
            let mut bytes = encode(&stepped).unwrap();
            let steps_at = bytes.len() - 12;
            bytes[steps_at..steps_at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
            bytes
        };
        fs::write(&path, &corrupt).unwrap();
        assert_eq!(store.load().unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(&path).unwrap(), corrupt);
        let mut negative = encode(&stepped).unwrap();
        let steps_at = negative.len() - 12;
        negative[steps_at + 4..steps_at + 8].copy_from_slice(&(-1.0f32).to_le_bytes());
        fs::write(&path, &negative).unwrap();
        assert_eq!(store.load().unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn recent_projects_are_bounded_deduplicated_and_removable_after_disappearance() {
        let scratch = Scratch::new("recent");
        let store = scratch.store();
        assert_eq!(store.load().unwrap(), Preferences::default());
        assert!(!store.directory.exists(), "loading defaults writes nothing");
        let root = scratch.0.canonicalize().unwrap();
        assert_eq!(
            store
                .set_project_directory(Some(&root))
                .unwrap()
                .project_directory(),
            Some(root.as_path())
        );
        let projects: Vec<_> = (0..MAX_RECENT + 1)
            .map(|index| {
                let project = root.join(format!("room-{index}-\u{1f3e0}"));
                fs::create_dir(&project).unwrap();
                store.record_opened_project(&project).unwrap();
                project
            })
            .collect();
        let recent = scratch.store().load().unwrap();
        assert_eq!(recent.project_directory(), Some(root.as_path()));
        let expected: Vec<_> = projects.iter().rev().take(MAX_RECENT).cloned().collect();
        assert_eq!(recent.recent_projects(), expected);
        let moved = &projects[1];
        fs::write(store.directory.join(TEMP_NAME), b"abandoned update").unwrap();
        let current = store.record_opened_project(moved).unwrap();
        assert_eq!(current.recent_projects()[0], *moved);
        assert_eq!(current.recent_projects().len(), MAX_RECENT);
        assert!(!store.directory.join(TEMP_NAME).exists());
        fs::remove_dir(moved).unwrap();
        let current = store.forget_recent_project(moved).unwrap();
        assert!(!current.recent_projects().contains(moved));
        assert_eq!(current.recent_projects().len(), MAX_RECENT - 1);
        assert_eq!(
            store
                .set_project_directory(None)
                .unwrap()
                .project_directory(),
            None
        );
        assert_eq!(
            scratch.store().load().unwrap().recent_projects(),
            current.recent_projects()
        );
    }

    #[test]
    fn concurrent_settings_instances_preserve_both_updates() {
        let scratch = Scratch::new("concurrent");
        let barrier = Arc::new(Barrier::new(2));
        let paths = [scratch.0.join("one"), scratch.0.join("two")];
        let threads = paths.each_ref().map(|path| {
            fs::create_dir(path).unwrap();
            let path = path.clone();
            let store = scratch.store();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                store.record_opened_project(&path).unwrap();
            })
        });
        for thread in threads {
            thread.join().unwrap();
        }
        let settings = scratch.store().load().unwrap();
        assert_eq!(settings.recent_projects().len(), paths.len());
        for path in paths {
            assert!(
                settings
                    .recent_projects()
                    .contains(&path.canonicalize().unwrap())
            );
        }
    }

    #[test]
    fn corrupt_or_oversized_settings_are_refused_without_replacing_them() {
        let scratch = Scratch::new("invalid");
        let store = scratch.store();
        fs::create_dir(&store.directory).unwrap();
        let path = store.directory.join(FILE_NAME);
        for bytes in [b"unknown-version".to_vec(), vec![0; MAX_FILE_BYTES + 1]] {
            fs::write(&path, &bytes).unwrap();
            assert_eq!(store.load().unwrap_err().kind(), io::ErrorKind::InvalidData);
            assert_eq!(
                store.record_opened_project(&scratch.0).unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert!(!store.directory.join(TEMP_NAME).exists());
        }
    }
}

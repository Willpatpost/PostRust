//! Build script for the optional, vendored SQLite provider (ruling DE-2,
//! Shape B). It intentionally uses only `std`: no `cc`, no `pkg-config`, no
//! build-dependencies. With `sqlite` disabled this script returns before
//! probing for a C compiler, preserving the local-only build contract.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SQLITE_DEFINES: &[&str] = &[
    "SQLITE_CORE",
    "SQLITE_DEFAULT_FOREIGN_KEYS=1",
    "SQLITE_ENABLE_API_ARMOR",
    "SQLITE_ENABLE_COLUMN_METADATA",
    "SQLITE_ENABLE_DBSTAT_VTAB",
    "SQLITE_ENABLE_FTS3",
    "SQLITE_ENABLE_FTS3_PARENTHESIS",
    "SQLITE_ENABLE_FTS5",
    "SQLITE_ENABLE_JSON1",
    "SQLITE_ENABLE_LOAD_EXTENSION=1",
    "SQLITE_ENABLE_MEMORY_MANAGEMENT",
    "SQLITE_ENABLE_RTREE",
    "SQLITE_ENABLE_STAT4",
    "SQLITE_SOUNDEX",
    "SQLITE_THREADSAFE=1",
    "SQLITE_USE_URI",
    "HAVE_USLEEP=1",
    "HAVE_ISNAN",
    "_POSIX_THREAD_SAFE_FUNCTIONS",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");
    println!("cargo:rerun-if-env-changed=CFLAGS");

    // The feature gate is a build-script gate too: a local-only build must
    // not require a compiler, inspect the vendored C, or link SQLite.
    if env::var_os("CARGO_FEATURE_SQLITE").is_none() {
        return;
    }

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let source = manifest
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .join("vendored/sqlite/sqlite3.c");
    println!("cargo:rerun-if-changed={}", source.display());
    let header = source.with_file_name("sqlite3.h");
    println!("cargo:rerun-if-changed={}", header.display());
    if !source.is_file() {
        panic!(
            "the pinned SQLite amalgamation is missing: {}",
            source.display()
        );
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let target = env::var("TARGET").expect("TARGET");
    if target.contains("windows") && target.contains("msvc") {
        compile_msvc(&source, &out, &target);
    } else {
        compile_cc(&source, &out, &target);
    }
}

fn cflags(name: &str) -> Vec<String> {
    env::var(name)
        .ok()
        .map(|value| value.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn compile_cc(source: &Path, out: &Path, target: &str) {
    let compiler = env::var_os("CC").unwrap_or_else(|| OsString::from("cc"));
    let object = "sqlite3.o";
    // Match Cargo's profile optimization, as the retired bundled build did:
    // debug `-O0`, release `-O3` (the compile-cost law, measured at E-4).
    let opt_level = env::var("OPT_LEVEL").unwrap_or_else(|_| "2".to_owned());
    let mut command = Command::new(compiler);
    command
        .current_dir(out)
        .arg("-fPIC")
        .arg(format!("-O{opt_level}"))
        .arg("-w")
        .args(cflags("CFLAGS"));
    for define in SQLITE_DEFINES {
        command.arg(format!("-D{define}"));
    }
    if !(target.contains("windows") || target.contains("wasm")) {
        command.arg("-DHAVE_LOCALTIME_R");
    }
    command.arg("-c").arg(source).arg("-o").arg(object);
    run(&mut command, "compile the vendored SQLite amalgamation");

    let archive = "libsqlite3.a";
    let ar = env::var_os("AR").unwrap_or_else(|| OsString::from("ar"));
    let mut command = Command::new(ar);
    command
        .current_dir(out)
        .arg("crus")
        .arg(archive)
        .arg(object);
    run(&mut command, "archive the vendored SQLite amalgamation");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=sqlite3");
    // Native system libraries used by the amalgamation's optional OS
    // surfaces. These are platform libraries, not registry dependencies.
    if target.contains("linux") || target.contains("android") {
        println!("cargo:rustc-link-lib=dylib=dl");
    }
    if !target.contains("windows") && !target.contains("wasm") {
        println!("cargo:rustc-link-lib=dylib=pthread");
        println!("cargo:rustc-link-lib=dylib=m");
    }
}

fn compile_msvc(source: &Path, out: &Path, target: &str) {
    let env_block = msvc_environment(target);
    let path = env_block
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("PATH"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    let cl = find_on_path("cl.exe", &path).unwrap_or_else(|| {
        panic!("MSVC cl.exe was not found after initializing the Visual Studio environment")
    });
    let lib = find_on_path("lib.exe", &path)
        .or_else(|| cl.parent().map(|dir| dir.join("lib.exe")))
        .unwrap_or_else(|| panic!("MSVC lib.exe was not found next to cl.exe"));

    let object = "sqlite3.obj";
    let static_crt = env::var("CARGO_CFG_TARGET_FEATURE")
        .ok()
        .is_some_and(|features| features.split(',').any(|feature| feature == "crt-static"));
    // The MSVC spelling of the same profile-matched optimization.
    let opt_level = env::var("OPT_LEVEL").unwrap_or_else(|_| "2".to_owned());
    let mut command = Command::new(cl);
    command
        .current_dir(out)
        .env_clear()
        .envs(env_block.iter().map(|(key, value)| (key, value)))
        .arg("/nologo")
        .arg("/c")
        .arg(if opt_level == "0" { "/Od" } else { "/O2" })
        .arg("/W3")
        .arg(if static_crt { "/MT" } else { "/MD" });
    for define in SQLITE_DEFINES {
        command.arg(format!("/D{define}"));
    }
    command.arg(format!("/Fo{object}")).arg(source);
    run(
        &mut command,
        "compile the vendored SQLite amalgamation with MSVC",
    );

    let archive = "sqlite3.lib";
    let mut command = Command::new(lib);
    command
        .current_dir(out)
        .env_clear()
        .envs(env_block.iter().map(|(key, value)| (key, value)))
        .arg("/NOLOGO")
        .arg(format!("/OUT:{archive}"))
        .arg(object);
    run(
        &mut command,
        "archive the vendored SQLite amalgamation with MSVC",
    );

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=sqlite3");
}

fn msvc_environment(target: &str) -> Vec<(String, String)> {
    let arch = if target.starts_with("aarch64") {
        "arm64"
    } else if target.starts_with("x86_64") {
        "x64"
    } else {
        "x86"
    };
    let component = if arch == "arm64" {
        "Microsoft.VisualStudio.Component.VC.Tools.ARM64"
    } else {
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64"
    };
    let program_files_x86 = env::var_os("ProgramFiles(x86)")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    let vswhere = program_files_x86.join(r"Microsoft Visual Studio\Installer\vswhere.exe");
    if !vswhere.is_file() {
        panic!("vswhere.exe was not found at {}", vswhere.display());
    }
    let output = Command::new(&vswhere)
        .args([
            OsStr::new("-latest"),
            OsStr::new("-products"),
            OsStr::new("*"),
            OsStr::new("-requires"),
            OsStr::new(component),
            OsStr::new("-property"),
            OsStr::new("installationPath"),
        ])
        .output()
        .expect("run vswhere");
    if !output.status.success() {
        panic!("vswhere failed to locate a Visual Studio C++ toolchain");
    }
    let install = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if install.is_empty() {
        panic!("no Visual Studio C++ toolchain is installed (component {component})");
    }
    let vcvars = match arch {
        "arm64" => "vcvarsarm64.bat",
        "x64" => "vcvars64.bat",
        _ => "vcvars32.bat",
    };
    let vcvars = Path::new(&install).join(r"VC\Auxiliary\Build").join(vcvars);
    if !vcvars.is_file() {
        panic!(
            "the Visual Studio environment script is missing: {}",
            vcvars.display()
        );
    }

    let script = env::temp_dir().join(format!(
        "engine-persist-vcvars-{}-{arch}.cmd",
        std::process::id()
    ));
    let text = format!("@echo off\r\ncall \"{}\" >NUL\r\nset\r\n", vcvars.display());
    fs::write(&script, text).expect("write the vcvars capture script");
    let output = Command::new("cmd.exe")
        .arg("/c")
        .arg(&script)
        .output()
        .expect("capture the Visual Studio environment");
    let _ = fs::remove_file(&script);
    if !output.status.success() {
        panic!(
            "vcvars capture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            if key.is_empty() || key.starts_with('=') {
                None
            } else {
                Some((key.to_owned(), value.to_owned()))
            }
        })
        .collect()
}

fn find_on_path(name: &str, path: &str) -> Option<PathBuf> {
    env::split_paths(path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn run(command: &mut Command, what: &str) {
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("failed to {what}: {error}"));
    if !output.status.success() {
        panic!(
            "failed to {what} (status {}):\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

//! The official spec corpus runner (DIALECT.md §6): every vendored
//! fixture (73 files, the WebAssembly 1.0 suite at `wg-1.0`) runs
//! through the crate's real path — decode, validate, instantiate,
//! execute — and every command is accounted as PASSED, DELIBERATELY
//! UNSUPPORTED (the dialect refuses the surface it uses) or
//! UNRESOLVED (a failure). The pinned manifest at the bottom is the
//! accounting table of record: the runner fails on any drift between
//! the measured run and the manifest, so neither coverage nor
//! refusals can silently change.
//!
//! Unsupported classes (DIALECT.md §2, deliberate):
//! - `module_type == "text"` cases: the text format is not the
//!   product dialect (binary-only).
//! - Modules using refused proposals (trunc_sat in conversions.wast,
//!   typed select/externref in select.wast, the reftypes elem/table
//!   shapes): the module command refuses typed, and the commands
//!   that depended on it cascade.
//! - assert_invalid modules whose refusal lands at DECODE with an
//!   unsupported-proposal kind (the spec classified them invalid;
//!   the dialect refuses the proposal earlier).

mod common;

use common::{Action, Command, WastVal, load_commands, spectest};
use engine_wasm::{
    DecodeError, Extern, Instance, InstantiateError, Module, ModuleError, Store, StoreLimits, Val,
    ValidModule, ValidateError,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// One fixture's measured outcome.
#[derive(Debug, Default, PartialEq, Eq)]
struct Outcome {
    total: usize,
    passed: usize,
    text_unsupported: usize,
    cascade_unsupported: usize,
    unresolved: Vec<String>,
}

/// The registry: named instances (register) plus spectest.
struct Registry {
    spectest: BTreeMap<String, Extern>,
    instances: BTreeMap<String, Instance>,
}

impl Registry {
    /// Resolves a module's imports positionally.
    fn resolve(
        &self,
        module: &ValidModule,
        store: &Store,
    ) -> Result<Vec<Extern>, (String, String)> {
        let mut values = Vec::new();
        for import in module.imports() {
            let found = self
                .instances
                .get(&import.module)
                .and_then(|instance| instance.export(store, &import.name))
                .or_else(|| {
                    (import.module == "spectest")
                        .then(|| self.spectest.get(&import.name))
                        .flatten()
                        .copied()
                });
            match found {
                Some(value) => values.push(value),
                None => return Err((import.module.clone(), import.name.clone())),
            }
        }
        Ok(values)
    }
}

/// The known fixture-conversion divergences (accounted, with the
/// reason — DIALECT.md §6): wabt 1.0.12 ELIDES an empty `(else)`
/// clause when compiling `(if ... (then ...) (else))`, so the
/// compiled binary lacks the else the 1.0 reference kept — the
/// source-level module is invalid (the empty else produces nothing
/// for a result-typed if) while the compiled binary is valid. The
/// engine is correct about the binary it was given.
const KNOWN_DIVERGENCES: &[(&str, u64)] = &[("if", 564), ("if", 576)];

/// Runs one fixture directory (its name, for the divergence list).
fn run_fixture(dir: &std::path::Path, name: &str) -> Outcome {
    let commands = load_commands(dir);
    let mut outcome = Outcome {
        total: commands.len(),
        ..Outcome::default()
    };
    let mut store = Store::new(StoreLimits::default());
    let mut registry = Registry {
        spectest: spectest(&mut store),
        instances: BTreeMap::new(),
    };
    // The current instance (the last successful module command).
    let mut current: Option<Instance> = None;
    // A module that refused for an unsupported proposal: the commands
    // until the next module cascade.
    let mut cascading = false;

    for entry in &commands {
        let command = &entry.command;
        let line = entry.line;
        let note = |outcome: &mut Outcome, message: String| {
            outcome.unresolved.push(format!("line {line}: {message}"));
        };
        match command {
            Command::Module { name, bytes, text } => {
                if *text {
                    outcome.text_unsupported += 1;
                    cascading = true;
                    current = None;
                    continue;
                }
                cascading = false;
                match Module::decode(bytes) {
                    Err(err) => {
                        note(
                            &mut outcome,
                            format!("module decode refused unexpectedly: {err}"),
                        );
                        current = None;
                    }
                    Ok(module) => match module.validate() {
                        Err(ValidateError::UnsupportedProposal(_)) => {
                            outcome.cascade_unsupported += 1;
                            cascading = true;
                            current = None;
                        }
                        Err(err) => {
                            note(&mut outcome, format!("module refused unexpectedly: {err}"));
                            current = None;
                        }
                        Ok(valid) => {
                            let imports = match registry.resolve(&valid, &store) {
                                Ok(imports) => imports,
                                Err((module, name)) => {
                                    note(
                                        &mut outcome,
                                        format!("module import unsatisfied: {module}.{name}"),
                                    );
                                    current = None;
                                    continue;
                                }
                            };
                            match Instance::new(&mut store, &valid, &imports) {
                                Ok(instance) => {
                                    outcome.passed += 1;
                                    current = Some(instance);
                                    if let Some(name) = name {
                                        registry.instances.insert(name.clone(), instance);
                                    }
                                }
                                Err(err) => {
                                    note(
                                        &mut outcome,
                                        format!("module instantiation refused: {err}"),
                                    );
                                    current = None;
                                }
                            }
                        }
                    },
                }
            }
            Command::Register { as_name } => match current {
                Some(instance) => {
                    registry.instances.insert(as_name.clone(), instance);
                    outcome.passed += 1;
                }
                None if cascading => outcome.cascade_unsupported += 1,
                None => note(&mut outcome, "register without a current instance".into()),
            },
            Command::Action { action }
            | Command::AssertReturn { action, .. }
            | Command::AssertTrap { action, .. }
            | Command::AssertExhaustion { action, .. }
            | Command::AssertReturnCanonicalNan { action, .. }
            | Command::AssertReturnArithmeticNan { action, .. } => {
                // Resolve the target instance (a named module, or the
                // current one). Actions run EXACTLY ONCE — several
                // have observable side effects (memory.grow).
                let target = if cascading && current.is_none() {
                    outcome.cascade_unsupported += 1;
                    continue;
                } else {
                    match &action.module {
                        Some(name) => registry.instances.get(name).copied(),
                        None => current,
                    }
                };
                let Some(instance) = target else {
                    note(&mut outcome, "action without a target instance".into());
                    continue;
                };
                match command {
                    Command::Action { .. } => match run_action(&mut store, instance, action) {
                        Ok(_) => outcome.passed += 1,
                        Err(e) => note(&mut outcome, format!("action failed: {e}")),
                    },
                    Command::AssertReturn { expected, .. } => {
                        match run_action(&mut store, instance, action) {
                            Ok(results) => {
                                let ok = results.len() == expected.len()
                                    && results
                                        .iter()
                                        .zip(expected)
                                        .all(|(actual, want)| want.matches(actual));
                                if ok {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!(
                                            "assert_return mismatch: got {results:?}, want {expected:?}"
                                        ),
                                    );
                                }
                            }
                            Err(e) => note(&mut outcome, format!("assert_return trapped: {e}")),
                        }
                    }
                    Command::AssertReturnCanonicalNan { float64, .. } => {
                        match run_action(&mut store, instance, action) {
                            Ok(results) => {
                                let want = if *float64 {
                                    WastVal::CanonicalNan64
                                } else {
                                    WastVal::CanonicalNan32
                                };
                                if results.len() == 1 && want.matches(&results[0]) {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!("canonical NaN mismatch: got {results:?}"),
                                    );
                                }
                            }
                            Err(e) => note(&mut outcome, format!("canonical NaN trapped: {e}")),
                        }
                    }
                    Command::AssertReturnArithmeticNan { float64, .. } => {
                        match run_action(&mut store, instance, action) {
                            Ok(results) => {
                                let want = if *float64 {
                                    WastVal::ArithmeticNan64
                                } else {
                                    WastVal::ArithmeticNan32
                                };
                                if results.len() == 1 && want.matches(&results[0]) {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!("arithmetic NaN mismatch: got {results:?}"),
                                    );
                                }
                            }
                            Err(e) => note(&mut outcome, format!("arithmetic NaN trapped: {e}")),
                        }
                    }
                    Command::AssertTrap { text, .. } => {
                        match run_action(&mut store, instance, action) {
                            Ok(results) => {
                                note(&mut outcome, format!("assert_trap returned: {results:?}"))
                            }
                            Err(e) => {
                                if e.to_string().contains(text.as_str()) {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!("assert_trap text mismatch: got {e}, want {text}"),
                                    );
                                }
                            }
                        }
                    }
                    Command::AssertExhaustion { text, .. } => {
                        match run_action(&mut store, instance, action) {
                            Ok(results) => note(
                                &mut outcome,
                                format!("assert_exhaustion returned: {results:?}"),
                            ),
                            Err(e) => {
                                if e.to_string().contains(text.as_str()) {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!("assert_exhaustion mismatch: got {e}, want {text}"),
                                    );
                                }
                            }
                        }
                    }
                    _ => unreachable!("the combined arm lists exactly these variants"),
                }
            }
            Command::AssertInvalid {
                bytes,
                text,
                text_module,
            } => {
                if *text_module {
                    outcome.text_unsupported += 1;
                    continue;
                }
                match Module::decode(bytes) {
                    Err(DecodeError::UnsupportedProposal(_)) => {
                        // The dialect refuses the proposal at decode;
                        // the spec classified the module invalid at
                        // validation. A deliberate stage difference,
                        // accounted (DIALECT.md §2).
                        outcome.cascade_unsupported += 1;
                    }
                    Err(err) => {
                        note(
                            &mut outcome,
                            format!("assert_invalid refused at decode: {err} (want {text})"),
                        );
                    }
                    Ok(module) => match module.validate() {
                        Err(err) if err.to_string().contains(text.as_str()) => {
                            outcome.passed += 1;
                        }
                        Err(err) => note(
                            &mut outcome,
                            format!("assert_invalid text mismatch: got {err}, want {text}"),
                        ),
                        Ok(_) => {
                            if KNOWN_DIVERGENCES
                                .iter()
                                .any(|&(fixture, line)| fixture == name && line == entry.line)
                            {
                                outcome.cascade_unsupported += 1;
                            } else {
                                note(
                                    &mut outcome,
                                    format!("assert_invalid validated (want {text})"),
                                )
                            }
                        }
                    },
                }
            }
            Command::AssertMalformed {
                bytes,
                text,
                text_module,
            } => {
                if *text_module {
                    outcome.text_unsupported += 1;
                    continue;
                }
                match Module::decode(bytes) {
                    Err(err) if err.to_string().contains(text.as_str()) => {
                        outcome.passed += 1;
                    }
                    Err(err) => note(
                        &mut outcome,
                        format!("assert_malformed text mismatch: got {err}, want {text}"),
                    ),
                    Ok(_) => note(
                        &mut outcome,
                        format!("assert_malformed decoded (want {text})"),
                    ),
                }
            }
            Command::AssertUnlinkable { bytes, text } => {
                match ValidModule::decode_and_validate(bytes) {
                    Err(ModuleError::Decode(DecodeError::UnsupportedProposal(_))) => {
                        outcome.cascade_unsupported += 1;
                    }
                    Err(ModuleError::Decode(DecodeError::UnknownOpcode(_))) => {
                        outcome.cascade_unsupported += 1;
                    }
                    Err(ModuleError::Decode(err)) => note(
                        &mut outcome,
                        format!("assert_unlinkable refused at decode: {err} (want {text})"),
                    ),
                    Err(ModuleError::Validate(err)) => note(
                        &mut outcome,
                        format!("assert_unlinkable refused at validation: {err} (want {text})"),
                    ),
                    Ok(valid) => {
                        let imports = match registry.resolve(&valid, &store) {
                            Ok(imports) => imports,
                            Err((module, name)) => {
                                // An unsatisfied import IS the
                                // unknown-import unlinkable class.
                                if text.contains("unknown import") {
                                    outcome.passed += 1;
                                } else {
                                    note(
                                        &mut outcome,
                                        format!(
                                            "assert_unlinkable import unsatisfied: {module}.{name} (want {text})"
                                        ),
                                    );
                                }
                                continue;
                            }
                        };
                        match Instance::new(&mut store, &valid, &imports) {
                            Err(err) if err.to_string().contains(text.as_str()) => {
                                outcome.passed += 1;
                            }
                            Err(err) => note(
                                &mut outcome,
                                format!("assert_unlinkable text mismatch: got {err}, want {text}"),
                            ),
                            Ok(_) => note(
                                &mut outcome,
                                format!("assert_unlinkable linked (want {text})"),
                            ),
                        }
                    }
                }
            }
            Command::AssertUninstantiable { bytes, text } => {
                match ValidModule::decode_and_validate(bytes) {
                    Err(ModuleError::Decode(DecodeError::UnsupportedProposal(_))) => {
                        outcome.cascade_unsupported += 1;
                    }
                    Err(err) => note(
                        &mut outcome,
                        format!("assert_uninstantiable refused at decode: {err}"),
                    ),
                    Ok(valid) => {
                        let imports = registry.resolve(&valid, &store).unwrap_or_default();
                        match Instance::new(&mut store, &valid, &imports) {
                            Err(InstantiateError::Trapped(trap))
                                if trap.to_string().contains(text.as_str()) =>
                            {
                                outcome.passed += 1;
                            }
                            Err(err) => note(
                                &mut outcome,
                                format!("assert_uninstantiable mismatch: got {err}, want {text}"),
                            ),
                            Ok(_) => note(
                                &mut outcome,
                                format!("assert_uninstantiable instantiated (want {text})"),
                            ),
                        }
                    }
                }
            }
        }
    }
    outcome
}

fn run_action(
    store: &mut Store,
    instance: Instance,
    action: &Action,
) -> Result<Vec<Val>, engine_wasm::Trap> {
    if action.get {
        match instance.export(store, &action.field) {
            Some(Extern::Global(global)) => Ok(vec![store.global_get(global)]),
            _ => Err(engine_wasm::Trap::Unreachable),
        }
    } else {
        let args: Vec<Val> = action.args.iter().map(|v| v.to_val()).collect();
        instance.invoke(store, &action.field, &args)
    }
}

/// The accounting manifest of record (DIALECT.md §6): per fixture —
/// (total, passed, text-unsupported, cascade-unsupported). Every
/// line moves only from a measured actual with a rationale; the
/// runner below refuses any drift, so the corpus cannot silently
/// change coverage or refusals.
const MANIFEST: &[(&str, usize, usize, usize, usize)] = &[
    // (fixture, total, passed, text-unsupported, cascade-unsupported)
    // MEASURED at the lane tree against the vendored wg-1.0 corpus;
    // every line moves only from a measured actual with a rationale.
    ("address", 243, 242, 1, 0),
    ("align", 156, 110, 46, 0),
    ("binary", 82, 82, 0, 0),
    ("binary-leb128", 81, 81, 0, 0),
    ("block", 171, 169, 2, 0),
    ("br", 84, 84, 0, 0),
    ("br_if", 118, 118, 0, 0),
    ("br_table", 168, 168, 0, 0),
    ("break-drop", 4, 4, 0, 0),
    ("call", 82, 82, 0, 0),
    ("call_indirect", 152, 141, 11, 0),
    ("comments", 4, 4, 0, 0),
    ("const", 668, 638, 30, 0),
    ("conversions", 435, 435, 0, 0),
    ("custom", 10, 10, 0, 0),
    ("data", 45, 45, 0, 0),
    ("elem", 55, 55, 0, 0),
    ("endianness", 69, 69, 0, 0),
    ("exports", 82, 82, 0, 0),
    ("f32", 2512, 2512, 0, 0),
    ("f32_bitwise", 364, 364, 0, 0),
    ("f32_cmp", 2407, 2407, 0, 0),
    ("f64", 2512, 2512, 0, 0),
    ("f64_bitwise", 364, 364, 0, 0),
    ("f64_cmp", 2407, 2407, 0, 0),
    ("fac", 7, 7, 0, 0),
    ("float_exprs", 900, 900, 0, 0),
    ("float_literals", 161, 85, 76, 0),
    ("float_memory", 90, 90, 0, 0),
    ("float_misc", 441, 441, 0, 0),
    ("forward", 5, 5, 0, 0),
    ("func", 123, 107, 16, 0),
    ("func_ptrs", 36, 36, 0, 0),
    ("globals", 78, 78, 0, 0),
    ("i32", 443, 443, 0, 0),
    ("i64", 389, 389, 0, 0),
    ("if", 151, 139, 10, 2),
    ("imports", 149, 133, 16, 0),
    ("inline-module", 1, 1, 0, 0),
    ("int_exprs", 108, 108, 0, 0),
    ("int_literals", 51, 31, 20, 0),
    ("labels", 29, 29, 0, 0),
    ("left-to-right", 96, 96, 0, 0),
    ("linking", 118, 118, 0, 0),
    ("load", 97, 84, 13, 0),
    ("local_get", 36, 36, 0, 0),
    ("local_set", 53, 53, 0, 0),
    ("local_tee", 97, 97, 0, 0),
    ("loop", 81, 79, 2, 0),
    ("memory", 71, 71, 0, 0),
    ("memory_grow", 94, 94, 0, 0),
    ("memory_redundancy", 8, 8, 0, 0),
    ("memory_size", 42, 42, 0, 0),
    ("memory_trap", 173, 173, 0, 0),
    ("names", 483, 483, 0, 0),
    ("nop", 88, 88, 0, 0),
    ("return", 84, 84, 0, 0),
    ("select", 111, 111, 0, 0),
    ("skip-stack-guard-page", 11, 11, 0, 0),
    ("stack", 5, 5, 0, 0),
    ("start", 19, 19, 0, 0),
    ("store", 68, 61, 7, 0),
    ("switch", 28, 28, 0, 0),
    ("token", 2, 0, 2, 0),
    ("traps", 36, 36, 0, 0),
    ("type", 5, 3, 2, 0),
    ("unreachable", 62, 62, 0, 0),
    ("unreached-invalid", 111, 111, 0, 0),
    ("unwind", 50, 50, 0, 0),
    ("utf8-custom-section-id", 176, 176, 0, 0),
    ("utf8-import-field", 176, 176, 0, 0),
    ("utf8-import-module", 176, 176, 0, 0),
    ("utf8-invalid-encoding", 176, 0, 176, 0),
];

#[test]
fn spec_mvp_corpus_accounts_exactly() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/spec");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the fixture root")
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    assert_eq!(dirs.len(), 73, "the vendored fixture count");

    let mut measured: Vec<(String, Outcome)> = Vec::new();
    for dir in &dirs {
        let name = dir
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .to_string();
        let outcome = run_fixture(dir, &name);
        // Every command is accounted (the law: passed + unsupported
        // + unresolved == total).
        assert_eq!(
            outcome.passed
                + outcome.text_unsupported
                + outcome.cascade_unsupported
                + outcome.unresolved.len(),
            outcome.total,
            "{name}: every command must be accounted"
        );
        measured.push((name, outcome));
    }

    let mut manifest_lines: Vec<String> = Vec::new();
    let mut all_unresolved: Vec<String> = Vec::new();
    for (name, outcome) in &measured {
        manifest_lines.push(format!(
            "| {name} | {} | {} | {} | {} | {} |",
            outcome.total,
            outcome.passed,
            outcome.text_unsupported,
            outcome.cascade_unsupported,
            outcome.unresolved.len()
        ));
        for line in &outcome.unresolved {
            all_unresolved.push(format!("{name}: {line}"));
        }
    }
    std::fs::write(
        "/tmp/opencode/spec-manifest.md",
        format!(
            "# measured manifest\n\n| fixture | total | passed | text | cascade | unresolved |\n|---|---|---|---|---|---|\n{}\n\n# unresolved\n{}\n",
            manifest_lines.join("\n"),
            all_unresolved.join("\n")
        ),
    )
    .expect("write the measured manifest");

    // The pinned manifest governs (empty while measuring: the first
    // run produces the table above for review before pinning).
    if !MANIFEST.is_empty() {
        assert_eq!(
            measured.len(),
            MANIFEST.len(),
            "the manifest and the fixture set must agree"
        );
        for ((name, outcome), (want_name, total, passed, text, cascade)) in
            measured.iter().zip(MANIFEST)
        {
            assert_eq!(name, want_name);
            assert_eq!(outcome.total, *total, "{name}: total");
            assert_eq!(outcome.passed, *passed, "{name}: passed");
            assert_eq!(outcome.text_unsupported, *text, "{name}: text");
            assert_eq!(outcome.cascade_unsupported, *cascade, "{name}: cascade");
            assert!(
                outcome.unresolved.is_empty(),
                "{name}: unresolved — {}",
                outcome.unresolved.join("; ")
            );
        }
    } else {
        // While unmeasured: no fixture may carry unresolved commands
        // silently — the run either accounts everything or reports.
        if !all_unresolved.is_empty() {
            panic!(
                "unresolved corpus commands (the manifest is not yet \
                 pinned; resolve or account them):\n{}",
                all_unresolved.join("\n")
            );
        }
    }
}

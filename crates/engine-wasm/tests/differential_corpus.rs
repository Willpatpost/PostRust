//! The frozen differential corpus's replay (PERMANENT — no oracle
//! needed): the seeded generator reproduces every module from its
//! seed; this test runs the house engine against the outcomes the
//! differential campaign recorded (wasmi-agreed, DIALECT.md §7).
//! A divergence from the recorded expectations is a REGRESSION —
//! the campaign's findings stay enforceable after the oracle's
//! removal.

mod common;

use common::gen_module;
use engine_wasm::{Instance, Store, StoreLimits, Val};

/// The house FNV-1a over the memory's first page (the campaign's
/// digest — identical to the campaign's).
fn fnv_page(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes.iter().take(65536) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100_0000_01B3);
    }
    hash
}

#[test]
fn frozen_differential_corpus_replays_exactly() {
    let corpus = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/differential/corpus.txt"
    ))
    .expect("the frozen corpus");
    // seed -> (module state): the corpus lines are grouped per seed,
    // in campaign order (three invokes then the memory digest).
    let mut expectations: Vec<(u64, [i32; 2], String)> = Vec::new();
    let mut digests: Vec<(u64, u64)> = Vec::new();
    for line in corpus.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let mut fields = line.split_whitespace();
        let seed: u64 = fields.next().expect("seed").parse().expect("a seed");
        let second = fields.next().expect("a field");
        if second == "mem" {
            let digest: u64 = fields.next().expect("digest").parse().expect("a digest");
            digests.push((seed, digest));
        } else {
            let a: i32 = second.parse().expect("arg a");
            let b: i32 = fields.next().expect("arg b").parse().expect("arg b");
            let outcome = fields.next().expect("the outcome").to_string();
            expectations.push((seed, [a, b], outcome));
        }
    }
    assert!(
        !expectations.is_empty() && !digests.is_empty(),
        "the corpus carries both outcomes and digests"
    );

    // Group per seed, invoke in the recorded order, compare.
    let mut by_seed: std::collections::BTreeMap<u64, Vec<([i32; 2], String)>> =
        std::collections::BTreeMap::new();
    for (seed, args, outcome) in expectations {
        by_seed.entry(seed).or_default().push((args, outcome));
    }

    for (seed, cases) in &by_seed {
        let generated = gen_module(*seed);
        let module = engine_wasm::ValidModule::decode_and_validate(&generated.bytes)
            .unwrap_or_else(|e| panic!("seed {seed}: the generator's module must stay valid: {e}"));
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[])
            .unwrap_or_else(|e| panic!("seed {seed}: instantiation: {e}"));
        for &(args, ref expected) in cases {
            let outcome = match instance.invoke(
                &mut store,
                "test",
                &[Val::I32(args[0]), Val::I32(args[1])],
            ) {
                Ok(results) => format!(
                    "ok:{}",
                    match results[0] {
                        Val::I32(v) => v as u32 as u64,
                        other => panic!("seed {seed}: the result type {other:?}"),
                    }
                ),
                Err(trap) => {
                    let message = trap.to_string();
                    let class = if message.contains("out of bounds") {
                        "oob"
                    } else if message.contains("divide by zero") {
                        "div0"
                    } else if message.contains("integer overflow") {
                        "overflow"
                    } else if message.contains("invalid conversion") {
                        "conv"
                    } else if message.contains("unreachable") {
                        "unreachable"
                    } else if message.contains("exhausted") {
                        "exhaustion"
                    } else {
                        "other"
                    };
                    format!("trap:{class}")
                }
            };
            assert_eq!(
                &outcome, expected,
                "seed {seed} args ({}, {}): a frozen-campaign regression",
                args[0], args[1]
            );
        }
        // The memory digest after the seed's invocation sequence.
        let Some(engine_wasm::Extern::Memory(memory)) = instance.export(&store, "mem") else {
            panic!("seed {seed}: the memory export");
        };
        let page = store.memory_read(memory, 0, 65536).expect("the first page");
        let digest = fnv_page(page);
        let want = digests
            .iter()
            .find(|&&(s, _)| s == *seed)
            .map(|&(_, d)| d)
            .unwrap_or_default();
        assert_eq!(digest, want, "seed {seed}: the memory digest regressed");
    }
}

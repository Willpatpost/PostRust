//! The house WebAssembly interpreter (Wave-2a, the scripting ladder's
//! ruled mechanism: FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings ruling 1 — hand-rolled, pure
//! safe Rust, `wasmi` never a dependency, the whole crate permanently
//! ZERO-dependency).
//!
//! The dialect is **WebAssembly 1.0 (MVP), binary format only**. The
//! complete contract — the admitted surface, every refused proposal with
//! its typed refusal kind, the deterministic NaN and resource-accounting
//! choices at observable host boundaries, and the four DISTINCT failure
//! stages — is [`DIALECT.md`](../DIALECT.md) at this crate's root. That
//! table precedes the code and the tests cite it; nothing outside the
//! admitted surface executes, and every refusal is typed, never a panic
//! and never silent misbehavior.
//!
//! # The four failure stages
//!
//! Decoding produces the module structure or a decode refusal (malformed
//! binaries and unsupported proposals, DIALECT.md §5); validation
//! type-checks it (value/control stacks, indices, constant expressions);
//! instantiation links imports, allocates store entities, initializes
//! segments and runs the start function, or refuses typed; invocation
//! runs instructions and either yields values or traps — traps are the
//! spec's runtime failures plus the typed resource exhaustion of
//! DIALECT.md §4, and they unwind the invocation atomically.
//!
//! # Determinism
//!
//! Identical bytes, store limits and inputs produce bit-identical
//! execution on every platform: MVP float semantics are exactly
//! specified (no libm on any path), every NaN-producing operation
//! yields the canonical positive quiet NaN (the spec permits any `nans`
//! element; the house pins the canonical one), and there is no hash
//! map or ambient state on any execution path. See DIALECT.md §3 for
//! the full record against the specification and the engine's
//! finite-input policy.

#[cfg(test)]
pub(crate) mod testkit;

pub mod decode;
pub mod exec;
pub mod instance;
pub mod instr;
pub mod store;
pub mod types;
pub mod validate;

pub use decode::{DecodeError, Module};
pub use exec::Trap;
pub use instance::InstantiateError;
pub use store::{
    ExhaustionKind, Extern, Func, Global, Instance, Memory, Store, StoreLimits, Table,
};
pub use validate::{ModuleError, ValidModule, ValidateError};

pub use instr::{BlockType, Instruction, MemArg};
pub use types::{
    FuncType, GlobalType, Limits, MemoryType, Mutability, TableElemType, TableType, Val, ValType,
    WASM_MAX_PAGES, WASM_PAGE_SIZE,
};

#[cfg(test)]
mod runtime_tests {
    //! The runtime battery (DIALECT.md §3/§4 enforcement): decode →
    //! validate → instantiate → invoke, exercising the deterministic
    //! float/NaN choices, the trap taxonomy, trap atomicity, memory
    //! growth, recursion/exhaustion, and the resource limits. Every
    //! case cites the dialect table row it protects.

    use crate::exec::Trap;
    use crate::store::{Extern, Store, StoreLimits};
    use crate::types::{Mutability, Val, ValType};
    use crate::{Instance, ValidModule};

    /// A store + instance over a one-function module with the export
    /// "f" and optional extra locals (as (count, type) runs).
    fn setup_with_locals(
        body: &[u8],
        params: &[u8],
        results: &[u8],
        local_runs: &[u8],
    ) -> (Store, Instance) {
        // local_runs: flattened (count, type) pairs, WITHOUT the
        // locals-vec count byte (the helper emits it).
        let mut body_bytes = Vec::with_capacity(1 + local_runs.len() + body.len());
        body_bytes.push((local_runs.len() / 2) as u8);
        body_bytes.extend_from_slice(local_runs);
        body_bytes.extend_from_slice(body);
        let mut b = crate::testkit::Bin::new();
        let mut code = vec![0x01, body_bytes.len() as u8];
        code.extend_from_slice(&body_bytes);
        b.section(
            1,
            &crate::testkit::Bin::type_section_payload(params, results),
        );
        b.section(3, &[0x01, 0x00]);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x00]);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[]).expect("instantiates");
        (store, instance)
    }

    /// A store + instance over a module, with the export "f".
    fn setup(body: &[u8], params: &[u8], results: &[u8]) -> (Store, Instance) {
        setup_with_locals(body, params, results, &[])
    }

    /// DIALECT.md §3: arithmetic results are exact IEEE values; NaN
    /// results are the canonical element; min/max follow the 1.0
    /// rules (NaN → canonical; the zeroes rule), NOT Rust's skip-NaN
    /// semantics.
    #[test]
    fn float_determinism_canonical_nan_and_minmax() {
        // NaN input propagates as canonical.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x92, 0x0B], // local.get 0; local.get 1; f32.add; end
            &[0x7D, 0x7D],
            &[0x7D],
        );
        let nan = f32::from_bits(0x7FA0_0000); // a NON-canonical NaN payload
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(nan), Val::F32(1.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(f32::from_bits(0x7FC0_0000))]);

        // 0/0 → canonical NaN.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x95, 0x0B], // f32.div
            &[0x7D, 0x7D],
            &[0x7D],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(0.0), Val::F32(0.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(f32::from_bits(0x7FC0_0000))]);

        // min(+0, −0) = −0; max(−0, +0) = +0; min(NaN, 1) = canonical.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x96, 0x0B], // f32.min
            &[0x7D, 0x7D],
            &[0x7D],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(0.0), Val::F32(-0.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(-0.0)]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(f32::NAN), Val::F32(1.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(f32::from_bits(0x7FC0_0000))]);

        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x97, 0x0B], // f32.max
            &[0x7D, 0x7D],
            &[0x7D],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-0.0), Val::F32(0.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(0.0)]);

        // copysign is a bit operation: payloads (and NaN-ness) pass
        // through untouched, sign taken from the second operand.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x98, 0x0B], // f32.copysign
            &[0x7D, 0x7D],
            &[0x7D],
        );
        let nan = f32::from_bits(0x7FA0_0000);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(nan), Val::F32(-1.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(f32::from_bits(0xFFA0_0000))]);

        // sqrt is the IEEE-exact operation (−0 and negative results).
        let (mut store, instance) = setup(&[0x20, 0x00, 0x91, 0x0B], &[0x7D], &[0x7D]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-0.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(-0.0)]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-1.0)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(f32::from_bits(0x7FC0_0000))]);

        // roundTiesToEven.
        let (mut store, instance) = setup(&[0x20, 0x00, 0x90, 0x0B], &[0x7D], &[0x7D]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(2.5)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(2.0)]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(1.5)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(2.0)]);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-2.5)])
            .expect("ok");
        assert_eq!(out, vec![Val::F32(-2.0)]);
    }

    /// DIALECT.md §3: integer division edges — zero divisor traps,
    /// MIN/−1 traps, MIN%−1 is 0; wrapping arithmetic never panics.
    #[test]
    fn integer_division_edges() {
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x6D, 0x0B], // i32.div_s
            &[0x7F, 0x7F],
            &[0x7F],
        );
        let err = instance
            .invoke(&mut store, "f", &[Val::I32(1), Val::I32(0)])
            .unwrap_err();
        assert_eq!(err, Trap::IntegerDivideByZero);
        assert!(err.to_string().contains("integer divide by zero"));
        let err = instance
            .invoke(&mut store, "f", &[Val::I32(i32::MIN), Val::I32(-1)])
            .unwrap_err();
        assert_eq!(err, Trap::IntegerOverflow);
        assert!(err.to_string().contains("integer overflow"));

        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x6F, 0x0B], // i32.rem_s
            &[0x7F, 0x7F],
            &[0x7F],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(i32::MIN), Val::I32(-1)])
            .expect("MIN % −1 is 0, not a trap");
        assert_eq!(out, vec![Val::I32(0)]);

        // Wrapping multiply/add never panic.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x6C, 0x0B], // i32.mul
            &[0x7F, 0x7F],
            &[0x7F],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(i32::MAX), Val::I32(2)])
            .expect("wraps");
        assert_eq!(out, vec![Val::I32(-2)]);

        // Shift counts are mod 32.
        let (mut store, instance) = setup(
            &[0x20, 0x00, 0x20, 0x01, 0x74, 0x0B], // i32.shl
            &[0x7F, 0x7F],
            &[0x7F],
        );
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(1), Val::I32(33)])
            .expect("mod 32");
        assert_eq!(out, vec![Val::I32(2)]);
    }

    /// DIALECT.md §3: float→int conversions trap on NaN and
    /// out-of-range (never saturate); the exact boundary values pass.
    #[test]
    fn float_to_int_traps_never_saturates() {
        let (mut store, instance) = setup(&[0x20, 0x00, 0xA8, 0x0B], &[0x7D], &[0x7F]);
        let err = instance
            .invoke(&mut store, "f", &[Val::F32(f32::NAN)])
            .unwrap_err();
        assert_eq!(err, Trap::InvalidConversionToInteger);
        assert!(err.to_string().contains("invalid conversion to integer"));
        let err = instance
            .invoke(&mut store, "f", &[Val::F32(2_147_483_648.0)])
            .unwrap_err();
        assert_eq!(err, Trap::IntegerOverflow);
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-2_147_483_648.0)])
            .expect("the exact bound passes");
        assert_eq!(out, vec![Val::I32(i32::MIN)]);
        // A fractional value inside the range truncates.
        let out = instance
            .invoke(&mut store, "f", &[Val::F32(-1.9)])
            .expect("truncates toward zero");
        assert_eq!(out, vec![Val::I32(-1)]);
    }

    /// DIALECT.md §1.2: control flow — blocks, loops, br, br_table —
    /// compute correctly through the label stack.
    #[test]
    fn control_flow_computes() {
        // A counting loop inside a block: sum 1..=10. Locals: 0 = the
        // param, 1 = i, 2 = sum. Inside the if, depth 0 = the if, 1 =
        // the loop, 2 = the enclosing block (the exit).
        let body: &[u8] = &[
            0x41, 0x00, 0x21, 0x02, // sum = 0
            0x41, 0x01, 0x21, 0x01, // i = 1
            0x02, 0x40, // block (the exit target)
            0x03, 0x40, // loop
            0x20, 0x01, 0x41, 0x0A, 0x4B, // i > 10?
            0x04, 0x40, // if
            0x0C, 0x02, // br 2 → the block (exit the loop)
            0x0B, // end if
            0x20, 0x02, 0x20, 0x01, 0x6A, 0x21, 0x02, // sum += i
            0x20, 0x01, 0x41, 0x01, 0x6A, 0x21, 0x01, // i += 1
            0x0C, 0x00, // br 0 → the loop
            0x0B, // end loop
            0x0B, // end block
            0x20, 0x02, 0x0B, // sum
        ];
        let (mut store, instance) =
            setup_with_locals(body, &[0x7F], &[0x7F], &[0x02, 0x7F, 0x02, 0x7F]);
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(0)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(55)]);

        // br_table: the canonical dispatch idiom — each arm's landing
        // zone is the code after its block's end, and the arms return
        // through the function label (the default falls out of the
        // outermost block).
        let body: &[u8] = &[
            0x02, 0x40, // block $default (B0)
            0x02, 0x40, // block $arm2 (B1)
            0x02, 0x40, // block $arm1 (B2)
            0x20, 0x00, // local.get 0 (the selector)
            0x0E, 0x02, 0x00, 0x01, 0x02, // br_table [arm1(0), arm2(1)], default(2)
            0x0B, // end $arm1 — the arm1 landing (inside $arm2)
            0x41, 0x01, 0x0C, 0x02, // 1; br 2 (the function label → return)
            0x0B, // end $arm2 — the arm2 landing (inside $default)
            0x41, 0x02, 0x0C, 0x01, // 2; br 1 (the function label → return)
            0x0B, // end $default — the default landing (function level)
            0x41, 0x00, // 0 (falls to the function end)
            0x0B,
        ];
        let (mut store, instance) = setup(body, &[0x7F], &[0x7F]);
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(0)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(1)], "selector 0 → arm 1");
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(1)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(2)], "selector 1 → arm 2");
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(9)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(0)], "the default");
    }

    /// DIALECT.md §1.2/§5: calls recurse; the call-depth limit is a
    /// typed exhaustion with the corpus's message; deep-but-legal
    /// recursion passes.
    #[test]
    fn recursion_and_call_depth_exhaustion() {
        // fac(n): if n <= 1 { 1 } else { n * fac(n-1) }
        let body: &[u8] = &[
            0x20, 0x00, 0x41, 0x01, 0x4D, // n <= 1
            0x04, 0x7F, // if (result i32)
            0x41, 0x01, // 1
            0x05, // else
            0x20, 0x00, 0x20, 0x00, 0x41, 0x01, 0x6B, 0x10, 0x00, 0x6C, // n * fac(n-1)
            0x0B, 0x0B, // end if, end func
        ];
        let (mut store, instance) = setup(body, &[0x7F], &[0x7F]);
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(10)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(3_628_800)]);

        // Runaway recursion: the typed exhaustion, "call stack
        // exhausted".
        let body: &[u8] = &[0x10, 0x00, 0x0B]; // call 0 (self); end
        let (mut store, instance) = setup(body, &[], &[]);
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert!(matches!(err, Trap::Exhaustion(_)));
        assert!(err.to_string().contains("call stack exhausted"));

        // A depth JUST inside the limit succeeds (100-deep chain).
        // f(n): if n == 0 { 0 } else { f(n-1) }
        let body: &[u8] = &[
            0x20, 0x00, 0x45, // n == 0?
            0x04, 0x7F, 0x41, 0x00, 0x05, // if: 0 else:
            0x20, 0x00, 0x41, 0x01, 0x6B, 0x10, 0x00, // f(n-1)
            0x0B, 0x0B,
        ];
        let (mut store, instance) = setup(body, &[0x7F], &[0x7F]);
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(100)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(0)]);
    }

    /// A one-function module builder for the memory/indirect tests:
    /// type section, one own function with locals + body, optional
    /// table/memory/elem sections, and exports (name, kind-byte,
    /// index).
    fn module_full(
        params: &[u8],
        results: &[u8],
        body: &[u8],
        extra: &[(u8, Vec<u8>)],
        exports: &[(&str, u8, u32)],
    ) -> ValidModule {
        let mut b = crate::testkit::Bin::new();
        b.section(
            1,
            &crate::testkit::Bin::type_section_payload(params, results),
        );
        b.section(3, &[0x01, 0x00]);
        for (id, payload) in extra {
            b.section(*id, payload);
        }
        let mut export_payload = vec![exports.len() as u8];
        for (name, kind, index) in exports {
            export_payload.push(name.len() as u8);
            export_payload.extend_from_slice(name.as_bytes());
            export_payload.push(*kind);
            export_payload.push(*index as u8);
        }
        b.section(7, &export_payload);
        let mut code = vec![0x01];
        code.push(1 + body.len() as u8);
        code.push(0x00);
        code.extend_from_slice(body);
        b.section(10, &code);
        ValidModule::decode_and_validate(&b.finish()).expect("valid")
    }

    fn run(module: &ValidModule, args: &[Val]) -> Result<Vec<Val>, Trap> {
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, module, &[]).expect("instantiates");
        instance.invoke(&mut store, "f", args)
    }

    /// DIALECT.md §1.2/§3: memory — bounds-checked little-endian
    /// access with static offsets, growth returning −1 on refusal,
    /// zero-filled grown pages.
    #[test]
    fn memory_access_and_growth() {
        // store16 0x1234 at 65534 (the page's last slot), load16_u it
        // back (0x1234 = LEB 0xB4 0x24).
        let body: &[u8] = &[
            0x41, 0x00, // i32.const 0 (the address; the offset carries 65534)
            0x41, 0xB4, 0x24, // i32.const 0x1234
            0x3B, 0x01, 0x7E, // i32.store16 align=1 offset=65534
            0x41, 0x00, // i32.const 0
            0x2F, 0x01, 0x7E, // i32.load16_u align=1 offset=65534
            0x0B,
        ];
        let module = module_full(
            &[],
            &[0x7F],
            body,
            &[(5, vec![0x01, 0x00, 0x01])],
            &[("f", 0, 0), ("m", 2, 0)],
        );
        let out = run(&module, &[]).expect("ok");
        assert_eq!(out, vec![Val::I32(0x1234)]);

        // An out-of-bounds store (address 65535, width 2) traps; the
        // storing function is void (65535 = LEB 0xFF 0xFF 0x03).
        let body: &[u8] = &[
            0x41, 0xFF, 0xFF, 0x03, // i32.const 65535
            0x41, 0xB4, 0x24, // 0x1234
            0x3B, 0x01, 0x00, // i32.store16 at 65535 → out of bounds
            0x0B,
        ];
        let module = module_full(
            &[],
            &[],
            body,
            &[(5, vec![0x01, 0x00, 0x01])],
            &[("f", 0, 0)],
        );
        let err = run(&module, &[]).unwrap_err();
        assert_eq!(err, Trap::OutOfBoundsMemoryAccess);

        // Growth: the fresh page reads zero; growth past the declared
        // max returns −1, never a trap.
        let body: &[u8] = &[
            0x41, 0x01, 0x40, 0x00, // grow 1 → old size (0)
            0x1A, // drop
            0x41, 0x80, 0x80, 0x04, // address 65536
            0x2D, 0x00, 0x00, // i32.load8_u → 0 (zero-filled)
            0x0B,
        ];
        let module = module_full(
            &[],
            &[0x7F],
            body,
            &[(5, vec![0x01, 0x01, 0x01, 0x02])],
            &[("f", 0, 0)],
        );
        let out = run(&module, &[]).expect("ok");
        assert_eq!(out, vec![Val::I32(0)]);

        let body: &[u8] = &[
            0x41, 0x02, 0x40, 0x00, // grow 2 with max 2 total → −1
            0x0B,
        ];
        let module = module_full(
            &[],
            &[0x7F],
            body,
            &[(5, vec![0x01, 0x01, 0x01, 0x02])],
            &[("f", 0, 0)],
        );
        let out = run(&module, &[]).expect("ok");
        assert_eq!(out, vec![Val::I32(-1)]);
    }

    /// DIALECT.md §3 (trap atomicity): the store's observable memory
    /// keeps exactly the pre-trap effects.
    #[test]
    fn trap_atomicity_keeps_pre_trap_effects() {
        let body: &[u8] = &[
            0x41, 0x00, 0x41, 0xAB, 0x01, 0x3A, 0x00, 0x00, // store8 0xAB at 0
            0x41, 0x80, 0x80, 0x04, 0x41, 0xCD, 0x01, 0x3A, 0x00,
            0x00, // store8 0xCD at 65536 → trap
            0x0B,
        ];
        let module = module_full(
            &[],
            &[],
            body,
            &[(5, vec![0x01, 0x00, 0x01])],
            &[("f", 0, 0), ("m", 2, 0)],
        );
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[]).expect("instantiates");
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert_eq!(err, Trap::OutOfBoundsMemoryAccess);
        let Some(Extern::Memory(memory)) = instance.export(&store, "m") else {
            panic!("the memory export exists");
        };
        assert_eq!(store.memory_read(memory, 0, 1), Some(&[0xAB][..]));
        assert_eq!(
            store.memory_read(memory, 1, 1),
            Some(&[0x00][..]),
            "the trapping write did not land"
        );
    }

    /// DIALECT.md §1.2/§5: call_indirect — a working indirect call,
    /// the uninitialized-element (null slot) and undefined-element
    /// (out of bounds) traps, and the type mismatch.
    #[test]
    fn call_indirect_traps_and_works() {
        // A module with: type 0 = [i32] -> [i32]; func 0 doubles its
        // argument; a table of 2 with func 0 at slot 1; func 1 (the
        // export "f") does call_indirect type 0 on its parameter.
        let mut b = crate::testkit::Bin::new();
        b.section(1, &[0x01, 0x60, 0x01, 0x7F, 0x01, 0x7F]);
        b.section(3, &[0x02, 0x00, 0x00]);
        b.section(4, &[0x01, 0x70, 0x00, 0x02]); // table 2
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x01]);
        // elem: table 0, func 0 at index 1 (the elem section follows
        // export; the segment carries its table index first)
        b.section(9, &[0x01, 0x00, 0x41, 0x01, 0x0B, 0x01, 0x00]);
        let mut code = vec![0x02];
        let callee: &[u8] = &[0x20, 0x00, 0x20, 0x00, 0x6A, 0x0B]; // n + n
        let caller: &[u8] = &[
            0x20, 0x00, 0x20, 0x00, 0x11, 0x00, 0x00,
            0x0B,
            // local.get 0 (the arg); local.get 0 (the index); call_indirect 0
        ];
        code.push(1 + callee.len() as u8);
        code.extend_from_slice(&[0x00]);
        code.extend_from_slice(callee);
        code.push(1 + caller.len() as u8);
        code.extend_from_slice(&[0x00]);
        code.extend_from_slice(caller);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[]).expect("instantiates");
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(1)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(2)], "arg 1 through the doubling callee");
        // Slot 0 is null: the uninitialized-element trap with the
        // index.
        let err = instance
            .invoke(&mut store, "f", &[Val::I32(0)])
            .unwrap_err();
        assert_eq!(err, Trap::UninitializedElement(0));
        assert!(err.to_string().contains("uninitialized element 0"));
        // Index outside the table: undefined element.
        let err = instance
            .invoke(&mut store, "f", &[Val::I32(9)])
            .unwrap_err();
        assert_eq!(err, Trap::UndefinedElement);

        // A type mismatch through the table: the caller expects type
        // 1 ([] -> [i64]) but slot 0 holds a type-0 function.
        let mut b = crate::testkit::Bin::new();
        b.section(1, &[0x02, 0x60, 0x00, 0x01, 0x7F, 0x60, 0x00, 0x01, 0x7E]);
        // func 0 (the table occupant, type 0) and func 1 (the caller,
        // type 1).
        b.section(3, &[0x02, 0x00, 0x01]);
        b.section(4, &[0x01, 0x70, 0x00, 0x01]);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x01]);
        b.section(9, &[0x01, 0x00, 0x41, 0x00, 0x0B, 0x01, 0x00]);
        let occupant: &[u8] = &[0x41, 0x00, 0x0B]; // i32.const 0
        let caller: &[u8] = &[0x41, 0x00, 0x11, 0x01, 0x00, 0x0B];
        let mut code = vec![0x02];
        for body in [occupant, caller] {
            code.push(1 + body.len() as u8);
            code.push(0x00);
            code.extend_from_slice(body);
        }
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[]).expect("instantiates");
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert_eq!(err, Trap::IndirectCallTypeMismatch);
        assert!(err.to_string().contains("indirect call type mismatch"));
    }

    /// RED (low 8): a host callback's results are validated against
    /// its declared signature — a wrong arity or type is a typed
    /// refusal, never operand-stack corruption or a panic (the host
    /// is the caller's responsibility; the engine is the boundary).
    #[test]
    fn host_callback_results_are_boundary_checked() {
        let mut b = crate::testkit::Bin::new();
        // type 0: [] -> [i32]; the module imports it and returns its
        // result.
        b.section(1, &[0x01, 0x60, 0x00, 0x01, 0x7F]);
        b.section(2, &[0x01, 0x01, b'e', 0x01, b'd', 0x00, 0x00]);
        let (funcs, code) = crate::testkit::Bin::func_code(&[0x10, 0x00, 0x0B]);
        b.section(3, &funcs);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x01]);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");

        // A host function DECLARING [] -> [i32] but returning an i64.
        let mut store = Store::new(StoreLimits::default());
        let lying = store.new_host_func(
            crate::types::FuncType {
                params: vec![],
                results: vec![ValType::I32],
            },
            std::rc::Rc::new(|_args: &[Val]| Ok(vec![Val::I64(7)])),
        );
        let instance = Instance::new(&mut store, &module, &[lying]).expect("links");
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert!(
            matches!(err, Trap::IndirectCallTypeMismatch),
            "typed, got {err}"
        );

        // And one returning the wrong ARITY (nothing).
        let mut store = Store::new(StoreLimits::default());
        let empty = store.new_host_func(
            crate::types::FuncType {
                params: vec![],
                results: vec![ValType::I32],
            },
            std::rc::Rc::new(|_args: &[Val]| Ok(vec![])),
        );
        let instance = Instance::new(&mut store, &module, &[empty]).expect("links");
        let err = instance.invoke(&mut store, "f", &[]).unwrap_err();
        assert!(
            matches!(err, Trap::IndirectCallTypeMismatch),
            "typed, got {err}"
        );
    }

    /// RED (medium 6): an imported memory's pages are counted ONCE
    /// (at its definition/creation) — importing must not add them
    /// again (a tight store budget must not refuse a valid import
    /// of a memory that already fits).
    #[test]
    fn imported_memory_pages_count_once() {
        // A module importing a memory (min 1) and exporting a
        // function reading its size.
        let mut b = crate::testkit::Bin::new();
        let (funcs, code) = crate::testkit::Bin::func_code(&[0x3F, 0x00, 0x0B]);
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[0x7F]));
        // import "m"."mem" memory (min 1).
        b.section(
            2,
            &[0x01, 0x01, b'm', 0x03, b'm', b'e', b'm', 0x02, 0x00, 0x01],
        );
        b.section(3, &funcs);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x00]);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");

        // The store's ENTIRE page budget is the memory itself.
        let mut store = Store::new(StoreLimits {
            memory_pages: 1,
            ..StoreLimits::default()
        });
        let host_memory = store.define_memory(1, None).unwrap();
        let imports = [Extern::Memory(host_memory)];
        let instance = Instance::new(&mut store, &module, &imports)
            .expect("the import fits the budget (counted once)");
        let out = instance.invoke(&mut store, "f", &[]).expect("ok");
        assert_eq!(out, vec![Val::I32(1)], "the memory is 1 page");
    }

    /// RED (high 4): a FAILED instantiation must leave the store
    /// exactly as before — no leaked entities, no leaked page budget
    /// (repeated hostile failures must not consume the store; the
    /// same failure repeats, not a budget refusal).
    #[test]
    fn failed_instantiation_rolls_the_store_back() {
        // A module with memory min 1 and an out-of-bounds data
        // segment: instantiation refuses on the segment. The store's
        // budget (2 pages, 1 consumed by a host memory) leaves room
        // for exactly one such module memory — the SECOND attempt
        // must fail on the segment again, not on a leaked budget.
        let mut b = crate::testkit::Bin::new();
        let (funcs, code) = crate::testkit::Bin::func_code(&[0x0B]);
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(5, &[0x01, 0x00, 0x01]); // memory 1
        // data at 0x10000 (out of bounds for 1 page).
        b.section(10, &code);
        b.section(
            11,
            &[0x01, 0x00, 0x41, 0x80, 0x80, 0x04, 0x0B, 0x01, 0x61], // memidx 0; i32.const 65536; 1 byte
        );
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits {
            memory_pages: 2,
            ..StoreLimits::default()
        });
        store.define_memory(1, None).unwrap(); // the host memory: 1 page of the budget
        for _ in 0..2 {
            let err = Instance::new(&mut store, &module, &[]).unwrap_err();
            assert!(
                matches!(
                    err,
                    crate::instance::InstantiateError::DataSegmentDoesNotFit
                ),
                "the segment refusal every time, got {err}"
            );
        }
    }

    /// DIALECT.md §4: the store limits — a module whose memory min
    /// exceeds the store budget refuses instantiation typed.
    #[test]
    fn store_limit_refuses_instantiation_typed() {
        let mut b = crate::testkit::Bin::new();
        b.section(5, &[0x01, 0x00, 0x02]); // memory 2
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits {
            memory_pages: 1,
            ..StoreLimits::default()
        });
        let err = Instance::new(&mut store, &module, &[]).unwrap_err();
        assert!(matches!(
            err,
            crate::instance::InstantiateError::ExceedsStoreLimit(_)
        ));
    }

    /// DIALECT.md §4: host functions — the capability-minimal surface
    /// (arguments in, results out, no store access).
    #[test]
    fn host_functions_round_trip() {
        let mut b = crate::testkit::Bin::new();
        // type 0: [i32] -> [i32]; the module imports it and calls it.
        b.section(1, &[0x01, 0x60, 0x01, 0x7F, 0x01, 0x7F]);
        b.section(
            2,
            &[0x01, 0x01, b'e', 0x01, b'd', 0x00, 0x00], // import "e"."d" func 0
        );
        let caller: &[u8] = &[
            0x20, 0x00, 0x10, 0x00, 0x0B, // local.get 0; call 0; end
        ];
        let (funcs, code) = crate::testkit::Bin::func_code(caller);
        b.section(3, &funcs);
        b.section(7, &[0x01, 0x01, b'f', 0x00, 0x01]);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits::default());
        let double = store.new_host_func(
            crate::types::FuncType {
                params: vec![ValType::I32],
                results: vec![ValType::I32],
            },
            std::rc::Rc::new(|args: &[Val]| {
                Ok(vec![Val::I32(match args[0] {
                    Val::I32(v) => v.wrapping_mul(2),
                    _ => 0,
                })])
            }),
        );
        let instance = Instance::new(&mut store, &module, &[double]).expect("instantiates");
        let out = instance
            .invoke(&mut store, "f", &[Val::I32(1)])
            .expect("ok");
        assert_eq!(out, vec![Val::I32(2)], "arg 1 through the doubling callee");

        // An import type mismatch refuses typed.
        let wrong = store.new_host_func(
            crate::types::FuncType {
                params: vec![],
                results: vec![],
            },
            std::rc::Rc::new(|_args: &[Val]| Ok(vec![])),
        );
        let err = Instance::new(&mut store, &module, &[wrong]).unwrap_err();
        assert_eq!(
            err,
            crate::instance::InstantiateError::IncompatibleImportType
        );
        assert!(err.to_string().contains("incompatible import type"));

        // A missing import names it.
        let err = Instance::new(&mut store, &module, &[]).unwrap_err();
        assert!(matches!(
            err,
            crate::instance::InstantiateError::UnknownImport(_)
        ));
        assert!(err.to_string().contains("unknown import"));
    }

    /// DIALECT.md §1: globals — initialization, import matching, and
    /// export reads (the runner's `get` surface).
    #[test]
    fn globals_initialize_and_export() {
        let mut b = crate::testkit::Bin::new();
        let (funcs, code) = crate::testkit::Bin::func_code(&[0x0B]);
        b.section(1, &crate::testkit::Bin::type_section_payload(&[], &[]));
        b.section(3, &funcs);
        b.section(
            6,
            &[0x01, 0x7F, 0x00, 0x41, 0x37, 0x0B], // global i32 const 0x37
        );
        b.section(7, &[0x02, 0x01, b'g', 0x03, 0x00, 0x01, b'f', 0x00, 0x00]);
        b.section(10, &code);
        let module = ValidModule::decode_and_validate(&b.finish()).expect("valid");
        let mut store = Store::new(StoreLimits::default());
        let instance = Instance::new(&mut store, &module, &[]).expect("instantiates");
        let Some(Extern::Global(global)) = instance.export(&store, "g") else {
            panic!("the global export exists");
        };
        assert_eq!(store.global_get(global), Val::I32(0x37));
        assert_eq!(store.global_type_of(global).mutability, Mutability::Const);
    }
}

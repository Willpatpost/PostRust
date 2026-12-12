# engine-wasm — the MVP dialect: the feature-and-limits table

**Status:** the Wave-2a contract of record (2026-12-08). Authority:
[Dependency rulings](../../docs/engineering-excellence/FUTURE-SCRIPTING-AND-DEPS.md#dependency-rulings)
ruling 1 (the hand-rolled house interpreter, safe Rust, WASM MVP dialect,
`wasmi` never a dependency) and
[Implementation plan §5 Wave-2a](../../docs/engineering-excellence/PROGRAM-REGISTER.md#implementation-and-acceptance)
(the lane brief: this table precedes the code; the tests cite it).

**What this crate is:** a WebAssembly interpreter for the binary format of
the WebAssembly 1.0 (MVP) standard, written in pure safe Rust under the
workspace `unsafe_code = "deny"` law, carrying ZERO dependencies (the
production graph — normal and build — gains nothing; the dependency pillar
holds by construction). The text format is deliberately NOT implemented:
the product dialect is binary-only, so a `wat` parser would be test-only
weight with no product consumer (the lightweight-source law).

Every table below is normative for this crate. Anything not listed as
admitted is refused, and every refusal is TYPED (section 5) — never a
panic, never silent misbehavior.

## 1. The admitted dialect — WebAssembly 1.0 (MVP), binary format

Source of truth: the WebAssembly 1.0 standard (the `wg-1.0` ratification,
spec repo commit `977f97014c962f7bd1291fcc6d28b41a924882bf`; the binary
format is the release's own appendix). Admitted surface:

| Surface | Admitted | Notes |
|---|---|---|
| Magic / version | `\0asm` + version `0x1` | any other header or version refuses typed |
| Value types | `i32` `i64` `f32` `f64` (bytes `0x7F 0x7E 0x7D 0x7C`) | the four MVP types only |
| Function types | `0x60` param vec × result vec over the four value types | a single result per signature at most (multi-result is multi-value, refused) |
| Limits (memory/table) | flags `0x00` (min) or `0x01` (min+max), u32 LEB128 | memory max 65536 pages (4 GiB); table max 2^32−1; min ≤ max |
| Tables | at most ONE per module (imports included), element type `funcref` (`0x70`) | `call_indirect`'s reserved table byte must be `0x00` |
| Memories | at most ONE per module (imports included) | page size 65536 bytes, little-endian linear memory |
| Globals | the four value types × const/mut | initializers: constant expressions only (section 1.1) |
| Imports | func / table / memory / global descriptors | resolved positionally at instantiation |
| Exports | func / table / memory / global, unique names | names are well-formed UTF-8 |
| Start function | optional, type `[] → []` | runs after segment initialization |
| Element segments | active, table 0, `i32` offset constant expression, function indices | the suite's grammar: a u32 table-index LEB first (canonical LEB forms of 0 admitted — the corpus's `binary-leb128` battery), which must be 0; nonzero refuses at validation (the multi-table surface) |
| Data segments | active, memory 0, `i32` offset constant expression, bytes | the suite's grammar: a u32 memory-index LEB first (canonical LEB forms of 0 admitted), which must be 0; nonzero refuses at validation (the multi-memory surface — the 2.0 passive shapes land in the same typed refusal) |
| Sections | custom (`0`) anywhere; `1..11` each at most once, in order | `1` type `2` import `3` function `4` table `5` memory `6` global `7` export `8` start `9` element `10` code `11` data |
| Integers | canonical LEB128 only | over-long encodings and set unused bits refuse typed (the spec's "integer representation too long" / "integer too large") |
| Names | well-formed UTF-8, unbounded length bounded by the section size | malformed UTF-8 refuses typed |

### 1.1 Constant expressions (global initializers, segment offsets)

`i32.const`, `i64.const`, `f32.const`, `f64.const`, and `global.get` of an
IMPORTED immutable global only (the 1.0 rule), terminated by `end`.
Anything else in a constant-expression position is a validation refusal
("constant expression required").

### 1.2 Instructions — the complete admitted opcode set

Control: `unreachable`, `nop`, `block`, `loop`, `if`, `else`, `end`, `br`,
`br_if`, `br_table`, `return`, `call`, `call_indirect`.
Parametric: `drop`, `select` (untyped — the 1.0 form with no immediate).
Variable: `local.get`, `local.set`, `local.tee`, `global.get`,
`global.set`.
Memory: `i32.load` `i64.load` `f32.load` `f64.load`, `i32.store`
`i64.store` `f32.store` `f64.store`, `i32.load8_s` `i32.load8_u`
`i32.load16_s` `i32.load16_u`, `i64.load8_s` `i64.load8_u`
`i64.load16_s` `i64.load16_u` `i64.load32_s` `i64.load32_u`,
`i32.store8` `i32.store16`, `i64.store8` `i64.store16` `i64.store32`,
`memory.size`, `memory.grow` (both with the reserved `0x00` byte). Every
memarg's alignment is validated against the access's natural alignment.
Numeric: `i32.const` `i64.const` `f32.const` `f64.const`; the full i32 and
i64 comparison / arithmetic / bitwise / shift / rotate sets; the full f32
and f64 comparison / arithmetic / min / max / sqrt / rounding /
`copysign` sets; the fifteen MVP conversions (`i32.wrap_i64`,
`i32.trunc_f32_s` `…_u`, `i32.trunc_f64_s` `…_u`, `i64.extend_i32_s`
`…_u`, `i64.trunc_f32_s` `…_u`, `i64.trunc_f64_s` `…_u`,
`f32.convert_i32_s` `…_u`, `f32.convert_i64_s` `…_u`, `f32.demote_f64`,
`f64.convert_i32_s` `…_u`, `f64.convert_i64_s` `…_u`, `f64.promote_f32`,
and the four `reinterpret`s).

## 2. The refused surface — typed refusals, never silent misbehavior

Detection point and refusal kind for every post-1.0 proposal surface. The
refusal names the proposal (the error vocabulary is in section 5); nothing
outside the dialect executes, and nothing outside the dialect is ACCEPTED
by silently ignoring bytes.

| Refused proposal | Detection point | Refusal kind |
|---|---|---|
| sign-extension-operators (`i32.extend8_s` … `0xC0..0xC4`) | opcode decode | `UnsupportedProposal` |
| nontrapping-float-to-int (`i32.trunc_sat_*`, `0xFC` sub 0..7) | opcode decode | `UnsupportedProposal` |
| bulk-memory (`memory.init/copy/fill`, `data.drop`, `table.init/copy`, `0xFC` sub 8..17) and the data-count section (`id 12`) | opcode / section decode | `UnsupportedProposal` |
| reference-types (`ref.*` `0xD0..0xD4`, `funcref`/`externref` VALUE types, table instructions, multiple tables, the 2.0 elem encodings) | type / opcode decode, validation | `UnsupportedProposal` |
| multi-value (multi-result signatures, block types with arity > 1, the `s33` block type) | type / blocktype decode | `UnsupportedProposal` |
| threads / atomics (`0xFE`) | opcode decode | `UnsupportedProposal` |
| SIMD (`0xFD`, `v128` `0x7B`) | opcode / valtype decode | `UnsupportedProposal` |
| tail-calls (`return_call*` `0x12 0x13`) | opcode decode | `UnsupportedProposal` |
| multi-memory, memory64, extended-const, GC, exception handling, every later proposal | the same detection points | `UnsupportedProposal` |
| the text format (`.wat`) | not implemented — the dialect is binary-only | the fixture accounting carries the corpus's 430 text-format cases as out-of-dialect |
| any opcode / valtype / section id not assigned above | decode | `UnknownOpcode` / `UnknownValueType` / malformed |

## 3. Deterministic behavior at observable host boundaries

The house pillar, applied to the interpreter. WASM float semantics are
specified by the standard — the interpreter replays bit-identically — and
the one specified-nondeterministic edge (NaN propagation) is pinned by an
explicit house choice. Recorded against the specification and the
engine's standing finite-input policy (the FA-17 discipline: finiteness
at observable boundaries is chosen and recorded, never inherited from the
platform):

| Boundary | The choice | The record against the spec |
|---|---|---|
| NaN results | every operation that produces a NaN — from NaN inputs, invalid operations, or `0/0` — yields the CANONICAL positive quiet NaN (`f32` bits `0x7FC00000`, `f64` bits `0x7FF8000000000000`) | the 1.0 numerics section permits any element of `nans` on propagation; the house pins the canonical element, so results are bit-identical on every platform and every run, and the corpus's `nan:canonical` / `nan:arithmetic` assertions hold by construction |
| `fmin` / `fmax` NaN operands | canonical NaN (not Rust's `f32::min` skip-NaN semantics) | the 1.0 spec: an NaN operand makes the result an `nans` element |
| `fmin(+0,−0)` / `fmax(−0,+0)` | `−0` / `+0` | the 1.0 spec zeroes rule; Rust's `min`/`max` agree here but not on NaN, hence the bit-level implementation |
| transcendental functions | NONE in the dialect | the house libm-free discipline holds by dialect construction: `sqrt` is the IEEE-754 exactly-rounded operation, `nearest` is `roundTiesToEven`, every other admitted float op is an exactly-specified IEEE-754 basic operation — there is no libm call on any path |
| float → integer conversions | TRAP on NaN and out-of-range (never saturate) | the 1.0 spec; the nontrapping forms are the refused `trunc_sat` proposal |
| integer division / remainder | trap on zero divisor; `MIN / −1` traps (overflow); `MIN % −1` is `0` (no trap) | the 1.0 spec's integer-overflow edge, implemented with checked arithmetic — never Rust debug panics |
| results observed by the host | exact IEEE values, including ±0, ±inf and the canonical NaN, exposed as `Val` with bit access | the interpreter is spec-faithful; the FUTURE behavior-seam admission (the post-alpha scripting milestone) applies the engine's standing finite-validation rule at that boundary — the seam refuses non-finite before values enter the deterministic spine, exactly as every other admission boundary in this engine does |
| host-callback results | validated against the callback's declared signature (arity and types) at the engine boundary — a lying host gets a typed refusal, never operand-stack corruption | the host is the caller's responsibility; the ENGINE is the boundary (a wrong-typed result must never reach the operand stack) |
| instantiation failure | TRANSACTIONAL up to the commit point: an unsatisfied/mismatched import, a budget refusal, or a segment that does not fit (checked BEFORE any write lands, per the two-phase discipline) rolls the store back exactly — repeated hostile failures cannot consume the store. A trapping START function runs after the commit and keeps the applied state (the spec's instantiation semantics; the linking corpus pins the shared-memory writes and shared-table entries) | trap atomicity extended to pre-commit instantiation failure; the start-trap retention is the spec's own model |
| memory growth | `memory.grow` returns `−1` on refusal (never traps); grown pages are zero-filled | the 1.0 spec |
| trap atomicity | a trap unwinds the whole invocation: the observable store (memories, tables, globals) keeps every effect performed BEFORE the trapping instruction, and partial frame state is never exposed | the 1.0 spec's trap semantics (stack unwinding); asserted by the lane's trap-atomicity battery |
| iteration order | none — no hash maps on any execution path; every lookup is index- or scan-ordered | the fixed-order discipline |

## 4. Resource accounting — explicit, typed, part of the store

Resource limits are STORE CONFIGURATION (a `StoreLimits` value), never
ambient state, so exhaustion is deterministic: identical store
configuration + identical module + identical inputs produce identical
exhaustion points. Exceeding a limit is a typed `Trap::Exhaustion`
carrying the kind — distinct from every other trap cause — and maps to
the corpus's "call stack exhausted" class for both stack kinds.

| Limit | Default | Kind | Rationale |
|---|---|---|---|
| call depth | 1024 frames | `Exhaustion::CallDepth` | above the corpus's deepest legal recursion, low enough to bound native recursion in the interpreter loop itself |
| value stack | 2^20 entries | `Exhaustion::ValueStack` | a hostile local count (up to the format's u32 sum) must exhaust typed, not OOM the host — validation itself is O(runs) over the local run table (never O(locals)); the budget check fires at invocation |
| memory pages (total, per store) | 65536 | `Exhaustion::MemoryPages` / instantiation refusal | the spec-legal maximum; a product host sets a lower store limit — the limit is the host's dial, not the module's |
| table elements (per table) | 2^20 | `Exhaustion::TableElems` | same reasoning as memory |
| host functions, instances | unbounded (usize) | — | store-local; the host that creates them owns their count |

## 5. The failure taxonomy — four DISTINCT stages

The lane law: decode, validation, instantiation and execution failures
are distinct typed kinds. A refusal names its stage; a caller can never
confuse a malformed binary with a type error with a link error with a
runtime trap.

| Stage | Type | Representative kinds |
|---|---|---|
| decode | `DecodeError` | `Magic`, `Version`, `UnexpectedEnd`, `SectionSizeMismatch`, `JunkAfterLastSection`, `MalformedSectionId`, `DuplicateSection`, `SectionOutOfOrder`, `IntegerRepresentationTooLong`, `IntegerTooLarge`, `ZeroByteExpected`, `UnexpectedEndOfSectionOrFunction`, `EndOpcodeExpected`, `TooManyLocals`, `FunctionCodeLengthMismatch`, `MalformedUtf8`, `MalformedMutability`, `MalformedImportKind`, `UnknownOpcode(u8)`, `UnknownSectionId(u8)`, `UnsupportedProposal(&'static str)` |
| validation | `ValidateError` | `TypeMismatch`, `UnknownLabel`, `UnknownLocal`, `UnknownGlobal`, `UnknownFunction(u32)`, `UnknownType`, `UnknownMemory(u32)`, `UnknownTable(u32)`, `AlignmentTooLarge`, `DuplicateExportName`, `ConstantExpressionRequired`, `MultipleMemories`, `MultipleTables`, `InvalidResultArity`, `MemorySizeTooLarge`, `SizeMinimumGreaterThanMaximum`, `StartFunctionType`, `GlobalImmutable`, `UnsupportedProposal(&'static str)` (e.g. a multi-result signature) |
| instantiation | `InstantiateError` | `UnknownImport`, `IncompatibleImportType`, `ExceedsStoreLimit(ExhaustionKind)`, `SegmentOutOfBounds`, `Trap(Trap)` (a start function or segment initialization trap) |
| execution | `Trap` | `Unreachable`, `IntegerDivideByZero`, `IntegerOverflow`, `InvalidConversionToInteger`, `OutOfBoundsMemoryAccess`, `UndefinedElement`, `IndirectCallTypeMismatch`, `Exhaustion(ExhaustionKind)` |

The `Display` strings are calibrated to the official corpus's expected
messages (the spec suite's `assert_malformed` / `assert_invalid` /
`assert_unlinkable` / `assert_trap` texts) so the fixture runner can match
them as substrings — the corpus disciplines the vocabulary.

## 6. Fixtures and provenance

Vendored under `tests/fixtures/spec/`: the official WebAssembly 1.0 spec
test suite, `test/core/*.wast` — 73 files, 19,270 commands — taken from
the spec repository at the `wg-1.0` ratification tag (commit
`977f97014c962f7bd1291fcc6d28b41a924882bf`), converted to the runner's
JSON + module-binary form with `wast2json` from wabt **1.0.12** (the
contemporaneous release that parses the 1.0-era text grammar natively —
no fixture text is modified), artifacts committed so CI needs no
external tool (the font8x8 generated-const precedent). The `.wast`
sources ship alongside the derived `.json`/`.wasm` artifacts;
`tests/fixtures/spec/PROVENANCE.md` records the pipeline and the
regeneration script. Every fixture is accounted as PASSED, DELIBERATELY
UNSUPPORTED (the 430 text-format cases, plus any case whose module uses
a refused proposal), or UNRESOLVED — the accounting manifest
(`tests/fixtures/spec/ACCOUNTING.md`) ships with the lane report and is
enforced by the runner: the suite is green only when the manifest's
expected dispositions match the measured run exactly.

## 7. The comparison oracle — temporary, dev-only, removed before landing

The development plan pre-authorizes `wasmi` as a TEMPORARY dev-only
differential oracle for the lane: seeded generated cases plus the whole
fixture corpus run through both engines with results, memory contents
and traps compared bit-exactly. It is a `[dev-dependencies]` entry ONLY
(never in a normal or build graph — the dependency census proves it),
and it — with every lock entry it adds — is REMOVED before the lane
lands. What survives landing: the seeded module generator, the frozen
regression corpus with the recorded expected results (captured from the
oracle comparison), and the seeds, all replayable in CI without `wasmi`.

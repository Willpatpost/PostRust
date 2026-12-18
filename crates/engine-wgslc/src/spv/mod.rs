//! The deterministic SPIR-V emitter (E6-4).
//!
//! The emitter reproduces naga 29.0.4's build-path emission
//! (`naga::back::spv::write_vec` with the build's options: SPIR-V 1.0,
//! `WriterFlags::DEBUG | LABEL_VARYINGS | ADJUST_COORDINATE_SPACE`,
//! force-loop-bounding on, unchecked bounds policies) byte for byte:
//!
//! - **Module phases** mirror naga's `write_logical_layout`: the KHR
//!   storage-buffer extension, `OpTypeVoid` (id 2) first in declarations,
//!   the GLSL.std.450 import (id 1), the type arena in naga's arena order
//!   (rebuilt from the IR's `type_events` replay and naga's
//!   post-lowering compaction filter), the globals in arena order, the
//!   plain functions in arena order, then the entry points in source
//!   order;
//! - **IDs are allocated lazily, in naga's exact operation order** — a
//!   composite type's id before its component's, a constant's id before
//!   its type's, a global's `OpVariable` after its wrapper and pointer;
//! - local types (scalars, vectors, matrices, images, samplers, pointers,
//!   sampled images) are deduplicated by shape across the whole module,
//!   first occurrence winning, exactly as naga's `LocalType` lookup does;
//! - function bodies go through `lower` (the virtual naga IR) and
//!   `function`/`block` (the `write_function`/`write_block` ports,
//!   including the loop-bounding polyfill, the spilled-composite
//!   temporaries, and the hash-ordered local-variable serialization).
//!
//! Determinism is structural: every table is a `Vec` searched linearly or
//! an index map, and the only ordering inputs are the IR (source order)
//! and `type_events`. The uniform-validity refusal duty runs before any
//! bytes are built.

mod binary;
mod block;
mod function;
mod hashorder;
mod lower;
mod uniform;

use crate::error::{CompileError, Span};
use crate::ir::{
    AddressSpace, GlobalId, Module, ScalarType, ShaderStage, Type, TypeId, VectorSize,
};
use crate::layout::{LayoutClass, LayoutEngine};
use binary::*;

/// Emits one SPIR-V 1.0 module for `module`.
///
/// `source` is the exact text `module` was parsed from; it is used only
/// to resolve the source locations of uniform-validity refusals. The
/// same `(module, source)` pair always produces the same bytes.
pub fn emit(module: &Module, source: &str) -> Result<Vec<u8>, CompileError> {
    Writer::new(module, source).run()
}

/// The SPIR-V storage classes of the mapped surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StorageClass {
    UniformConstant,
    Input,
    Uniform,
    Output,
    Function,
    PushConstant,
    StorageBuffer,
}

impl StorageClass {
    const fn word(self) -> u32 {
        match self {
            Self::UniformConstant => STORAGE_UNIFORM_CONSTANT,
            Self::Input => STORAGE_INPUT,
            Self::Uniform => STORAGE_UNIFORM,
            Self::Output => STORAGE_OUTPUT,
            Self::Function => STORAGE_FUNCTION,
            Self::PushConstant => STORAGE_PUSH_CONSTANT,
            Self::StorageBuffer => STORAGE_BUFFER,
        }
    }

    fn of(space: AddressSpace) -> Self {
        match space {
            AddressSpace::Handle => Self::UniformConstant,
            AddressSpace::Uniform => Self::Uniform,
            AddressSpace::StorageRead => Self::StorageBuffer,
            AddressSpace::Immediate => Self::PushConstant,
        }
    }
}

/// naga's `NumericType` (32-bit surface).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumericType {
    Scalar(ScalarType),
    Vector {
        size: VectorSize,
        scalar: ScalarType,
    },
    Matrix {
        columns: VectorSize,
        rows: VectorSize,
        scalar: ScalarType,
    },
}

/// naga's `LocalType` (mapped surface): types deduplicated by shape
/// across the whole module, independent of the arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalType {
    Numeric(NumericType),
    Pointer { base: u32, class: StorageClass },
    Image(ImageType),
    Sampler,
    SampledImage { image_type_id: u32 },
}

/// naga's `LocalImageType`: the `OpTypeImage` shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImageType {
    Depth2d,
    Sampled2d(ScalarType),
}

/// naga's `CachedConstant` key.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ConstKey {
    /// A scalar constant, keyed by value (f32 by bits).
    Lit(lower::Lit),
    /// A composite constant, keyed by type and constituents.
    Composite {
        lookup: CompositeLookup,
        ids: Vec<u32>,
    },
    /// `OpConstantNull`, keyed by type id.
    Null(u32),
}

/// naga's `LookupType` for composite constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompositeLookup {
    Handle(TypeId),
    LocalVector {
        size: VectorSize,
        scalar: ScalarType,
    },
}

/// One emitted global variable (naga's `GlobalVariable` record).
#[derive(Clone, Copy)]
pub(super) struct GlobalVar {
    pub var_id: u32,
    pub handle_id: u32,
    pub access_id: u32,
    pub wrapped: bool,
    pub class: StorageClass,
    pub ty: TypeId,
}

/// One SPIR-V block under construction (naga's `Block`): a label and a
/// body of encoded instruction words, not yet terminated.
pub(super) struct Block {
    pub label: u32,
    pub body: Vec<u32>,
}

impl Block {
    pub fn new(label: u32) -> Self {
        Self {
            label,
            body: Vec::new(),
        }
    }

    pub fn push(&mut self, opcode: u32, operands: &[u32]) {
        push_op(&mut self.body, opcode, operands);
    }
}

/// A function under construction (naga's `Function`).
pub(super) struct FnBuild {
    /// The encoded `OpFunctionParameter` instructions, in order.
    pub parameters: Vec<Vec<u32>>,
    /// The encoded local `OpVariable`s, indexed by the lowering's local
    /// arena (serialization order comes from `hashorder`).
    pub local_vars: Vec<Vec<u32>>,
    /// The loop-bounding counter variables, in insertion order.
    pub loop_counters: Vec<Vec<u32>>,
    /// The spilled-composite temporaries, in insertion order.
    pub spilled: Vec<(u32, Vec<u32>)>,
    /// The terminated blocks, in order.
    pub blocks: Vec<Block>,
    /// The expressions whose value was spilled to a temporary.
    pub spilled_accesses: Vec<u32>,
    /// The reference counts of `Access`/`AccessIndex` bases (naga's
    /// `access_uses`), as `(expression, count)` in counting order.
    pub access_uses: Vec<(u32, u32)>,
}

impl FnBuild {
    pub fn new() -> Self {
        Self {
            parameters: Vec::new(),
            local_vars: Vec::new(),
            loop_counters: Vec::new(),
            spilled: Vec::new(),
            blocks: Vec::new(),
            spilled_accesses: Vec::new(),
            access_uses: Vec::new(),
        }
    }

    /// naga's `Function::consume`: terminate `block` and append it.
    pub fn consume(&mut self, mut block: Block, opcode: u32, operands: &[u32]) {
        push_op(&mut block.body, opcode, operands);
        self.blocks.push(block);
    }
}

impl Default for FnBuild {
    fn default() -> Self {
        Self::new()
    }
}

struct Writer<'a> {
    module: &'a Module,
    source: &'a str,
    /// The last allocated id (naga's `IdGenerator`).
    ids: u32,
    void_type: u32,
    gl450: u32,
    /// The local-type cache: `(LocalType, id)` in first-occurrence order.
    local_types: Vec<(LocalType, u32)>,
    /// Our `TypeId` → SPIR-V id (arena types and every later alias).
    handle_types: Vec<Option<u32>>,
    /// The module-level constant cache.
    constants: Vec<(ConstKey, u32)>,
    /// The function-type cache: `(return, params, id)`.
    function_types: Vec<(u32, Vec<u32>, u32)>,
    /// Emitted globals, indexed by our `GlobalId`.
    globals: Vec<Option<GlobalVar>>,
    /// Emitted function ids, indexed by our function index.
    function_ids: Vec<Option<u32>>,
    /// Capabilities in insertion order (`Shader` is preinserted).
    capabilities: Vec<u32>,
    extensions: Vec<u32>,
    ext_inst_imports: Vec<u32>,
    memory_model: Vec<u32>,
    debugs: Vec<u32>,
    annotations: Vec<u32>,
    declarations: Vec<u32>,
    entry_points: Vec<u32>,
    execution_modes: Vec<u32>,
    function_definitions: Vec<u32>,
    /// naga's post-compaction type arena, as our `TypeId`s.
    arena: Vec<TypeId>,
}

impl<'a> Writer<'a> {
    fn new(module: &'a Module, source: &'a str) -> Self {
        Self {
            module,
            source,
            ids: 2,
            void_type: 2,
            gl450: 1,
            local_types: Vec::new(),
            handle_types: vec![None; module.types.len()],
            constants: Vec::new(),
            function_types: Vec::new(),
            globals: (0..module.globals.len()).map(|_| None).collect(),
            function_ids: (0..module.functions.len()).map(|_| None).collect(),
            capabilities: {
                let mut words = Vec::new();
                push_op(&mut words, OP_CAPABILITY, &[CAPABILITY_SHADER]);
                words
            },
            extensions: Vec::new(),
            ext_inst_imports: Vec::new(),
            memory_model: Vec::new(),
            debugs: Vec::new(),
            annotations: Vec::new(),
            declarations: Vec::new(),
            entry_points: Vec::new(),
            execution_modes: Vec::new(),
            function_definitions: Vec::new(),
            arena: Vec::new(),
        }
    }

    fn alloc(&mut self) -> u32 {
        self.ids += 1;
        self.ids
    }

    fn invalid(&self, span: Span, rule: &'static str, message: impl Into<String>) -> CompileError {
        CompileError::at(&self.module.file, self.source, span, rule, message)
    }

    fn invalid_ir(&self, message: impl Into<String>) -> CompileError {
        self.invalid(Span::empty(0), "emit/invalid-ir", message)
    }

    fn run(mut self) -> Result<Vec<u8>, CompileError> {
        // The uniform-validity duty runs before any bytes are built: an
        // invalid uniform global refuses the whole module.
        uniform::validate_uniform_globals(self.module, self.source)?;
        self.build_arena();

        // Phase order (naga's write_logical_layout): the KHR
        // storage-buffer extension, the void type (first declaration),
        // the GLSL.std.450 import, the types in arena order, the
        // std140-compat types (none on this surface), the module
        // constants (none on this surface), the globals, the plain
        // functions, the entry points, then the memory model.
        let has_storage = self
            .module
            .globals
            .iter()
            .any(|global| global.address_space == AddressSpace::StorageRead);
        if has_storage {
            let mut operands = Vec::new();
            operands.extend(string_words("SPV_KHR_storage_buffer_storage_class"));
            push_op(&mut self.extensions, OP_EXTENSION, &operands);
        }
        push_op(&mut self.declarations, OP_TYPE_VOID, &[self.void_type]);
        let mut import = vec![self.gl450];
        import.extend(string_words("GLSL.std.450"));
        push_op(&mut self.ext_inst_imports, OP_EXT_INST_IMPORT, &import);

        for ty in self.arena.clone() {
            self.write_type_declaration_arena(ty)?;
        }
        for global in 0..self.module.globals.len() as GlobalId {
            self.write_global_variable(global)?;
        }
        self.write_functions()?;
        self.write_entry_points()?;

        push_op(
            &mut self.memory_model,
            OP_MEMORY_MODEL,
            &[ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450],
        );

        let mut words = vec![MAGIC, VERSION_1_0, GENERATOR, self.ids + 1, SCHEMA];
        words.extend_from_slice(&self.capabilities);
        words.extend_from_slice(&self.extensions);
        words.extend_from_slice(&self.ext_inst_imports);
        words.extend_from_slice(&self.memory_model);
        words.extend_from_slice(&self.entry_points);
        words.extend_from_slice(&self.execution_modes);
        words.extend_from_slice(&self.debugs);
        words.extend_from_slice(&self.annotations);
        words.extend_from_slice(&self.declarations);
        words.extend_from_slice(&self.function_definitions);
        Ok(to_bytes(&words))
    }

    // ------------------------------------------------------------------
    // The type arena

    /// Rebuilds naga's post-compaction type arena from the `type_events`
    /// replay: first-occurrence order over the events, filtered by the
    /// usage roots naga's compaction keeps (struct members, global
    /// variables, function signatures, `var` locals, compose expressions,
    /// short-circuit temporaries, entry io variables).
    ///
    /// # The compaction-equivalence argument (the #290 review's tracked
    /// item, recorded at E6-5)
    ///
    /// naga's `compact(module, KeepUnused::Yes)` roots its usage filter
    /// at: all named types, every global variable, every function (and
    /// thus every local/argument/result type and every expression's
    /// type handle), every non-abstract named constant, and the special
    /// types — then reaches through struct members and array bases.
    /// THIS filter roots at the same declaration-reachable surface
    /// minus three classes that cannot occur in a corpus our frontend
    /// accepts:
    ///
    /// - **unreferenced global variables** — naga's `KeepUnused::Yes`
    ///   marks all globals used regardless of reference; this filter
    ///   marks every `module.globals` entry the same way, so the
    ///   classes coincide by construction (the corpus's globals are
    ///   all bound resources or push-constant blocks);
    /// - **unreachable functions** — the same `KeepUnused::Yes`
    ///   symmetry: naga keeps every function, and this emitter emits
    ///   every entry of `module.functions` in order regardless of
    ///   call reachability;
    /// - **named module constants** — the corpus carries none (E6-4's
    ///   measured fact), and the frontend has no module-scope `const`
    ///   declaration form to introduce one.
    ///
    /// A **fourth class is UNPROVEN beyond the corpus and named as
    /// such (the #291 review's MEDIUM)**: an unreferenced NAMED
    /// struct — a struct declared and never used by any global,
    /// signature, local, or expression. naga's compaction keeps every
    /// named type (`KeepUnused::Yes` marks `ty.name.is_some()`, so the
    /// struct, its OpTypeStruct, and its OpName all survive), while
    /// THIS filter marks no root for it (a struct enters `arena` only
    /// through a referencing root) — the emitted module would drop
    /// the struct and its name. Empirically demonstrated by the
    /// review's probe (`struct UnusedStruct {...}` used nowhere:
    /// naga emits 2 OpTypeStruct + the name; ours emits 1, name
    /// absent). The corpus cannot reach the class today (every
    /// declared struct is referenced — measured by the 20/20 pin
    /// equality), and the recorded-digest oracle fails loudly the
    /// moment a corpus growth introduces one; closing the gap (a
    /// `declaration_order`-style root walk) is a reviewed-lane
    /// decision if a future corpus ever declares an unused struct.
    ///
    /// The equivalence held for the whole corpus at E6-4 (the
    /// arena-order check matched naga 20/20, and the emitted bytes are
    /// pinned). **The re-qualification protocol when the corpus
    /// grows**: a new WGSL shape lands only with its frontend tests,
    /// and the emitted module's digest pin moves ONLY from a measured
    /// actual on that reviewed lane — the recorded-digest oracle
    /// (`engine-renderer/tests/wgslc_spv_oracle.rs`) fails loudly on
    /// any divergence, so a new shape that exercises one of the three
    /// classes above (or any other compaction asymmetry) surfaces as a
    /// pin failure at review time, never as silent drift.
    fn build_arena(&mut self) {
        let mut seen = vec![false; self.module.types.len()];
        let mut order: Vec<TypeId> = Vec::new();
        for ty in &self.module.type_events {
            if !seen[*ty as usize] {
                seen[*ty as usize] = true;
                order.push(*ty);
            }
        }
        let mut used = vec![false; self.module.types.len()];
        // Mark from every handle root, mirroring the compaction filter.
        for global in &self.module.globals {
            mark(self.module, global.ty, &mut used);
        }
        for function in &self.module.functions {
            for param in &function.params {
                mark(self.module, param.ty, &mut used);
            }
            if let Some(returned) = function.return_type {
                mark(self.module, returned, &mut used);
            }
            for local in &function.locals {
                if local.mutable {
                    mark(self.module, local.ty, &mut used);
                }
            }
            mark_expressions(self.module, &function.body, &mut used);
        }
        for entry in &self.module.entry_points {
            for input in &entry.inputs {
                mark(self.module, input.ty, &mut used);
            }
            for output in &entry.outputs {
                mark(self.module, output.ty, &mut used);
            }
        }
        self.arena = order.into_iter().filter(|ty| used[*ty as usize]).collect();
    }

    // ------------------------------------------------------------------
    // Types

    /// naga's `localtype_from_inner`.
    fn localtype_from(&self, ty: TypeId) -> Option<LocalType> {
        match self.module.ty(ty) {
            Type::Bool => Some(LocalType::Numeric(NumericType::Scalar(ScalarType::Bool))),
            Type::I32 => Some(LocalType::Numeric(NumericType::Scalar(ScalarType::I32))),
            Type::U32 => Some(LocalType::Numeric(NumericType::Scalar(ScalarType::U32))),
            Type::F32 => Some(LocalType::Numeric(NumericType::Scalar(ScalarType::F32))),
            Type::Vector { size, scalar } => Some(LocalType::Numeric(NumericType::Vector {
                size: *size,
                scalar: *scalar,
            })),
            Type::Matrix {
                columns,
                rows,
                scalar,
            } => Some(LocalType::Numeric(NumericType::Matrix {
                columns: *columns,
                rows: *rows,
                scalar: *scalar,
            })),
            Type::Texture2D { sample_type } => {
                Some(LocalType::Image(ImageType::Sampled2d(*sample_type)))
            }
            Type::TextureDepth2D => Some(LocalType::Image(ImageType::Depth2d)),
            Type::Sampler | Type::SamplerComparison => Some(LocalType::Sampler),
            // Arrays, runtime arrays, and structs are always per-handle.
            _ => None,
        }
    }

    /// naga's `get_type_id(LookupType::Local(local))`.
    fn get_localtype_id(&mut self, local: LocalType) -> u32 {
        if let Some((_, id)) = self.local_types.iter().find(|(have, _)| *have == local) {
            return *id;
        }
        let id = self.alloc();
        self.local_types.push((local, id));
        self.write_type_declaration_local(id, local);
        id
    }

    /// naga's `get_handle_type_id`: every arena type resolves here; a
    /// type outside the arena is a defect and fails closed.
    fn get_handle_type_id(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        if let Some(id) = self.handle_types.get(ty as usize).and_then(|slot| *slot) {
            return Ok(id);
        }
        if !self.arena.contains(&ty) {
            return Err(self.invalid_ir(format!(
                "type id {ty} ({:?}) is outside the reconstructed arena",
                self.module.types.get(ty as usize)
            )));
        }
        let id = self.write_type_declaration_arena(ty)?;
        Ok(id)
    }

    fn get_numeric_type_id(&mut self, numeric: NumericType) -> u32 {
        self.get_localtype_id(LocalType::Numeric(numeric))
    }

    /// naga's `get_expression_type_id`: scalars, vectors, matrices, images,
    /// and samplers resolve through the local-type cache (their ids are
    /// the same objects the arena aliases); arrays and structs through
    /// the arena handles.
    pub(super) fn expression_type_id(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        match self.localtype_from(ty) {
            Some(local) => Ok(self.get_localtype_id(local)),
            None => self.get_handle_type_id(ty),
        }
    }

    fn get_pointer_type_id(&mut self, base: u32, class: StorageClass) -> u32 {
        self.get_localtype_id(LocalType::Pointer { base, class })
    }

    fn get_handle_pointer_type_id(
        &mut self,
        ty: TypeId,
        class: StorageClass,
    ) -> Result<u32, CompileError> {
        let base = self.get_handle_type_id(ty)?;
        Ok(self.get_pointer_type_id(base, class))
    }

    /// naga's `get_index_constant`.
    fn get_index_constant(&mut self, index: u32) -> u32 {
        self.get_constant_scalar(lower::Lit::U32(index))
    }

    // ------------------------------------------------------------------
    // Constants

    /// naga's `get_constant_scalar` (the id is allocated before the
    /// scalar type's id, and the type instruction lands first).
    pub(super) fn get_constant_scalar(&mut self, value: lower::Lit) -> u32 {
        let key = ConstKey::Lit(value);
        if let Some((_, id)) = self.constants.iter().find(|(have, _)| *have == key) {
            return *id;
        }
        let id = self.alloc();
        let numeric = NumericType::Scalar(value.scalar());
        let type_id = self.get_numeric_type_id(numeric);
        match value {
            lower::Lit::Bool(true) => {
                push_op(&mut self.declarations, OP_CONSTANT_TRUE, &[type_id, id])
            }
            lower::Lit::Bool(false) => {
                push_op(&mut self.declarations, OP_CONSTANT_FALSE, &[type_id, id])
            }
            lower::Lit::I32(bits) => push_op(
                &mut self.declarations,
                OP_CONSTANT,
                &[type_id, id, bits as u32],
            ),
            lower::Lit::U32(bits) => {
                push_op(&mut self.declarations, OP_CONSTANT, &[type_id, id, bits])
            }
            lower::Lit::F32(bits) => push_op(
                &mut self.declarations,
                OP_CONSTANT,
                &[type_id, id, bits.to_bits()],
            ),
        }
        self.constants.push((key, id));
        id
    }

    /// naga's `get_constant_composite`.
    pub(super) fn get_constant_composite(
        &mut self,
        lookup: CompositeLookup,
        constituents: &[u32],
    ) -> Result<u32, CompileError> {
        let key = ConstKey::Composite {
            lookup,
            ids: constituents.to_vec(),
        };
        if let Some((_, id)) = self.constants.iter().find(|(have, _)| *have == key) {
            return Ok(*id);
        }
        let id = self.alloc();
        let type_id = match lookup {
            CompositeLookup::Handle(ty) => self.get_handle_type_id(ty)?,
            CompositeLookup::LocalVector { size, scalar } => {
                self.get_numeric_type_id(NumericType::Vector { size, scalar })
            }
        };
        let mut operands = vec![type_id, id];
        operands.extend_from_slice(constituents);
        push_op(&mut self.declarations, OP_CONSTANT_COMPOSITE, &operands);
        self.constants.push((key, id));
        Ok(id)
    }

    /// naga's `write_constant_null`: a fresh null per call — the local
    /// variable initializers do not dedup.
    pub(super) fn write_constant_null(&mut self, type_id: u32) -> u32 {
        let id = self.alloc();
        push_op(&mut self.declarations, OP_CONSTANT_NULL, &[type_id, id]);
        id
    }

    /// naga's `get_constant_null`.
    pub(super) fn get_constant_null(&mut self, type_id: u32) -> u32 {
        let key = ConstKey::Null(type_id);
        if let Some((_, id)) = self.constants.iter().find(|(have, _)| *have == key) {
            return *id;
        }
        let id = self.alloc();
        push_op(&mut self.declarations, OP_CONSTANT_NULL, &[type_id, id]);
        self.constants.push((key, id));
        id
    }

    // ------------------------------------------------------------------
    // Type declarations

    /// naga's `write_type_declaration_local`.
    fn write_type_declaration_local(&mut self, id: u32, local: LocalType) {
        match local {
            LocalType::Numeric(NumericType::Scalar(scalar)) => {
                let instruction = match scalar {
                    ScalarType::Bool => (OP_TYPE_BOOL, vec![id]),
                    ScalarType::I32 => (OP_TYPE_INT, vec![id, 32, 1]),
                    ScalarType::U32 => (OP_TYPE_INT, vec![id, 32, 0]),
                    ScalarType::F32 => (OP_TYPE_FLOAT, vec![id, 32]),
                };
                push_op(&mut self.declarations, instruction.0, &instruction.1);
            }
            LocalType::Numeric(NumericType::Vector { size, scalar }) => {
                let scalar_id = self.get_numeric_type_id(NumericType::Scalar(scalar));
                push_op(
                    &mut self.declarations,
                    OP_TYPE_VECTOR,
                    &[id, scalar_id, u32::from(size.components())],
                );
            }
            LocalType::Numeric(NumericType::Matrix {
                columns,
                rows,
                scalar,
            }) => {
                let column_id =
                    self.get_numeric_type_id(NumericType::Vector { size: rows, scalar });
                push_op(
                    &mut self.declarations,
                    OP_TYPE_MATRIX,
                    &[id, column_id, u32::from(columns.components())],
                );
            }
            LocalType::Pointer { base, class } => {
                push_op(
                    &mut self.declarations,
                    OP_TYPE_POINTER,
                    &[id, class.word(), base],
                );
            }
            LocalType::Image(image) => {
                let (sampled_scalar, depth) = match image {
                    ImageType::Sampled2d(scalar) => (scalar, 0u32),
                    ImageType::Depth2d => (ScalarType::F32, 1u32),
                };
                let sampled_type_id = self.get_numeric_type_id(NumericType::Scalar(sampled_scalar));
                push_op(
                    &mut self.declarations,
                    OP_TYPE_IMAGE,
                    &[id, sampled_type_id, 1, depth, 0, 0, 1, 0],
                );
            }
            LocalType::Sampler => {
                push_op(&mut self.declarations, OP_TYPE_SAMPLER, &[id]);
            }
            LocalType::SampledImage { image_type_id } => {
                push_op(
                    &mut self.declarations,
                    OP_TYPE_SAMPLED_IMAGE,
                    &[id, image_type_id],
                );
            }
        }
    }

    /// naga's `write_type_declaration_arena`.
    fn write_type_declaration_arena(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        let definition = self
            .module
            .types
            .get(ty as usize)
            .cloned()
            .ok_or_else(|| self.invalid_ir(format!("type id {ty} is outside the arena")))?;
        let id = match self.localtype_from(ty) {
            Some(local) => self.get_localtype_id(local),
            None => match definition {
                Type::Array { element, count } => {
                    let id = self.alloc();
                    let stride = self.array_stride(ty)?;
                    push_decorate1(&mut self.annotations, id, DECORATION_ARRAY_STRIDE, stride);
                    let element_id = self.get_handle_type_id(element)?;
                    let length_id = self.get_index_constant(count);
                    push_op(
                        &mut self.declarations,
                        OP_TYPE_ARRAY,
                        &[id, element_id, length_id],
                    );
                    id
                }
                Type::RuntimeArray { element } => {
                    let id = self.alloc();
                    let stride = self.array_stride(ty)?;
                    push_decorate1(&mut self.annotations, id, DECORATION_ARRAY_STRIDE, stride);
                    let element_id = self.get_handle_type_id(element)?;
                    push_op(
                        &mut self.declarations,
                        OP_TYPE_RUNTIME_ARRAY,
                        &[id, element_id],
                    );
                    id
                }
                Type::Struct(struct_ty) => {
                    let id = self.alloc();
                    let layout = LayoutEngine::new(self.module, LayoutClass::Storage)
                        .struct_layout(ty)
                        .map_err(|error| self.invalid_ir(format!("struct layout: {error}")))?;
                    let mut member_ids = Vec::with_capacity(struct_ty.members.len());
                    let mut has_runtime_array = false;
                    for (index, member) in struct_ty.members.iter().enumerate() {
                        if matches!(self.module.ty(member.ty), Type::RuntimeArray { .. }) {
                            has_runtime_array = true;
                        }
                        // naga's `decorate_struct_member`: offset,
                        // member name, then the matrix decorations.
                        let offset = layout
                            .members
                            .get(index)
                            .map(|member| member.offset)
                            .ok_or_else(|| {
                                self.invalid_ir("the struct layout is missing a member")
                            })?;
                        push_member_decorate1(
                            &mut self.annotations,
                            id,
                            index as u32,
                            DECORATION_OFFSET,
                            offset,
                        );
                        let mut operands = vec![id, index as u32];
                        operands.extend(string_words(&member.name));
                        push_op(&mut self.debugs, OP_MEMBER_NAME, &operands);
                        if let Some(stride) = self.matrix_stride_through_arrays(member.ty)? {
                            push_member_decorate0(
                                &mut self.annotations,
                                id,
                                index as u32,
                                DECORATION_COL_MAJOR,
                            );
                            push_member_decorate1(
                                &mut self.annotations,
                                id,
                                index as u32,
                                DECORATION_MATRIX_STRIDE,
                                stride,
                            );
                        }
                        member_ids.push(self.get_handle_type_id(member.ty)?);
                    }
                    if has_runtime_array {
                        push_decorate0(&mut self.annotations, id, DECORATION_BLOCK);
                    }
                    let mut operands = vec![id];
                    operands.extend(member_ids);
                    push_op(&mut self.declarations, OP_TYPE_STRUCT, &operands);
                    push_string_inst(&mut self.debugs, OP_NAME, id, &struct_ty.name);
                    id
                }
                other => {
                    return Err(
                        self.invalid_ir(format!("a type outside the mapped surface ({other:?})"))
                    );
                }
            },
        };
        self.handle_types[ty as usize] = Some(id);
        Ok(id)
    }

    fn array_stride(&self, ty: TypeId) -> Result<u32, CompileError> {
        let mut engine = LayoutEngine::new(self.module, LayoutClass::Storage);
        match engine.array_layout(ty) {
            Ok(layout) => Ok(layout.stride),
            Err(error) => Err(self.invalid_ir(format!("array layout: {error}"))),
        }
    }

    /// If `ty` is a matrix or an array (possibly nested) of matrices,
    /// returns the matrix's column stride (naga's see-through rule).
    fn matrix_stride_through_arrays(&self, ty: TypeId) -> Result<Option<u32>, CompileError> {
        let mut current = ty;
        loop {
            match self.module.types.get(current as usize) {
                Some(Type::Array { element, .. } | Type::RuntimeArray { element }) => {
                    current = *element;
                }
                Some(Type::Matrix { .. }) => {
                    let mut engine = LayoutEngine::new(self.module, LayoutClass::Storage);
                    let layout = engine
                        .matrix_layout(current)
                        .map_err(|error| self.invalid_ir(format!("matrix layout: {error}")))?;
                    return Ok(Some(layout.column_stride));
                }
                Some(_) => return Ok(None),
                None => {
                    return Err(self.invalid_ir(format!("type id {current} is outside the arena")));
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Globals

    /// build.rs's binding map: group 0's binding 1 aliases the combined
    /// image sampler at descriptor 0.
    fn mapped_binding(group: u32, binding: u32) -> u32 {
        if group == 0 && binding == 1 {
            0
        } else {
            binding
        }
    }

    /// naga's `write_global_variable`.
    fn write_global_variable(&mut self, global_id: GlobalId) -> Result<(), CompileError> {
        let global = self
            .module
            .globals
            .get(global_id as usize)
            .cloned()
            .ok_or_else(|| self.invalid_ir(format!("global id {global_id} is missing")))?;
        let class = StorageClass::of(global.address_space);
        let id = self.alloc();
        push_string_inst(&mut self.debugs, OP_NAME, id, &global.name);
        if global.address_space == AddressSpace::StorageRead {
            push_decorate0(&mut self.annotations, id, DECORATION_NON_WRITABLE);
        }
        if let (Some(group), Some(binding)) = (global.group, global.binding) {
            push_decorate1(&mut self.annotations, id, DECORATION_DESCRIPTOR_SET, group);
            push_decorate1(
                &mut self.annotations,
                id,
                DECORATION_BINDING,
                Self::mapped_binding(group, binding),
            );
        }
        let inner_type_id = self.get_handle_type_id(global.ty)?;
        let pointer_type_id = if global_needs_wrapper(self.module, &global) {
            let wrapper = self.alloc();
            push_decorate0(&mut self.annotations, wrapper, DECORATION_BLOCK);
            push_member_decorate1(&mut self.annotations, wrapper, 0, DECORATION_OFFSET, 0);
            if let Some(stride) = self.matrix_stride_through_arrays(global.ty)? {
                push_member_decorate0(&mut self.annotations, wrapper, 0, DECORATION_COL_MAJOR);
                push_member_decorate1(
                    &mut self.annotations,
                    wrapper,
                    0,
                    DECORATION_MATRIX_STRIDE,
                    stride,
                );
            }
            push_op(
                &mut self.declarations,
                OP_TYPE_STRUCT,
                &[wrapper, inner_type_id],
            );
            let pointer = self.alloc();
            push_op(
                &mut self.declarations,
                OP_TYPE_POINTER,
                &[pointer, class.word(), wrapper],
            );
            pointer
        } else {
            self.get_handle_pointer_type_id(global.ty, class)?
        };
        push_op(
            &mut self.declarations,
            OP_VARIABLE,
            &[pointer_type_id, id, class.word()],
        );
        self.globals[global_id as usize] = Some(GlobalVar {
            var_id: id,
            handle_id: 0,
            access_id: id,
            wrapped: global_needs_wrapper(self.module, &global),
            class,
            ty: global.ty,
        });
        Ok(())
    }

    // ------------------------------------------------------------------
    // Functions and entry points

    fn write_functions(&mut self) -> Result<(), CompileError> {
        let entry_functions: Vec<usize> = self
            .module
            .entry_points
            .iter()
            .map(|entry| entry.function as usize)
            .collect();
        for index in 0..self.module.functions.len() {
            if entry_functions.contains(&index) {
                continue;
            }
            let lowered = lower::lower_function(self.module, &self.module.functions[index], false)?;
            let used = self.used_globals(&lowered);
            let out = function::write_function(self, &lowered, None, &used)?;
            self.function_ids[index] = Some(out.id);
        }
        Ok(())
    }

    fn write_entry_points(&mut self) -> Result<(), CompileError> {
        for index in 0..self.module.entry_points.len() {
            let entry = self.module.entry_points[index].clone();
            let function_index = entry.function as usize;
            let lowered =
                lower::lower_function(self.module, &self.module.functions[function_index], true)?;
            let used = self.used_globals(&lowered);
            let out = function::write_function(self, &lowered, Some(&entry), &used)?;
            self.function_ids[function_index] = Some(out.id);

            let execution_model = match entry.stage {
                ShaderStage::Vertex => EXECUTION_MODEL_VERTEX,
                ShaderStage::Fragment => {
                    push_op(
                        &mut self.execution_modes,
                        OP_EXECUTION_MODE,
                        &[out.id, EXECUTION_MODE_ORIGIN_UPPER_LEFT],
                    );
                    EXECUTION_MODEL_FRAGMENT
                }
            };
            let mut operands = vec![execution_model, out.id];
            operands.extend(string_words(&entry.name));
            // SPIR-V 1.0: only the io variables belong to the interface.
            operands.extend(out.io_ids);
            push_op(&mut self.entry_points, OP_ENTRY_POINT, &operands);
        }
        Ok(())
    }

    /// The globals a function uses, directly and through its callees
    /// (naga's analyzer inherits callee usage).
    fn used_globals(&self, lowered: &lower::VFunction) -> Vec<GlobalId> {
        let mut used = vec![false; self.module.globals.len()];
        for expr in &lowered.expressions {
            if let lower::VExprKind::Global(global) = expr.kind {
                used[global as usize] = true;
            }
        }
        // Union the callees' usage transitively.
        let mut stack = callees_of(&lowered.statements);
        let mut visited = vec![false; self.module.functions.len()];
        while let Some(callee) = stack.pop() {
            if visited[callee as usize] {
                continue;
            }
            visited[callee as usize] = true;
            if let Some(function) = self.module.functions.get(callee as usize) {
                for (index, _) in self.module.globals.iter().enumerate() {
                    if references_global(function, index as GlobalId) {
                        used[index] = true;
                    }
                }
            }
        }
        (0..self.module.globals.len() as GlobalId)
            .filter(|global| used[*global as usize])
            .collect()
    }
}

/// The transitive usage mark of one type (naga's compaction walk).
fn mark(module: &Module, ty: TypeId, used: &mut Vec<bool>) {
    if used[ty as usize] {
        return;
    }
    used[ty as usize] = true;
    match module.ty(ty) {
        Type::Array { element, .. } | Type::RuntimeArray { element } => {
            mark(module, *element, used);
        }
        Type::Struct(struct_ty) => {
            for member in &struct_ty.members {
                mark(module, member.ty, used);
            }
        }
        _ => {}
    }
}

/// naga's `global_needs_wrapper` (free function form).
fn global_needs_wrapper(module: &Module, global: &crate::ir::Global) -> bool {
    match global.address_space {
        AddressSpace::Uniform | AddressSpace::StorageRead | AddressSpace::Immediate => {}
        _ => return false,
    }
    match module.ty(global.ty) {
        Type::Struct(struct_ty) => match struct_ty.members.last() {
            Some(member) => !matches!(module.ty(member.ty), Type::RuntimeArray { .. }),
            None => false,
        },
        _ => true,
    }
}

/// Whether a function references the global directly.
fn references_global(function: &crate::ir::Function, global: GlobalId) -> bool {
    fn expr_references(expr: &crate::ir::Expr, global: GlobalId) -> bool {
        match &expr.kind {
            crate::ir::ExprKind::Global(have) => *have == global,
            crate::ir::ExprKind::Unary { expr, .. } => expr_references(expr, global),
            crate::ir::ExprKind::Binary { left, right, .. } => {
                expr_references(left, global) || expr_references(right, global)
            }
            crate::ir::ExprKind::Call { args, .. }
            | crate::ir::ExprKind::Builtin { args, .. }
            | crate::ir::ExprKind::Construct { args } => {
                args.iter().any(|arg| expr_references(arg, global))
            }
            crate::ir::ExprKind::Index { base, index } => {
                expr_references(base, global) || expr_references(index, global)
            }
            crate::ir::ExprKind::Member { base, .. }
            | crate::ir::ExprKind::Swizzle { base, .. } => expr_references(base, global),
            _ => false,
        }
    }
    fn stmt_references(stmt: &crate::ir::Stmt, global: GlobalId) -> bool {
        match stmt {
            crate::ir::Stmt::Let { init, .. } => expr_references(init, global),
            crate::ir::Stmt::Var { init, .. } => init
                .as_ref()
                .is_some_and(|init| expr_references(init, global)),
            crate::ir::Stmt::Assign { target, value, .. } => {
                expr_references(target, global) || expr_references(value, global)
            }
            crate::ir::Stmt::Call { expr, .. } => expr_references(expr, global),
            crate::ir::Stmt::If {
                condition,
                accept,
                reject,
                ..
            } => {
                expr_references(condition, global)
                    || accept.iter().any(|stmt| stmt_references(stmt, global))
                    || reject.iter().any(|stmt| stmt_references(stmt, global))
            }
            crate::ir::Stmt::Loop { body, .. } => {
                body.iter().any(|stmt| stmt_references(stmt, global))
            }
            crate::ir::Stmt::While {
                condition, body, ..
            } => {
                expr_references(condition, global)
                    || body.iter().any(|stmt| stmt_references(stmt, global))
            }
            crate::ir::Stmt::For {
                init,
                condition,
                continuing,
                body,
                ..
            } => {
                init.as_deref()
                    .is_some_and(|stmt| stmt_references(stmt, global))
                    || condition
                        .as_ref()
                        .is_some_and(|cond| expr_references(cond, global))
                    || continuing
                        .as_deref()
                        .is_some_and(|stmt| stmt_references(stmt, global))
                    || body.iter().any(|stmt| stmt_references(stmt, global))
            }
            crate::ir::Stmt::Return { value, .. } => value
                .as_ref()
                .is_some_and(|value| expr_references(value, global)),
            crate::ir::Stmt::Discard { .. } => false,
            crate::ir::Stmt::Block { body, .. } => {
                body.iter().any(|stmt| stmt_references(stmt, global))
            }
        }
    }
    function
        .body
        .iter()
        .any(|stmt| stmt_references(stmt, global))
}

/// The functions called by a statement tree.
fn callees_of(stmts: &[lower::VStmt]) -> Vec<u32> {
    let mut callees = Vec::new();
    fn walk(stmts: &[lower::VStmt], out: &mut Vec<u32>) {
        for stmt in stmts {
            match stmt {
                lower::VStmt::Block(body) => walk(body, out),
                lower::VStmt::If { accept, reject, .. } => {
                    walk(accept, out);
                    walk(reject, out);
                }
                lower::VStmt::Loop {
                    body, continuing, ..
                } => {
                    walk(body, out);
                    walk(continuing, out);
                }
                lower::VStmt::Call { function, .. } => out.push(*function),
                _ => {}
            }
        }
    }
    walk(stmts, &mut callees);
    callees
}

/// The usage-filter root walk over the raw IR's expressions (the
/// compaction mirror of the harness's `--simarena` check).
fn mark_expressions(module: &Module, stmts: &[crate::ir::Stmt], used: &mut Vec<bool>) {
    fn mark_expr(module: &Module, expr: &crate::ir::Expr, used: &mut Vec<bool>) {
        // naga: only `Compose` carries a type handle. Conversions are
        // `As` (inline), and single-scalar-argument vector constructors
        // are `Splat` (size + value only). The short-circuit lowering's
        // synthesized boolean temporary keeps the bool type alive.
        if let crate::ir::ExprKind::Construct { args } = &expr.kind {
            let composite_marks = match module.ty(expr.ty) {
                Type::Vector { .. } => {
                    !(args.len() == 1
                        && matches!(
                            module.ty(args[0].ty),
                            Type::Bool | Type::I32 | Type::U32 | Type::F32 | Type::Vector { .. }
                        ))
                }
                Type::Bool | Type::I32 | Type::U32 | Type::F32 => args.len() != 1,
                _ => true,
            };
            if composite_marks {
                mark(module, expr.ty, used);
            }
        }
        if let crate::ir::ExprKind::Binary {
            op: crate::ir::BinaryOp::LogicalAnd | crate::ir::BinaryOp::LogicalOr,
            ..
        } = &expr.kind
        {
            used[crate::ir::BOOL_TYPE as usize] = true;
        }
        match &expr.kind {
            crate::ir::ExprKind::Unary { expr, .. } => mark_expr(module, expr, used),
            crate::ir::ExprKind::Binary { left, right, .. } => {
                mark_expr(module, left, used);
                mark_expr(module, right, used);
            }
            crate::ir::ExprKind::Call { args, .. }
            | crate::ir::ExprKind::Builtin { args, .. }
            | crate::ir::ExprKind::Construct { args } => {
                for arg in args {
                    mark_expr(module, arg, used);
                }
            }
            crate::ir::ExprKind::Index { base, index } => {
                mark_expr(module, base, used);
                mark_expr(module, index, used);
            }
            crate::ir::ExprKind::Member { base, .. }
            | crate::ir::ExprKind::Swizzle { base, .. } => mark_expr(module, base, used),
            _ => {}
        }
    }
    fn walk(module: &Module, stmts: &[crate::ir::Stmt], used: &mut Vec<bool>) {
        for stmt in stmts {
            match stmt {
                crate::ir::Stmt::Let { init, .. } => mark_expr(module, init, used),
                crate::ir::Stmt::Var { init, .. } => {
                    if let Some(init) = init {
                        mark_expr(module, init, used);
                    }
                }
                crate::ir::Stmt::Assign { target, value, .. } => {
                    mark_expr(module, target, used);
                    mark_expr(module, value, used);
                }
                crate::ir::Stmt::Call { expr, .. } => mark_expr(module, expr, used),
                crate::ir::Stmt::If {
                    condition,
                    accept,
                    reject,
                    ..
                } => {
                    mark_expr(module, condition, used);
                    walk(module, accept, used);
                    walk(module, reject, used);
                }
                crate::ir::Stmt::Loop { body, .. } => walk(module, body, used),
                crate::ir::Stmt::While {
                    condition, body, ..
                } => {
                    mark_expr(module, condition, used);
                    walk(module, body, used);
                }
                crate::ir::Stmt::For {
                    init,
                    condition,
                    continuing,
                    body,
                    ..
                } => {
                    if let Some(init) = init {
                        walk(module, core::slice::from_ref(&**init), used);
                    }
                    if let Some(condition) = condition {
                        mark_expr(module, condition, used);
                    }
                    if let Some(continuing) = continuing {
                        walk(module, core::slice::from_ref(&**continuing), used);
                    }
                    walk(module, body, used);
                }
                crate::ir::Stmt::Return { value, .. } => {
                    if let Some(value) = value {
                        mark_expr(module, value, used);
                    }
                }
                crate::ir::Stmt::Discard { .. } => {}
                crate::ir::Stmt::Block { body, .. } => walk(module, body, used),
            }
        }
    }
    walk(module, stmts, used);
}

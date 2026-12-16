//! The deterministic SPIR-V emitter (E6-3).
//!
//! The emitter consumes the E6-1 typed IR and the E6-2 layout
//! calculator and writes a SPIR-V 1.0 module. Byte-identity is by
//! construction:
//!
//! - IDs are allocated from one monotone counter in a fixed order
//!   (the GLSL.std.450 import, function ids, then types, constants,
//!   globals, entry-point variables, and function-local ids in
//!   source/IR order);
//! - every table is a `Vec` indexed by the IR's numeric ids or searched
//!   linearly — no hash map is consulted, so iteration order can never
//!   leak into the output;
//! - instructions are emitted in the fixed SPIR-V logical-layout order
//!   (capabilities, extensions, imports, memory model, entry points,
//!   execution modes, debug names, annotations, declarations,
//!   functions), and function bodies in source statement order with
//!   structured control flow.
//!
//! The phase boundary: `engine-renderer/build.rs` stays on naga's
//! spv-out; this module is consumed by E6-3's tests and becomes the
//! build's emitter at E6-4's qualified switch. Naga is the validity
//! oracle (spv-in re-parse) in the tests only.

mod binary;
mod uniform;

use crate::error::{CompileError, Span};
use crate::ir::{
    AddressSpace, Attribute, BinaryOp, Builtin, BuiltinFunction, Expr, ExprKind, GlobalId,
    IoBinding, LocalId, Module, ScalarType, ShaderStage, Stmt, Type, TypeId, UnaryOp, VectorSize,
};
use crate::layout::{LayoutClass, LayoutEngine};
use binary::*;

/// Emits one SPIR-V 1.0 module for `module`.
///
/// `source` is the exact text `module` was parsed from; it is used only
/// to resolve the source locations of uniform-validity refusals. The
/// same `(module, source)` pair always produces the same bytes.
pub fn emit(module: &Module, source: &str) -> Result<Vec<u8>, CompileError> {
    Emitter::new(module, source).run()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StorageClass {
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

    fn from_address_space(space: AddressSpace) -> Option<Self> {
        match space {
            AddressSpace::Uniform => Some(Self::Uniform),
            AddressSpace::StorageRead => Some(Self::StorageBuffer),
            AddressSpace::Immediate => Some(Self::PushConstant),
            AddressSpace::Handle => Some(Self::UniformConstant),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ptr {
    id: u32,
    ty: TypeId,
    class: StorageClass,
}

#[derive(Clone, Copy, Debug)]
enum Value {
    Id(u32),
    Ptr(Ptr),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConstKey {
    Bool(bool),
    Int(TypeId, u32),
    Null(TypeId),
}

struct GlobalVar {
    id: u32,
    ty: TypeId,
    class: StorageClass,
    wrapped: bool,
}

#[derive(Default)]
struct EntryVars {
    inputs: Vec<u32>,
    outputs: Vec<u32>,
}

#[derive(Clone)]
struct EntryCtx {
    index: usize,
    inputs: Vec<u32>,
    outputs: Vec<u32>,
}

struct FnCtx {
    entry_vars: Vec<u32>,
    body: Vec<u32>,
    current_block: u32,
    terminated: bool,
    params: Vec<Value>,
    local_values: Vec<Option<u32>>,
    local_ptrs: Vec<Option<Ptr>>,
    locals: Vec<crate::ir::Local>,
    entry: Option<EntryCtx>,
}

struct Emitter<'a> {
    module: &'a Module,
    source: &'a str,
    ids: u32,
    ext_inst_id: u32,
    void_id: Option<u32>,
    sampler_type_id: Option<u32>,
    type_ids: Vec<Option<u32>>,
    vector_type_ids: Vec<(VectorSize, ScalarType, u32)>,
    sampled_image_type_ids: Vec<(u32, u32)>,
    pointer_type_ids: Vec<(u32, StorageClass, u32)>,
    function_type_ids: Vec<(u32, Vec<u32>, u32)>,
    constants: Vec<(ConstKey, u32)>,
    block_decorated: Vec<u32>,
    function_ids: Vec<u32>,
    global_vars: Vec<Option<GlobalVar>>,
    entry_vars: Vec<EntryVars>,
    declarations: Vec<u32>,
    annotations: Vec<u32>,
    debug: Vec<u32>,
    functions: Vec<u32>,
}

impl<'a> Emitter<'a> {
    fn new(module: &'a Module, source: &'a str) -> Self {
        Self {
            module,
            source,
            // ID 1 is the always-present GLSL.std.450 import.
            ids: 2,
            ext_inst_id: 1,
            void_id: None,
            sampler_type_id: None,
            type_ids: vec![None; module.types.len()],
            vector_type_ids: Vec::new(),
            sampled_image_type_ids: Vec::new(),
            pointer_type_ids: Vec::new(),
            function_type_ids: Vec::new(),
            constants: Vec::new(),
            block_decorated: Vec::new(),
            function_ids: Vec::new(),
            global_vars: Vec::new(),
            entry_vars: Vec::new(),
            declarations: Vec::new(),
            annotations: Vec::new(),
            debug: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn alloc(&mut self) -> u32 {
        let id = self.ids;
        self.ids += 1;
        id
    }

    fn invalid(&self, span: Span, rule: &'static str, message: impl Into<String>) -> CompileError {
        CompileError::at(&self.module.file, self.source, span, rule, message)
    }

    fn invalid_ir(&self, message: impl Into<String>) -> CompileError {
        self.invalid(Span::empty(0), "emit/invalid-ir", message)
    }

    fn run(mut self) -> Result<Vec<u8>, CompileError> {
        // The uniform-validity duty runs before any bytes are built:
        // an invalid uniform global refuses the whole module.
        uniform::validate_uniform_globals(self.module, self.source)?;

        // Fixed ID allocation: function ids first, in module order, so
        // calls can target any function regardless of emission order.
        self.function_ids = (0..self.module.functions.len())
            .map(|_| self.alloc())
            .collect();
        self.global_vars = (0..self.module.globals.len()).map(|_| None).collect();

        for global in 0..self.module.globals.len() {
            self.emit_global(global as GlobalId)?;
        }
        for entry in 0..self.module.entry_points.len() {
            let vars = self.emit_entry_io(entry)?;
            self.entry_vars.push(vars);
        }
        for function in 0..self.module.functions.len() {
            self.emit_function(function)?;
        }

        let mut entry_section = Vec::new();
        for (index, entry) in self.module.entry_points.iter().enumerate() {
            let execution_model = match entry.stage {
                ShaderStage::Vertex => EXECUTION_MODEL_VERTEX,
                ShaderStage::Fragment => EXECUTION_MODEL_FRAGMENT,
            };
            let function_id = *self
                .function_ids
                .get(entry.function as usize)
                .ok_or_else(|| self.invalid_ir("entry point names a missing function"))?;
            let mut operands = vec![execution_model, function_id];
            operands.extend(string_words(&entry.name));
            let vars = &self.entry_vars[index];
            operands.extend_from_slice(&vars.inputs);
            operands.extend_from_slice(&vars.outputs);
            push_op(&mut entry_section, OP_ENTRY_POINT, &operands);
        }
        // SPIR-V's logical layout requires every OpEntryPoint before
        // any OpExecutionMode.
        for entry in &self.module.entry_points {
            if entry.stage == ShaderStage::Fragment {
                let function_id = self.function_ids[entry.function as usize];
                push_op(
                    &mut entry_section,
                    OP_EXECUTION_MODE,
                    &[function_id, EXECUTION_MODE_ORIGIN_UPPER_LEFT],
                );
            }
        }

        let mut preamble = Vec::new();
        push_op(&mut preamble, OP_CAPABILITY, &[CAPABILITY_SHADER]);
        if self.uses_image_query() {
            push_op(&mut preamble, OP_CAPABILITY, &[CAPABILITY_IMAGE_QUERY]);
        }
        if self
            .module
            .globals
            .iter()
            .any(|global| global.address_space == AddressSpace::StorageRead)
        {
            // SPIR-V 1.0 needs the KHR storage-buffer class extension.
            let mut operands = Vec::new();
            operands.extend(string_words("SPV_KHR_storage_buffer_storage_class"));
            push_op(&mut preamble, 10, &operands);
        }
        let mut import_operands = vec![self.ext_inst_id];
        import_operands.extend(string_words("GLSL.std.450"));
        push_op(&mut preamble, OP_EXT_INST_IMPORT, &import_operands);
        push_op(
            &mut preamble,
            OP_MEMORY_MODEL,
            &[ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450],
        );

        let mut words = vec![MAGIC, VERSION_1_0, GENERATOR, 0, SCHEMA];
        words.extend(preamble);
        words.extend(entry_section);
        words.extend(self.debug);
        words.extend(self.annotations);
        words.extend(self.declarations);
        words.extend(self.functions);
        words[3] = self.ids;
        Ok(to_bytes(&words))
    }

    // ------------------------------------------------------------------
    // Types, constants, pointers

    fn void_type(&mut self) -> u32 {
        if let Some(id) = self.void_id {
            return id;
        }
        let id = self.alloc();
        push_op(&mut self.declarations, OP_TYPE_VOID, &[id]);
        self.void_id = Some(id);
        id
    }

    fn scalar_type_id(&mut self, scalar: ScalarType) -> Result<u32, CompileError> {
        self.emit_type(scalar.type_id())
    }

    fn vector_type_id(
        &mut self,
        size: VectorSize,
        scalar: ScalarType,
    ) -> Result<u32, CompileError> {
        if let Some((_, _, id)) = self
            .vector_type_ids
            .iter()
            .find(|(have_size, have_scalar, _)| *have_size == size && *have_scalar == scalar)
        {
            return Ok(*id);
        }
        let component = self.scalar_type_id(scalar)?;
        let id = self.alloc();
        push_op(
            &mut self.declarations,
            OP_TYPE_VECTOR,
            &[id, component, u32::from(size.components())],
        );
        self.vector_type_ids.push((size, scalar, id));
        Ok(id)
    }

    fn emit_type(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        if let Some(id) = self.type_ids.get(ty as usize).and_then(|slot| *slot) {
            return Ok(id);
        }
        let definition =
            self.module.types.get(ty as usize).cloned().ok_or_else(|| {
                self.invalid_ir(format!("type id {ty} is outside the type arena"))
            })?;
        let id = match definition {
            Type::Bool => {
                let id = self.alloc();
                push_op(&mut self.declarations, OP_TYPE_BOOL, &[id]);
                id
            }
            Type::I32 => {
                let id = self.alloc();
                push_op(&mut self.declarations, OP_TYPE_INT, &[id, 32, 1]);
                id
            }
            Type::U32 => {
                let id = self.alloc();
                push_op(&mut self.declarations, OP_TYPE_INT, &[id, 32, 0]);
                id
            }
            Type::F32 => {
                let id = self.alloc();
                push_op(&mut self.declarations, OP_TYPE_FLOAT, &[id, 32]);
                id
            }
            Type::Void => self.void_type(),
            Type::Vector { size, scalar } => self.vector_type_id(size, scalar)?,
            Type::Matrix {
                columns,
                rows,
                scalar,
            } => {
                let column = self.vector_type_id(rows, scalar)?;
                let id = self.alloc();
                push_op(
                    &mut self.declarations,
                    OP_TYPE_MATRIX,
                    &[id, column, u32::from(columns.components())],
                );
                id
            }
            Type::Array { element, count } => {
                let element_id = self.emit_type(element)?;
                let count_id = self.const_int(crate::ir::U32_TYPE, count)?;
                let id = self.alloc();
                push_op(
                    &mut self.declarations,
                    OP_TYPE_ARRAY,
                    &[id, element_id, count_id],
                );
                let stride = self.array_stride(ty)?;
                push_decorate1(&mut self.annotations, id, DECORATION_ARRAY_STRIDE, stride);
                id
            }
            Type::RuntimeArray { element } => {
                let element_id = self.emit_type(element)?;
                let id = self.alloc();
                push_op(
                    &mut self.declarations,
                    OP_TYPE_RUNTIME_ARRAY,
                    &[id, element_id],
                );
                let stride = self.array_stride(ty)?;
                push_decorate1(&mut self.annotations, id, DECORATION_ARRAY_STRIDE, stride);
                id
            }
            Type::Struct(struct_ty) => {
                let mut member_ids = Vec::with_capacity(struct_ty.members.len());
                for member in &struct_ty.members {
                    member_ids.push(self.emit_type(member.ty)?);
                }
                let id = self.alloc();
                let mut operands = vec![id];
                operands.extend(member_ids);
                push_op(&mut self.declarations, OP_TYPE_STRUCT, &operands);

                let layout = LayoutEngine::new(self.module, LayoutClass::Storage)
                    .struct_layout(ty)
                    .map_err(|error| self.invalid_ir(format!("struct layout: {error}")))?;
                for (index, (member, member_layout)) in struct_ty
                    .members
                    .iter()
                    .zip(layout.members.iter())
                    .enumerate()
                {
                    let index = index as u32;
                    push_member_decorate1(
                        &mut self.annotations,
                        id,
                        index,
                        DECORATION_OFFSET,
                        member_layout.offset,
                    );
                    if let Some(stride) = self.matrix_stride_through_arrays(member.ty)? {
                        push_member_decorate0(
                            &mut self.annotations,
                            id,
                            index,
                            DECORATION_COL_MAJOR,
                        );
                        push_member_decorate1(
                            &mut self.annotations,
                            id,
                            index,
                            DECORATION_MATRIX_STRIDE,
                            stride,
                        );
                    }
                }
                push_string_inst(&mut self.debug, OP_NAME, id, &struct_ty.name);
                for (index, member) in struct_ty.members.iter().enumerate() {
                    let mut operands = vec![id, index as u32];
                    operands.extend(string_words(&member.name));
                    push_op(&mut self.debug, OP_MEMBER_NAME, &operands);
                }
                id
            }
            Type::Texture2D { sample_type } => {
                let sample = self.scalar_type_id(sample_type)?;
                let id = self.alloc();
                push_op(
                    &mut self.declarations,
                    OP_TYPE_IMAGE,
                    &[id, sample, 1, 0, 0, 0, 1, 0],
                );
                id
            }
            Type::TextureDepth2D => {
                let sample = self.scalar_type_id(ScalarType::F32)?;
                let id = self.alloc();
                push_op(
                    &mut self.declarations,
                    OP_TYPE_IMAGE,
                    &[id, sample, 1, 1, 0, 0, 1, 0],
                );
                id
            }
            Type::Sampler | Type::SamplerComparison => {
                if let Some(id) = self.sampler_type_id {
                    id
                } else {
                    let id = self.alloc();
                    push_op(&mut self.declarations, OP_TYPE_SAMPLER, &[id]);
                    self.sampler_type_id = Some(id);
                    id
                }
            }
        };
        self.type_ids[ty as usize] = Some(id);
        Ok(id)
    }

    fn array_stride(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        let mut engine = LayoutEngine::new(self.module, LayoutClass::Storage);
        match engine.array_layout(ty) {
            Ok(layout) => Ok(layout.stride),
            Err(error) => Err(self.invalid_ir(format!("array layout: {error}"))),
        }
    }

    /// If `ty` is a matrix or an array (possibly nested) of matrices,
    /// returns the matrix's column stride; otherwise `None`. This is
    /// the same see-through rule naga uses for member decorations.
    fn matrix_stride_through_arrays(&mut self, ty: TypeId) -> Result<Option<u32>, CompileError> {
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
                    return Err(
                        self.invalid_ir(format!("type id {current} is outside the type arena"))
                    );
                }
            }
        }
    }

    fn function_type(
        &mut self,
        return_type: Option<TypeId>,
        params: &[TypeId],
    ) -> Result<u32, CompileError> {
        let return_id = match return_type {
            Some(ty) => self.emit_type(ty)?,
            None => self.void_type(),
        };
        let mut param_ids = Vec::with_capacity(params.len());
        for param in params {
            param_ids.push(self.emit_type(*param)?);
        }
        if let Some((_, _, id)) =
            self.function_type_ids
                .iter()
                .find(|(have_return, have_params, _)| {
                    *have_return == return_id && *have_params == param_ids
                })
        {
            return Ok(*id);
        }
        let id = self.alloc();
        let mut operands = vec![id, return_id];
        operands.extend(&param_ids);
        push_op(&mut self.declarations, OP_TYPE_FUNCTION, &operands);
        self.function_type_ids.push((return_id, param_ids, id));
        Ok(id)
    }

    fn pointer_type(&mut self, base: u32, class: StorageClass) -> Result<u32, CompileError> {
        if let Some((_, _, id)) = self
            .pointer_type_ids
            .iter()
            .find(|(have_base, have_class, _)| *have_base == base && *have_class == class)
        {
            return Ok(*id);
        }
        let id = self.alloc();
        push_op(
            &mut self.declarations,
            OP_TYPE_POINTER,
            &[id, class.word(), base],
        );
        self.pointer_type_ids.push((base, class, id));
        Ok(id)
    }

    fn sampled_image_type(&mut self, image_type: u32) -> u32 {
        if let Some((_, id)) = self
            .sampled_image_type_ids
            .iter()
            .find(|(have_image, _)| *have_image == image_type)
        {
            return *id;
        }
        let id = self.alloc();
        push_op(
            &mut self.declarations,
            OP_TYPE_SAMPLED_IMAGE,
            &[id, image_type],
        );
        self.sampled_image_type_ids.push((image_type, id));
        id
    }

    fn const_int(&mut self, ty: TypeId, bits: u32) -> Result<u32, CompileError> {
        if let Some((_, id)) = self
            .constants
            .iter()
            .find(|(key, _)| *key == ConstKey::Int(ty, bits))
        {
            return Ok(*id);
        }
        let type_id = self.emit_type(ty)?;
        let id = self.alloc();
        push_op(&mut self.declarations, OP_CONSTANT, &[type_id, id, bits]);
        self.constants.push((ConstKey::Int(ty, bits), id));
        Ok(id)
    }

    fn const_u32(&mut self, value: u32) -> Result<u32, CompileError> {
        self.const_int(crate::ir::U32_TYPE, value)
    }

    fn const_bool(&mut self, value: bool) -> Result<u32, CompileError> {
        if let Some((_, id)) = self
            .constants
            .iter()
            .find(|(key, _)| *key == ConstKey::Bool(value))
        {
            return Ok(*id);
        }
        let type_id = self.emit_type(crate::ir::BOOL_TYPE)?;
        let id = self.alloc();
        push_op(
            &mut self.declarations,
            if value {
                OP_CONSTANT_TRUE
            } else {
                OP_CONSTANT_FALSE
            },
            &[type_id, id],
        );
        self.constants.push((ConstKey::Bool(value), id));
        Ok(id)
    }

    fn const_null(&mut self, ty: TypeId) -> Result<u32, CompileError> {
        if let Some((_, id)) = self
            .constants
            .iter()
            .find(|(key, _)| *key == ConstKey::Null(ty))
        {
            return Ok(*id);
        }
        let type_id = self.emit_type(ty)?;
        let id = self.alloc();
        push_op(&mut self.declarations, OP_CONSTANT_NULL, &[type_id, id]);
        self.constants.push((ConstKey::Null(ty), id));
        Ok(id)
    }

    fn uses_image_query(&self) -> bool {
        self.module
            .functions
            .iter()
            .any(|function| function.body.iter().any(stmt_uses_image_query))
    }

    // ------------------------------------------------------------------
    // Globals and entry-point interface variables

    fn needs_wrapper(&self, ty: TypeId) -> bool {
        match self.module.types.get(ty as usize) {
            Some(Type::Struct(struct_ty)) => match struct_ty.members.last() {
                Some(member) => !matches!(
                    self.module.types.get(member.ty as usize),
                    Some(Type::RuntimeArray { .. })
                ),
                None => false,
            },
            Some(_) => true,
            None => false,
        }
    }

    fn decorate_block(&mut self, type_id: u32) {
        if !self.block_decorated.contains(&type_id) {
            push_decorate0(&mut self.annotations, type_id, DECORATION_BLOCK);
            self.block_decorated.push(type_id);
        }
    }

    fn mapped_binding(group: u32, binding: u32) -> u32 {
        // build.rs's binding map: group 0's binding 1 aliases the
        // combined image sampler at descriptor 0.
        if group == 0 && binding == 1 {
            0
        } else {
            binding
        }
    }

    fn emit_global(&mut self, global_id: GlobalId) -> Result<(), CompileError> {
        let global = self
            .module
            .globals
            .get(global_id as usize)
            .cloned()
            .ok_or_else(|| self.invalid_ir(format!("global id {global_id} is missing")))?;
        let class = StorageClass::from_address_space(global.address_space)
            .ok_or_else(|| self.invalid_ir("global has no storage class"))?;
        let user_type = self.emit_type(global.ty)?;

        let (pointer, wrapped) = if global.address_space == AddressSpace::Handle {
            (self.pointer_type(user_type, class)?, false)
        } else if self.needs_wrapper(global.ty) {
            let wrapper = self.alloc();
            self.decorate_block(wrapper);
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
                &[wrapper, user_type],
            );
            (self.pointer_type(wrapper, class)?, true)
        } else {
            self.decorate_block(user_type);
            (self.pointer_type(user_type, class)?, false)
        };

        let id = self.alloc();
        push_op(
            &mut self.declarations,
            OP_VARIABLE,
            &[pointer, id, class.word()],
        );
        if let (Some(group), Some(binding)) = (global.group, global.binding) {
            push_decorate1(&mut self.annotations, id, DECORATION_DESCRIPTOR_SET, group);
            push_decorate1(
                &mut self.annotations,
                id,
                DECORATION_BINDING,
                Self::mapped_binding(group, binding),
            );
        }
        if global.address_space == AddressSpace::StorageRead {
            push_decorate0(&mut self.annotations, id, DECORATION_NON_WRITABLE);
        }
        push_string_inst(&mut self.debug, OP_NAME, id, &global.name);
        self.global_vars[global_id as usize] = Some(GlobalVar {
            id,
            ty: global.ty,
            class,
            wrapped,
        });
        Ok(())
    }

    fn emit_entry_io(&mut self, entry_index: usize) -> Result<EntryVars, CompileError> {
        let entry = self
            .module
            .entry_points
            .get(entry_index)
            .cloned()
            .ok_or_else(|| self.invalid_ir("entry point index is missing"))?;
        let mut vars = EntryVars::default();
        for input in &entry.inputs {
            let id = self.emit_io_variable(input, StorageClass::Input, entry.stage)?;
            vars.inputs.push(id);
        }
        for output in &entry.outputs {
            let id = self.emit_io_variable(output, StorageClass::Output, entry.stage)?;
            vars.outputs.push(id);
        }
        Ok(vars)
    }

    fn emit_io_variable(
        &mut self,
        io: &crate::ir::IoVariable,
        class: StorageClass,
        stage: ShaderStage,
    ) -> Result<u32, CompileError> {
        let ty = self.emit_type(io.ty)?;
        let pointer = self.pointer_type(ty, class)?;
        let id = self.alloc();
        push_op(
            &mut self.declarations,
            OP_VARIABLE,
            &[pointer, id, class.word()],
        );
        match io.binding {
            IoBinding::Location(location) => {
                push_decorate1(&mut self.annotations, id, DECORATION_LOCATION, location);
            }
            IoBinding::Builtin(Builtin::Position) => {
                push_decorate1(
                    &mut self.annotations,
                    id,
                    DECORATION_BUILTIN,
                    BUILTIN_POSITION,
                );
            }
            IoBinding::Builtin(Builtin::VertexIndex) => {
                push_decorate1(
                    &mut self.annotations,
                    id,
                    DECORATION_BUILTIN,
                    BUILTIN_VERTEX_INDEX,
                );
            }
        }
        if io.invariant {
            push_decorate0(&mut self.annotations, id, DECORATION_INVARIANT);
        }
        // Vulkan requires integer fragment inputs to be flat; the
        // same decoration is forbidden on vertex inputs and fragment
        // outputs (VUID-StandaloneSpirv-Flat-06201/06202), so the
        // stage/direction decides, exactly as naga's writer does.
        if class == StorageClass::Input
            && stage == ShaderStage::Fragment
            && self.io_is_integer(io.ty)
        {
            push_decorate0(&mut self.annotations, id, DECORATION_FLAT);
        }
        push_string_inst(&mut self.debug, OP_NAME, id, &io.name);
        Ok(id)
    }

    fn io_is_integer(&self, ty: TypeId) -> bool {
        match self.module.types.get(ty as usize) {
            Some(Type::I32 | Type::U32) => true,
            Some(Type::Vector { scalar, .. }) => scalar.is_integer(),
            _ => false,
        }
    }

    fn emit_global_ptr(&mut self, ctx: &mut FnCtx, global: GlobalId) -> Result<Ptr, CompileError> {
        let (var_id, var_ty, var_class, wrapped) = {
            let var = self
                .global_vars
                .get(global as usize)
                .and_then(|slot| slot.as_ref())
                .ok_or_else(|| self.invalid_ir(format!("global id {global} was not emitted")))?;
            (var.id, var.ty, var.class, var.wrapped)
        };
        if !wrapped {
            return Ok(Ptr {
                id: var_id,
                ty: var_ty,
                class: var_class,
            });
        }
        let zero = self.const_u32(0)?;
        let user_type = self.emit_type(var_ty)?;
        let pointer_type = self.pointer_type(user_type, var_class)?;
        let id = self.alloc();
        push_op(
            &mut ctx.body,
            OP_ACCESS_CHAIN,
            &[pointer_type, id, var_id, zero],
        );
        Ok(Ptr {
            id,
            ty: var_ty,
            class: var_class,
        })
    }

    // ------------------------------------------------------------------
    // Functions

    fn emit_function(&mut self, function_index: usize) -> Result<(), CompileError> {
        let function = self
            .module
            .functions
            .get(function_index)
            .cloned()
            .ok_or_else(|| self.invalid_ir("function index is missing"))?;
        let entry_index = self
            .module
            .entry_points
            .iter()
            .position(|entry| entry.function as usize == function_index);
        let function_id = self.function_ids[function_index];

        let (return_type, param_types): (Option<TypeId>, Vec<TypeId>) = if entry_index.is_some() {
            (None, Vec::new())
        } else {
            (
                function.return_type,
                function.params.iter().map(|param| param.ty).collect(),
            )
        };
        let return_id = match return_type {
            Some(ty) => self.emit_type(ty)?,
            None => self.void_type(),
        };
        let function_type = self.function_type(return_type, &param_types)?;

        let mut header = Vec::new();
        push_op(
            &mut header,
            OP_FUNCTION,
            &[return_id, function_id, FUNCTION_CONTROL_NONE, function_type],
        );
        push_string_inst(&mut self.debug, OP_NAME, function_id, &function.name);

        let mut params = Vec::with_capacity(function.params.len());
        if entry_index.is_none() {
            for param in &function.params {
                let ty = self.emit_type(param.ty)?;
                let id = self.alloc();
                push_op(&mut header, OP_FUNCTION_PARAMETER, &[ty, id]);
                push_string_inst(&mut self.debug, OP_NAME, id, &param.name);
                params.push(Value::Id(id));
            }
        }
        let label = self.alloc();
        push_op(&mut header, OP_LABEL, &[label]);

        let mut ctx = FnCtx {
            entry_vars: Vec::new(),
            body: Vec::new(),
            current_block: label,
            terminated: false,
            params,
            local_values: vec![None; function.locals.len()],
            local_ptrs: vec![None; function.locals.len()],
            locals: function.locals.clone(),
            entry: entry_index.map(|index| EntryCtx {
                index,
                inputs: self.entry_vars[index].inputs.clone(),
                outputs: self.entry_vars[index].outputs.clone(),
            }),
        };

        if let Some(index) = entry_index {
            let entry = self.module.entry_points[index].clone();
            let mut next_input = 0usize;
            for param in &function.params {
                let has_binding = param
                    .attrs
                    .iter()
                    .any(|attr| matches!(attr, Attribute::Location(_) | Attribute::Builtin(_)));
                if has_binding {
                    let input = entry.inputs.get(next_input).ok_or_else(|| {
                        self.invalid_ir("entry point inputs do not match its parameters")
                    })?;
                    let variable = *ctx
                        .entry
                        .as_ref()
                        .and_then(|entry| entry.inputs.get(next_input))
                        .ok_or_else(|| {
                            self.invalid_ir("entry point inputs do not match its parameters")
                        })?;
                    let ty = self.emit_type(input.ty)?;
                    let id = self.alloc();
                    push_op(&mut ctx.body, OP_LOAD, &[ty, id, variable]);
                    ctx.params.push(Value::Id(id));
                    next_input += 1;
                    continue;
                }
                if !matches!(
                    self.module.types.get(param.ty as usize),
                    Some(Type::Struct(_))
                ) {
                    return Err(
                        self.invalid_ir("an entry parameter has no binding and is not a struct")
                    );
                }
                let value = self.load_entry_input(&mut ctx, &mut next_input, param.ty)?;
                ctx.params.push(Value::Id(value));
            }
            if next_input != entry.inputs.len() {
                return Err(self.invalid_ir("entry point inputs do not match its parameters"));
            }
        }

        self.emit_stmts(&mut ctx, &function.body)?;
        if !ctx.terminated {
            if return_type.is_some() {
                // Type checking rejects a missing return; this is a
                // fail-closed guard for hand-built IR.
                push_op(&mut ctx.body, OP_UNREACHABLE, &[]);
            } else {
                push_op(&mut ctx.body, OP_RETURN, &[]);
            }
        }
        push_op(&mut ctx.body, OP_FUNCTION_END, &[]);

        let mut words = header;
        words.extend(ctx.entry_vars);
        words.extend(ctx.body);
        self.functions.extend(words);
        Ok(())
    }

    fn alloc_local(&mut self, ctx: &mut FnCtx, ty: TypeId) -> Result<Ptr, CompileError> {
        let type_id = self.emit_type(ty)?;
        let pointer_type = self.pointer_type(type_id, StorageClass::Function)?;
        let id = self.alloc();
        push_op(
            &mut ctx.entry_vars,
            OP_VARIABLE,
            &[pointer_type, id, STORAGE_FUNCTION],
        );
        Ok(Ptr {
            id,
            ty,
            class: StorageClass::Function,
        })
    }

    fn load_ptr(&mut self, ctx: &mut FnCtx, ptr: Ptr) -> Result<u32, CompileError> {
        let ty = self.emit_type(ptr.ty)?;
        let id = self.alloc();
        push_op(&mut ctx.body, OP_LOAD, &[ty, id, ptr.id]);
        Ok(id)
    }

    fn store_ptr(&mut self, ctx: &mut FnCtx, ptr: Ptr, value: u32) {
        push_op(&mut ctx.body, OP_STORE, &[ptr.id, value]);
    }

    fn begin_block(&mut self, ctx: &mut FnCtx, label: u32) {
        push_op(&mut ctx.body, OP_LABEL, &[label]);
        ctx.current_block = label;
        ctx.terminated = false;
    }

    fn branch(&mut self, ctx: &mut FnCtx, target: u32) {
        push_op(&mut ctx.body, OP_BRANCH, &[target]);
        ctx.terminated = true;
    }

    // ------------------------------------------------------------------
    // Statements

    fn emit_stmts(&mut self, ctx: &mut FnCtx, stmts: &[Stmt]) -> Result<(), CompileError> {
        for stmt in stmts {
            if ctx.terminated {
                break;
            }
            self.emit_stmt(ctx, stmt)?;
        }
        Ok(())
    }

    fn emit_stmt(&mut self, ctx: &mut FnCtx, stmt: &Stmt) -> Result<(), CompileError> {
        match stmt {
            Stmt::Let { local, init, .. } => {
                let value = self.emit_value(ctx, init)?;
                self.set_local_value(ctx, *local, value)?;
            }
            Stmt::Var { local, init, .. } => {
                let local_def = self.local(ctx, *local)?;
                let ptr = self.alloc_local(ctx, local_def.ty)?;
                self.set_local_ptr(ctx, *local, ptr)?;
                let value = match init {
                    Some(init) => self.emit_value(ctx, init)?,
                    None => self.const_null(local_def.ty)?,
                };
                self.store_ptr(ctx, ptr, value);
            }
            Stmt::Assign { target, value, .. } => {
                let ptr = self.emit_lvalue(ctx, target)?;
                let value = self.emit_value(ctx, value)?;
                self.store_ptr(ctx, ptr, value);
            }
            Stmt::Call { expr, .. } => {
                let _ = self.emit_expr(ctx, expr)?;
            }
            Stmt::If {
                condition,
                accept,
                reject,
                ..
            } => {
                let condition = self.emit_value(ctx, condition)?;
                let accept_label = self.alloc();
                let reject_label = self.alloc();
                let merge_label = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_SELECTION_MERGE,
                    &[merge_label, SELECTION_CONTROL_NONE],
                );
                push_op(
                    &mut ctx.body,
                    OP_BRANCH_CONDITIONAL,
                    &[condition, accept_label, reject_label],
                );
                ctx.terminated = true;

                self.begin_block(ctx, accept_label);
                self.emit_stmts(ctx, accept)?;
                let accept_falls = !ctx.terminated;
                if accept_falls {
                    self.branch(ctx, merge_label);
                }

                self.begin_block(ctx, reject_label);
                self.emit_stmts(ctx, reject)?;
                let reject_falls = !ctx.terminated;
                if reject_falls {
                    self.branch(ctx, merge_label);
                }

                self.begin_block(ctx, merge_label);
                if !accept_falls && !reject_falls {
                    push_op(&mut ctx.body, OP_UNREACHABLE, &[]);
                    ctx.terminated = true;
                }
            }
            Stmt::Loop { body, .. } => {
                let header = self.alloc();
                let body_label = self.alloc();
                let continue_label = self.alloc();
                let merge_label = self.alloc();
                self.branch(ctx, header);

                self.begin_block(ctx, header);
                push_op(
                    &mut ctx.body,
                    OP_LOOP_MERGE,
                    &[merge_label, continue_label, LOOP_CONTROL_NONE],
                );
                self.branch(ctx, body_label);

                self.begin_block(ctx, body_label);
                self.emit_stmts(ctx, body)?;
                let body_falls = !ctx.terminated;
                if body_falls {
                    self.branch(ctx, continue_label);
                }

                self.begin_block(ctx, continue_label);
                if body_falls {
                    self.branch(ctx, header);
                } else {
                    push_op(&mut ctx.body, OP_UNREACHABLE, &[]);
                    ctx.terminated = true;
                }

                self.begin_block(ctx, merge_label);
                push_op(&mut ctx.body, OP_UNREACHABLE, &[]);
                ctx.terminated = true;
            }
            Stmt::While {
                condition, body, ..
            } => {
                let header = self.alloc();
                let condition_label = self.alloc();
                let body_label = self.alloc();
                let continue_label = self.alloc();
                let merge_label = self.alloc();
                self.branch(ctx, header);

                self.begin_block(ctx, header);
                push_op(
                    &mut ctx.body,
                    OP_LOOP_MERGE,
                    &[merge_label, continue_label, LOOP_CONTROL_NONE],
                );
                self.branch(ctx, condition_label);

                self.begin_block(ctx, condition_label);
                let condition = self.emit_value(ctx, condition)?;
                push_op(
                    &mut ctx.body,
                    OP_BRANCH_CONDITIONAL,
                    &[condition, body_label, merge_label],
                );
                ctx.terminated = true;

                self.begin_block(ctx, body_label);
                self.emit_stmts(ctx, body)?;
                let body_falls = !ctx.terminated;
                if body_falls {
                    self.branch(ctx, continue_label);
                }

                self.begin_block(ctx, continue_label);
                if body_falls {
                    self.branch(ctx, header);
                } else {
                    push_op(&mut ctx.body, OP_UNREACHABLE, &[]);
                    ctx.terminated = true;
                }

                self.begin_block(ctx, merge_label);
            }
            Stmt::For {
                init,
                condition,
                continuing,
                body,
                ..
            } => {
                if let Some(init) = init {
                    self.emit_stmt(ctx, init)?;
                }
                let header = self.alloc();
                let condition_label = self.alloc();
                let body_label = self.alloc();
                let continue_label = self.alloc();
                let merge_label = self.alloc();
                self.branch(ctx, header);

                self.begin_block(ctx, header);
                push_op(
                    &mut ctx.body,
                    OP_LOOP_MERGE,
                    &[merge_label, continue_label, LOOP_CONTROL_NONE],
                );
                self.branch(ctx, condition_label);

                self.begin_block(ctx, condition_label);
                if let Some(condition) = condition {
                    let condition = self.emit_value(ctx, condition)?;
                    push_op(
                        &mut ctx.body,
                        OP_BRANCH_CONDITIONAL,
                        &[condition, body_label, merge_label],
                    );
                } else {
                    self.branch(ctx, body_label);
                }
                ctx.terminated = true;

                self.begin_block(ctx, body_label);
                self.emit_stmts(ctx, body)?;
                let body_falls = !ctx.terminated;
                if body_falls {
                    self.branch(ctx, continue_label);
                }

                self.begin_block(ctx, continue_label);
                if let Some(continuing) = continuing {
                    self.emit_stmt(ctx, continuing)?;
                }
                if !ctx.terminated {
                    self.branch(ctx, header);
                }

                self.begin_block(ctx, merge_label);
            }
            Stmt::Return { value, .. } => {
                if let Some(entry) = ctx.entry.clone() {
                    self.emit_entry_return(ctx, &entry, value.as_ref())?;
                } else if let Some(value) = value {
                    let value = self.emit_value(ctx, value)?;
                    push_op(&mut ctx.body, OP_RETURN_VALUE, &[value]);
                } else {
                    push_op(&mut ctx.body, OP_RETURN, &[]);
                }
                ctx.terminated = true;
            }
            Stmt::Discard { .. } => {
                push_op(&mut ctx.body, OP_KILL, &[]);
                ctx.terminated = true;
            }
            Stmt::Block { body, .. } => {
                self.emit_stmts(ctx, body)?;
            }
        }
        Ok(())
    }

    fn local(&self, ctx: &FnCtx, local: LocalId) -> Result<crate::ir::Local, CompileError> {
        ctx.locals
            .get(local as usize)
            .cloned()
            .ok_or_else(|| self.invalid_ir(format!("local id {local} is missing")))
    }

    fn set_local_value(
        &mut self,
        ctx: &mut FnCtx,
        local: LocalId,
        value: u32,
    ) -> Result<(), CompileError> {
        let slot = ctx
            .local_values
            .get_mut(local as usize)
            .ok_or_else(|| self.invalid_ir(format!("local id {local} is missing")))?;
        *slot = Some(value);
        Ok(())
    }

    fn set_local_ptr(
        &mut self,
        ctx: &mut FnCtx,
        local: LocalId,
        ptr: Ptr,
    ) -> Result<(), CompileError> {
        let slot = ctx
            .local_ptrs
            .get_mut(local as usize)
            .ok_or_else(|| self.invalid_ir(format!("local id {local} is missing")))?;
        *slot = Some(ptr);
        Ok(())
    }

    /// Loads one flattened entry input, recursively rebuilding a
    /// struct parameter from its leaf members.
    fn load_entry_input(
        &mut self,
        ctx: &mut FnCtx,
        next: &mut usize,
        ty: TypeId,
    ) -> Result<u32, CompileError> {
        if let Some(Type::Struct(struct_ty)) = self.module.types.get(ty as usize).cloned() {
            let mut members = Vec::with_capacity(struct_ty.members.len());
            for member in &struct_ty.members {
                members.push(self.load_entry_input(ctx, next, member.ty)?);
            }
            let struct_type = self.emit_type(ty)?;
            let id = self.alloc();
            let mut operands = vec![struct_type, id];
            operands.extend(members);
            push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
            return Ok(id);
        }
        let variable = *ctx
            .entry
            .as_ref()
            .and_then(|entry| entry.inputs.get(*next))
            .ok_or_else(|| self.invalid_ir("entry point inputs do not match its parameters"))?;
        let ty = self.emit_type(ty)?;
        let id = self.alloc();
        push_op(&mut ctx.body, OP_LOAD, &[ty, id, variable]);
        *next += 1;
        Ok(id)
    }

    /// Stores a returned value into the entry point's flattened output
    /// variables, recursively decomposing a struct return.
    fn store_entry_output(
        &mut self,
        ctx: &mut FnCtx,
        entry: &EntryCtx,
        next: &mut usize,
        ty: TypeId,
        value: u32,
    ) -> Result<(), CompileError> {
        if let Some(Type::Struct(struct_ty)) = self.module.types.get(ty as usize).cloned() {
            for (index, member) in struct_ty.members.iter().enumerate() {
                let member_type = self.emit_type(member.ty)?;
                let id = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_COMPOSITE_EXTRACT,
                    &[member_type, id, value, index as u32],
                );
                self.store_entry_output(ctx, entry, next, member.ty, id)?;
            }
            return Ok(());
        }
        let variable = *entry
            .outputs
            .get(*next)
            .ok_or_else(|| self.invalid_ir("entry point outputs do not match its return type"))?;
        push_op(&mut ctx.body, OP_STORE, &[variable, value]);
        *next += 1;
        Ok(())
    }

    fn emit_entry_return(
        &mut self,
        ctx: &mut FnCtx,
        entry: &EntryCtx,
        value: Option<&Expr>,
    ) -> Result<(), CompileError> {
        let entry_def = self
            .module
            .entry_points
            .get(entry.index)
            .cloned()
            .ok_or_else(|| self.invalid_ir("entry point is missing"))?;
        if !entry_def.outputs.is_empty() {
            let value = value.ok_or_else(|| {
                self.invalid_ir("an entry point with outputs must return a value")
            })?;
            let value_id = self.emit_value(ctx, value)?;
            let mut next_output = 0usize;
            self.store_entry_output(ctx, entry, &mut next_output, value.ty, value_id)?;
            if next_output != entry_def.outputs.len() {
                return Err(self.invalid_ir("entry point outputs do not match its return type"));
            }
        }

        // The coordinate epilogue: naga's
        // write_epilogue_position_y_flip equivalent. A Vulkan clip
        // position has the opposite Y direction from the WGSL/NDC
        // convention, so every vertex-position output is negated in Y
        // exactly once, after the store that writes it.
        for (index, output) in entry_def.outputs.iter().enumerate() {
            if output.binding == IoBinding::Builtin(Builtin::Position)
                && entry_def.stage == ShaderStage::Vertex
            {
                let variable = entry.outputs[index];
                let float_type = self.scalar_type_id(ScalarType::F32)?;
                let pointer_type = self.pointer_type(float_type, StorageClass::Output)?;
                let one = self.const_u32(1)?;
                let access = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_ACCESS_CHAIN,
                    &[pointer_type, access, variable, one],
                );
                let loaded = self.alloc();
                push_op(&mut ctx.body, OP_LOAD, &[float_type, loaded, access]);
                let negated = self.alloc();
                push_op(&mut ctx.body, OP_F_NEGATE, &[float_type, negated, loaded]);
                push_op(&mut ctx.body, OP_STORE, &[access, negated]);
            }
        }
        push_op(&mut ctx.body, OP_RETURN, &[]);
        Ok(())
    }

    // ------------------------------------------------------------------
    // Expressions

    fn emit_expr(&mut self, ctx: &mut FnCtx, expr: &Expr) -> Result<Value, CompileError> {
        match &expr.kind {
            ExprKind::Bool(value) => Ok(Value::Id(self.const_bool(*value)?)),
            ExprKind::Int { value, .. } => {
                let bits = *value as u32;
                Ok(Value::Id(self.const_int(expr.ty, bits)?))
            }
            ExprKind::Float(value) => Ok(Value::Id(self.const_int(expr.ty, value.to_bits())?)),
            ExprKind::Param(index) => ctx
                .params
                .get(*index as usize)
                .copied()
                .ok_or_else(|| self.invalid_ir(format!("parameter index {index} is missing"))),
            ExprKind::Local(local) => {
                if let Some(value) = ctx.local_values.get(*local as usize).and_then(|slot| *slot) {
                    Ok(Value::Id(value))
                } else if let Some(ptr) = ctx.local_ptrs.get(*local as usize).and_then(|slot| *slot)
                {
                    Ok(Value::Ptr(ptr))
                } else {
                    Err(self.invalid_ir(format!("local id {local} is not bound")))
                }
            }
            ExprKind::Global(global) => Ok(Value::Ptr(self.emit_global_ptr(ctx, *global)?)),
            ExprKind::Unary { op, expr: operand } => {
                let value = self.emit_value(ctx, operand)?;
                self.emit_unary(ctx, *op, value, expr.ty)
            }
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) {
                    let value = self.emit_logical(ctx, *op, left, right)?;
                    Ok(Value::Id(value))
                } else {
                    let left_value = self.emit_value(ctx, left)?;
                    let right_value = self.emit_value(ctx, right)?;
                    self.emit_binary(
                        ctx,
                        *op,
                        left_value,
                        left.ty,
                        right_value,
                        right.ty,
                        expr.ty,
                    )
                }
            }
            ExprKind::Call { function, args } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let function_id = *self
                    .function_ids
                    .get(*function as usize)
                    .ok_or_else(|| self.invalid_ir("call names a missing function"))?;
                let function_def = self
                    .module
                    .functions
                    .get(*function as usize)
                    .ok_or_else(|| self.invalid_ir("call names a missing function"))?;
                let return_type = function_def.return_type;
                let result_type = match return_type {
                    Some(ty) => self.emit_type(ty)?,
                    None => self.void_type(),
                };
                let result = self.alloc();
                let mut operands = vec![result_type, result, function_id];
                operands.extend(values);
                push_op(&mut ctx.body, OP_FUNCTION_CALL, &operands);
                Ok(Value::Id(result))
            }
            ExprKind::Builtin { function, args } => {
                let value = self.emit_builtin(ctx, *function, args, expr.ty)?;
                Ok(Value::Id(value))
            }
            ExprKind::Construct { args } => {
                let value = self.emit_construct(ctx, expr.ty, args)?;
                Ok(Value::Id(value))
            }
            ExprKind::Index { base, index } => self.emit_index(ctx, expr, base, index),
            ExprKind::Member { base, member } => self.emit_member(ctx, expr, base, *member),
            ExprKind::Swizzle { base, components } => {
                self.emit_swizzle(ctx, expr, base, components)
            }
        }
    }

    fn emit_value(&mut self, ctx: &mut FnCtx, expr: &Expr) -> Result<u32, CompileError> {
        match self.emit_expr(ctx, expr)? {
            Value::Id(id) => Ok(id),
            Value::Ptr(ptr) => self.load_ptr(ctx, ptr),
        }
    }

    fn emit_lvalue(&mut self, ctx: &mut FnCtx, expr: &Expr) -> Result<Ptr, CompileError> {
        match self.emit_expr(ctx, expr)? {
            Value::Ptr(ptr) => Ok(ptr),
            Value::Id(id) => {
                let ptr = self.alloc_local(ctx, expr.ty)?;
                self.store_ptr(ctx, ptr, id);
                Ok(ptr)
            }
        }
    }

    fn emit_unary(
        &mut self,
        ctx: &mut FnCtx,
        op: UnaryOp,
        value: u32,
        ty: TypeId,
    ) -> Result<Value, CompileError> {
        let opcode = match op {
            UnaryOp::Neg => match self.module.types.get(ty as usize) {
                Some(Type::F32)
                | Some(Type::Vector {
                    scalar: ScalarType::F32,
                    ..
                }) => OP_F_NEGATE,
                Some(Type::Matrix { .. }) => {
                    return self.emit_matrix_unary(ctx, OP_F_NEGATE, value, ty);
                }
                Some(Type::I32 | Type::U32)
                | Some(Type::Vector {
                    scalar: ScalarType::I32 | ScalarType::U32,
                    ..
                }) => OP_S_NEGATE,
                _ => return Err(self.invalid_ir("negation of a non-numeric value")),
            },
            UnaryOp::Not => OP_LOGICAL_NOT,
            UnaryOp::BitNot => OP_NOT,
        };
        let result_type = self.emit_type(ty)?;
        let result = self.alloc();
        push_op(&mut ctx.body, opcode, &[result_type, result, value]);
        Ok(Value::Id(result))
    }

    fn emit_matrix_unary(
        &mut self,
        ctx: &mut FnCtx,
        opcode: u32,
        value: u32,
        ty: TypeId,
    ) -> Result<Value, CompileError> {
        let (columns, rows, scalar) = match self.module.types.get(ty as usize) {
            Some(Type::Matrix {
                columns,
                rows,
                scalar,
            }) => (*columns, *rows, *scalar),
            _ => return Err(self.invalid_ir("matrix unary operand is not a matrix")),
        };
        let column_type = self.vector_type_id(rows, scalar)?;
        let matrix_type = self.emit_type(ty)?;
        let mut column_values = Vec::new();
        for column in 0..columns.components() {
            let source = self.alloc();
            push_op(
                &mut ctx.body,
                OP_COMPOSITE_EXTRACT,
                &[column_type, source, value, u32::from(column)],
            );
            let negated = self.alloc();
            push_op(&mut ctx.body, opcode, &[column_type, negated, source]);
            column_values.push(negated);
        }
        let result = self.alloc();
        let mut operands = vec![matrix_type, result];
        operands.extend(column_values);
        push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
        Ok(Value::Id(result))
    }

    fn emit_logical(
        &mut self,
        ctx: &mut FnCtx,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
    ) -> Result<u32, CompileError> {
        let left_value = self.emit_value(ctx, left)?;
        let left_end = ctx.current_block;
        let rhs_label = self.alloc();
        let merge_label = self.alloc();
        push_op(
            &mut ctx.body,
            OP_SELECTION_MERGE,
            &[merge_label, SELECTION_CONTROL_NONE],
        );
        let (true_label, false_label) = match op {
            BinaryOp::LogicalAnd => (rhs_label, merge_label),
            BinaryOp::LogicalOr => (merge_label, rhs_label),
            _ => return Err(self.invalid_ir("non-logical operator in logical emission")),
        };
        push_op(
            &mut ctx.body,
            OP_BRANCH_CONDITIONAL,
            &[left_value, true_label, false_label],
        );
        ctx.terminated = true;

        self.begin_block(ctx, rhs_label);
        let right_value = self.emit_value(ctx, right)?;
        let right_end = ctx.current_block;
        if !ctx.terminated {
            self.branch(ctx, merge_label);
        }

        self.begin_block(ctx, merge_label);
        let bool_type = self.emit_type(crate::ir::BOOL_TYPE)?;
        let result = self.alloc();
        push_op(
            &mut ctx.body,
            OP_PHI,
            &[
                bool_type,
                result,
                left_value,
                left_end,
                right_value,
                right_end,
            ],
        );
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_binary(
        &mut self,
        ctx: &mut FnCtx,
        op: BinaryOp,
        left: u32,
        left_ty: TypeId,
        right: u32,
        right_ty: TypeId,
        result_ty: TypeId,
    ) -> Result<Value, CompileError> {
        let result_type = self.emit_type(result_ty)?;
        let left_def = self.module.types.get(left_ty as usize).cloned();
        let right_def = self.module.types.get(right_ty as usize).cloned();
        let scalar = match &left_def {
            Some(Type::Bool) => Some(ScalarType::Bool),
            Some(Type::I32) => Some(ScalarType::I32),
            Some(Type::U32) => Some(ScalarType::U32),
            Some(Type::F32) => Some(ScalarType::F32),
            Some(Type::Vector { scalar, .. }) | Some(Type::Matrix { scalar, .. }) => Some(*scalar),
            _ => None,
        };

        let simple_opcode = match op {
            BinaryOp::Add => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ADD,
                _ => OP_I_ADD,
            }),
            BinaryOp::Sub => Some(match scalar {
                Some(ScalarType::F32) => OP_F_SUB,
                _ => OP_I_SUB,
            }),
            BinaryOp::Mul => None,
            BinaryOp::Div => None,
            BinaryOp::Rem => Some(match scalar {
                Some(ScalarType::I32) => OP_S_REM,
                _ => OP_U_MOD,
            }),
            BinaryOp::Shl | BinaryOp::Shr => None,
            BinaryOp::BitAnd => Some(OP_BITWISE_AND),
            BinaryOp::BitXor => Some(OP_BITWISE_XOR),
            BinaryOp::BitOr => Some(OP_BITWISE_OR),
            BinaryOp::LogicalAnd | BinaryOp::LogicalOr => None,
            BinaryOp::Equal => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_EQUAL,
                Some(ScalarType::Bool) => OP_LOGICAL_EQUAL,
                _ => OP_I_EQUAL,
            }),
            BinaryOp::NotEqual => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_NOT_EQUAL,
                Some(ScalarType::Bool) => OP_LOGICAL_NOT_EQUAL,
                _ => OP_I_NOT_EQUAL,
            }),
            BinaryOp::Less => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_LESS_THAN,
                Some(ScalarType::I32) => OP_S_LESS_THAN,
                _ => OP_U_LESS_THAN,
            }),
            BinaryOp::LessEqual => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_LESS_THAN_EQUAL,
                Some(ScalarType::I32) => OP_S_LESS_THAN_EQUAL,
                _ => OP_U_LESS_THAN_EQUAL,
            }),
            BinaryOp::Greater => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_GREATER_THAN,
                Some(ScalarType::I32) => OP_S_GREATER_THAN,
                _ => OP_U_GREATER_THAN,
            }),
            BinaryOp::GreaterEqual => Some(match scalar {
                Some(ScalarType::F32) => OP_F_ORD_GREATER_THAN_EQUAL,
                Some(ScalarType::I32) => OP_S_GREATER_THAN_EQUAL,
                _ => OP_U_GREATER_THAN_EQUAL,
            }),
        };

        if let Some(opcode) = simple_opcode {
            if matches!(left_def, Some(Type::Matrix { .. }))
                && matches!(op, BinaryOp::Add | BinaryOp::Sub)
            {
                return self.emit_matrix_binary(ctx, opcode, left, right, result_ty);
            }
            let result = self.alloc();
            push_op(&mut ctx.body, opcode, &[result_type, result, left, right]);
            return Ok(Value::Id(result));
        }

        match op {
            BinaryOp::Mul => match (&left_def, &right_def) {
                (Some(Type::Matrix { .. }), Some(Type::Matrix { .. })) => {
                    let result = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_MATRIX_TIMES_MATRIX,
                        &[result_type, result, left, right],
                    );
                    Ok(Value::Id(result))
                }
                (Some(Type::Matrix { .. }), Some(Type::Vector { .. })) => {
                    let result = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_MATRIX_TIMES_VECTOR,
                        &[result_type, result, left, right],
                    );
                    Ok(Value::Id(result))
                }
                (Some(Type::Vector { .. }), Some(Type::Matrix { .. })) => {
                    let result = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_VECTOR_TIMES_MATRIX,
                        &[result_type, result, left, right],
                    );
                    Ok(Value::Id(result))
                }
                (Some(Type::Matrix { .. }), Some(Type::F32))
                | (Some(Type::F32), Some(Type::Matrix { .. })) => {
                    let (matrix, scalar) = if matches!(left_def, Some(Type::Matrix { .. })) {
                        (left, right)
                    } else {
                        (right, left)
                    };
                    let result = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_MATRIX_TIMES_SCALAR,
                        &[result_type, result, matrix, scalar],
                    );
                    Ok(Value::Id(result))
                }
                (Some(Type::Vector { scalar, .. }), Some(Type::I32 | Type::U32 | Type::F32))
                | (Some(Type::I32 | Type::U32 | Type::F32), Some(Type::Vector { scalar, .. })) => {
                    let (vector, scalar_id) = if matches!(left_def, Some(Type::Vector { .. })) {
                        (left, right)
                    } else {
                        (right, left)
                    };
                    if *scalar == ScalarType::F32 {
                        let result = self.alloc();
                        push_op(
                            &mut ctx.body,
                            OP_VECTOR_TIMES_SCALAR,
                            &[result_type, result, vector, scalar_id],
                        );
                        Ok(Value::Id(result))
                    } else {
                        let splat = self.splat_scalar(ctx, scalar_id, result_ty)?;
                        let result = self.alloc();
                        push_op(
                            &mut ctx.body,
                            OP_I_MUL,
                            &[result_type, result, vector, splat],
                        );
                        Ok(Value::Id(result))
                    }
                }
                _ => {
                    let opcode = match scalar {
                        Some(ScalarType::F32) => OP_F_MUL,
                        _ => OP_I_MUL,
                    };
                    let result = self.alloc();
                    push_op(&mut ctx.body, opcode, &[result_type, result, left, right]);
                    Ok(Value::Id(result))
                }
            },
            BinaryOp::Div => match (&left_def, &right_def) {
                (Some(Type::Vector { .. }), Some(Type::I32 | Type::U32 | Type::F32)) => {
                    let splat = self.splat_scalar(ctx, right, result_ty)?;
                    let opcode = match scalar {
                        Some(ScalarType::F32) => OP_F_DIV,
                        Some(ScalarType::I32) => OP_S_DIV,
                        _ => OP_U_DIV,
                    };
                    let result = self.alloc();
                    push_op(&mut ctx.body, opcode, &[result_type, result, left, splat]);
                    Ok(Value::Id(result))
                }
                (Some(Type::Matrix { .. }), Some(Type::F32)) => {
                    self.emit_matrix_scalar_div(ctx, left, right, result_ty)
                }
                _ => {
                    let opcode = match scalar {
                        Some(ScalarType::F32) => OP_F_DIV,
                        Some(ScalarType::I32) => OP_S_DIV,
                        _ => OP_U_DIV,
                    };
                    let result = self.alloc();
                    push_op(&mut ctx.body, opcode, &[result_type, result, left, right]);
                    Ok(Value::Id(result))
                }
            },
            BinaryOp::Shl | BinaryOp::Shr => {
                let right = if matches!(left_def, Some(Type::Vector { .. }))
                    && !matches!(right_def, Some(Type::Vector { .. }))
                {
                    self.splat_scalar(ctx, right, left_ty)?
                } else if matches!(left_def, Some(Type::Vector { .. }))
                    == matches!(right_def, Some(Type::Vector { .. }))
                {
                    right
                } else {
                    return Err(self.invalid_ir("shift operand shapes are incompatible"));
                };
                let opcode = if op == BinaryOp::Shl {
                    OP_SHIFT_LEFT_LOGICAL
                } else if scalar == Some(ScalarType::I32) {
                    OP_SHIFT_RIGHT_ARITHMETIC
                } else {
                    OP_SHIFT_RIGHT_LOGICAL
                };
                let result = self.alloc();
                push_op(&mut ctx.body, opcode, &[result_type, result, left, right]);
                Ok(Value::Id(result))
            }
            _ => Err(self.invalid_ir(format!("unsupported binary operator {op:?}"))),
        }
    }

    fn emit_matrix_binary(
        &mut self,
        ctx: &mut FnCtx,
        opcode: u32,
        left: u32,
        right: u32,
        ty: TypeId,
    ) -> Result<Value, CompileError> {
        let (columns, rows, scalar) = match self.module.types.get(ty as usize) {
            Some(Type::Matrix {
                columns,
                rows,
                scalar,
            }) => (*columns, *rows, *scalar),
            _ => return Err(self.invalid_ir("matrix arithmetic on a non-matrix")),
        };
        let column_type = self.vector_type_id(rows, scalar)?;
        let matrix_type = self.emit_type(ty)?;
        let mut column_values = Vec::new();
        for column in 0..columns.components() {
            let left_column = self.alloc();
            push_op(
                &mut ctx.body,
                OP_COMPOSITE_EXTRACT,
                &[column_type, left_column, left, u32::from(column)],
            );
            let right_column = self.alloc();
            push_op(
                &mut ctx.body,
                OP_COMPOSITE_EXTRACT,
                &[column_type, right_column, right, u32::from(column)],
            );
            let value = self.alloc();
            push_op(
                &mut ctx.body,
                opcode,
                &[column_type, value, left_column, right_column],
            );
            column_values.push(value);
        }
        let result = self.alloc();
        let mut operands = vec![matrix_type, result];
        operands.extend(column_values);
        push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
        Ok(Value::Id(result))
    }

    fn emit_matrix_scalar_div(
        &mut self,
        ctx: &mut FnCtx,
        matrix: u32,
        scalar: u32,
        ty: TypeId,
    ) -> Result<Value, CompileError> {
        let (columns, rows, scalar_type) = match self.module.types.get(ty as usize) {
            Some(Type::Matrix {
                columns,
                rows,
                scalar,
            }) => (*columns, *rows, *scalar),
            _ => return Err(self.invalid_ir("matrix division on a non-matrix")),
        };
        let column_type = self.vector_type_id(rows, scalar_type)?;
        let scalar_splat = self.splat_scalar(ctx, scalar, column_type)?;
        let matrix_type = self.emit_type(ty)?;
        let mut column_values = Vec::new();
        for column in 0..columns.components() {
            let column_value = self.alloc();
            push_op(
                &mut ctx.body,
                OP_COMPOSITE_EXTRACT,
                &[column_type, column_value, matrix, u32::from(column)],
            );
            let divided = self.alloc();
            push_op(
                &mut ctx.body,
                OP_F_DIV,
                &[column_type, divided, column_value, scalar_splat],
            );
            column_values.push(divided);
        }
        let result = self.alloc();
        let mut operands = vec![matrix_type, result];
        operands.extend(column_values);
        push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
        Ok(Value::Id(result))
    }

    fn splat_scalar(
        &mut self,
        ctx: &mut FnCtx,
        scalar: u32,
        vector_ty: TypeId,
    ) -> Result<u32, CompileError> {
        let size = match self.module.types.get(vector_ty as usize) {
            Some(Type::Vector { size, .. }) => *size,
            _ => return Err(self.invalid_ir("splat target is not a vector")),
        };
        let vector_type = self.emit_type(vector_ty)?;
        let result = self.alloc();
        let mut operands = vec![vector_type, result];
        for _ in 0..size.components() {
            operands.push(scalar);
        }
        push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
        Ok(result)
    }

    fn emit_construct(
        &mut self,
        ctx: &mut FnCtx,
        ty: TypeId,
        args: &[Expr],
    ) -> Result<u32, CompileError> {
        if args.is_empty() {
            return self.const_null(ty);
        }
        let definition = self
            .module
            .types
            .get(ty as usize)
            .cloned()
            .ok_or_else(|| self.invalid_ir("constructor target type is missing"))?;
        match definition {
            Type::I32 | Type::U32 | Type::F32 | Type::Bool => {
                let value = self.emit_value(ctx, &args[0])?;
                self.emit_conversion(ctx, value, args[0].ty, ty)
            }
            Type::Vector { size, scalar } => {
                if args.len() == 1 {
                    let arg = &args[0];
                    if arg.ty == ty {
                        return self.emit_value(ctx, arg);
                    }
                    let value = self.emit_value(ctx, arg)?;
                    return match self.module.types.get(arg.ty as usize) {
                        Some(Type::Vector { .. }) => self.emit_conversion(ctx, value, arg.ty, ty),
                        Some(Type::I32 | Type::U32 | Type::F32 | Type::Bool) => {
                            let converted =
                                self.emit_conversion(ctx, value, arg.ty, scalar.type_id())?;
                            let target = self.emit_type(ty)?;
                            let result = self.alloc();
                            let mut operands = vec![target, result];
                            for _ in 0..size.components() {
                                operands.push(converted);
                            }
                            push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
                            Ok(result)
                        }
                        _ => Err(self.invalid_ir("invalid vector constructor argument")),
                    };
                }
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let target = self.emit_type(ty)?;
                let result = self.alloc();
                let mut operands = vec![target, result];
                operands.extend(values);
                push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
                Ok(result)
            }
            Type::Matrix { columns, rows, .. } => {
                if args.len() == 1 {
                    let arg = &args[0];
                    if arg.ty == ty {
                        return self.emit_value(ctx, arg);
                    }
                    return Err(self.invalid_ir("matrix conversion is not supported"));
                }
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let target = self.emit_type(ty)?;
                let result = self.alloc();
                let mut operands = vec![target, result];
                let column_count = columns.components() as usize;
                let row_count = rows.components() as usize;
                if values.len() == column_count * row_count {
                    // Scalar elements: build each column vector, then
                    // the matrix.
                    let column_type = self.vector_type_id(rows, ScalarType::F32)?;
                    let mut column_values = Vec::with_capacity(column_count);
                    for column in 0..column_count {
                        let column_id = self.alloc();
                        let mut column_operands = vec![column_type, column_id];
                        column_operands
                            .extend(&values[column * row_count..(column + 1) * row_count]);
                        push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &column_operands);
                        column_values.push(column_id);
                    }
                    operands.extend(column_values);
                } else {
                    operands.extend(values);
                }
                push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
                Ok(result)
            }
            Type::Array { .. } => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let target = self.emit_type(ty)?;
                let result = self.alloc();
                let mut operands = vec![target, result];
                operands.extend(values);
                push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
                Ok(result)
            }
            Type::Struct(_) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let target = self.emit_type(ty)?;
                let result = self.alloc();
                let mut operands = vec![target, result];
                operands.extend(values);
                push_op(&mut ctx.body, OP_COMPOSITE_CONSTRUCT, &operands);
                Ok(result)
            }
            _ => Err(self.invalid_ir("constructor for an unsupported type")),
        }
    }

    fn emit_conversion(
        &mut self,
        ctx: &mut FnCtx,
        value: u32,
        from: TypeId,
        to: TypeId,
    ) -> Result<u32, CompileError> {
        if from == to {
            return Ok(value);
        }
        let from_def = self.module.types.get(from as usize).cloned();
        let to_def = self.module.types.get(to as usize).cloned();
        let from_scalar = match from_def {
            Some(Type::I32) => Some(ScalarType::I32),
            Some(Type::U32) => Some(ScalarType::U32),
            Some(Type::F32) => Some(ScalarType::F32),
            Some(Type::Bool) => Some(ScalarType::Bool),
            Some(Type::Vector { scalar, .. }) => Some(scalar),
            _ => None,
        };
        let to_scalar = match to_def {
            Some(Type::I32) => Some(ScalarType::I32),
            Some(Type::U32) => Some(ScalarType::U32),
            Some(Type::F32) => Some(ScalarType::F32),
            Some(Type::Bool) => Some(ScalarType::Bool),
            Some(Type::Vector { scalar, .. }) => Some(scalar),
            _ => None,
        };
        let (Some(from_scalar), Some(to_scalar)) = (from_scalar, to_scalar) else {
            return Err(self.invalid_ir("unsupported conversion"));
        };
        let opcode = match (from_scalar, to_scalar) {
            (ScalarType::F32, ScalarType::I32) => OP_CONVERT_F_TO_S,
            (ScalarType::F32, ScalarType::U32) => OP_CONVERT_F_TO_U,
            (ScalarType::I32, ScalarType::F32) => OP_CONVERT_S_TO_F,
            (ScalarType::U32, ScalarType::F32) => OP_CONVERT_U_TO_F,
            (ScalarType::I32, ScalarType::U32) | (ScalarType::U32, ScalarType::I32) => OP_BITCAST,
            _ => return Err(self.invalid_ir("unsupported scalar conversion")),
        };
        let result_type = self.emit_type(to)?;
        let result = self.alloc();
        push_op(&mut ctx.body, opcode, &[result_type, result, value]);
        Ok(result)
    }

    fn emit_index(
        &mut self,
        ctx: &mut FnCtx,
        expr: &Expr,
        base: &Expr,
        index: &Expr,
    ) -> Result<Value, CompileError> {
        let base_value = self.emit_expr(ctx, base)?;
        let index_value = self.emit_value(ctx, index)?;
        match base_value {
            Value::Ptr(ptr) => {
                let pointer_type = {
                    let ty = self.emit_type(expr.ty)?;
                    self.pointer_type(ty, ptr.class)?
                };
                let id = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_ACCESS_CHAIN,
                    &[pointer_type, id, ptr.id, index_value],
                );
                Ok(Value::Ptr(Ptr {
                    id,
                    ty: expr.ty,
                    class: ptr.class,
                }))
            }
            Value::Id(base_id) => {
                let base_def = self.module.types.get(base.ty as usize).cloned();
                match base_def {
                    Some(Type::Vector { .. }) => {
                        let result_type = self.emit_type(expr.ty)?;
                        let id = self.alloc();
                        push_op(
                            &mut ctx.body,
                            OP_VECTOR_EXTRACT_DYNAMIC,
                            &[result_type, id, base_id, index_value],
                        );
                        Ok(Value::Id(id))
                    }
                    Some(Type::Matrix { .. } | Type::Array { .. }) => {
                        if let Some(literal) = constant_index(index) {
                            let result_type = self.emit_type(expr.ty)?;
                            let id = self.alloc();
                            push_op(
                                &mut ctx.body,
                                OP_COMPOSITE_EXTRACT,
                                &[result_type, id, base_id, literal],
                            );
                            Ok(Value::Id(id))
                        } else {
                            let ptr = self.alloc_local(ctx, base.ty)?;
                            self.store_ptr(ctx, ptr, base_id);
                            let pointer_type = {
                                let ty = self.emit_type(expr.ty)?;
                                self.pointer_type(ty, StorageClass::Function)?
                            };
                            let id = self.alloc();
                            push_op(
                                &mut ctx.body,
                                OP_ACCESS_CHAIN,
                                &[pointer_type, id, ptr.id, index_value],
                            );
                            Ok(Value::Ptr(Ptr {
                                id,
                                ty: expr.ty,
                                class: StorageClass::Function,
                            }))
                        }
                    }
                    _ => Err(self.invalid_ir("indexing a non-indexable value")),
                }
            }
        }
    }

    fn emit_member(
        &mut self,
        ctx: &mut FnCtx,
        expr: &Expr,
        base: &Expr,
        member: u32,
    ) -> Result<Value, CompileError> {
        match self.emit_expr(ctx, base)? {
            Value::Ptr(ptr) => {
                let index = self.const_u32(member)?;
                let member_type = self.emit_type(expr.ty)?;
                let pointer_type = self.pointer_type(member_type, ptr.class)?;
                let id = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_ACCESS_CHAIN,
                    &[pointer_type, id, ptr.id, index],
                );
                Ok(Value::Ptr(Ptr {
                    id,
                    ty: expr.ty,
                    class: ptr.class,
                }))
            }
            Value::Id(base_id) => {
                let result_type = self.emit_type(expr.ty)?;
                let id = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_COMPOSITE_EXTRACT,
                    &[result_type, id, base_id, member],
                );
                Ok(Value::Id(id))
            }
        }
    }

    fn emit_swizzle(
        &mut self,
        ctx: &mut FnCtx,
        expr: &Expr,
        base: &Expr,
        components: &[u8],
    ) -> Result<Value, CompileError> {
        if components.len() == 1 {
            let component = u32::from(components[0]);
            return match self.emit_expr(ctx, base)? {
                Value::Ptr(ptr) => {
                    let index = self.const_u32(component)?;
                    let scalar_type = self.emit_type(expr.ty)?;
                    let pointer_type = self.pointer_type(scalar_type, ptr.class)?;
                    let id = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_ACCESS_CHAIN,
                        &[pointer_type, id, ptr.id, index],
                    );
                    Ok(Value::Ptr(Ptr {
                        id,
                        ty: expr.ty,
                        class: ptr.class,
                    }))
                }
                Value::Id(base_id) => {
                    let result_type = self.emit_type(expr.ty)?;
                    let id = self.alloc();
                    push_op(
                        &mut ctx.body,
                        OP_COMPOSITE_EXTRACT,
                        &[result_type, id, base_id, component],
                    );
                    Ok(Value::Id(id))
                }
            };
        }
        let base_id = self.emit_value(ctx, base)?;
        let result_type = self.emit_type(expr.ty)?;
        let id = self.alloc();
        let mut operands = vec![result_type, id, base_id, base_id];
        operands.extend(components.iter().map(|component| u32::from(*component)));
        push_op(&mut ctx.body, OP_VECTOR_SHUFFLE, &operands);
        Ok(Value::Id(id))
    }

    fn emit_builtin(
        &mut self,
        ctx: &mut FnCtx,
        function: BuiltinFunction,
        args: &[Expr],
        result_ty: TypeId,
    ) -> Result<u32, CompileError> {
        let result_type = self.emit_type(result_ty)?;
        match function {
            BuiltinFunction::Abs => {
                let value = self.emit_value(ctx, &args[0])?;
                let scalar = self.value_scalar(args[0].ty)?;
                let op = match scalar {
                    ScalarType::F32 => GLSL_STD450_F_ABS,
                    ScalarType::I32 => GLSL_STD450_S_ABS,
                    ScalarType::U32 => return Ok(value),
                    ScalarType::Bool => return Err(self.invalid_ir("abs of bool")),
                };
                self.ext_inst(ctx, result_type, op, &[value])
            }
            BuiltinFunction::Min | BuiltinFunction::Max | BuiltinFunction::Clamp => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.emit_value(ctx, arg)?);
                }
                let scalar = self.value_scalar(args[0].ty)?;
                if function == BuiltinFunction::Clamp && scalar != ScalarType::F32 {
                    // WGSL's integer clamp is min(max(x, low), high).
                    // GLSL's SClamp/UClamp are undefined when low >
                    // high, so naga emits the two operations explicitly
                    // (block.rs's Mf::Clamp) and this does too.
                    let (min_op, max_op) = match scalar {
                        ScalarType::I32 => (GLSL_STD450_S_MIN, GLSL_STD450_S_MAX),
                        ScalarType::U32 => (GLSL_STD450_U_MIN, GLSL_STD450_U_MAX),
                        _ => return Err(self.invalid_ir("clamp of a non-numeric value")),
                    };
                    let max_id = self.ext_inst(ctx, result_type, max_op, &values[0..2])?;
                    return self.ext_inst(ctx, result_type, min_op, &[max_id, values[2]]);
                }
                let op = match (function, scalar) {
                    (BuiltinFunction::Min, ScalarType::F32) => GLSL_STD450_F_MIN,
                    (BuiltinFunction::Min, ScalarType::U32) => GLSL_STD450_U_MIN,
                    (BuiltinFunction::Min, ScalarType::I32) => GLSL_STD450_S_MIN,
                    (BuiltinFunction::Max, ScalarType::F32) => GLSL_STD450_F_MAX,
                    (BuiltinFunction::Max, ScalarType::U32) => GLSL_STD450_U_MAX,
                    (BuiltinFunction::Max, ScalarType::I32) => GLSL_STD450_S_MAX,
                    (BuiltinFunction::Clamp, ScalarType::F32) => GLSL_STD450_F_CLAMP,
                    _ => return Err(self.invalid_ir("min/max/clamp of a non-numeric value")),
                };
                self.ext_inst(ctx, result_type, op, &values)
            }
            BuiltinFunction::Dot => {
                let left = self.emit_value(ctx, &args[0])?;
                let right = self.emit_value(ctx, &args[1])?;
                let result = self.alloc();
                push_op(&mut ctx.body, OP_DOT, &[result_type, result, left, right]);
                Ok(result)
            }
            BuiltinFunction::Normalize => {
                let value = self.emit_value(ctx, &args[0])?;
                self.ext_inst(ctx, result_type, GLSL_STD450_NORMALIZE, &[value])
            }
            BuiltinFunction::Sqrt => {
                let value = self.emit_value(ctx, &args[0])?;
                self.ext_inst(ctx, result_type, GLSL_STD450_SQRT, &[value])
            }
            BuiltinFunction::Pow => {
                let left = self.emit_value(ctx, &args[0])?;
                let right = self.emit_value(ctx, &args[1])?;
                self.ext_inst(ctx, result_type, GLSL_STD450_POW, &[left, right])
            }
            BuiltinFunction::Select => {
                let false_value = self.emit_value(ctx, &args[0])?;
                let true_value = self.emit_value(ctx, &args[1])?;
                let condition = self.emit_value(ctx, &args[2])?;
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_SELECT,
                    &[result_type, result, condition, true_value, false_value],
                );
                Ok(result)
            }
            BuiltinFunction::TextureDimensions => {
                let texture = self.emit_value(ctx, &args[0])?;
                let level = if args.len() > 1 {
                    self.emit_value(ctx, &args[1])?
                } else {
                    self.const_u32(0)?
                };
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_IMAGE_QUERY_SIZE_LOD,
                    &[result_type, result, texture, level],
                );
                Ok(result)
            }
            BuiltinFunction::TextureLoad => {
                let texture = self.emit_value(ctx, &args[0])?;
                let coords = self.emit_value(ctx, &args[1])?;
                let level = self.emit_value(ctx, &args[2])?;
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_IMAGE_FETCH,
                    &[
                        result_type,
                        result,
                        texture,
                        coords,
                        IMAGE_OPERANDS_LOD,
                        level,
                    ],
                );
                Ok(result)
            }
            BuiltinFunction::TextureSample => {
                let texture = self.emit_value(ctx, &args[0])?;
                let sampler = self.emit_value(ctx, &args[1])?;
                let coords = self.emit_value(ctx, &args[2])?;
                let sampled = self.sampled_image(ctx, args[0].ty, texture, sampler)?;
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_IMAGE_SAMPLE_IMPLICIT_LOD,
                    &[result_type, result, sampled, coords],
                );
                Ok(result)
            }
            BuiltinFunction::TextureSampleLevel => {
                let texture = self.emit_value(ctx, &args[0])?;
                let sampler = self.emit_value(ctx, &args[1])?;
                let coords = self.emit_value(ctx, &args[2])?;
                let level = self.emit_value(ctx, &args[3])?;
                let sampled = self.sampled_image(ctx, args[0].ty, texture, sampler)?;
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_IMAGE_SAMPLE_EXPLICIT_LOD,
                    &[
                        result_type,
                        result,
                        sampled,
                        coords,
                        IMAGE_OPERANDS_LOD,
                        level,
                    ],
                );
                Ok(result)
            }
            BuiltinFunction::TextureSampleCompare => {
                let texture = self.emit_value(ctx, &args[0])?;
                let sampler = self.emit_value(ctx, &args[1])?;
                let coords = self.emit_value(ctx, &args[2])?;
                let reference = self.emit_value(ctx, &args[3])?;
                let sampled = self.sampled_image(ctx, args[0].ty, texture, sampler)?;
                let result = self.alloc();
                push_op(
                    &mut ctx.body,
                    OP_IMAGE_SAMPLE_DREF_IMPLICIT_LOD,
                    &[result_type, result, sampled, coords, reference],
                );
                Ok(result)
            }
        }
    }

    fn value_scalar(&self, ty: TypeId) -> Result<ScalarType, CompileError> {
        match self.module.types.get(ty as usize) {
            Some(Type::I32) => Ok(ScalarType::I32),
            Some(Type::U32) => Ok(ScalarType::U32),
            Some(Type::F32) => Ok(ScalarType::F32),
            Some(Type::Bool) => Ok(ScalarType::Bool),
            Some(Type::Vector { scalar, .. } | Type::Matrix { scalar, .. }) => Ok(*scalar),
            _ => Err(self.invalid_ir("value has no scalar type")),
        }
    }

    fn ext_inst(
        &mut self,
        ctx: &mut FnCtx,
        result_type: u32,
        instruction: u32,
        operands: &[u32],
    ) -> Result<u32, CompileError> {
        let result = self.alloc();
        let mut words = vec![result_type, result, self.ext_inst_id, instruction];
        words.extend_from_slice(operands);
        push_op(&mut ctx.body, OP_EXT_INST, &words);
        Ok(result)
    }

    fn sampled_image(
        &mut self,
        ctx: &mut FnCtx,
        texture_ty: TypeId,
        texture: u32,
        sampler: u32,
    ) -> Result<u32, CompileError> {
        let image_type = self.emit_type(texture_ty)?;
        let sampled_type = self.sampled_image_type(image_type);
        let result = self.alloc();
        push_op(
            &mut ctx.body,
            OP_SAMPLED_IMAGE,
            &[sampled_type, result, texture, sampler],
        );
        Ok(result)
    }
}

/// A literal array/vector/matrix index, when the index expression is a
/// non-negative integer literal.
fn constant_index(expr: &Expr) -> Option<u32> {
    match expr.kind {
        ExprKind::Int { value, .. } if value >= 0 && value <= i128::from(u32::MAX) => {
            Some(value as u32)
        }
        _ => None,
    }
}
fn stmt_uses_image_query(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Let { init, .. } => expr_uses_image_query(init),
        Stmt::Var { init, .. } => init.as_ref().is_some_and(expr_uses_image_query),
        Stmt::Assign { target, value, .. } => {
            expr_uses_image_query(target) || expr_uses_image_query(value)
        }
        Stmt::Call { expr, .. } => expr_uses_image_query(expr),
        Stmt::If {
            condition,
            accept,
            reject,
            ..
        } => {
            expr_uses_image_query(condition)
                || accept.iter().any(stmt_uses_image_query)
                || reject.iter().any(stmt_uses_image_query)
        }
        Stmt::Loop { body, .. } => body.iter().any(stmt_uses_image_query),
        Stmt::While {
            condition, body, ..
        } => expr_uses_image_query(condition) || body.iter().any(stmt_uses_image_query),
        Stmt::For {
            init,
            condition,
            continuing,
            body,
            ..
        } => {
            init.as_deref().is_some_and(stmt_uses_image_query)
                || condition.as_ref().is_some_and(expr_uses_image_query)
                || continuing.as_deref().is_some_and(stmt_uses_image_query)
                || body.iter().any(stmt_uses_image_query)
        }
        Stmt::Return { value, .. } => value.as_ref().is_some_and(expr_uses_image_query),
        Stmt::Discard { .. } => false,
        Stmt::Block { body, .. } => body.iter().any(stmt_uses_image_query),
    }
}

fn expr_uses_image_query(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Unary { expr, .. } => expr_uses_image_query(expr),
        ExprKind::Binary { left, right, .. } => {
            expr_uses_image_query(left) || expr_uses_image_query(right)
        }
        ExprKind::Call { args, .. } | ExprKind::Construct { args } => {
            args.iter().any(expr_uses_image_query)
        }
        ExprKind::Builtin { function, args } => {
            *function == BuiltinFunction::TextureDimensions
                || args.iter().any(expr_uses_image_query)
        }
        ExprKind::Index { base, index } => {
            expr_uses_image_query(base) || expr_uses_image_query(index)
        }
        ExprKind::Member { base, .. } | ExprKind::Swizzle { base, .. } => {
            expr_uses_image_query(base)
        }
        _ => false,
    }
}

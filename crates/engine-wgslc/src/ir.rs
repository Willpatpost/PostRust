//! The typed module IR.
//!
//! The frontend's output is this module: a deterministic, source-ordered
//! representation of the measured WGSL subset. Later phases consume it —
//! E6-2's memory-layout calculator reads `types` (struct member order and
//! types), E6-3's SPIR-V emitter reads everything else.
//!
//! Determinism is structural: declarations, functions, entry points, and
//! bindings are stored in source order; there is no hash table anywhere
//! in the IR or its construction. Type IDs are interned in first-use
//! order, with the four scalar types and `void` at fixed IDs.

use crate::error::Span;

pub type TypeId = u32;
pub type GlobalId = u32;
pub type FunctionId = u32;
pub type LocalId = u32;

/// Fixed IDs for the predeclared scalar types and the internal void type.
pub const BOOL_TYPE: TypeId = 0;
pub const I32_TYPE: TypeId = 1;
pub const U32_TYPE: TypeId = 2;
pub const F32_TYPE: TypeId = 3;
/// Sentinel type of a call to a void function. It is not a WGSL type
/// and is not present in the module's type arena.
pub const VOID_TYPE: TypeId = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType {
    Bool,
    I32,
    U32,
    F32,
}

impl ScalarType {
    #[must_use]
    pub const fn is_numeric(self) -> bool {
        !matches!(self, Self::Bool)
    }

    #[must_use]
    pub const fn is_integer(self) -> bool {
        matches!(self, Self::I32 | Self::U32)
    }

    #[must_use]
    pub const fn type_id(self) -> TypeId {
        match self {
            Self::Bool => BOOL_TYPE,
            Self::I32 => I32_TYPE,
            Self::U32 => U32_TYPE,
            Self::F32 => F32_TYPE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorSize {
    Two = 2,
    Three = 3,
    Four = 4,
}

impl VectorSize {
    #[must_use]
    pub const fn components(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn from_components(components: u8) -> Option<Self> {
        match components {
            2 => Some(Self::Two),
            3 => Some(Self::Three),
            4 => Some(Self::Four),
            _ => None,
        }
    }
}

/// A type in the module's type arena.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    Bool,
    I32,
    U32,
    F32,
    /// The internal type of a call to a void function. It cannot be named
    /// in WGSL and never appears in a declaration.
    Void,
    Vector {
        size: VectorSize,
        scalar: ScalarType,
    },
    Matrix {
        columns: VectorSize,
        rows: VectorSize,
        /// WGSL matrices are always f32.
        scalar: ScalarType,
    },
    Array {
        element: TypeId,
        count: u32,
    },
    RuntimeArray {
        element: TypeId,
    },
    Struct(StructType),
    Texture2D {
        sample_type: ScalarType,
    },
    TextureDepth2D,
    Sampler,
    SamplerComparison,
}

impl Type {
    #[must_use]
    pub const fn scalar(&self) -> Option<ScalarType> {
        match self {
            Self::Bool => Some(ScalarType::Bool),
            Self::I32 => Some(ScalarType::I32),
            Self::U32 => Some(ScalarType::U32),
            Self::F32 => Some(ScalarType::F32),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_handle(&self) -> bool {
        matches!(
            self,
            Self::Texture2D { .. } | Self::TextureDepth2D | Self::Sampler | Self::SamplerComparison
        )
    }

    #[must_use]
    pub const fn is_texture(&self) -> bool {
        matches!(self, Self::Texture2D { .. } | Self::TextureDepth2D)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructType {
    pub name: String,
    /// Members in source order — the E6-2 layout calculator's input.
    pub members: Vec<StructMember>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructMember {
    pub name: String,
    pub ty: TypeId,
    pub attrs: Vec<Attribute>,
    /// The member's own source span, including its attributes and type.
    /// Entry-point diagnostics for this member point here rather than
    /// at the enclosing function.
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderStage {
    Vertex,
    Fragment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Builtin {
    Position,
    VertexIndex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attribute {
    Group(u32),
    Binding(u32),
    Location(u32),
    Builtin(Builtin),
    Invariant,
    Vertex,
    Fragment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressSpace {
    /// `var<uniform>` — a uniform buffer.
    Uniform,
    /// `var<storage, read>` — the read-only storage buffer.
    StorageRead,
    /// `var<immediate>` — the push-constant/immediate block.
    Immediate,
    /// A texture or sampler global (no source address space).
    Handle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Global {
    pub name: String,
    pub ty: TypeId,
    pub address_space: AddressSpace,
    pub group: Option<u32>,
    pub binding: Option<u32>,
    pub attrs: Vec<Attribute>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingKind {
    UniformBuffer,
    StorageBufferRead,
    Texture2D,
    TextureDepth2D,
    Sampler,
    SamplerComparison,
}

/// One descriptor binding in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Binding {
    pub group: u32,
    pub binding: u32,
    pub global: GlobalId,
    pub kind: BindingKind,
}

/// A texture and sampler used together by a texture built-in. The pair is
/// recorded in first-use order; it is the frontend's contribution to the
/// emitter's combined-image-sampler binding map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureSamplerPair {
    pub texture: GlobalId,
    pub sampler: GlobalId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoBinding {
    Location(u32),
    Builtin(Builtin),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IoVariable {
    pub name: String,
    pub ty: TypeId,
    pub binding: IoBinding,
    pub invariant: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryPoint {
    pub stage: ShaderStage,
    pub name: String,
    pub function: FunctionId,
    pub inputs: Vec<IoVariable>,
    pub outputs: Vec<IoVariable>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    pub name: String,
    pub ty: TypeId,
    pub attrs: Vec<Attribute>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub ty: TypeId,
    pub mutable: bool,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub stage: Option<ShaderStage>,
    pub attrs: Vec<Attribute>,
    pub params: Vec<Param>,
    pub return_type: Option<TypeId>,
    pub return_attrs: Vec<Attribute>,
    pub body: Vec<Stmt>,
    pub locals: Vec<Local>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let {
        local: LocalId,
        init: Expr,
        span: Span,
    },
    Var {
        local: LocalId,
        init: Option<Expr>,
        span: Span,
    },
    Assign {
        target: Expr,
        value: Expr,
        span: Span,
    },
    Call {
        expr: Expr,
        span: Span,
    },
    If {
        condition: Expr,
        accept: Vec<Stmt>,
        reject: Vec<Stmt>,
        span: Span,
    },
    Loop {
        body: Vec<Stmt>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    For {
        init: Option<Box<Stmt>>,
        condition: Option<Expr>,
        continuing: Option<Box<Stmt>>,
        body: Vec<Stmt>,
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Discard {
        span: Span,
    },
    Block {
        body: Vec<Stmt>,
        span: Span,
    },
}

impl Stmt {
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Let { span, .. }
            | Self::Var { span, .. }
            | Self::Assign { span, .. }
            | Self::Call { span, .. }
            | Self::If { span, .. }
            | Self::Loop { span, .. }
            | Self::While { span, .. }
            | Self::For { span, .. }
            | Self::Return { span, .. }
            | Self::Discard { span }
            | Self::Block { span, .. } => *span,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl,
    Shr,
    BitAnd,
    BitXor,
    BitOr,
    LogicalAnd,
    LogicalOr,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl BinaryOp {
    #[must_use]
    pub const fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Equal
                | Self::NotEqual
                | Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
        )
    }

    #[must_use]
    pub const fn is_logical(self) -> bool {
        matches!(self, Self::LogicalAnd | Self::LogicalOr)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntKind {
    /// Unsuffixed: an abstract integer until a context chooses a type.
    Abstract,
    I32,
    U32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinFunction {
    Abs,
    Min,
    Max,
    Clamp,
    Dot,
    Normalize,
    Sqrt,
    Pow,
    Select,
    TextureDimensions,
    TextureLoad,
    TextureSample,
    TextureSampleLevel,
    TextureSampleCompare,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: TypeId,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Bool(bool),
    Int {
        value: i128,
        kind: IntKind,
    },
    Float(f32),
    Param(u32),
    Local(LocalId),
    Global(GlobalId),
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        function: FunctionId,
        args: Vec<Expr>,
    },
    Builtin {
        function: BuiltinFunction,
        args: Vec<Expr>,
    },
    /// A vector/matrix/array constructor or a scalar/vector conversion.
    /// The target type is `Expr::ty`.
    Construct {
        args: Vec<Expr>,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    /// A struct member access, resolved to the member's source index.
    Member {
        base: Box<Expr>,
        member: u32,
    },
    /// A vector swizzle, resolved to component indices (0 = x/r, ...).
    Swizzle {
        base: Box<Expr>,
        components: Vec<u8>,
    },
}

/// The deterministic module IR.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Module {
    pub file: String,
    /// Type arena: builtins first, then struct declarations in source
    /// order, then derived types in deterministic first-use order.
    pub types: Vec<Type>,
    pub globals: Vec<Global>,
    pub functions: Vec<Function>,
    pub entry_points: Vec<EntryPoint>,
    pub bindings: Vec<Binding>,
    pub texture_sampler_pairs: Vec<TextureSamplerPair>,
    /// The type-resolution replay: every point at which the WGSL front
    /// end's counterpart (naga 29.0.4's `ensure_type_exists`) inserts a
    /// type into its arena, as our `TypeId`s, in source order. The
    /// E6-4 emitter derives naga's type-arena order from this sequence
    /// (first occurrence wins; types never referenced by a handle are
    /// dropped, mirroring naga's post-lowering compaction).
    ///
    /// Recorded by the type checker at every resolved source type: a
    /// templated composite (`vecN<T>`, `matCxR<T>`, `texture_2d<T>`)
    /// records its scalar first and then the composite, an array
    /// records its element first and then the array, and an inferred
    /// local (`var x = init`) records its resolved type once.
    pub type_events: Vec<TypeId>,
}

impl Module {
    #[must_use]
    pub fn ty(&self, id: TypeId) -> &Type {
        &self.types[id as usize]
    }

    #[must_use]
    pub fn function_named(&self, name: &str) -> Option<(FunctionId, &Function)> {
        self.functions
            .iter()
            .enumerate()
            .find(|(_, function)| function.name == name)
            .map(|(index, function)| (index as FunctionId, function))
    }

    #[must_use]
    pub fn global_named(&self, name: &str) -> Option<(GlobalId, &Global)> {
        self.globals
            .iter()
            .enumerate()
            .find(|(_, global)| global.name == name)
            .map(|(index, global)| (index as GlobalId, global))
    }

    #[must_use]
    pub fn struct_member(&self, ty: TypeId, name: &str) -> Option<(u32, &StructMember)> {
        match self.ty(ty) {
            Type::Struct(struct_ty) => struct_ty
                .members
                .iter()
                .enumerate()
                .find(|(_, member)| member.name == name)
                .map(|(index, member)| (index as u32, member)),
            _ => None,
        }
    }
}

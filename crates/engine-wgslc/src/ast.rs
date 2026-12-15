//! Untyped syntax tree produced by the parser.
//!
//! Every node carries its source span. The type checker consumes this
//! tree and produces the typed [`crate::ir::Module`]; nothing in this
//! file is part of the emitted IR.

use crate::error::Span;
use crate::ir::{BinaryOp, IntKind, UnaryOp};

#[derive(Clone, Debug)]
pub struct AstModule {
    pub decls: Vec<AstDecl>,
}

#[derive(Clone, Debug)]
pub enum AstDecl {
    Struct(AstStruct),
    Global(AstGlobal),
    Function(AstFunction),
}

#[derive(Clone, Debug)]
pub struct AstStruct {
    pub name: String,
    pub members: Vec<AstStructMember>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstStructMember {
    pub attrs: Vec<AstAttribute>,
    pub name: String,
    pub ty: AstType,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstGlobal {
    pub attrs: Vec<AstAttribute>,
    pub address_space: Option<AstAddressSpace>,
    pub name: String,
    pub ty: AstType,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstAddressSpace {
    pub name: String,
    pub access: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstFunction {
    pub attrs: Vec<AstAttribute>,
    pub name: String,
    pub params: Vec<AstParam>,
    pub return_attrs: Vec<AstAttribute>,
    pub return_type: Option<AstType>,
    pub body: Vec<AstStmt>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstParam {
    pub attrs: Vec<AstAttribute>,
    pub name: String,
    pub ty: AstType,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct AstAttribute {
    pub name: String,
    pub args: Vec<AstAttributeArg>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum AstAttributeArg {
    Int(u64),
    Ident(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AstScalar {
    Bool,
    I32,
    U32,
    F32,
}

#[derive(Clone, Debug)]
pub enum AstType {
    Scalar(AstScalar, Span),
    Vector {
        size: u8,
        scalar: AstScalar,
        span: Span,
    },
    Matrix {
        columns: u8,
        rows: u8,
        scalar: AstScalar,
        span: Span,
    },
    Array {
        element: Box<AstType>,
        count: Option<u32>,
        span: Span,
    },
    Texture2D {
        scalar: AstScalar,
        span: Span,
    },
    TextureDepth2D(Span),
    Sampler(Span),
    SamplerComparison(Span),
    Named(String, Span),
}

impl AstType {
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Scalar(_, span)
            | Self::Vector { span, .. }
            | Self::Matrix { span, .. }
            | Self::Array { span, .. }
            | Self::Texture2D { span, .. }
            | Self::TextureDepth2D(span)
            | Self::Sampler(span)
            | Self::SamplerComparison(span)
            | Self::Named(_, span) => *span,
        }
    }
}

#[derive(Clone, Debug)]
pub enum AstStmt {
    Let {
        name: String,
        ty: Option<AstType>,
        init: AstExpr,
        span: Span,
    },
    Var {
        name: String,
        ty: Option<AstType>,
        init: Option<AstExpr>,
        span: Span,
    },
    Assign {
        target: AstExpr,
        value: AstExpr,
        span: Span,
    },
    Call {
        expr: AstExpr,
        span: Span,
    },
    If {
        condition: AstExpr,
        accept: Vec<AstStmt>,
        reject: Option<Vec<AstStmt>>,
        span: Span,
    },
    Loop {
        body: Vec<AstStmt>,
        span: Span,
    },
    While {
        condition: AstExpr,
        body: Vec<AstStmt>,
        span: Span,
    },
    For {
        init: Option<Box<AstStmt>>,
        condition: Option<AstExpr>,
        continuing: Option<Box<AstStmt>>,
        body: Vec<AstStmt>,
        span: Span,
    },
    Return {
        value: Option<AstExpr>,
        span: Span,
    },
    Discard {
        span: Span,
    },
    Block {
        body: Vec<AstStmt>,
        span: Span,
    },
}

impl AstStmt {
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

#[derive(Clone, Debug)]
pub struct AstExpr {
    pub kind: AstExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum AstExprKind {
    Int {
        value: u64,
        kind: IntKind,
    },
    Float(f32),
    Bool(bool),
    Ident(String),
    Unary {
        op: UnaryOp,
        expr: Box<AstExpr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<AstExpr>,
        right: Box<AstExpr>,
    },
    Call {
        name: String,
        type_args: Option<AstType>,
        args: Vec<AstExpr>,
    },
    Index {
        base: Box<AstExpr>,
        index: Box<AstExpr>,
    },
    Member {
        base: Box<AstExpr>,
        name: String,
    },
}

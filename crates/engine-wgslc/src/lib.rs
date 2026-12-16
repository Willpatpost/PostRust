//! engine-wgslc — the deterministic WGSL frontend.
//!
//! Lexer, parser, and type checker for the renderer's measured WGSL
//! subset (the 43-file shader corpus is the language definition), the
//! E6-2 memory-layout calculator, and the E6-3 deterministic SPIR-V
//! emitter. The frontend's output is the typed [`Module`] IR; the
//! emitter consumes it (and the layout calculator) to produce
//! byte-identical SPIR-V for the same module and source.
//!
//! The crate is std-only and deterministic: source order is the
//! construction order of every table, and no hash map participates in
//! any output-affecting path. Constructs outside the measured subset
//! refuse with a located, named rule (see [`CompileError::rule`]).

mod ast;
pub mod error;
pub mod ir;
pub mod layout;
mod lexer;
mod parser;
pub mod spv;
mod typeck;

pub use error::{CompileError, Span};
pub use ir::Module;
pub use spv::emit;

/// Parses and type-checks one WGSL module, naming it `<memory>` in
/// diagnostics.
pub fn parse(source: &str) -> Result<Module, CompileError> {
    parse_with_name("<memory>", source)
}

/// Parses and type-checks one WGSL module with a caller-supplied file
/// name for diagnostics (the build's composition uses the variant
/// name; direct files use their path).
pub fn parse_with_name(file: &str, source: &str) -> Result<Module, CompileError> {
    let tokens = lexer::Lexer::new(file, source).tokenize()?;
    let ast = parser::Parser::new(file, source, tokens).parse_module()?;
    typeck::check(file, source, ast)
}

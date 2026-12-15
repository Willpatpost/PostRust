//! Source locations and the fail-closed error type.
//!
//! Every refusal carries the file, 1-based line and column, a stable
//! rule name, and a human message. The rule name is the contract:
//! callers (tests, future driver code) match on it, so it never
//! changes spelling for an existing refusal.

use std::fmt;

/// A half-open byte range in the parsed source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    #[must_use]
    pub const fn new(start: u32, end: u32) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub const fn empty(at: u32) -> Self {
        Self { start: at, end: at }
    }

    #[must_use]
    pub fn join(self, other: Self) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// A typed, located compile refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub rule: &'static str,
    pub message: String,
}

impl CompileError {
    #[must_use]
    pub fn new(
        file: impl Into<String>,
        line: u32,
        column: u32,
        rule: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            file: file.into(),
            line,
            column,
            rule,
            message: message.into(),
        }
    }

    /// Builds an error at a byte span, resolving the 1-based line and
    /// column from `source`.
    #[must_use]
    pub fn at(
        file: &str,
        source: &str,
        span: Span,
        rule: &'static str,
        message: impl Into<String>,
    ) -> Self {
        let (line, column) = line_column(source, span.start);
        Self::new(file, line, column, rule, message)
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}:{}: {}: {}",
            self.file, self.line, self.column, self.rule, self.message
        )
    }
}

impl std::error::Error for CompileError {}

/// Resolves a byte offset to a 1-based (line, column) pair. Columns
/// count Unicode scalar values, matching what a reader sees.
#[must_use]
pub fn line_column(source: &str, offset: u32) -> (u32, u32) {
    let offset = (offset as usize).min(source.len());
    let mut line = 1u32;
    let mut column = 1u32;
    for (index, ch) in source.char_indices() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

/// The stable rule names used across the frontend.
pub mod rule {
    pub const LEX_UNEXPECTED_CHAR: &str = "lex/unexpected-char";
    pub const LEX_UNTERMINATED_COMMENT: &str = "lex/unterminated-block-comment";
    pub const LEX_INVALID_NUMBER: &str = "lex/invalid-number";
    pub const LEX_NUMBER_RANGE: &str = "lex/number-out-of-range";

    pub const PARSE_EXPECTED_TOKEN: &str = "parse/expected-token";
    pub const PARSE_UNEXPECTED_TOKEN: &str = "parse/unexpected-token";
    pub const PARSE_EXPECTED_DECLARATION: &str = "parse/expected-declaration";
    pub const PARSE_EXPECTED_STATEMENT: &str = "parse/expected-statement";
    pub const PARSE_EXPECTED_EXPRESSION: &str = "parse/expected-expression";
    pub const PARSE_EXPECTED_TYPE: &str = "parse/expected-type";
    pub const PARSE_EXPECTED_BLOCK: &str = "parse/expected-block";
    pub const PARSE_EXPECTED_IDENTIFIER: &str = "parse/expected-identifier";
    pub const PARSE_EXPECTED_ATTRIBUTE_ARGUMENT: &str = "parse/attribute-argument";
    pub const PARSE_EXPRESSION_STATEMENT: &str = "parse/expression-statement";
    pub const PARSE_CALL_TARGET: &str = "parse/call-target";
    pub const PARSE_ARRAY_COUNT: &str = "parse/array-count";

    pub const REFUSE_CONST: &str = "refuse/const";
    pub const REFUSE_OVERRIDE: &str = "refuse/override";
    pub const REFUSE_ENABLE: &str = "refuse/enable";
    pub const REFUSE_DIAGNOSTIC: &str = "refuse/diagnostic";
    pub const REFUSE_CONST_ASSERT: &str = "refuse/const-assert";
    pub const REFUSE_ALIAS: &str = "refuse/alias";
    pub const REFUSE_SWITCH: &str = "refuse/switch";
    pub const REFUSE_BREAK: &str = "refuse/break";
    pub const REFUSE_CONTINUE: &str = "refuse/continue";
    pub const REFUSE_CONTINUING: &str = "refuse/continuing";
    pub const REFUSE_COMPOUND_ASSIGNMENT: &str = "refuse/compound-assignment";
    pub const REFUSE_INCREMENT: &str = "refuse/increment";
    pub const REFUSE_COMPUTE: &str = "refuse/compute";
    pub const REFUSE_ATTRIBUTE: &str = "refuse/attribute";
    pub const REFUSE_BUILTIN: &str = "refuse/builtin";
    pub const REFUSE_POINTER: &str = "refuse/pointer";
    pub const REFUSE_TEXTURE_TYPE: &str = "refuse/texture-type";
    pub const REFUSE_ADDRESS_SPACE: &str = "refuse/address-space";
    pub const REFUSE_TYPE: &str = "refuse/type";
    pub const REFUSE_BUILTIN_FUNCTION: &str = "refuse/builtin-function";
    pub const REFUSE_TEXTURE_BUILTIN: &str = "refuse/texture-builtin";

    pub const ATTRIBUTE_ARGUMENT: &str = "attribute/argument";
    pub const ATTRIBUTE_CONTEXT: &str = "attribute/context";
    pub const ATTRIBUTE_DUPLICATE: &str = "attribute/duplicate";

    pub const TYPE_UNKNOWN_TYPE: &str = "type/unknown-type";
    pub const TYPE_DUPLICATE_STRUCT: &str = "type/duplicate-struct";
    pub const TYPE_DUPLICATE_MEMBER: &str = "type/duplicate-member";
    pub const TYPE_RECURSIVE_STRUCT: &str = "type/recursive-struct";
    pub const TYPE_RUNTIME_ARRAY_PLACEMENT: &str = "type/runtime-array-placement";
    pub const TYPE_UNKNOWN_IDENTIFIER: &str = "type/unknown-identifier";
    pub const TYPE_DUPLICATE_FUNCTION: &str = "type/duplicate-function";
    pub const TYPE_DUPLICATE_GLOBAL: &str = "type/duplicate-global";
    pub const TYPE_DUPLICATE_VARIABLE: &str = "type/duplicate-variable";
    pub const TYPE_DUPLICATE_PARAMETER: &str = "type/duplicate-parameter";
    pub const TYPE_MISMATCH: &str = "type/mismatch";
    pub const TYPE_BINARY_OPERANDS: &str = "type/binary-operands";
    pub const TYPE_UNARY_OPERAND: &str = "type/unary-operand";
    pub const TYPE_CALL_ARITY: &str = "type/call-arity";
    pub const TYPE_CALL_ARGUMENT: &str = "type/call-argument";
    pub const TYPE_UNKNOWN_FUNCTION: &str = "type/unknown-function";
    pub const TYPE_CALL_ENTRY_POINT: &str = "type/call-entry-point";
    pub const TYPE_CONSTRUCTOR_ARITY: &str = "type/constructor-arity";
    pub const TYPE_CONSTRUCTOR_ARGUMENT: &str = "type/constructor-argument";
    pub const TYPE_INDEX_BASE: &str = "type/index-base";
    pub const TYPE_INDEX_TYPE: &str = "type/index-type";
    pub const TYPE_MEMBER_BASE: &str = "type/member-base";
    pub const TYPE_UNKNOWN_MEMBER: &str = "type/unknown-member";
    pub const TYPE_INVALID_SWIZZLE: &str = "type/invalid-swizzle";
    pub const TYPE_ASSIGNMENT_TARGET: &str = "type/assignment-target";
    pub const TYPE_ASSIGNMENT_MISMATCH: &str = "type/assignment-mismatch";
    pub const TYPE_VAR_DECLARATION: &str = "type/var-declaration";
    pub const TYPE_LOCAL_HANDLE: &str = "type/local-handle";
    pub const TYPE_RETURN_MISMATCH: &str = "type/return-mismatch";
    pub const TYPE_MISSING_RETURN: &str = "type/missing-return";
    pub const TYPE_CONDITION: &str = "type/condition";
    pub const TYPE_DISCARD_STAGE: &str = "type/discard-stage";
    pub const TYPE_INTEGER_RANGE: &str = "type/integer-range";

    pub const BINDING_MISSING: &str = "binding/missing";
    pub const BINDING_UNEXPECTED: &str = "binding/unexpected";
    pub const BINDING_DUPLICATE: &str = "binding/duplicate";
    pub const BINDING_MULTIPLE_IMMEDIATE: &str = "binding/multiple-immediate";
    pub const BINDING_ADDRESS_SPACE_TYPE: &str = "binding/address-space-type";

    pub const ENTRY_STAGE_ATTRIBUTE: &str = "entry/stage-attribute";
    pub const ENTRY_DUPLICATE: &str = "entry/duplicate";
    pub const ENTRY_MISSING_BINDING: &str = "entry/missing-binding";
    pub const ENTRY_BINDING_TYPE: &str = "entry/binding-type";
    pub const ENTRY_BUILTIN_STAGE: &str = "entry/builtin-stage";
    pub const ENTRY_DUPLICATE_LOCATION: &str = "entry/duplicate-location";
    pub const ENTRY_DUPLICATE_BUILTIN: &str = "entry/duplicate-builtin";
    pub const ENTRY_MISSING_POSITION: &str = "entry/missing-position";
    pub const ENTRY_INVARIANT_PLACEMENT: &str = "entry/invariant-placement";
    pub const ENTRY_STRUCT_BINDING: &str = "entry/struct-binding";
    pub const ENTRY_FUNCTION_IO_ATTRIBUTE: &str = "entry/function-io-attribute";

    pub const CALL_RECURSION: &str = "call/recursion";
}

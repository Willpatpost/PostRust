//! The SPIR-V binary format: opcodes, enums, and instruction encoding.
//!
//! The emitter writes the logical layout directly: fixed opcodes, fixed
//! operand order, no external table. All words are little-endian at the
//! final `to_bytes` step. The constants here are the SPIR-V 1.0 values
//! (cross-checked against the pinned `spirv` headers during E6-3).

pub(super) const MAGIC: u32 = 0x0723_0203;
pub(super) const VERSION_1_0: u32 = 0x0001_0000;
/// naga's build-path generator id (naga `back/spv/layout.rs`).
pub(super) const GENERATOR: u32 = 28;
pub(super) const SCHEMA: u32 = 0;

// Opcodes (SPIR-V 1.0).
pub(super) const OP_NAME: u32 = 5;
pub(super) const OP_MEMBER_NAME: u32 = 6;
pub(super) const OP_EXTENSION: u32 = 10;
pub(super) const OP_EXT_INST_IMPORT: u32 = 11;
pub(super) const OP_EXT_INST: u32 = 12;
pub(super) const OP_MEMORY_MODEL: u32 = 14;
pub(super) const OP_ENTRY_POINT: u32 = 15;
pub(super) const OP_EXECUTION_MODE: u32 = 16;
pub(super) const OP_CAPABILITY: u32 = 17;
pub(super) const OP_TYPE_VOID: u32 = 19;
pub(super) const OP_TYPE_BOOL: u32 = 20;
pub(super) const OP_TYPE_INT: u32 = 21;
pub(super) const OP_TYPE_FLOAT: u32 = 22;
pub(super) const OP_TYPE_VECTOR: u32 = 23;
pub(super) const OP_TYPE_MATRIX: u32 = 24;
pub(super) const OP_TYPE_IMAGE: u32 = 25;
pub(super) const OP_TYPE_SAMPLER: u32 = 26;
pub(super) const OP_TYPE_SAMPLED_IMAGE: u32 = 27;
pub(super) const OP_TYPE_ARRAY: u32 = 28;
pub(super) const OP_TYPE_RUNTIME_ARRAY: u32 = 29;
pub(super) const OP_TYPE_STRUCT: u32 = 30;
pub(super) const OP_TYPE_POINTER: u32 = 32;
pub(super) const OP_TYPE_FUNCTION: u32 = 33;
pub(super) const OP_CONSTANT_TRUE: u32 = 41;
pub(super) const OP_CONSTANT_FALSE: u32 = 42;
pub(super) const OP_CONSTANT: u32 = 43;
pub(super) const OP_CONSTANT_COMPOSITE: u32 = 44;
pub(super) const OP_CONSTANT_NULL: u32 = 46;
pub(super) const OP_FUNCTION: u32 = 54;
pub(super) const OP_FUNCTION_PARAMETER: u32 = 55;
pub(super) const OP_FUNCTION_END: u32 = 56;
pub(super) const OP_FUNCTION_CALL: u32 = 57;
pub(super) const OP_VARIABLE: u32 = 59;
pub(super) const OP_LOAD: u32 = 61;
pub(super) const OP_STORE: u32 = 62;
pub(super) const OP_ACCESS_CHAIN: u32 = 65;
pub(super) const OP_DECORATE: u32 = 71;
pub(super) const OP_MEMBER_DECORATE: u32 = 72;
pub(super) const OP_VECTOR_EXTRACT_DYNAMIC: u32 = 77;
pub(super) const OP_VECTOR_SHUFFLE: u32 = 79;
pub(super) const OP_COMPOSITE_CONSTRUCT: u32 = 80;
pub(super) const OP_COMPOSITE_EXTRACT: u32 = 81;
pub(super) const OP_SAMPLED_IMAGE: u32 = 86;
pub(super) const OP_IMAGE_SAMPLE_IMPLICIT_LOD: u32 = 87;
pub(super) const OP_IMAGE_SAMPLE_EXPLICIT_LOD: u32 = 88;
pub(super) const OP_IMAGE_SAMPLE_DREF_IMPLICIT_LOD: u32 = 89;
pub(super) const OP_IMAGE_SAMPLE_DREF_EXPLICIT_LOD: u32 = 90;
pub(super) const OP_IMAGE_FETCH: u32 = 95;
pub(super) const OP_IMAGE_QUERY_SIZE_LOD: u32 = 103;
pub(super) const OP_CONVERT_F_TO_U: u32 = 109;
pub(super) const OP_CONVERT_F_TO_S: u32 = 110;
pub(super) const OP_CONVERT_S_TO_F: u32 = 111;
pub(super) const OP_CONVERT_U_TO_F: u32 = 112;
pub(super) const OP_BITCAST: u32 = 124;
pub(super) const OP_S_NEGATE: u32 = 126;
pub(super) const OP_F_NEGATE: u32 = 127;
pub(super) const OP_I_ADD: u32 = 128;
pub(super) const OP_F_ADD: u32 = 129;
pub(super) const OP_I_SUB: u32 = 130;
pub(super) const OP_F_SUB: u32 = 131;
pub(super) const OP_I_MUL: u32 = 132;
pub(super) const OP_F_MUL: u32 = 133;
pub(super) const OP_F_DIV: u32 = 136;
pub(super) const OP_F_REM: u32 = 141;
pub(super) const OP_VECTOR_TIMES_SCALAR: u32 = 142;
pub(super) const OP_MATRIX_TIMES_SCALAR: u32 = 143;
pub(super) const OP_VECTOR_TIMES_MATRIX: u32 = 144;
pub(super) const OP_MATRIX_TIMES_VECTOR: u32 = 145;
pub(super) const OP_MATRIX_TIMES_MATRIX: u32 = 146;
pub(super) const OP_DOT: u32 = 148;
pub(super) const OP_ALL: u32 = 155;
pub(super) const OP_COPY_OBJECT: u32 = 166;
pub(super) const OP_LOGICAL_EQUAL: u32 = 164;
pub(super) const OP_LOGICAL_NOT_EQUAL: u32 = 165;
pub(super) const OP_LOGICAL_NOT: u32 = 168;
pub(super) const OP_LOGICAL_AND: u32 = 166;
pub(super) const OP_LOGICAL_OR: u32 = 167;
pub(super) const OP_SELECT: u32 = 169;
pub(super) const OP_I_EQUAL: u32 = 170;
pub(super) const OP_I_NOT_EQUAL: u32 = 171;
pub(super) const OP_U_GREATER_THAN: u32 = 172;
pub(super) const OP_S_GREATER_THAN: u32 = 173;
pub(super) const OP_U_GREATER_THAN_EQUAL: u32 = 174;
pub(super) const OP_S_GREATER_THAN_EQUAL: u32 = 175;
pub(super) const OP_U_LESS_THAN: u32 = 176;
pub(super) const OP_S_LESS_THAN: u32 = 177;
pub(super) const OP_U_LESS_THAN_EQUAL: u32 = 178;
pub(super) const OP_S_LESS_THAN_EQUAL: u32 = 179;
pub(super) const OP_F_ORD_EQUAL: u32 = 180;
pub(super) const OP_F_ORD_NOT_EQUAL: u32 = 182;
pub(super) const OP_F_ORD_LESS_THAN: u32 = 184;
pub(super) const OP_F_ORD_GREATER_THAN: u32 = 186;
pub(super) const OP_F_ORD_LESS_THAN_EQUAL: u32 = 188;
pub(super) const OP_F_ORD_GREATER_THAN_EQUAL: u32 = 190;
pub(super) const OP_SHIFT_RIGHT_LOGICAL: u32 = 194;
pub(super) const OP_SHIFT_RIGHT_ARITHMETIC: u32 = 195;
pub(super) const OP_SHIFT_LEFT_LOGICAL: u32 = 196;
pub(super) const OP_BITWISE_OR: u32 = 197;
pub(super) const OP_BITWISE_XOR: u32 = 198;
pub(super) const OP_BITWISE_AND: u32 = 199;
pub(super) const OP_NOT: u32 = 200;
pub(super) const OP_LOOP_MERGE: u32 = 246;
pub(super) const OP_SELECTION_MERGE: u32 = 247;
pub(super) const OP_LABEL: u32 = 248;
pub(super) const OP_BRANCH: u32 = 249;
pub(super) const OP_BRANCH_CONDITIONAL: u32 = 250;
pub(super) const OP_RETURN: u32 = 253;
pub(super) const OP_RETURN_VALUE: u32 = 254;
pub(super) const OP_KILL: u32 = 252;

// Capability / execution / memory enums.
pub(super) const CAPABILITY_SHADER: u32 = 1;
pub(super) const CAPABILITY_IMAGE_QUERY: u32 = 50;
pub(super) const ADDRESSING_LOGICAL: u32 = 0;
pub(super) const MEMORY_MODEL_GLSL450: u32 = 1;
pub(super) const EXECUTION_MODEL_VERTEX: u32 = 0;
pub(super) const EXECUTION_MODEL_FRAGMENT: u32 = 4;
pub(super) const EXECUTION_MODE_ORIGIN_UPPER_LEFT: u32 = 7;
pub(super) const FUNCTION_CONTROL_NONE: u32 = 0;
pub(super) const SELECTION_CONTROL_NONE: u32 = 0;
pub(super) const LOOP_CONTROL_NONE: u32 = 0;

// Storage classes.
pub(super) const STORAGE_UNIFORM_CONSTANT: u32 = 0;
pub(super) const STORAGE_INPUT: u32 = 1;
pub(super) const STORAGE_UNIFORM: u32 = 2;
pub(super) const STORAGE_OUTPUT: u32 = 3;
pub(super) const STORAGE_FUNCTION: u32 = 7;
pub(super) const STORAGE_PUSH_CONSTANT: u32 = 9;
pub(super) const STORAGE_BUFFER: u32 = 12;

// Decorations.
pub(super) const DECORATION_BLOCK: u32 = 2;
pub(super) const DECORATION_COL_MAJOR: u32 = 5;
pub(super) const DECORATION_ARRAY_STRIDE: u32 = 6;
pub(super) const DECORATION_MATRIX_STRIDE: u32 = 7;
pub(super) const DECORATION_BUILTIN: u32 = 11;
pub(super) const DECORATION_INVARIANT: u32 = 18;
pub(super) const DECORATION_NON_WRITABLE: u32 = 24;
pub(super) const DECORATION_LOCATION: u32 = 30;
pub(super) const DECORATION_BINDING: u32 = 33;
pub(super) const DECORATION_DESCRIPTOR_SET: u32 = 34;
pub(super) const DECORATION_OFFSET: u32 = 35;

// BuiltIns.
pub(super) const BUILTIN_POSITION: u32 = 0;
pub(super) const BUILTIN_FRAG_COORD: u32 = 15;
pub(super) const BUILTIN_VERTEX_INDEX: u32 = 42;

// Image operands.
pub(super) const IMAGE_OPERANDS_LOD: u32 = 0x2;

// GLSL.std.450 extended instructions.
pub(super) const GLSL_STD450_F_ABS: u32 = 4;
pub(super) const GLSL_STD450_S_ABS: u32 = 5;
pub(super) const GLSL_STD450_F_MIN: u32 = 37;
pub(super) const GLSL_STD450_U_MIN: u32 = 38;
pub(super) const GLSL_STD450_S_MIN: u32 = 39;
pub(super) const GLSL_STD450_F_MAX: u32 = 40;
pub(super) const GLSL_STD450_U_MAX: u32 = 41;
pub(super) const GLSL_STD450_S_MAX: u32 = 42;
pub(super) const GLSL_STD450_F_CLAMP: u32 = 43;
pub(super) const GLSL_STD450_POW: u32 = 26;
pub(super) const GLSL_STD450_SQRT: u32 = 31;
pub(super) const GLSL_STD450_NORMALIZE: u32 = 69;

/// Appends one instruction to `out`.
pub(super) fn push_op(out: &mut Vec<u32>, opcode: u32, operands: &[u32]) {
    let word_count = u32::try_from(operands.len() + 1).expect("instruction word count fits u32");
    out.push((word_count << 16) | opcode);
    out.extend_from_slice(operands);
}

/// Encodes a SPIR-V literal string: UTF-8 bytes, NUL terminator, zero
/// padding to a whole word.
#[must_use]
pub(super) fn string_words(text: &str) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut words = vec![0u32; (bytes.len() + 4) / 4];
    for (index, byte) in bytes.iter().enumerate() {
        words[index / 4] |= u32::from(*byte) << ((index % 4) * 8);
    }
    // The NUL terminator is already present in the zero-initialized
    // tail word; if the string ends exactly on a word boundary the
    // extra word is the terminator.
    words
}

/// Appends `OpName`-shaped instructions (opcode, target id, string).
pub(super) fn push_string_inst(out: &mut Vec<u32>, opcode: u32, target: u32, text: &str) {
    let mut operands = vec![target];
    operands.extend(string_words(text));
    push_op(out, opcode, &operands);
}

/// Appends an `OpDecorate` with one literal operand.
pub(super) fn push_decorate1(out: &mut Vec<u32>, target: u32, decoration: u32, operand: u32) {
    push_op(out, OP_DECORATE, &[target, decoration, operand]);
}

/// Appends an `OpDecorate` with no operands.
pub(super) fn push_decorate0(out: &mut Vec<u32>, target: u32, decoration: u32) {
    push_op(out, OP_DECORATE, &[target, decoration]);
}

/// Appends an `OpMemberDecorate` with one literal operand.
pub(super) fn push_member_decorate1(
    out: &mut Vec<u32>,
    structure: u32,
    member: u32,
    decoration: u32,
    operand: u32,
) {
    push_op(
        out,
        OP_MEMBER_DECORATE,
        &[structure, member, decoration, operand],
    );
}

/// Appends an `OpMemberDecorate` with no operands.
pub(super) fn push_member_decorate0(
    out: &mut Vec<u32>,
    structure: u32,
    member: u32,
    decoration: u32,
) {
    push_op(out, OP_MEMBER_DECORATE, &[structure, member, decoration]);
}

/// Serializes words to little-endian bytes.
#[must_use]
pub(super) fn to_bytes(words: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(words.len() * 4);
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes
}

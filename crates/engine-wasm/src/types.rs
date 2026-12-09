//! The MVP type vocabulary (DIALECT.md §1): the four value types,
//! function signatures, limits, and the table/memory/global types the
//! binary format admits. Every post-1.0 value type (SIMD's `v128`, the
//! reference types) refuses typed at decode — see DIALECT.md §2.

use std::fmt;

/// A value type — the four the 1.0 standard defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValType {
    /// 32-bit integer.
    I32,
    /// 64-bit integer.
    I64,
    /// 32-bit IEEE-754 float.
    F32,
    /// 64-bit IEEE-754 float.
    F64,
}

impl ValType {
    /// The binary format's type byte (the 1.0 encoding).
    pub const fn byte(self) -> u8 {
        match self {
            ValType::I32 => 0x7F,
            ValType::I64 => 0x7E,
            ValType::F32 => 0x7D,
            ValType::F64 => 0x7C,
        }
    }

    /// The natural memory-access width in bytes (the alignment
    /// ceiling a memarg is validated against — DIALECT.md §1.2).
    pub const fn natural_width(self) -> u32 {
        match self {
            ValType::I32 | ValType::F32 => 4,
            ValType::I64 | ValType::F64 => 8,
        }
    }
}

impl fmt::Display for ValType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ValType::I32 => "i32",
            ValType::I64 => "i64",
            ValType::F32 => "f32",
            ValType::F64 => "f64",
        })
    }
}

/// A function signature: parameters then results, over the four value
/// types. A result count above one is multi-value — refused typed at
/// decode, so this type never carries it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FuncType {
    /// The parameter types, in order.
    pub params: Vec<ValType>,
    /// The result types, in order (at most one in the MVP dialect).
    pub results: Vec<ValType>,
}

impl fmt::Display for FuncType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[")?;
        for (i, p) in self.params.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{p}")?;
        }
        f.write_str("] -> [")?;
        for (i, r) in self.results.iter().enumerate() {
            if i > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{r}")?;
        }
        f.write_str("]")
    }
}

/// A min/max pair shared by tables and memories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The minimum (inclusive), a u32 per the 1.0 encoding.
    pub min: u32,
    /// The maximum (inclusive), if declared.
    pub max: Option<u32>,
}

/// Global mutability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutability {
    /// `const` — assignable only by its initializer.
    Const,
    /// `var` — assignable by `global.set`.
    Var,
}

/// A global's type: value type plus mutability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlobalType {
    /// The stored value's type.
    pub ty: ValType,
    /// Whether `global.set` may write it.
    pub mutability: Mutability,
}

/// A table's element type. The MVP dialect admits exactly one: a
/// nullable function reference (`funcref`, binary byte `0x70`). The
/// enum exists so the refusal vocabulary can name the surface
/// precisely instead of smuggling an untyped byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableElemType {
    /// Always [`TABLE_FUNCREF`] in the admitted dialect.
    pub funcref: bool,
}

/// The single admitted table element type.
pub const TABLE_FUNCREF: TableElemType = TableElemType { funcref: true };

/// A table's type: element type plus limits (element counts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableType {
    /// The element type (funcref in the admitted dialect).
    pub element: TableElemType,
    /// The element-count limits.
    pub limits: Limits,
}

/// A memory's type: page-count limits (page = 65536 bytes, the 1.0
/// constant, little-endian contents).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryType {
    /// The page-count limits.
    pub limits: Limits,
}

/// The 1.0 memory page size in bytes.
pub const WASM_PAGE_SIZE: usize = 65536;

/// The 1.0 maximum page count (4 GiB).
pub const WASM_MAX_PAGES: u32 = 65536;

/// A runtime value — the observable host boundary's currency
/// (DIALECT.md §3): exact IEEE values, including ±0, ±inf and the
/// canonical NaN; the interpreter never widens or reorders bits, and
/// the future behavior-seam admission applies the engine's standing
/// finite-validation rule on top of this faithful surface.
#[derive(Debug, Clone, Copy)]
pub enum Val {
    /// A 32-bit integer value.
    I32(i32),
    /// A 64-bit integer value.
    I64(i64),
    /// A 32-bit float value (exact bits preserved).
    F32(f32),
    /// A 64-bit float value (exact bits preserved).
    F64(f64),
}

impl Val {
    /// The zero value of a type — the local-slot and grow-fill
    /// initialization (DIALECT.md §3: memory growth is zero-filled,
    /// locals start at zero).
    pub const fn zero(ty: ValType) -> Val {
        match ty {
            ValType::I32 => Val::I32(0),
            ValType::I64 => Val::I64(0),
            ValType::F32 => Val::F32(0.0),
            ValType::F64 => Val::F64(0.0),
        }
    }

    /// The value's type.
    pub const fn ty(&self) -> ValType {
        match *self {
            Val::I32(_) => ValType::I32,
            Val::I64(_) => ValType::I64,
            Val::F32(_) => ValType::F32,
            Val::F64(_) => ValType::F64,
        }
    }
}

impl PartialEq for Val {
    /// Bit-identity, not IEEE `==` semantics: `nan == nan` is false
    /// under IEEE but a value must compare equal to itself for the
    /// replay and test disciplines — so equality is over the exact
    /// bits (the determinism pillar's currency at this boundary).
    fn eq(&self, other: &Val) -> bool {
        match (*self, *other) {
            (Val::I32(a), Val::I32(b)) => a == b,
            (Val::I64(a), Val::I64(b)) => a == b,
            (Val::F32(a), Val::F32(b)) => a.to_bits() == b.to_bits(),
            (Val::F64(a), Val::F64(b)) => a.to_bits() == b.to_bits(),
            _ => false,
        }
    }
}

impl Eq for Val {}

#[cfg(test)]
mod tests {
    use super::*;

    /// DIALECT.md §1: the four admitted value types map to exactly the
    /// four 1.0 binary bytes — nothing else round-trips.
    #[test]
    fn value_type_bytes_are_the_1_0_encoding() {
        let admitted = [
            (ValType::I32, 0x7F),
            (ValType::I64, 0x7E),
            (ValType::F32, 0x7D),
            (ValType::F64, 0x7C),
        ];
        for (ty, byte) in admitted {
            assert_eq!(ty.byte(), byte);
        }
        // The refused value-type bytes are pairwise distinct from the
        // admitted four (0x7B v128/SIMD, 0x70 funcref, 0x6F externref).
        for refused in [0x7B, 0x70, 0x6F] {
            assert!(
                !admitted.iter().any(|&(_, b)| b == refused),
                "refused value-type byte {refused:#x} must not alias an admitted one"
            );
        }
    }

    /// DIALECT.md §1.2: natural widths are the alignment ceilings.
    #[test]
    fn natural_widths_are_the_alignment_ceilings() {
        assert_eq!(ValType::I32.natural_width(), 4);
        assert_eq!(ValType::F32.natural_width(), 4);
        assert_eq!(ValType::I64.natural_width(), 8);
        assert_eq!(ValType::F64.natural_width(), 8);
    }

    /// DIALECT.md §3: local/grow zero-fill and bit-exact value equality.
    #[test]
    fn zero_values_and_bit_identity() {
        for ty in [ValType::I32, ValType::I64, ValType::F32, ValType::F64] {
            let z = Val::zero(ty);
            assert_eq!(z.ty(), ty);
            assert_eq!(z, Val::zero(ty));
        }
        // NaN is bit-equal to itself under the boundary equality (the
        // replay discipline), and -0.0 is distinct from +0.0.
        let nan = Val::F32(f32::from_bits(0x7FC0_0000));
        assert_eq!(nan, nan);
        assert_ne!(Val::F32(0.0), Val::F32(-0.0));
        assert_ne!(Val::I32(0), Val::I64(0), "the boundary never widens types");
    }

    /// Signatures display in the spec's bracket form (the corpus's
    /// error-text vocabulary cites these).
    #[test]
    fn func_type_display_matches_the_spec_form() {
        let ft = FuncType {
            params: vec![ValType::I32, ValType::F32],
            results: vec![ValType::I64],
        };
        assert_eq!(ft.to_string(), "[i32 f32] -> [i64]");
    }
}

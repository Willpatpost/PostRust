//! WGSL memory layout over the typed module IR.
//!
//! The calculator implements the layout rules E6-2 owns: scalar/vector
//! alignment, matrices as columns with AlignOf/SizeOf semantics,
//! ArrayStride, nested-structure propagation, and trailing rounding.
//! WGSL 14.4: the layout is ADDRESS-SPACE INDEPENDENT (naga 29.0.4's
//! proc/layouter.rs — the ONE table); 14.4.5's roundUp(align, size)
//! applies to array strides and struct footprints only — matrices keep
//! their column-vector alignment with the stride roundUp(align, size).
//! The uniform-buffer VALIDITY constraints (naga's validator layer —
//! e.g. uniform arrays' 16-byte stride minimum) are a separate
//! validation surface, the emitter phase's duty (the recorded deferral
//! at wgslc_oracle.rs:951-963). The computation is deterministic and
//! source ordered; no hash table participates.
//!
//! Layout is always derived from the frontend's [`Module`] IR, never
//! from naga. `engine-renderer/build.rs` feeds its generated
//! `layout_pins.rs` from this module; the E6-2 acceptance is that the
//! resulting file is byte-identical to the naga-derived reference.

use std::fmt;

use crate::ir::{Module, ScalarType, Type, TypeId, VectorSize};

/// The address-space class whose layout rules apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutClass {
    /// `var<uniform>` — WGSL 14.4: the SAME address-space-independent
    /// layout table as every other class (the #284 remediation's
    /// correction: the former std140-shaped re-rounding was not WGSL).
    /// The class survives for address-space bookkeeping and the
    /// emitter's uniform-validity duty.
    Uniform,
    /// `var<storage, read>` — the natural AlignOf/SizeOf rules
    /// (identical to every other class).
    Storage,
    /// `var<immediate>` — the push-constant class: the same layout
    /// table (address-space independent); Vulkan's push-constant
    /// layout follows the same natural rules.
    Immediate,
}

impl LayoutClass {
    #[must_use]
    pub const fn from_address_space(space: crate::ir::AddressSpace) -> Option<Self> {
        match space {
            crate::ir::AddressSpace::Uniform => Some(Self::Uniform),
            crate::ir::AddressSpace::StorageRead => Some(Self::Storage),
            crate::ir::AddressSpace::Immediate => Some(Self::Immediate),
            crate::ir::AddressSpace::Handle => None,
        }
    }

    // WGSL 14.4 (naga 29.0.4's proc/layouter.rs, the ONE table): memory
    // layout is ADDRESS-SPACE INDEPENDENT — there is no std140-style
    // re-rounding of arrays/structs/matrix columns in any class. The
    // #284 review's MEDIUM correction: the former Uniform-class
    // rounds_to_sixteen diverged from WGSL on valid non-corpus shapes
    // (struct{a:f32} 16/16 vs the spec's 4/4; mat2x2 re-rounded vs the
    // column alignment's own 8). The class survives for address-space
    // bookkeeping only; the layout math below is class-independent.
    fn array_alignment(self, element_alignment: u32) -> Result<u32, LayoutError> {
        let _ = self;
        Ok(element_alignment)
    }

    fn struct_alignment(self, natural_alignment: u32) -> Result<u32, LayoutError> {
        let _ = self;
        Ok(natural_alignment)
    }

    fn array_geometry(self, element: TypeLayout) -> Result<(u32, u32), LayoutError> {
        let alignment = self.array_alignment(element.alignment)?;
        let stride = round_up_to(alignment, element.size).ok_or(LayoutError::SizeOverflow)?;
        Ok((alignment, stride))
    }
}

/// The byte size and alignment of one type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeLayout {
    pub size: u32,
    pub alignment: u32,
}

impl TypeLayout {
    /// The stride this type would have as an array element before any
    /// address-space-specific array-alignment rounding.
    #[must_use]
    pub const fn to_stride(self) -> u32 {
        let mask = self.alignment - 1;
        (self.size + mask) & !mask
    }
}

/// One structure member's resolved offset and size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberLayout {
    pub name: String,
    pub ty: TypeId,
    pub offset: u32,
    pub size: u32,
    pub alignment: u32,
}

/// A structure's resolved layout, in source member order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructLayout {
    pub size: u32,
    pub alignment: u32,
    pub members: Vec<MemberLayout>,
}

/// An array's resolved stride and element layout. `count` is `None`
/// for a runtime-sized array, whose `size` is the nominal one-element
/// size used by layout tables (the runtime element count is supplied
/// by the buffer binding, not the type).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArrayLayout {
    pub size: u32,
    pub alignment: u32,
    pub stride: u32,
    pub count: Option<u32>,
    pub element: TypeLayout,
}

/// A matrix's resolved layout. Matrices are column-major arrays of
/// aligned column vectors, so `column_stride` is the byte distance
/// between adjacent columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatrixLayout {
    pub size: u32,
    pub alignment: u32,
    pub column_stride: u32,
    pub columns: u8,
    pub rows: u8,
}

/// A typed layout failure. The frontend's structural checks reject
/// malformed source earlier; these errors keep the public calculator
/// fail-closed for hand-built or otherwise malformed IR as well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    InvalidType(TypeId),
    RecursiveType(TypeId),
    UnsupportedType(TypeId),
    InvalidMatrixScalar { ty: TypeId, scalar: ScalarType },
    EmptyStruct(TypeId),
    InvalidArrayCount(TypeId),
    RuntimeArrayRequiresStorage(TypeId),
    RuntimeArrayElement { array: TypeId, element: TypeId },
    RuntimeArrayPlacement { ty: TypeId, member: usize },
    SizeOverflow,
    NotAStruct(TypeId),
    NotAnArray(TypeId),
    NotAMatrix(TypeId),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidType(ty) => write!(f, "type id {ty} is outside the module's type arena"),
            Self::RecursiveType(ty) => write!(f, "type id {ty} is recursively defined"),
            Self::UnsupportedType(ty) => write!(f, "type id {ty} has no host memory layout"),
            Self::InvalidMatrixScalar { ty, scalar } => {
                write!(f, "matrix type id {ty} has non-f32 scalar {scalar:?}")
            }
            Self::EmptyStruct(ty) => write!(f, "struct type id {ty} has no members"),
            Self::InvalidArrayCount(ty) => {
                write!(f, "array type id {ty} has a zero element count")
            }
            Self::RuntimeArrayRequiresStorage(ty) => {
                write!(
                    f,
                    "runtime array type id {ty} is only valid in the storage class"
                )
            }
            Self::RuntimeArrayElement { array, element } => write!(
                f,
                "array type id {array} has runtime-sized element type id {element}"
            ),
            Self::RuntimeArrayPlacement { ty, member } => write!(
                f,
                "runtime-sized member {member} of struct type id {ty} must be a final direct runtime array"
            ),
            Self::SizeOverflow => write!(f, "the computed type layout exceeds u32::MAX bytes"),
            Self::NotAStruct(ty) => write!(f, "type id {ty} is not a struct"),
            Self::NotAnArray(ty) => write!(f, "type id {ty} is not an array"),
            Self::NotAMatrix(ty) => write!(f, "type id {ty} is not a matrix"),
        }
    }
}

impl std::error::Error for LayoutError {}

#[derive(Clone, Debug)]
struct ComputedLayout {
    layout: TypeLayout,
    detail: LayoutDetail,
    runtime_sized: bool,
}

#[derive(Clone, Debug)]
enum LayoutDetail {
    Scalar,
    Vector,
    Matrix(MatrixLayout),
    Array(ArrayLayout),
    Struct(StructLayout),
}

/// A reusable, cached layout calculator for one module and one class.
/// The cache is keyed by the IR's numeric type id and is never iterated,
/// so its use cannot affect output order.
pub struct LayoutEngine<'a> {
    module: &'a Module,
    class: LayoutClass,
    cache: Vec<Option<Result<ComputedLayout, LayoutError>>>,
    active: Vec<bool>,
}

impl<'a> LayoutEngine<'a> {
    #[must_use]
    pub fn new(module: &'a Module, class: LayoutClass) -> Self {
        let type_count = module.types.len();
        Self {
            module,
            class,
            cache: vec![None; type_count],
            active: vec![false; type_count],
        }
    }

    #[must_use]
    pub const fn class(&self) -> LayoutClass {
        self.class
    }

    pub fn type_layout(&mut self, ty: TypeId) -> Result<TypeLayout, LayoutError> {
        self.compute(ty).map(|computed| computed.layout)
    }

    pub fn struct_layout(&mut self, ty: TypeId) -> Result<StructLayout, LayoutError> {
        match self.compute(ty)?.detail {
            LayoutDetail::Struct(layout) => Ok(layout),
            _ => Err(LayoutError::NotAStruct(ty)),
        }
    }

    pub fn array_layout(&mut self, ty: TypeId) -> Result<ArrayLayout, LayoutError> {
        match self.compute(ty)?.detail {
            LayoutDetail::Array(layout) => Ok(layout),
            _ => Err(LayoutError::NotAnArray(ty)),
        }
    }

    pub fn matrix_layout(&mut self, ty: TypeId) -> Result<MatrixLayout, LayoutError> {
        match self.compute(ty)?.detail {
            LayoutDetail::Matrix(layout) => Ok(layout),
            _ => Err(LayoutError::NotAMatrix(ty)),
        }
    }

    fn compute(&mut self, ty: TypeId) -> Result<ComputedLayout, LayoutError> {
        let index = ty as usize;
        let Some(_) = self.module.types.get(index) else {
            return Err(LayoutError::InvalidType(ty));
        };
        if let Some(cached) = &self.cache[index] {
            return cached.clone();
        }
        if self.active[index] {
            return Err(LayoutError::RecursiveType(ty));
        }
        self.active[index] = true;
        let result = self.compute_uncached(ty);
        self.active[index] = false;
        self.cache[index] = Some(result.clone());
        result
    }

    fn compute_uncached(&mut self, ty: TypeId) -> Result<ComputedLayout, LayoutError> {
        match self.module.ty(ty) {
            Type::Bool | Type::I32 | Type::U32 | Type::F32 => Ok(ComputedLayout {
                layout: TypeLayout {
                    size: 4,
                    alignment: 4,
                },
                detail: LayoutDetail::Scalar,
                runtime_sized: false,
            }),
            Type::Void => Err(LayoutError::UnsupportedType(ty)),
            Type::Vector { size, scalar } => {
                let components = u32::from(size.components());
                let component_size = scalar_size(*scalar);
                let size_bytes = components
                    .checked_mul(component_size)
                    .ok_or(LayoutError::SizeOverflow)?;
                let alignment = match size {
                    VectorSize::Two => component_size
                        .checked_mul(2)
                        .ok_or(LayoutError::SizeOverflow)?,
                    VectorSize::Three | VectorSize::Four => component_size
                        .checked_mul(4)
                        .ok_or(LayoutError::SizeOverflow)?,
                };
                Ok(ComputedLayout {
                    layout: TypeLayout {
                        size: size_bytes,
                        alignment,
                    },
                    detail: LayoutDetail::Vector,
                    runtime_sized: false,
                })
            }
            Type::Matrix {
                columns,
                rows,
                scalar,
            } => {
                if *scalar != ScalarType::F32 {
                    return Err(LayoutError::InvalidMatrixScalar {
                        ty,
                        scalar: *scalar,
                    });
                }
                let columns = columns.components();
                let rows = rows.components();
                let column = vector_layout(rows, ScalarType::F32)?;
                // WGSL 14.4: a matrix's alignment is its column vector's
                // alignment (NO re-rounding); the column stride is
                // roundUp(align, size) — naga's TypeLayout::to_stride.
                let alignment = column.alignment;
                let column_stride =
                    round_up_to(alignment, column.size).ok_or(LayoutError::SizeOverflow)?;
                let size = column_stride
                    .checked_mul(u32::from(columns))
                    .ok_or(LayoutError::SizeOverflow)?;
                let matrix = MatrixLayout {
                    size,
                    alignment,
                    column_stride,
                    columns,
                    rows,
                };
                Ok(ComputedLayout {
                    layout: TypeLayout { size, alignment },
                    detail: LayoutDetail::Matrix(matrix),
                    runtime_sized: false,
                })
            }
            Type::Array { element, count } => {
                if *count == 0 {
                    return Err(LayoutError::InvalidArrayCount(ty));
                }
                let element_layout = self.compute(*element)?;
                if element_layout.runtime_sized {
                    return Err(LayoutError::RuntimeArrayElement {
                        array: ty,
                        element: *element,
                    });
                }
                let (alignment, stride) = self.class.array_geometry(element_layout.layout)?;
                let size = stride
                    .checked_mul(*count)
                    .ok_or(LayoutError::SizeOverflow)?;
                let array = ArrayLayout {
                    size,
                    alignment,
                    stride,
                    count: Some(*count),
                    element: element_layout.layout,
                };
                Ok(ComputedLayout {
                    layout: TypeLayout { size, alignment },
                    detail: LayoutDetail::Array(array),
                    runtime_sized: false,
                })
            }
            Type::RuntimeArray { element } => {
                if self.class != LayoutClass::Storage {
                    return Err(LayoutError::RuntimeArrayRequiresStorage(ty));
                }
                let element_layout = self.compute(*element)?;
                if element_layout.runtime_sized {
                    return Err(LayoutError::RuntimeArrayElement {
                        array: ty,
                        element: *element,
                    });
                }
                let (alignment, stride) = self.class.array_geometry(element_layout.layout)?;
                // The runtime count is a property of the bound buffer.
                // Keep the nominal one-element size used by layout
                // tables; `count: None` carries the runtime nature.
                let size = stride;
                let array = ArrayLayout {
                    size,
                    alignment,
                    stride,
                    count: None,
                    element: element_layout.layout,
                };
                Ok(ComputedLayout {
                    layout: TypeLayout { size, alignment },
                    detail: LayoutDetail::Array(array),
                    runtime_sized: true,
                })
            }
            Type::Struct(struct_ty) => {
                if struct_ty.members.is_empty() {
                    return Err(LayoutError::EmptyStruct(ty));
                }
                let mut offset = 0u32;
                let mut natural_alignment = 1u32;
                let mut members = Vec::with_capacity(struct_ty.members.len());
                let mut runtime_sized = false;
                for (index, member) in struct_ty.members.iter().enumerate() {
                    let member_layout = self.compute(member.ty)?;
                    if member_layout.runtime_sized {
                        if !matches!(self.module.ty(member.ty), Type::RuntimeArray { .. })
                            || index + 1 != struct_ty.members.len()
                        {
                            return Err(LayoutError::RuntimeArrayPlacement { ty, member: index });
                        }
                        runtime_sized = true;
                    }
                    offset = round_up_to(member_layout.layout.alignment, offset)
                        .ok_or(LayoutError::SizeOverflow)?;
                    natural_alignment = natural_alignment.max(member_layout.layout.alignment);
                    let end = offset
                        .checked_add(member_layout.layout.size)
                        .ok_or(LayoutError::SizeOverflow)?;
                    members.push(MemberLayout {
                        name: member.name.clone(),
                        ty: member.ty,
                        offset,
                        size: member_layout.layout.size,
                        alignment: member_layout.layout.alignment,
                    });
                    offset = end;
                }
                let alignment = self.class.struct_alignment(natural_alignment)?;
                let size = round_up_to(alignment, offset).ok_or(LayoutError::SizeOverflow)?;
                let layout = StructLayout {
                    size,
                    alignment,
                    members,
                };
                Ok(ComputedLayout {
                    layout: TypeLayout { size, alignment },
                    detail: LayoutDetail::Struct(layout),
                    runtime_sized,
                })
            }
            Type::Texture2D { .. }
            | Type::TextureDepth2D
            | Type::Sampler
            | Type::SamplerComparison => Err(LayoutError::UnsupportedType(ty)),
        }
    }
}

fn scalar_size(scalar: ScalarType) -> u32 {
    match scalar {
        ScalarType::Bool | ScalarType::I32 | ScalarType::U32 | ScalarType::F32 => 4,
    }
}

fn vector_layout(rows: u8, scalar: ScalarType) -> Result<TypeLayout, LayoutError> {
    let components = u32::from(rows);
    let component_size = scalar_size(scalar);
    let size = components
        .checked_mul(component_size)
        .ok_or(LayoutError::SizeOverflow)?;
    let alignment = match rows {
        2 => component_size
            .checked_mul(2)
            .ok_or(LayoutError::SizeOverflow)?,
        3 | 4 => component_size
            .checked_mul(4)
            .ok_or(LayoutError::SizeOverflow)?,
        _ => return Err(LayoutError::SizeOverflow),
    };
    Ok(TypeLayout { size, alignment })
}

fn round_up_to(alignment: u32, value: u32) -> Option<u32> {
    debug_assert!(alignment.is_power_of_two());
    let mask = alignment.checked_sub(1)?;
    value.checked_add(mask).map(|sum| sum & !mask)
}

/// Computes one type's layout with the supplied class rules.
pub fn type_layout(
    module: &Module,
    ty: TypeId,
    class: LayoutClass,
) -> Result<TypeLayout, LayoutError> {
    LayoutEngine::new(module, class).type_layout(ty)
}

/// Computes one structure's layout with the supplied class rules.
pub fn struct_layout(
    module: &Module,
    ty: TypeId,
    class: LayoutClass,
) -> Result<StructLayout, LayoutError> {
    LayoutEngine::new(module, class).struct_layout(ty)
}

/// Computes one array's stride/layout with the supplied class rules.
pub fn array_layout(
    module: &Module,
    ty: TypeId,
    class: LayoutClass,
) -> Result<ArrayLayout, LayoutError> {
    LayoutEngine::new(module, class).array_layout(ty)
}

/// Computes one matrix's column layout with the supplied class rules.
pub fn matrix_layout(
    module: &Module,
    ty: TypeId,
    class: LayoutClass,
) -> Result<MatrixLayout, LayoutError> {
    LayoutEngine::new(module, class).matrix_layout(ty)
}

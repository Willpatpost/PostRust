//! The uniform-validity duty (the recorded E6-1/E6-2 deferral).
//!
//! WGSL's layout table is address-space independent, but Vulkan's
//! uniform-buffer rules are a separate, stricter validation layer:
//! uniform arrays carry a 16-byte minimum stride alignment, every
//! member offset must satisfy its type's uniform alignment, and a
//! struct member must be followed by at least `roundUp(16, SizeOf)`
//! bytes before the next member. These are exactly naga 29.0.4's
//! `valid::type` `uniform_layout` rules. The emitter must refuse a
//! module whose `var<uniform>` global would violate them, with the
//! source location and the rule — the toolchain must never emit a
//! Vulkan-invalid uniform layout.
//!
//! The two differential-battery shapes this closes are recorded at
//! `wgslc_oracle.rs` (the former `951-963` comment): the nested small
//! struct (`MemberOffsetAfterStruct [12 < 20]`) and the `array<f32, 4>`
//! member (`ArrayStride [4 vs Alignment(16)]`).

use crate::error::{CompileError, Span};
use crate::ir::{AddressSpace, Module, ScalarType, Type, TypeId, VectorSize};
use crate::layout::{LayoutClass, LayoutEngine};

const MIN_UNIFORM_ALIGNMENT: u32 = 16;

/// A uniform-layout violation, before it is attached to a source
/// location. The rule names are the emitter's stable contract.
#[derive(Clone, Debug)]
enum Violation {
    ArrayStride {
        path: String,
        stride: u32,
        required: u32,
    },
    MemberOffset {
        path: String,
        member: usize,
        offset: u32,
        alignment: u32,
    },
    MemberOffsetAfterStruct {
        path: String,
        member: usize,
        offset: u32,
        expected: u32,
    },
    RuntimeArray {
        path: String,
    },
    NonHostShareable {
        path: String,
    },
    Unsupported {
        path: String,
    },
}

impl Violation {
    fn rule(&self) -> &'static str {
        match self {
            Self::ArrayStride { .. } => "uniform/array-stride",
            Self::MemberOffset { .. } => "uniform/member-offset",
            Self::MemberOffsetAfterStruct { .. } => "uniform/member-offset-after-struct",
            Self::RuntimeArray { .. } => "uniform/runtime-array",
            Self::NonHostShareable { .. } => "uniform/non-host-shareable",
            Self::Unsupported { .. } => "uniform/unsupported-type",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::ArrayStride {
                path,
                stride,
                required,
            } => format!(
                "uniform layout requires `{path}`'s array stride {stride} to be a multiple of \
                 {required} (the uniform minimum alignment is 16)"
            ),
            Self::MemberOffset {
                path,
                member,
                offset,
                alignment,
            } => format!(
                "uniform layout requires member {member} of `{path}` at offset {offset} to be \
                 aligned to {alignment}"
            ),
            Self::MemberOffsetAfterStruct {
                path,
                member,
                offset,
                expected,
            } => format!(
                "uniform layout requires member {member} of `{path}` at offset {offset} to be at \
                 least {expected} (the previous struct member's roundUp(16, size) boundary)"
            ),
            Self::RuntimeArray { path } => {
                format!("`{path}` is runtime-sized and cannot live in a uniform buffer")
            }
            Self::NonHostShareable { path } => {
                format!("`{path}` has a type that is not host-shareable in a uniform buffer")
            }
            Self::Unsupported { path } => {
                format!("`{path}` has a type that cannot appear in a uniform buffer")
            }
        }
    }
}

struct Validator<'a> {
    module: &'a Module,
    engine: LayoutEngine<'a>,
    file: &'a str,
    source: &'a str,
    span: Span,
}

impl<'a> Validator<'a> {
    fn new(module: &'a Module, source: &'a str, span: Span) -> Self {
        Self {
            module,
            engine: LayoutEngine::new(module, LayoutClass::Storage),
            file: &module.file,
            source,
            span,
        }
    }

    fn error(&self, violation: Violation) -> CompileError {
        CompileError::at(
            self.file,
            self.source,
            self.span,
            violation.rule(),
            violation.message(),
        )
    }

    /// Returns the type's uniform alignment, or the first rule it
    /// violates. The recursion mirrors naga's `uniform_layout`.
    fn uniform_alignment(&mut self, ty: TypeId, path: &str) -> Result<u32, Violation> {
        match self.module.types.get(ty as usize) {
            None => Err(Violation::Unsupported {
                path: path.to_string(),
            }),
            Some(Type::Bool) => Err(Violation::NonHostShareable {
                path: path.to_string(),
            }),
            Some(Type::I32 | Type::U32 | Type::F32) => Ok(4),
            Some(Type::Void) => Err(Violation::Unsupported {
                path: path.to_string(),
            }),
            Some(Type::Vector { size, scalar }) => {
                let components = match size {
                    VectorSize::Two => 2,
                    VectorSize::Three | VectorSize::Four => 4,
                };
                let width = match scalar {
                    ScalarType::Bool => {
                        return Err(Violation::NonHostShareable {
                            path: path.to_string(),
                        });
                    }
                    ScalarType::I32 | ScalarType::U32 | ScalarType::F32 => 4,
                };
                Ok(components * width)
            }
            Some(Type::Matrix { rows, scalar, .. }) => {
                if *scalar != ScalarType::F32 {
                    return Err(Violation::Unsupported {
                        path: path.to_string(),
                    });
                }
                let rows = match rows {
                    VectorSize::Two => 2,
                    VectorSize::Three | VectorSize::Four => 4,
                };
                Ok(rows * 4)
            }
            Some(Type::Array { element, .. }) => {
                let element_uniform = self.uniform_alignment(*element, path)?;
                let element_general = self
                    .engine
                    .type_layout(*element)
                    .map_err(|_| Violation::Unsupported {
                        path: path.to_string(),
                    })?
                    .alignment;
                let required = element_uniform
                    .max(element_general)
                    .max(MIN_UNIFORM_ALIGNMENT);
                let stride = self
                    .engine
                    .array_layout(ty)
                    .map_err(|_| Violation::Unsupported {
                        path: path.to_string(),
                    })?
                    .stride;
                if stride % required != 0 {
                    return Err(Violation::ArrayStride {
                        path: path.to_string(),
                        stride,
                        required,
                    });
                }
                Ok(required)
            }
            Some(Type::RuntimeArray { .. }) => Err(Violation::RuntimeArray {
                path: path.to_string(),
            }),
            Some(Type::Struct(_)) => self.uniform_struct_alignment(ty, path),
            Some(Type::Texture2D { .. })
            | Some(Type::TextureDepth2D)
            | Some(Type::Sampler)
            | Some(Type::SamplerComparison) => Err(Violation::Unsupported {
                path: path.to_string(),
            }),
        }
    }

    fn uniform_struct_alignment(&mut self, ty: TypeId, path: &str) -> Result<u32, Violation> {
        let layout = self
            .engine
            .struct_layout(ty)
            .map_err(|_| Violation::Unsupported {
                path: path.to_string(),
            })?;
        let struct_ty = match self.module.ty(ty) {
            Type::Struct(struct_ty) => struct_ty.clone(),
            _ => {
                return Err(Violation::Unsupported {
                    path: path.to_string(),
                });
            }
        };
        let mut uniform_alignment = MIN_UNIFORM_ALIGNMENT;
        let mut first_error: Option<Violation> = None;
        let mut last_after_struct: Option<Violation> = None;
        let mut previous_struct: Option<(u32, u32)> = None;

        for (index, (member, member_layout)) in struct_ty
            .members
            .iter()
            .zip(layout.members.iter())
            .enumerate()
        {
            let member_path = format!("{path}.{}", member.name);
            let member_alignment = match self.uniform_alignment(member.ty, &member_path) {
                Ok(alignment) => Some(alignment),
                Err(violation) => {
                    if first_error.is_none() {
                        first_error = Some(violation);
                    }
                    None
                }
            };
            if let Some(alignment) = member_alignment {
                uniform_alignment = uniform_alignment.max(alignment);
                if member_layout.offset % alignment != 0 && first_error.is_none() {
                    first_error = Some(Violation::MemberOffset {
                        path: path.to_string(),
                        member: index,
                        offset: member_layout.offset,
                        alignment,
                    });
                }
            }

            // naga's rule: if the previous member is a struct S, the
            // next member must start at least roundUp(16, SizeOf(S))
            // bytes after it. This check overwrites an earlier
            // member-offset error, matching naga's final verdict.
            if let Some((previous_offset, previous_size)) = previous_struct {
                let minimum = round_up_16(previous_size);
                let distance = member_layout.offset.saturating_sub(previous_offset);
                if distance < minimum {
                    last_after_struct = Some(Violation::MemberOffsetAfterStruct {
                        path: path.to_string(),
                        member: index,
                        offset: member_layout.offset,
                        expected: previous_offset + minimum,
                    });
                }
            }

            previous_struct = match self.module.types.get(member.ty as usize) {
                Some(Type::Struct(_)) => Some((member_layout.offset, member_layout.size)),
                _ => None,
            };
        }

        if let Some(violation) = last_after_struct {
            return Err(violation);
        }
        if let Some(violation) = first_error {
            return Err(violation);
        }
        Ok(uniform_alignment)
    }
}

fn round_up_16(value: u32) -> u32 {
    (value + 15) & !15
}

/// Validates every `var<uniform>` global in source order. The first
/// violation is returned, attached to its global's source span.
pub(super) fn validate_uniform_globals(module: &Module, source: &str) -> Result<(), CompileError> {
    for global in &module.globals {
        if global.address_space != AddressSpace::Uniform {
            continue;
        }
        let mut validator = Validator::new(module, source, global.span);
        if let Err(violation) = validator.uniform_alignment(global.ty, &global.name) {
            return Err(validator.error(violation));
        }
    }
    Ok(())
}

//! The byte-boundary Pod module — depelim E-2's in-tree replacement
//! for the `bytemuck` registry dependency (owner brief §6, ruling
//! DE-1: hand-written `unsafe impl`s, the traits + helpers living
//! HERE at the SkinnedVertex byte boundary, never a proc-macro,
//! never a new dependency of any kind). This crate keeps its
//! workspace lint inheritance (`unsafe_code = "deny"` + clippy
//! `undocumented_unsafe_blocks = "warn"`); THIS MODULE is the one
//! scoped exception — the same precedent shape as the test-support
//! allocator seam in `asset.rs` (a module-scoped allow under a
//! naming comment; nothing else in the crate is uncovered). The
//! unsafe here is exactly: two `unsafe trait` declarations, the
//! `unsafe impl`s that certify types against them, and the two
//! pointer reinterpretations the helpers perform — every `unsafe`
//! block carries its SAFETY comment.
//!
//! The traits transcribe bytemuck 1.25.2's SEMANTIC contract (the
//! lock's exact version; the safety obligations are documented at
//! each trait definition, and the `unsafe trait` shape is
//! bytemuck's, so every impl is unsafe by construction). NOT
//! carried: bytemuck's convenience surface this tree never calls
//! (`zeroed()`, the `_mut` forms, `from_bytes`, `cast_ref`,
//! `try_*`, `NoUninit`/`AnyBitPattern`, the alignment helpers) —
//! the consumed surface is `Pod`, `Zeroable`, `cast_slice`,
//! `bytes_of` and nothing else (the lightweight-source law: a
//! second real consumer earns the abstraction).

#![allow(unsafe_code)]

use crate::SkinnedVertex;
use core::mem::{align_of, offset_of, size_of, size_of_val};

/// Marker trait for types that can be safely created from an
/// all-zero byte pattern — bytemuck's `Zeroable` contract,
/// transcribed.
///
/// # Safety
///
/// Implementing this trait asserts that the type:
/// - is inhabited (no `Infallible`-like empty types), and
/// - allows an all-zeroes bit pattern as a valid value (no
///   `NonNull<T>`-like types whose zero bits are invalid).
///
/// (bytemuck also provides a `zeroed()` convenience method on this
/// trait; no caller exists in this tree, so it is not carried.)
pub unsafe trait Zeroable: Sized {}

/// Marker trait for "plain old data" — bytemuck's `Pod` contract,
/// transcribed. The point of the trait is that once a type is
/// marked Pod you can reinterpret its bytes freely; it is a
/// relatively strong claim, not to be added casually.
///
/// # Safety
///
/// Implementing this trait asserts that the type:
/// - is inhabited,
/// - allows ANY bit pattern as a valid value (no `bool`/`char`,
///   whose illegal bit patterns would make reinterpreted bytes
///   unsound to read back),
/// - contains no uninit or padding bytes, in the middle or on the
///   end,
/// - has all fields also `Pod`,
/// - is `repr(C)` or `repr(transparent)` (with `packed`/`align`
///   modifiers only if every other rule still holds),
/// - contains no pointers, `Cell`, `UnsafeCell`, atomics, or any
///   other interior mutability — a shared reference to the type
///   must permit reads, and only reads.
pub unsafe trait Pod: Zeroable + Copy + 'static {}

// ---------------------------------------------------------------------------
// The primitive and array impls the tree's cast sites consume (the
// measured consumed set, nothing speculative): u8 is the target of
// every cast_slice call and the return of bytes_of; u16/u32 are the
// index-stream element types; [f32; 4] and [[f32; 4]; 4] are the
// push-constant matrix types.
// ---------------------------------------------------------------------------

// SAFETY: u8 is inhabited and every byte value is a valid u8; the
// all-zero byte is valid. A single-language-primitive type has no
// fields and no padding by definition.
unsafe impl Zeroable for u8 {}
// SAFETY: every bit pattern is a valid u8; no padding; no interior
// mutability; Copy + 'static hold.
unsafe impl Pod for u8 {}

// SAFETY: u16 is inhabited and every 16-bit pattern is a valid u16;
// all-zero is the value 0.
unsafe impl Zeroable for u16 {}
// SAFETY: any bit pattern valid; dense 2-byte primitive; Copy +
// 'static hold.
unsafe impl Pod for u16 {}

// SAFETY: u32 is inhabited and every 32-bit pattern is a valid u32;
// all-zero is the value 0.
unsafe impl Zeroable for u32 {}
// SAFETY: any bit pattern valid; dense 4-byte primitive; Copy +
// 'static hold.
unsafe impl Pod for u32 {}

// SAFETY: i32 is inhabited and every 32-bit pattern is a valid i32
// (two's-complement, every bit pattern some value); all-zero is 0.
unsafe impl Zeroable for i32 {}
// SAFETY: any bit pattern valid; dense 4-byte primitive; Copy +
// 'static hold. (Consumed by the renderer's upload-layer policy
// tests, whose integer-literal stand-in vertices infer i32 — the
// same primitive surface bytemuck carries.)
unsafe impl Pod for i32 {}

// SAFETY: [f32; 4] is inhabited; all-zero bits are four 0.0s, valid.
unsafe impl Zeroable for [f32; 4] {}
const _: () = assert!(size_of::<[f32; 4]>() == 16 && align_of::<[f32; 4]>() == 4);
// SAFETY: four consecutive f32s — arrays are densely packed (no
// padding by construction), and every f32 bit pattern is a valid
// IEEE-754 value (signaling/quiet NaN payloads included), so every
// byte pattern of the array is valid. 16 bytes, align 4, pinned by
// the assert above.
unsafe impl Pod for [f32; 4] {}

// SAFETY: [[f32; 4]; 4] is inhabited; all-zero bits are valid
// ([f32; 4] is Zeroable, and the array of four is densely packed).
unsafe impl Zeroable for [[f32; 4]; 4] {}
const _: () = assert!(size_of::<[[f32; 4]; 4]>() == 64 && align_of::<[[f32; 4]; 4]>() == 4);
// SAFETY: four consecutive [f32; 4] fields — all fields Pod (the
// element impl above), dense (no padding), every bit pattern valid
// through the element argument. 64 bytes, align 4, pinned by the
// assert above.
unsafe impl Pod for [[f32; 4]; 4] {}

// ---------------------------------------------------------------------------
// This crate's own byte-boundary type. SkinnedVertex is defined in
// lib.rs (the skinning core's parameter type); its Pod impls live
// HERE so the crate's entire unsafe surface stays inside this one
// module (the DE-1 "exactly this module" scope).
// ---------------------------------------------------------------------------

// SAFETY: an all-zero SkinnedVertex is valid — every field is f32
// or u32, and all-zero bits are 0.0 / index 0, well-formed values
// (the same argument each primitive impl above carries).
unsafe impl Zeroable for SkinnedVertex {}
const _: () = assert!(size_of::<SkinnedVertex>() == 64 && align_of::<SkinnedVertex>() == 4);
const _: () = assert!(offset_of!(SkinnedVertex, pos) == 0);
const _: () = assert!(offset_of!(SkinnedVertex, normal) == 12);
const _: () = assert!(offset_of!(SkinnedVertex, uv) == 24);
const _: () = assert!(offset_of!(SkinnedVertex, joints) == 32);
const _: () = assert!(offset_of!(SkinnedVertex, weights) == 48);
// SAFETY: SkinnedVertex is #[repr(C)] (no invalid repr); all five
// fields are arrays of f32/u32 — Pod primitives in dense arrays
// (all-fields-Pod); and the layout is pinned dense by the asserts
// above: 64 bytes total with every field at a 4-lane offset, so
// there is no padding in the middle or on the end. Every bit
// pattern is a valid instance (the joint-index palette bound is a
// SKINNING-rule check at the wrappers, never a memory-safety
// invariant — see `skin_vertex`'s refusal).
unsafe impl Pod for SkinnedVertex {}

// ---------------------------------------------------------------------------
// The helpers — bytemuck 1.25.2's byte semantics exactly: the output
// BYTES are the law (same address, same total byte length, zero
// copying), with the same panic conditions in the same order.
// ---------------------------------------------------------------------------

/// Cast `&[A]` into `&[B]` (bytemuck's `cast_slice` semantics).
///
/// Reinterprets the slice's bytes in place: the output starts at the
/// same address and spans the same total byte length
/// (`input.len() * size_of::<A>() == output.len() * size_of::<B>()`),
/// with the element count adjusted for the element-size change. No
/// bytes are copied or rewritten.
///
/// ## Panics
///
/// - if `B` has a greater alignment requirement than `A` and the
///   input slice's address is not aligned to it (this applies even
///   to an empty slice), or
/// - if the input's byte length is not a whole number of `B`
///   elements ("slop" — e.g. three `u16` values cannot become
///   `u32` values; likewise a non-empty slice cannot become a
///   zero-sized element type).
pub fn cast_slice<A: Pod, B: Pod>(a: &[A]) -> &[B] {
    let input_bytes = size_of_val(a);
    // bytemuck's order: the alignment rule first, then the size
    // cases (same-size fast path, then the slop rule).
    if align_of::<B>() > align_of::<A>() && !(a.as_ptr() as usize).is_multiple_of(align_of::<B>()) {
        panic!("cast_slice: target alignment greater and input not aligned");
    }
    let new_len = if size_of::<B>() == size_of::<A>() {
        a.len()
    } else if (size_of::<B>() != 0 && input_bytes.is_multiple_of(size_of::<B>()))
        || (size_of::<B>() == 0 && input_bytes == 0)
    {
        if size_of::<B>() != 0 {
            input_bytes / size_of::<B>()
        } else {
            0
        }
    } else {
        panic!("cast_slice: output slice would have slop");
    };
    // SAFETY: the Pod bounds certify that any bit pattern of the
    // input bytes is a valid `B` value and that neither type
    // carries padding, so reinterpreting the same address range as
    // `B` elements is sound to read through a shared reference;
    // `new_len` preserves the exact byte span (the alignment and
    // slop rules above were checked first, bytemuck's order); the
    // returned slice borrows `a`'s lifetime, so no ownership or
    // lifetime escape occurs. No bytes are written.
    unsafe { core::slice::from_raw_parts(a.as_ptr() as *const B, new_len) }
}

/// Re-interprets `&T` as `&[u8]` (bytemuck's `bytes_of` semantics).
///
/// The output is the value's exact in-memory byte image: the same
/// address, `size_of::<T>()` bytes, zero copying. `u8`'s alignment
/// (1) never exceeds `T`'s and its size divides every byte length,
/// so this cast is unconditional for every `Pod` type.
pub fn bytes_of<T: Pod>(t: &T) -> &[u8] {
    // SAFETY: `u8` has no alignment requirement and Pod certifies
    // the type's bytes are fully initialized (no padding) and safe
    // to read through a shared reference; the length is exactly
    // `size_of::<T>()`, preserving the byte span; the returned
    // slice borrows `t`'s lifetime. No bytes are written.
    unsafe { core::slice::from_raw_parts(t as *const T as *const u8, size_of::<T>()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The E-2 byte-identity witness for `bytes_of`: the exact
    /// 64-byte `#[repr(C)]` image of one hand-built SkinnedVertex,
    /// authored lane by lane with the repo's little-endian
    /// `to_le_bytes` discipline (the pack_pose_bytes convention).
    /// The lanes are chosen to cover every byte class: a NaN
    /// payload, -0.0, a subnormal, and u32::MAX joint ids — any
    /// field-order, padding, or helper drift moves a byte and this
    /// witness goes RED (the doctor-the-cast oracle; depelim E-2).
    #[test]
    fn bytes_of_is_the_repr_c_byte_image() {
        let v = SkinnedVertex {
            pos: [f32::from_bits(0x7FC0_0001), -0.0, 1.5],
            normal: [0.0, -1.0, f32::from_bits(0x0000_0001)],
            uv: [0.25, -2.75],
            joints: [u32::MAX, 0, 7, 0xDEAD_BEEF],
            weights: [f32::from_bits(0x7F80_0007), 0.5, 0.0, 1.0],
        };
        // The authored image: field order pos, normal, uv, joints,
        // weights — each lane's little-endian bytes, densely packed.
        fn put_le32(expected: &mut [u8; 64], at: &mut usize, bytes: [u8; 4]) {
            expected[*at..*at + 4].copy_from_slice(&bytes);
            *at += 4;
        }
        let mut expected = [0u8; 64];
        let mut o = 0usize;
        for f in v.pos {
            put_le32(&mut expected, &mut o, f.to_le_bytes());
        }
        for f in v.normal {
            put_le32(&mut expected, &mut o, f.to_le_bytes());
        }
        for f in v.uv {
            put_le32(&mut expected, &mut o, f.to_le_bytes());
        }
        for j in v.joints {
            put_le32(&mut expected, &mut o, j.to_le_bytes());
        }
        for w in v.weights {
            put_le32(&mut expected, &mut o, w.to_le_bytes());
        }
        assert_eq!(o, 64, "the authored image is exactly the 64 pinned bytes");
        let bytes = bytes_of(&v);
        assert_eq!(
            bytes,
            expected.as_slice(),
            "bytes_of must be the exact repr(C) little-endian byte image"
        );
    }

    /// The E-2 byte-identity witness for `cast_slice`: the output
    /// bytes are the concatenation of the elements' own images (the
    /// same address, the same total byte length — length-in-bytes
    /// is the law), over the two element shapes the renderer's cast
    /// sites consume: SkinnedVertex (the VBO uploads) and the
    /// u16/u32 index streams (IndexStream::bytes). The u16/u32
    /// expectations are the little-endian images, the same
    /// byte-order every pinned digest in the repo assumes.
    #[test]
    fn cast_slice_preserves_bytes_and_length() {
        let a = SkinnedVertex {
            pos: [1.0, 2.0, 3.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
            joints: [3, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let b = SkinnedVertex {
            pos: [-1.0, -2.0, -3.0],
            normal: [0.0, -1.0, 0.0],
            uv: [-0.5, -0.5],
            joints: [11, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        };
        let pair = [a, b];
        let two = cast_slice::<SkinnedVertex, u8>(&pair);
        assert_eq!(two.len(), 128, "length in BYTES preserved (2 x 64)");
        assert_eq!(&two[..64], bytes_of(&a), "element 0's bytes land first");
        assert_eq!(
            &two[64..],
            bytes_of(&b),
            "element 1's bytes follow contiguously"
        );

        let u16s: [u16; 3] = [0x0102, 0x0304, 0x0F10];
        let expected_u16: Vec<u8> = u16s.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert_eq!(
            cast_slice::<u16, u8>(&u16s),
            expected_u16.as_slice(),
            "the u16 index stream's bytes (2 per element)"
        );
        assert_eq!(cast_slice::<u16, u8>(&u16s).len(), 6);

        let u32s: [u32; 2] = [0x1122_3344, 0xAABB_CCDD];
        let expected_u32: Vec<u8> = u32s.iter().flat_map(|x| x.to_le_bytes()).collect();
        assert_eq!(
            cast_slice::<u32, u8>(&u32s),
            expected_u32.as_slice(),
            "the u32 index stream's bytes (4 per element)"
        );
        assert_eq!(cast_slice::<u32, u8>(&u32s).len(), 8);

        let empty: [SkinnedVertex; 0] = [];
        assert!(
            cast_slice::<SkinnedVertex, u8>(&empty).is_empty(),
            "an empty input is zero bytes, not slop"
        );
    }
}

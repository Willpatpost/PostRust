#!/usr/bin/env bash
# gen-font-basic-legacy.sh — the dev-time capture tool for the
# embedded BASIC_LEGACY font table (depelim E-1, 2026-12-06; owner
# brief OWNER-BRIEF-2026-12-05-DEPELIM.md §5 — the campaign's first
# registry-dependency elimination).
#
# WHAT THIS DOES: scaffolds a THROWAWAY cargo project OUTSIDE the
# workspace (default /tmp/opencode/e1-fontgen; override with
# E1_FONTGEN_DIR), pinned to `font8x8 = "=0.3.1"` — the exact version
# the tree's Cargo.lock resolved at capture — runs it once against
# the crate's `legacy::BASIC_LEGACY`, and emits the Rust source for
# the committed generated const in
# crates/engine-renderer/src/font_basic_legacy.rs, plus the raw
# 1024-byte capture (so the shell can pin the capture's sha256 into
# the provenance header; the FNV-1a witness digest and the set-bit
# census are computed in the program itself).
#
# font8x8 is a dependency of NO workspace member — dev-time only,
# outside the workspace, never committed as a Cargo project (the
# brief's law; the committed generated data + this script are the
# product, the scratch project is not). The scratch project needs
# registry access or a warm cargo cache for font8x8 0.3.1 and nothing
# else.
#
# DETERMINISM: the emitted source is a pure function of the crate
# data — no timestamps, no paths, no environment — so re-running
# reproduces the file byte-identically. Default mode VERIFIES the
# committed file (regenerate to the scratch dir, cmp, exit 1 on
# drift); `--write` overwrites the committed file (the original
# generation action, or an owner-ruled re-capture against a new pin).
#
# bash + cargo + sed + sha256sum + cmp only; no bash-4 constructs
# (the macOS bash 3.2 discipline, dep-census.sh's precedent).
set -eu
cd "$(dirname "$0")/.."

committed="crates/engine-renderer/src/font_basic_legacy.rs"
scratch="${E1_FONTGEN_DIR:-/tmp/opencode/e1-fontgen}"

write=false
if [ "${1:-}" = "--write" ]; then
  write=true
fi

if [ ! -f "$committed" ]; then
  if $write; then
    echo "gen-font-basic-legacy: $committed is missing — generating it fresh"
  else
    echo "gen-font-basic-legacy: $committed is missing (first run? pass --write)" >&2
    exit 1
  fi
fi

# --- the throwaway capture project (never inside the workspace) ---
rm -rf "$scratch"
mkdir -p "$scratch/src"
cat > "$scratch/Cargo.toml" <<'EOF'
# THROWAWAY dev-time capture project (depelim E-1) — lives OUTSIDE
# the PostRust workspace and is never committed. The exact pin is the
# Cargo.lock-resolved version at capture: 0.3.1.
[package]
name = "e1-fontgen"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
font8x8 = "=0.3.1"
EOF
cat > "$scratch/src/main.rs" <<'EOF'
// e1-fontgen — the depelim E-1 capture program (THROWAWAY: dev-time
// only, scaffolded outside the PostRust workspace by
// scripts/gen-font-basic-legacy.sh, never committed). Emits the Rust
// source for the embedded BASIC_LEGACY const table from font8x8
// =0.3.1's own data, plus the raw 1024-byte capture the shell pins
// with sha256sum. Deterministic: a pure function of the crate data.
use std::fmt::Write as _;

fn main() {
    let table = font8x8::legacy::BASIC_LEGACY;
    assert_eq!(table.len(), 128, "the 0.3.1 basic legacy set is 128 glyphs");
    for glyph in &table {
        assert_eq!(glyph.len(), 8);
    }
    // The flattened 1024-byte capture (glyph-major, row-minor — the
    // same fold the committed digest witness performs).
    let mut flat = Vec::with_capacity(1024);
    for glyph in &table {
        flat.extend_from_slice(glyph);
    }
    // FNV-1a 64 over the flattened bytes — the same algorithm and
    // constants as engine-core's Fingerprinter. The committed test
    // computes this with Fingerprinter and pins the literal below;
    // the two implementations agreeing on the pinned value is a
    // cross-check of the capture.
    let mut fnv: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in &flat {
        fnv ^= u64::from(*byte);
        fnv = fnv.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let set_bits: u32 = table
        .iter()
        .map(|glyph| glyph.iter().map(|row| row.count_ones()).sum::<u32>())
        .sum();

    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"//! The embedded 8x8 `BASIC_LEGACY` font table — the debug overlay's
//! glyph source, committed as generated constant data at depelim E-1
//! (2026-12-06): the first registry dependency the elimination
//! campaign removes from the engine (`docs/depelim-campaign.md`,
//! owner brief §5). The atlas builder (`glyph_atlas`) and the legacy
//! per-pixel rasterizer (`overlay`) both consume this table; bit 0 of
//! each row byte is the LEFTMOST pixel (the font8x8 legacy
//! convention).
//!
//! PROVENANCE — the capture of record, every field measured at
//! generation time by `scripts/gen-font-basic-legacy.sh`:
//! - Source: the `font8x8` crate, version 0.3.1 — the exact version
//!   this tree's `Cargo.lock` resolved at capture, fetched from the
//!   crates.io registry (package checksum
//!   `875488b8711a968268c7cf5d139578713097ca4635a76044e8fe8eedf831d07e`).
//! - Data: `font8x8::legacy::BASIC_LEGACY` — the 128 basic-Latin
//!   glyphs (U+0000-U+007F), 8 row bytes each, 1024 bytes total. The
//!   font DATA is public domain (the crate README's own chain: Marcel
//!   Sondaar's `font8_8.asm` and IBM's public-domain VGA fonts, via
//!   Daniel Hepper's public-domain `font8x8` C header); the crate's
//!   Rust packaging carries its MIT license.
//! - Capture digest (sha256 over the 1024 flattened bytes):
//!   `@SHA256@`.
//! - Witness digest (FNV-1a 64 — the repo's own fingerprint tooling,
//!   the value the capture test below enforces): `0x{:016x}`;
//!   set-bit census `{}`.
//! - Regeneration/verification: `bash scripts/gen-font-basic-legacy.sh`
//!   re-runs the capture against `font8x8 = "=0.3.1"` (a throwaway
//!   cargo project OUTSIDE the workspace — `font8x8` is a dependency
//!   of no workspace member, the campaign's dependency-free law) and
//!   verifies this file byte-identically.
//!
//! DETERMINISM CONTRACT: compile-time constant data, identical on
//! every platform and every build; the text surfaces are pure
//! functions of these bytes, pinned by the glyph-atlas layout
//! witness, the overlay known-glyph and placement witnesses, and the
//! capture digest test below.

/// The 128-glyph basic-Latin 8x8 bitmap font, captured from font8x8
/// 0.3.1: `BASIC_LEGACY[code point][row]`, one byte per row, bit 0
/// the leftmost pixel.
pub(crate) const BASIC_LEGACY: [[u8; 8]; 128] = ["#,
        fnv,
        set_bits
    );
    for (code, glyph) in table.iter().enumerate() {
        let mut row = String::new();
        row.push_str("    [");
        for (i, byte) in glyph.iter().enumerate() {
            if i > 0 {
                row.push_str(", ");
            }
            let _ = write!(row, "0x{byte:02X}");
        }
        row.push(']');
        if (0x20..0x7F).contains(&code) {
            let _ = write!(row, ", // 0x{code:02X} '{}'", char::from_u32(code as u32).unwrap());
        } else {
            let _ = write!(row, ", // 0x{code:02X}");
        }
        let _ = writeln!(out, "{row}");
    }
    let _ = write!(
        out,
        r#"];

#[cfg(test)]
mod tests {{
    use super::BASIC_LEGACY;
    use engine_core::Fingerprinter;

    /// THE CAPTURE WITNESS (depelim E-1): the embedded table is
    /// byte-identical to the font8x8 0.3.1 crate capture — the
    /// FNV-1a 64 fingerprint over the 1024 bytes (glyph-major,
    /// row-minor, the same fold the generator performs) equals the
    /// digest measured at generation time. Any single-byte drift in
    /// the embedded data moves this fingerprint: an investigation,
    /// never a silent repin.
    #[test]
    fn embedded_table_matches_the_crate_capture_digest() {{
        let mut fp = Fingerprinter::new();
        for glyph in &BASIC_LEGACY {{
            fp.write_bytes(glyph);
        }}
        assert_eq!(
            fp.finish(),
            0x{:016x},
            "the embedded BASIC_LEGACY table drifted from the font8x8 0.3.1 \
             capture (regenerate with scripts/gen-font-basic-legacy.sh and \
             investigate the difference — never a silent repin)"
        );
    }}

    /// The set-bit census: `{}` lit font pixels across the 128
    /// glyphs — the human-diagnosable aggregate of the same capture
    /// (the glyph-atlas bitmap carries exactly these texels; the
    /// overlay's 'A' witness pins 28 of them on one glyph).
    #[test]
    fn set_bit_census_matches_the_crate_capture() {{
        let set_bits: u32 = BASIC_LEGACY
            .iter()
            .map(|glyph| glyph.iter().map(|row| row.count_ones()).sum::<u32>())
            .sum();
        assert_eq!(
            set_bits, {},
            "the embedded table's set-bit census drifted from the capture"
        );
    }}
}}
"#,
        fnv,
        set_bits,
        set_bits
    );
    std::fs::write("font_basic_legacy.rs", out).unwrap();
    std::fs::write("basic_legacy.bin", &flat).unwrap();
    eprintln!(
        "captured 1024 bytes from font8x8 0.3.1; fnv=0x{fnv:016x}; set_bits={set_bits}"
    );
}
EOF

(cd "$scratch" && cargo run -q --release)

sha=$(sha256sum "$scratch/basic_legacy.bin" | awk '{print $1}')
sed "s/@SHA256@/$sha/" "$scratch/font_basic_legacy.rs" > "$scratch/final.rs"

if $write; then
  cp "$scratch/final.rs" "$committed"
  echo "gen-font-basic-legacy: wrote $committed (capture sha256 $sha)"
  exit 0
fi
if cmp -s "$scratch/final.rs" "$committed"; then
  echo "gen-font-basic-legacy: the committed table matches the font8x8 =0.3.1 capture (sha256 $sha)"
  exit 0
fi
echo "gen-font-basic-legacy: DRIFT — the committed table differs from the font8x8 =0.3.1 capture:" >&2
diff "$committed" "$scratch/final.rs" | head -30 >&2
exit 1

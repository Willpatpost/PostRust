# Editor bitmap type study

Compare PostRust's current embedded Basic Legacy face with a newly drawn
8×8 candidate. Both columns use the same strings, colors, 9-pixel advance
at 1×, and nearest-neighbor sampling. Open the PNG at 100% zoom to judge
the physical 1×, 2×, and 3× specimens.

![Basic Legacy and original PostRust bitmap glyphs shown side by side](comparison.png)

The candidate uses open counters, simple terminals, a consistent baseline,
and one-pixel stems. Look for the rounded **O** and slashed **0**, the
distinct caps and feet of **I**, **l**, and **1**, and the open transitions in
**S**, **5**, **B**, and **8**. The thinner strokes give text more separation
at 2× and 3×. The heavier legacy strokes remain more prominent at 1×.
Compare the faces at real display sizes before assigning either to a
dense role.

[`postrust-8x8.txt`](postrust-8x8.txt) covers U+0020–U+007E. Each line
lists a hex code point followed by eight top-to-bottom pixel rows.
The renderer centers that pattern in an 8×8 cell. The escaped accented
path shows the editor's ASCII display fallback. The specimen's coverage
is printable ASCII.

## Regenerate the specimen

From this directory, run the standard-library generator. It reads the
legacy column directly from the embedded Rust table and verifies the
recorded digest before drawing. [Legacy table](../../crates/engine-renderer/src/font_basic_legacy.rs)

```text
python render_comparison.py comparison.png
```

With Python 3.14.10 on Windows and legacy source tree
`3e402cd532692ff0ee4476292224bca2d1e2988c`, the command exited 0.
Regeneration into a temporary file gave identical PNG bytes. Compare the
RGB digest when using a Python build with a different zlib encoder.

| Output | SHA-256 |
| --- | --- |
| RGB pixels | `6ffe7c01c8fdf4f1658ca9a80232be1f7f5128cc8678d137aee38e744e1631bf` |
| PNG | `b70a7f15aa235e26e0583ef191cb2128c9848684d01cf2455692cfff35363edb` |

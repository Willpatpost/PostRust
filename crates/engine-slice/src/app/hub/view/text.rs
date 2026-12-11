//! Text fitting in the same units as the editor's bitmap glyph quads.

use std::{borrow::Cow, path::Path};

const CELL: f32 = 8.0;
const ADVANCE: f32 = 9.0;
const LINE: f32 = 10.0;
const ELLIPSIS: &str = "...";

fn literal(ch: char) -> bool {
    ch.is_ascii_graphic() || ch == ' '
}

fn cells(ch: char) -> usize {
    if literal(ch) {
        1
    } else {
        ch.escape_unicode().len()
    }
}

fn append_display(output: &mut String, raw: &str) {
    for ch in raw.chars() {
        if literal(ch) {
            output.push(ch);
        } else {
            output.extend(ch.escape_unicode());
        }
    }
}

fn display(raw: &str) -> Cow<'_, str> {
    if raw.chars().all(literal) {
        return Cow::Borrowed(raw);
    }
    let mut output = String::with_capacity(raw.len());
    append_display(&mut output, raw);
    Cow::Owned(output)
}

fn glyph_limit(width: f32, scale: f32) -> usize {
    if !(width.is_finite() && scale.is_finite() && scale > 0.0 && width >= CELL * scale) {
        return 0;
    }
    ((width / scale + ADVANCE - CELL) / ADVANCE).floor() as usize
}

fn prefix(raw: &str, limit: usize) -> (&str, usize) {
    let mut available = limit;
    for (byte, ch) in raw.char_indices() {
        let cost = cells(ch);
        if cost > available {
            return (&raw[..byte], limit - available);
        }
        available -= cost;
    }
    (raw, limit - available)
}

fn suffix(raw: &str, limit: usize) -> (&str, usize) {
    let mut available = limit;
    let mut start = raw.len();
    for (byte, ch) in raw.char_indices().rev() {
        let cost = cells(ch);
        if cost > available {
            break;
        }
        start = byte;
        available -= cost;
    }
    (&raw[start..], limit - available)
}

fn abbreviated(raw: &str, limit: usize) -> Cow<'_, str> {
    if limit <= ELLIPSIS.len() {
        return Cow::Borrowed(&ELLIPSIS[..limit]);
    }
    let (head, count) = prefix(raw, limit - ELLIPSIS.len());
    let mut output = String::with_capacity(count + ELLIPSIS.len());
    append_display(&mut output, head);
    output.push_str(ELLIPSIS);
    Cow::Owned(output)
}

fn fit_cells(raw: &str, limit: usize) -> Cow<'_, str> {
    let (head, _) = prefix(raw, limit);
    if head.len() == raw.len() {
        display(raw)
    } else {
        abbreviated(raw, limit)
    }
}

/// Quad bounds for a display run. A blank line still reserves vertical space.
pub(super) fn measure(raw: &str, scale: f32) -> [f32; 2] {
    if raw.is_empty() || !(scale > 0.0 && scale.is_finite()) {
        return [0.0, 0.0];
    }
    let mut widest = 0;
    let mut lines = 0;
    for line in raw.split('\n') {
        widest = widest.max(line.chars().map(cells).sum());
        lines += 1;
    }
    let width = if widest == 0 {
        0.0
    } else {
        CELL + (widest - 1) as f32 * ADVANCE
    };
    [width * scale, (CELL + (lines - 1) as f32 * LINE) * scale]
}

/// Fit one row. Escaped display tokens are indivisible.
pub(super) fn fit_into<'a>(
    raw: &'a str,
    width: f32,
    scale: f32,
    buffer: &'a mut String,
) -> &'a str {
    let limit = glyph_limit(width, scale);
    let (head, _) = prefix(raw, limit);
    buffer.clear();
    if head.len() == raw.len() {
        if raw.chars().all(literal) {
            return raw;
        }
        append_display(buffer, raw);
    } else {
        let (part, _) = prefix(raw, limit.saturating_sub(ELLIPSIS.len()));
        append_display(buffer, part);
        buffer.push_str(&ELLIPSIS[..limit.min(ELLIPSIS.len())]);
    }
    buffer
}

#[cfg(test)]
pub(super) fn fit(raw: &str, width: f32, scale: f32) -> Cow<'_, str> {
    fit_cells(raw, glyph_limit(width, scale))
}

fn drive_root(raw: &str) -> bool {
    raw.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && matches!(raw.as_bytes().get(1..3), Some(b":/" | b":\\"))
}

fn display_path(raw: &str) -> Cow<'_, str> {
    if let Some(tail) = raw.strip_prefix(r"\\?\") {
        if drive_root(tail) {
            return Cow::Borrowed(tail);
        }
        if tail
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("UNC\\"))
        {
            return Cow::Owned(format!(r"\\{}", &tail[4..]));
        }
    }
    Cow::Borrowed(raw)
}

fn root(raw: &str) -> &str {
    if drive_root(raw) {
        &raw[..3]
    } else if let Some(tail) = raw.strip_prefix(r"\\") {
        let mut separators = tail.match_indices('\\');
        if separators.next().is_some() {
            separators.next().map_or(raw, |(byte, _)| &raw[..byte + 3])
        } else {
            ""
        }
    } else {
        raw.get(..1).filter(|start| *start == "/").unwrap_or("")
    }
}

/// A read-only path label keeps the leaf and, when it fits, the root.
pub(super) fn path_label(path: &Path, width: f32, scale: f32) -> String {
    let raw = path.to_string_lossy();
    let raw = display_path(&raw);
    let limit = glyph_limit(width, scale);
    let (whole, _) = prefix(&raw, limit);
    if whole.len() == raw.len() {
        return display(&raw).into_owned();
    }
    if limit <= ELLIPSIS.len() {
        return ELLIPSIS[..limit].to_owned();
    }

    let available = limit - ELLIPSIS.len();
    let root = root(&raw);
    let (root_fit, root_cells) = prefix(root, available / 3);
    let (root, root_cells) = if root_fit.len() == root.len() {
        (root, root_cells)
    } else {
        ("", 0)
    };
    let (tail, tail_cells) = suffix(&raw[root.len()..], available - root_cells);
    let mut output = String::with_capacity(root_cells + ELLIPSIS.len() + tail_cells);
    append_display(&mut output, root);
    output.push_str(ELLIPSIS);
    append_display(&mut output, tail);
    output
}

/// A view of the raw edit at a byte caret. Leave one scaled unit for its stroke.
pub(super) fn field_window(
    raw: &str,
    caret_byte: usize,
    width: f32,
    scale: f32,
) -> (Cow<'_, str>, f32) {
    let limit = glyph_limit(width, scale);
    if limit == 0 {
        return (Cow::Borrowed(""), 0.0);
    }
    let (before, after) = raw.split_at(raw.floor_char_boundary(caret_byte.min(raw.len())));
    let caret_limit = (((width / scale) - 1.0) / ADVANCE).floor() as usize;
    let (before_fit, before_cells) = prefix(before, caret_limit);
    let (after_fit, _) = prefix(after, limit - before_cells);
    if before_fit.len() == before.len() && after_fit.len() == after.len() {
        return (display(raw), before_cells as f32 * ADVANCE * scale);
    }

    let (left, left_cells, marker) = if before_fit.len() == before.len() {
        (before, before_cells, "")
    } else {
        let marker = &ELLIPSIS[..caret_limit.min(ELLIPSIS.len())];
        let reserve = if after.is_empty() {
            0
        } else {
            (caret_limit - marker.len()).min(4)
        };
        let (left, left_cells) = suffix(before, caret_limit - marker.len() - reserve);
        (left, left_cells, marker)
    };
    let caret_cells = marker.len() + left_cells;
    let right = fit_cells(after, limit - caret_cells);
    let mut output = String::with_capacity(caret_cells + right.len());
    output.push_str(marker);
    append_display(&mut output, left);
    output.push_str(&right);
    (Cow::Owned(output), caret_cells as f32 * ADVANCE * scale)
}

/// Wrap on word boundaries first, with an ellipsis if the visible rows run out.
pub(super) fn wrap_rows(
    raw: &str,
    width: f32,
    scale: f32,
    max_lines: usize,
    buffer: &mut String,
    mut draw: impl FnMut(usize, &str),
) {
    let limit = glyph_limit(width, scale);
    if limit == 0 || max_lines == 0 || raw.is_empty() {
        return;
    }
    let mut emit = |index, text: &str, truncate: bool| {
        buffer.clear();
        if truncate {
            let (part, _) = prefix(text, limit.saturating_sub(ELLIPSIS.len()));
            append_display(buffer, part);
            buffer.push_str(&ELLIPSIS[..limit.min(ELLIPSIS.len())]);
        } else {
            append_display(buffer, text);
        }
        draw(index, buffer);
    };
    let mut index = 0;
    let mut remaining = Some(raw);
    while let Some(rest) = remaining {
        let (mut paragraph, following) = if let Some((line, next)) = rest.split_once('\n') {
            (line.strip_suffix('\r').unwrap_or(line), Some(next))
        } else {
            (rest, None)
        };
        loop {
            let (candidate, _) = prefix(paragraph, limit);
            let fits = candidate.len() == paragraph.len();
            if index + 1 == max_lines {
                emit(index, paragraph, !fits || following.is_some());
                return;
            }
            if fits {
                emit(index, paragraph, false);
                index += 1;
                break;
            }
            if candidate.is_empty() {
                // One escaped scalar can exceed a very narrow column.
                let ch = paragraph.chars().next().expect("empty paragraph fits");
                emit(index, "", true);
                paragraph = &paragraph[ch.len_utf8()..];
            } else {
                let end = if paragraph[candidate.len()..].starts_with(' ') {
                    None
                } else {
                    candidate.rfind(' ').filter(|&index| index > 0)
                };
                let end = end.unwrap_or(candidate.len());
                emit(index, paragraph[..end].trim_end_matches(' '), false);
                paragraph = paragraph[end..].trim_start_matches(' ');
            }
            index += 1;
        }
        remaining = following;
    }
}

#[cfg(test)]
fn wrap(raw: &str, width: f32, scale: f32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    wrap_rows(
        raw,
        width,
        scale,
        max_lines,
        &mut String::new(),
        |_, line| lines.push(line.to_owned()),
    );
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_bounds_follow_atlas_cells_line_advance_and_scale() {
        use engine_renderer::glyph_atlas::{GlyphAtlas, push_glyph_quads};

        assert_eq!(measure("", 1.0), [0.0, 0.0]);
        assert_eq!(measure("ab\nxyz", 2.0), [52.0, 36.0]);
        assert_eq!(measure("é", 1.0), measure(r"\u{e9}", 1.0));
        assert_eq!(measure("ab", f32::NAN), [0.0, 0.0]);

        let mut quads = Vec::new();
        let atlas = GlyphAtlas::new();
        push_glyph_quads(&mut quads, [0.0, 0.0], 2.0, "ab\nxyz", [1.0; 4], &atlas);
        let (width, height) = quads
            .iter()
            .fold((0.0f32, 0.0f32), |(width, height), quad| {
                (width.max(quad.dst_px[2]), height.max(quad.dst_px[3]))
            });
        assert_eq!(measure("ab\nxyz", 2.0), [width, height]);
    }

    #[test]
    fn fitting_borrows_plain_ascii_and_keeps_escapes_whole() {
        let mut scratch = String::new();
        for value in [
            "",
            "Test éa",
            "é",
            "Inspector",
            "xéz",
            "\t\n",
            "long title that needs to be abbreviated",
        ] {
            for width in 0..=160 {
                assert_eq!(
                    fit_into(value, width as f32, 1.0, &mut scratch),
                    fit(value, width as f32, 1.0)
                );
            }
        }
        assert!(matches!(fit("Inspector", 80.0, 1.0), Cow::Borrowed(_)));
        assert_eq!(fit("xéz", 71.0, 1.0), r"x\u{e9}z");
        assert_eq!(fit("xéz", 62.0, 1.0), "x...");
        assert_eq!(fit("é", 14.0, 1.0), ".");
        assert_eq!(fit("é", 0.0, 1.0), "");
    }

    #[test]
    fn path_labels_retain_the_leaf_and_normalize_device_prefixes_only_for_display() {
        let unc = Path::new(r"\\?\UNC\studio\art\long folder\misc notes\QuarterTurn.glb");
        assert_eq!(
            path_label(unc, 440.0, 1.0),
            r"\\studio\art\...folder\misc notes\QuarterTurn.glb",
        );
        assert_eq!(
            unc.as_os_str(),
            r"\\?\UNC\studio\art\long folder\misc notes\QuarterTurn.glb"
        );
        let drive = Path::new(r"\\?\C:\import source\archive\stair.glb");
        assert_eq!(
            path_label(drive, 440.0, 1.0),
            r"C:\import source\archive\stair.glb",
        );
        assert!(path_label(drive, 152.0, 1.0).ends_with("stair.glb"));
    }

    #[test]
    fn a_field_tracks_its_raw_byte_caret_through_complete_display_tokens() {
        let (plain, caret) = field_window("abc", 1, 80.0, 1.0);
        assert!(matches!(plain, Cow::Borrowed("abc")));
        assert_eq!(caret, 9.0);

        let (text, caret) = field_window("aéz", 3, 90.0, 1.0);
        assert_eq!(text, r"a\u{e9}z");
        assert_eq!(caret, 63.0);
        // A stale byte offset inside a scalar snaps to its start.
        assert_eq!(field_window("aéz", 2, 90.0, 1.0).1, 9.0);

        let (text, caret) = field_window("wide path é.glb", 16, 108.0, 1.0);
        assert!(text.starts_with("..."));
        assert!(text.ends_with(".glb"));
        assert!(caret + 1.0 <= 108.0);
        assert!(measure(&text, 1.0)[0] <= 108.0);
    }

    #[test]
    fn wrapping_keeps_words_and_reports_hidden_rows() {
        assert_eq!(
            wrap("Open failed. Try again now.", 107.0, 1.0, 3),
            ["Open failed.", "Try again", "now."],
        );
        assert_eq!(
            wrap("Open failed.\r\nDetails", 107.0, 1.0, 1),
            ["Open fail..."],
        );
        assert_eq!(wrap("éa", 8.0, 1.0, 3), [".", "a"]);
        assert!(wrap("hidden", 0.0, 1.0, 1).is_empty());
    }

    #[test]
    fn short_fields_keep_all_emitted_quads_and_the_caret_in_bounds() {
        let raw = "C:\\art\\À rebours\n😀\\stair.glb";
        for scale in [0.5, 1.0, 1.5, 2.0] {
            for width in 0..160 {
                let width = width as f32;
                for before in [0, 4, 13, raw.len() - 2, raw.len(), usize::MAX] {
                    let (text, caret) = field_window(raw, before, width, scale);
                    assert!(text.chars().all(literal));
                    assert!(measure(&text, scale)[0] <= width);
                    if width >= scale {
                        assert!(caret + scale <= width);
                    }
                }
            }
        }
    }
}

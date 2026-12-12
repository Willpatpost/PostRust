//! Deterministic JSON parsing, exact number handling and typed member access.
use super::ImportRefusal;
use std::collections::HashSet;

/// One parsed JSON value. The subset reader's own DOM — arrays keep
/// file order (deterministic walks), objects keep member order with
/// duplicates refused at parse. Numbers keep their FORM: an integer
/// form stays [`Self::Int`] (exact, for counts and offsets), a
/// decimal or exponent form becomes [`Self::Float`] through the
/// exact-domain conversion (the module doc's determinism section).
pub(super) enum Json {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Null,
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Whether this is the `null` literal.
    pub(super) fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}

/// The exact-domain power-of-ten table: 10^k for k in −22..=22,
/// correctly rounded (exactly representable for k ≥ 0). One IEEE-754
/// multiply off the mantissa — platform-uniform by construction,
/// never strtod.
const POW10: [f64; 45] = [
    1e-22, 1e-21, 1e-20, 1e-19, 1e-18, 1e-17, 1e-16, 1e-15, 1e-14, 1e-13, 1e-12, 1e-11, 1e-10,
    1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2, 1e-1, 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7,
    1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// The nesting depth cap — a hand-rolled recursive reader must never
/// turn adversarial nesting into a stack overflow (the na3 law: no
/// panic-equivalent on any public path). glTF's real depth is ~4.
const JSON_MAX_DEPTH: u32 = 64;

/// The mantissa digit cap — the exact-parse domain's u64 bound (19
/// nines still fit; a twentieth digit refuses rather than parsing
/// inexactly).
const JSON_MAX_DIGITS: u32 = 19;

/// The folded-exponent bound — the table's extent (|10^E| ≤ 10^22).
const JSON_MAX_EXPONENT: i32 = 22;

// FA-23 test instrumentation: one count per per-object membership
// operation (the replacement for the old O(N²) scan's comparisons)
// and the membership set's final capacity for the growth/memory
// record. Test-only; production carries no counter.
#[cfg(test)]
thread_local! {
    static JSON_MEMBERSHIP_PROBES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static JSON_MEMBERSHIP_CAPACITY: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Resets the membership-work counters (test-only).
#[cfg(test)]
pub(super) fn reset_membership_work() {
    JSON_MEMBERSHIP_PROBES.with(|count| count.set(0));
    JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.set(0));
}

/// The membership probes and final set capacity (test-only).
#[cfg(test)]
pub(super) fn membership_work() -> (u64, u64) {
    (
        JSON_MEMBERSHIP_PROBES.with(|count| count.get()),
        JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.get()),
    )
}

/// Parses a complete JSON document (one value, trailing whitespace
/// only). Every malformation refuses with the byte position in the
/// message.
pub(super) fn parse_json(text: &str) -> Result<Json, String> {
    let mut reader = JsonReader {
        bytes: text.as_bytes(),
        pos: 0,
    };
    reader.skip_whitespace();
    let value = reader.read_value(0)?;
    reader.skip_whitespace();
    if reader.pos != reader.bytes.len() {
        return Err(format!(
            "trailing content after the JSON document at byte {}",
            reader.pos
        ));
    }
    Ok(value)
}

/// The byte-cursor JSON reader. Strings collect raw bytes and
/// UTF-8-validate the result (the slice can only cut at `"` bytes,
/// which never appear inside a multi-byte sequence, so the
/// validation is fail-closed belt-and-braces, not a parse step).
struct JsonReader<'t> {
    bytes: &'t [u8],
    pos: usize,
}

impl JsonReader<'_> {
    /// The byte under the cursor, if any.
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// Advances past one byte, refusing the end of the text.
    fn advance(&mut self) -> Result<u8, String> {
        let byte = self
            .peek()
            .ok_or_else(|| "the JSON text ends where a value must continue".to_owned())?;
        self.pos += 1;
        Ok(byte)
    }

    /// Skips JSON whitespace (space, tab, LF, CR — RFC 8259's set).
    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    /// Reads one value at the given depth (the cap refuses adversarial
    /// nesting before the recursion can overflow the stack).
    fn read_value(&mut self, depth: u32) -> Result<Json, String> {
        if depth > JSON_MAX_DEPTH {
            return Err(format!(
                "JSON nesting deeper than {JSON_MAX_DEPTH} levels — outside the M5 \
                 subset's exact-parse domain"
            ));
        }
        match self.peek() {
            Some(b'{') => {
                self.pos += 1;
                self.read_object(depth).map(Json::Object)
            }
            Some(b'[') => {
                self.pos += 1;
                self.read_array(depth).map(Json::Array)
            }
            Some(b'"') => {
                self.pos += 1;
                self.read_string().map(Json::Str)
            }
            Some(b't') => self.read_literal(b"true", Json::Bool(true)),
            Some(b'f') => self.read_literal(b"false", Json::Bool(false)),
            Some(b'n') => self.read_literal(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.read_number(),
            Some(byte) => Err(format!(
                "byte {:#04x} at offset {} does not start a JSON value",
                byte, self.pos
            )),
            None => Err("the JSON text is empty".to_owned()),
        }
    }

    /// Reads a keyword literal (`true`/`false`/`null`), refusing a
    /// truncated or corrupted spelling.
    fn read_literal(&mut self, expected: &[u8], value: Json) -> Result<Json, String> {
        if self.bytes.len() - self.pos < expected.len()
            || &self.bytes[self.pos..self.pos + expected.len()] != expected
        {
            return Err(format!(
                "the JSON text at offset {} is not the literal '{}'",
                self.pos,
                String::from_utf8_lossy(expected)
            ));
        }
        self.pos += expected.len();
        Ok(value)
    }

    /// Reads an object — `{` already consumed. Duplicate member names
    /// refuse (a DOM that could disagree with itself is a
    /// malformation, and the subset's lookups are by name).
    ///
    /// FA-23: duplicate detection is a PER-OBJECT membership set, not
    /// a rescan of every preceding member. The set is membership-only
    /// (never iterated), so its hash seed cannot reach any output —
    /// acceptance, member order and the duplicate refusal stay exactly
    /// the old scan's. The value is parsed BEFORE the membership
    /// check, preserving the old error ordering (a malformed value
    /// after a duplicate name still reports the value's error first).
    fn read_object(&mut self, depth: u32) -> Result<Vec<(String, Json)>, String> {
        let mut members: Vec<(String, Json)> = Vec::new();
        let mut names: HashSet<String> = HashSet::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(members);
        }
        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(format!(
                    "expected a member name at byte {} (a quoted string after '{{' or \
                     ',')",
                    self.pos
                ));
            }
            self.pos += 1;
            let name = self.read_string()?;
            self.skip_whitespace();
            if self.advance()? != b':' {
                return Err(format!(
                    "expected ':' after the member name at byte {}",
                    self.pos - 1
                ));
            }
            self.skip_whitespace();
            let value = self.read_value(depth + 1)?;
            #[cfg(test)]
            JSON_MEMBERSHIP_PROBES.with(|count| count.set(count.get() + 1));
            if !names.insert(name.clone()) {
                return Err(format!(
                    "the object declares the member '{name}' twice (duplicate members \
                     are a malformation)"
                ));
            }
            #[cfg(test)]
            JSON_MEMBERSHIP_CAPACITY.with(|capacity| capacity.set(names.capacity() as u64));
            members.push((name, value));
            self.skip_whitespace();
            match self.advance()? {
                b',' => {}
                b'}' => return Ok(members),
                byte => {
                    return Err(format!(
                        "expected ',' or '}}' after a member at byte {:#04x}",
                        byte
                    ));
                }
            }
        }
    }

    /// Reads an array — `[` already consumed. A trailing comma
    /// refuses.
    fn read_array(&mut self, depth: u32) -> Result<Vec<Json>, String> {
        let mut items: Vec<Json> = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            self.skip_whitespace();
            items.push(self.read_value(depth + 1)?);
            self.skip_whitespace();
            match self.advance()? {
                b',' => {}
                b']' => return Ok(items),
                byte => {
                    return Err(format!(
                        "expected ',' or ']' after an array item at byte {:#04x}",
                        byte
                    ));
                }
            }
        }
    }

    /// Reads a string — the opening `"` already consumed. Escapes are
    /// decoded (`\uXXXX` with surrogate pairing); unescaped control
    /// bytes refuse; the collected bytes UTF-8-validate.
    fn read_string(&mut self) -> Result<String, String> {
        let mut out: Vec<u8> = Vec::new();
        loop {
            match self.advance()? {
                b'"' => {
                    return String::from_utf8(out).map_err(|_| {
                        "a JSON string carries invalid UTF-8 after escape decoding".to_owned()
                    });
                }
                b'\\' => match self.advance()? {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let first = self.read_hex4()?;
                        let code = if (0xD800..0xDC00).contains(&first) {
                            // A high surrogate must pair with a low one.
                            if self.advance()? != b'\\' || self.advance()? != b'u' {
                                return Err(
                                    "a lone high surrogate in a \\u escape must pair with \
                                     a low surrogate"
                                        .to_owned(),
                                );
                            }
                            let second = self.read_hex4()?;
                            if !(0xDC00..0xE000).contains(&second) {
                                return Err(format!(
                                    "the surrogate pair's second half {second:#06x} is \
                                     not a low surrogate"
                                ));
                            }
                            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                        } else if (0xDC00..0xE000).contains(&first) {
                            return Err(format!(
                                "the lone low surrogate {first:#06x} in a \\u escape has \
                                 no high half"
                            ));
                        } else {
                            first
                        };
                        let decoded = char::from_u32(code).ok_or_else(|| {
                            format!("the code point {code:#06x} is not a Unicode scalar")
                        })?;
                        let mut buffer = [0u8; 4];
                        out.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                    }
                    byte => {
                        return Err(format!(
                            "the escape '\\{}' at byte {} is not a JSON escape",
                            byte as char, self.pos
                        ));
                    }
                },
                byte if byte < 0x20 => {
                    return Err(format!(
                        "the control byte {byte:#04x} inside a JSON string must be escaped"
                    ));
                }
                byte => out.push(byte),
            }
        }
    }

    /// Reads exactly four hex digits (a `\u` escape's payload).
    fn read_hex4(&mut self) -> Result<u32, String> {
        let mut value = 0u32;
        for _ in 0..4 {
            let digit = self.advance()?;
            let nibble = match digit {
                b'0'..=b'9' => u32::from(digit - b'0'),
                b'a'..=b'f' => u32::from(digit - b'a') + 10,
                b'A'..=b'F' => u32::from(digit - b'A') + 10,
                _ => {
                    return Err(format!(
                        "the byte {digit:#04x} at offset {} is not a hex digit (a \\u \
                         escape carries exactly four)",
                        self.pos - 1
                    ));
                }
            };
            value = value * 16 + nibble;
        }
        Ok(value)
    }

    /// Reads one JSON number. Integer forms (no fraction, no
    /// exponent) parse as [`Json::Int`] through checked i64
    /// arithmetic; every other form parses through the exact domain
    /// (≤ [`JSON_MAX_DIGITS`] collected digits, folded exponent
    /// within ±[`JSON_MAX_EXPONENT`], ONE multiply off the
    /// [`POW10`] table) into [`Json::Float`]. Leading zeros refuse
    /// (RFC 8259); so do a bare sign, a fraction without digits, an
    /// exponent without digits, and every out-of-domain form.
    fn read_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        let negative = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut mantissa: u64 = 0;
        let mut digits: u32 = 0;
        let mut frac_digits: i32 = 0;
        let mut decimal = false;
        // The integer part: 0 alone, or a nonzero-leading run.
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                digits += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(self.number_message(start, "carries a leading zero"));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    let digit = u32::from(self.advance()? - b'0');
                    (mantissa, digits) = self.accumulate(mantissa, digits, digit, start)?;
                }
            }
            _ => return Err(self.number_message(start, "must carry a digit after the sign")),
        }
        // The optional fraction.
        if self.peek() == Some(b'.') {
            self.pos += 1;
            decimal = true;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.number_message(start, "has a fraction without digits"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                let digit = u32::from(self.advance()? - b'0');
                (mantissa, digits) = self.accumulate(mantissa, digits, digit, start)?;
                frac_digits += 1;
            }
        }
        // The optional exponent.
        let mut exponent: i32 = 0;
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            decimal = true;
            let exp_negative = if matches!(self.peek(), Some(b'+' | b'-')) {
                self.advance()? == b'-'
            } else {
                false
            };
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.number_message(start, "has an exponent without digits"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                let digit = i32::from(self.advance()? - b'0');
                exponent = exponent
                    .checked_mul(10)
                    .and_then(|scaled| scaled.checked_add(digit))
                    .ok_or_else(|| self.number_message(start, "carries an unbounded exponent"))?;
                if exponent > JSON_MAX_EXPONENT * 2 {
                    return Err(self.number_message(start, "carries an unbounded exponent"));
                }
            }
            if exp_negative {
                exponent = -exponent;
            }
        }
        if !decimal {
            // The integer form: exact i64.
            let value = if negative && mantissa == i64::MAX as u64 + 1 {
                i64::MIN
            } else {
                i64::try_from(mantissa)
                    .map_err(|_| self.number_message(start, "is outside the i64 domain"))?
            };
            return Ok(Json::Int(if negative { -value } else { value }));
        }
        // The decimal form: the exact-domain table multiply.
        let folded = exponent
            .checked_sub(frac_digits)
            .ok_or_else(|| self.number_message(start, "carries an unbounded exponent"))?;
        if folded.abs() > JSON_MAX_EXPONENT {
            return Err(format!(
                "the number '{}' needs the power 10^{folded} — outside the M5 subset's \
                 exact-parse domain",
                self.scanned(start)
            ));
        }
        let mut value = (mantissa as f64) * POW10[(folded + JSON_MAX_EXPONENT) as usize];
        if negative {
            value = -value;
        }
        Ok(Json::Float(value))
    }

    /// One digit into the mantissa, refusing the digit cap and any
    /// u64 overflow (both are the exact-domain boundary).
    fn accumulate(
        &self,
        mantissa: u64,
        digits: u32,
        digit: u32,
        start: usize,
    ) -> Result<(u64, u32), String> {
        if digits >= JSON_MAX_DIGITS {
            return Err(
                self.number_message(start, "carries more than the exact-parse digit budget")
            );
        }
        let scaled = mantissa
            .checked_mul(10)
            .and_then(|scaled| scaled.checked_add(u64::from(digit)))
            .ok_or_else(|| {
                self.number_message(start, "carries more than the exact-parse digit budget")
            })?;
        Ok((scaled, digits + 1))
    }

    /// Formats `the number '<text>' <tail> — outside the M5 subset's
    /// exact-parse domain` over the scanned text.
    fn number_message(&self, start: usize, tail: &str) -> String {
        format!(
            "the number '{}' {tail} — outside the M5 subset's exact-parse domain",
            self.scanned(start)
        )
    }

    /// The number's scanned text (sign through the last digit read).
    fn scanned(&self, start: usize) -> String {
        String::from_utf8_lossy(&self.bytes[start..self.pos]).into_owned()
    }
}

// ═══════════════════ the JSON member helpers ═══════════════════
// (the subset walk's typed lookups — every shape mismatch refuses
// as an [`ImportRefusal::Subset`]: the JSON itself parsed, but the
// glTF member does not carry the shape the subset reads)

/// Looks one member up by name (duplicates refused at parse, so at
/// most one hit).
pub(super) fn member<'j>(object: &'j [(String, Json)], name: &str) -> Option<&'j Json> {
    object
        .iter()
        .find(|(taken, _)| taken == name)
        .map(|(_, value)| value)
}

/// An object-typed member, refusing any other shape.
pub(super) fn expect_object<'j>(
    value: &'j Json,
    path: &str,
) -> Result<&'j [(String, Json)], ImportRefusal> {
    match value {
        Json::Object(members) => Ok(members),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON object"
        ))),
    }
}

/// An array-typed member, refusing any other shape.
pub(super) fn expect_array<'j>(value: &'j Json, path: &str) -> Result<&'j [Json], ImportRefusal> {
    match value {
        Json::Array(items) => Ok(items),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON array"
        ))),
    }
}

/// A string-typed member, refusing any other shape.
pub(super) fn expect_str<'j>(value: &'j Json, path: &str) -> Result<&'j str, ImportRefusal> {
    match value {
        Json::Str(text) => Ok(text),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON string"
        ))),
    }
}

/// An integer-form number in the subset's usize domain (counts,
/// offsets, indices — all non-negative and pointer-scale), refusing
/// decimals, exponent forms, and negatives.
pub(super) fn expect_index(value: &Json, path: &str) -> Result<usize, ImportRefusal> {
    match value {
        Json::Int(int) if *int >= 0 => usize::try_from(*int).map_err(|_| {
            ImportRefusal::Subset(format!(
                "the member '{path}' carries the integer {int} — outside the subset's \
                 index domain"
            ))
        }),
        Json::Int(_) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a non-negative integer"
        ))),
        Json::Float(_) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be an integer (a decimal or exponent form is \
             outside the subset's integer domain)"
        ))),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be an integer"
        ))),
    }
}

/// A number-typed member as f64 — an integer form converts exactly
/// within ±2^53 (the f64 integer domain), a decimal form passes
/// through (the exact-parse domain already bounded it at parse).
pub(super) fn expect_f64(value: &Json, path: &str) -> Result<f64, ImportRefusal> {
    match value {
        Json::Float(float) => Ok(*float),
        Json::Int(int) if int.unsigned_abs() <= 1u64 << 53 => Ok(*int as f64),
        Json::Int(int) => Err(ImportRefusal::Subset(format!(
            "the member '{path}' carries the integer {int} — outside the exact f64 \
             domain (|value| ≤ 2^53)"
        ))),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a number"
        ))),
    }
}

/// A bool-typed member, refusing any other shape.
pub(super) fn expect_bool(value: &Json, path: &str) -> Result<bool, ImportRefusal> {
    match value {
        Json::Bool(flag) => Ok(*flag),
        _ => Err(ImportRefusal::Subset(format!(
            "the member '{path}' must be a JSON boolean"
        ))),
    }
}

/// Refuses every member outside `admitted` — the subset's
/// unknown-member discipline: a member the importer does not read is
/// a member that could change the meaning of what it does read, so
/// it names itself and refuses (fail-closed, never a silent skip).
/// `noun` names the object kind ("the root member", "the primitive
/// member", …).
pub(super) fn refuse_unknown_members(
    object: &[(String, Json)],
    admitted: &[&str],
    noun: &str,
) -> Result<(), ImportRefusal> {
    for (name, _) in object {
        if !admitted.contains(&name.as_str()) {
            return Err(ImportRefusal::Subset(format!(
                "{noun} '{name}' is outside the M5 subset"
            )));
        }
    }
    Ok(())
}

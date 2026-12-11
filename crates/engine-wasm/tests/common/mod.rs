//! The spec-corpus test kit (integration-test only): a minimal
//! zero-dependency JSON reader for the wast2json command files, the
//! wast command model, and the spectest host module the corpus
//! imports from. The runner itself lives in `tests/spec_mvp.rs`
//! (DIALECT.md §6: every fixture accounted, manifest-enforced).

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::rc::Rc;

/// A host callback (the store's own alias, named for readability).
type HostFn = Rc<dyn Fn(&[Val]) -> Result<Vec<Val>, engine_wasm::Trap>>;

use engine_wasm::{Extern, FuncType, GlobalType, Mutability, Store, Val, ValType};

// ---------------------------------------------------------------------------
// A minimal JSON reader (the wast2json schema only: objects, arrays,
// strings, numbers — booleans never appear in this schema).
// ---------------------------------------------------------------------------

/// A parsed JSON value.
#[derive(Debug)]
pub enum Json {
    /// A string.
    Str(String),
    /// A number (unsigned; the schema carries only non-negative
    /// integers and the value bit patterns).
    Num(u64),
    /// An array.
    Arr(Vec<Json>),
    /// An object ( insertion-ordered — the command order is the
    /// execution order).
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// Parses a complete document.
    pub fn parse(text: &str) -> Json {
        let mut parser = Parser {
            bytes: text.as_bytes(),
            pos: 0,
        };
        parser.skip_ws();
        let value = parser.value();
        parser.skip_ws();
        assert!(
            parser.pos == parser.bytes.len(),
            "trailing JSON bytes at {}",
            parser.pos
        );
        value
    }

    /// An object field.
    pub fn field(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Obj(fields) => fields.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }

    /// A string field.
    pub fn str_field(&self, name: &str) -> &str {
        match self.field(name) {
            Some(Json::Str(s)) => s,
            other => panic!("expected a string field {name}, got {other:?}"),
        }
    }

    /// An optional string field.
    pub fn opt_str_field(&self, name: &str) -> Option<String> {
        match self.field(name) {
            Some(Json::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }

    /// A number field.
    pub fn num_field(&self, name: &str) -> u64 {
        match self.field(name) {
            Some(Json::Num(n)) => *n,
            other => panic!("expected a number field {name}, got {other:?}"),
        }
    }

    /// An optional number field.
    pub fn opt_num_field(&self, name: &str) -> Option<u64> {
        match self.field(name) {
            Some(Json::Num(n)) => Some(*n),
            _ => None,
        }
    }

    /// An array field.
    pub fn arr_field(&self, name: &str) -> &[Json] {
        match self.field(name) {
            Some(Json::Arr(items)) => items,
            other => panic!("expected an array field {name}, got {other:?}"),
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        while let Some(b) = self.bytes.get(self.pos) {
            if b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn value(&mut self) -> Json {
        match self.bytes[self.pos] {
            b'"' => Json::Str(self.string()),
            b'[' => self.array(),
            b'{' => self.object(),
            b'0'..=b'9' => self.number(),
            other => panic!("unexpected JSON byte {other:?} at {}", self.pos),
        }
    }

    fn string(&mut self) -> String {
        assert_eq!(self.bytes[self.pos], b'"');
        self.pos += 1;
        let mut out = String::new();
        loop {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return out,
                b'\\' => {
                    let escape = self.bytes[self.pos];
                    self.pos += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .expect("hex");
                            self.pos += 4;
                            let code = u32::from_str_radix(hex, 16).expect("a code unit");
                            out.push(char::from_u32(code).expect("a valid scalar"));
                        }
                        other => panic!("unexpected JSON escape {other:?}"),
                    }
                }
                _ => {
                    // Multi-byte UTF-8 passes through byte-wise.
                    let start = self.pos - 1;
                    let len = utf8_len(b);
                    self.pos = start + len;
                    out.push_str(std::str::from_utf8(&self.bytes[start..self.pos]).expect("UTF-8"));
                }
            }
        }
    }

    fn number(&mut self) -> Json {
        let start = self.pos;
        while let Some(b) = self.bytes.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        Json::Num(
            std::str::from_utf8(&self.bytes[start..self.pos])
                .expect("digits")
                .parse()
                .expect("a u64"),
        )
    }

    fn array(&mut self) -> Json {
        assert_eq!(self.bytes[self.pos], b'[');
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.bytes[self.pos] == b']' {
            self.pos += 1;
            return Json::Arr(items);
        }
        loop {
            self.skip_ws();
            items.push(self.value());
            self.skip_ws();
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Json::Arr(items);
                }
                other => panic!("unexpected JSON byte {other:?} in array"),
            }
        }
    }

    fn object(&mut self) -> Json {
        assert_eq!(self.bytes[self.pos], b'{');
        self.pos += 1;
        let mut fields = Vec::new();
        self.skip_ws();
        if self.bytes[self.pos] == b'}' {
            self.pos += 1;
            return Json::Obj(fields);
        }
        loop {
            self.skip_ws();
            let key = self.string();
            self.skip_ws();
            assert_eq!(self.bytes[self.pos], b':');
            self.pos += 1;
            self.skip_ws();
            let value = self.value();
            fields.push((key, value));
            self.skip_ws();
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Json::Obj(fields);
                }
                other => panic!("unexpected JSON byte {other:?} in object"),
            }
        }
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------------------
// The wast command model (wast2json 1.0.12's schema).
// ---------------------------------------------------------------------------

/// One wast value: a bit pattern, or the NaN classes.
#[derive(Debug, Clone, PartialEq)]
pub enum WastVal {
    /// An i32 (raw bits).
    I32(u32),
    /// An i64 (raw bits).
    I64(u64),
    /// An f32 (raw bits).
    F32(u32),
    /// An f64 (raw bits).
    F64(u64),
    /// A canonical NaN of either sign.
    CanonicalNan32,
    /// An arithmetic NaN (any quiet payload).
    ArithmeticNan32,
    /// A canonical NaN of either sign.
    CanonicalNan64,
    /// An arithmetic NaN (any quiet payload).
    ArithmeticNan64,
}

impl WastVal {
    /// Parses one expected/argument value object.
    pub fn parse(json: &Json) -> WastVal {
        let ty = json.str_field("type");
        let value = json.str_field("value");
        match ty {
            "i32" => WastVal::I32(value.parse::<u32>().expect("u32 bits")),
            "i64" => WastVal::I64(value.parse::<u64>().expect("u64 bits")),
            "f32" => match value {
                "nan:canonical" => WastVal::CanonicalNan32,
                "nan:arithmetic" => WastVal::ArithmeticNan32,
                bits => WastVal::F32(bits.parse::<u32>().expect("f32 bits")),
            },
            "f64" => match value {
                "nan:canonical" => WastVal::CanonicalNan64,
                "nan:arithmetic" => WastVal::ArithmeticNan64,
                bits => WastVal::F64(bits.parse::<u64>().expect("f64 bits")),
            },
            other => panic!("an out-of-dialect value type {other:?} (refused proposal)"),
        }
    }

    /// The engine value for an argument.
    pub fn to_val(&self) -> Val {
        match self {
            WastVal::I32(bits) => Val::I32(*bits as i32),
            WastVal::I64(bits) => Val::I64(*bits as i64),
            WastVal::F32(bits) => Val::F32(f32::from_bits(*bits)),
            WastVal::F64(bits) => Val::F64(f64::from_bits(*bits)),
            other => panic!("a NaN class cannot be an argument: {other:?}"),
        }
    }

    /// Compares an engine result against this expectation (bit
    /// equality; the NaN classes per their definitions — DIALECT.md
    /// §3: the engine's arithmetic NaNs are the canonical element,
    /// which satisfies both classes).
    pub fn matches(&self, actual: &Val) -> bool {
        match (self, actual) {
            (WastVal::I32(want), Val::I32(got)) => want == &(*got as u32),
            (WastVal::I64(want), Val::I64(got)) => want == &(*got as u64),
            (WastVal::F32(want), Val::F32(got)) => want == &got.to_bits(),
            (WastVal::F64(want), Val::F64(got)) => want == &got.to_bits(),
            (WastVal::CanonicalNan32, Val::F32(got)) => {
                let bits = got.to_bits();
                bits & 0x7FFF_FFFF == 0x7FC0_0000
            }
            (WastVal::ArithmeticNan32, Val::F32(got)) => {
                let bits = got.to_bits();
                bits & 0x7FC0_0000 == 0x7FC0_0000
            }
            (WastVal::CanonicalNan64, Val::F64(got)) => {
                let bits = got.to_bits();
                bits & 0x7FFF_FFFF_FFFF_FFFF == 0x7FF8_0000_0000_0000
            }
            (WastVal::ArithmeticNan64, Val::F64(got)) => {
                let bits = got.to_bits();
                bits & 0x7FF8_0000_0000_0000 == 0x7FF8_0000_0000_0000
            }
            _ => false,
        }
    }
}

/// One action (invoke or get), optionally targeting a named instance.
pub struct Action {
    /// The target instance's wast-level name (`$Mf`), if any — None
    /// means the current (last) instance.
    pub module: Option<String>,
    /// The invoked field name (or the gotten global).
    pub field: String,
    /// The arguments (invoke only).
    pub args: Vec<WastVal>,
    /// Whether this is a `get`.
    pub get: bool,
}

impl Action {
    /// Parses an action object.
    pub fn parse(json: &Json) -> Action {
        let kind = json.str_field("type");
        let module = json.opt_str_field("module");
        match kind {
            "invoke" => Action {
                module,
                field: json.str_field("field").to_string(),
                args: json.arr_field("args").iter().map(WastVal::parse).collect(),
                get: false,
            },
            "get" => Action {
                module,
                field: json.str_field("field").to_string(),
                args: Vec::new(),
                get: true,
            },
            other => panic!("an unknown action kind {other:?}"),
        }
    }
}

/// One wast command (with its source line, for accounting reports).
pub struct CommandEntry {
    /// The wast source line.
    pub line: u64,
    /// The command.
    pub command: Command,
}

/// One wast command.
pub enum Command {
    /// A module to instantiate (with its binary, its optional name,
    /// and whether it is TEXT-format — the out-of-dialect case).
    Module {
        /// The module's wast-level name (`$Mf`), if any.
        name: Option<String>,
        /// The referenced file's contents (binary or the text source).
        bytes: Vec<u8>,
        /// module_type == "text": out of dialect (DIALECT.md §2).
        text: bool,
    },
    /// register $name as "name".
    Register {
        /// The registered registry name.
        as_name: String,
    },
    /// A bare action.
    Action {
        /// The action.
        action: Action,
    },
    /// assert_return.
    AssertReturn {
        /// The action.
        action: Action,
        /// The expected results.
        expected: Vec<WastVal>,
    },
    /// assert_return_canonical_nan (the 1.0-era command form).
    AssertReturnCanonicalNan {
        /// The action.
        action: Action,
        /// The expected result TYPE (f32/f64).
        float64: bool,
    },
    /// assert_return_arithmetic_nan (the 1.0-era command form).
    AssertReturnArithmeticNan {
        /// The action.
        action: Action,
        /// The expected result TYPE (f32/f64).
        float64: bool,
    },
    /// assert_trap.
    AssertTrap {
        /// The action.
        action: Action,
        /// The expected message (substring).
        text: String,
    },
    /// assert_invalid.
    AssertInvalid {
        /// The module binary.
        bytes: Vec<u8>,
        /// The expected message (substring).
        text: String,
        /// module_type == "text".
        text_module: bool,
    },
    /// assert_malformed.
    AssertMalformed {
        /// The module binary (or text source).
        bytes: Vec<u8>,
        /// The expected message (substring).
        text: String,
        /// module_type == "text": out of dialect.
        text_module: bool,
    },
    /// assert_unlinkable.
    AssertUnlinkable {
        /// The module binary.
        bytes: Vec<u8>,
        /// The expected message (substring).
        text: String,
    },
    /// assert_uninstantiable.
    AssertUninstantiable {
        /// The module binary.
        bytes: Vec<u8>,
        /// The expected message (substring).
        text: String,
    },
    /// assert_exhaustion.
    AssertExhaustion {
        /// The action.
        action: Action,
        /// The expected message (substring).
        text: String,
    },
}

/// Loads a fixture's command list (the JSON plus every referenced
/// file's bytes, resolved relative to the fixture directory).
pub fn load_commands(dir: &std::path::Path) -> Vec<CommandEntry> {
    let stem = dir.file_name().expect("a fixture directory name");
    let json_path = dir.join(format!("{}.json", stem.to_string_lossy()));
    let text = std::fs::read_to_string(&json_path)
        .unwrap_or_else(|e| panic!("read {}: {e}", json_path.display()));
    let json = Json::parse(&text);
    let commands = json.arr_field("commands");
    commands
        .iter()
        .map(|command| {
            let line = command.opt_num_field("line").unwrap_or(0);
            let ty = command.str_field("type");
            let file_bytes = |field: &str| -> Vec<u8> {
                let name = command.str_field(field);
                std::fs::read(dir.join(name))
                    .unwrap_or_else(|e| panic!("read {name} in {}: {e}", stem.to_string_lossy()))
            };
            let is_text_module =
                |command: &Json| command.opt_str_field("module_type").as_deref() == Some("text");
            let command_body = match ty {
                "module" => Command::Module {
                    name: command.field("name").and_then(|n| match n {
                        Json::Str(s) => Some(s.clone()),
                        _ => None,
                    }),
                    bytes: file_bytes("filename"),
                    text: false,
                },
                "register" => Command::Register {
                    as_name: command.str_field("as").to_string(),
                },
                "action" => Command::Action {
                    action: Action::parse(command.field("action").expect("an action")),
                },
                "assert_return" => Command::AssertReturn {
                    action: Action::parse(command.field("action").expect("an action")),
                    expected: match command.field("expected") {
                        Some(Json::Arr(items)) => items.iter().map(WastVal::parse).collect(),
                        _ => Vec::new(),
                    },
                },
                "assert_return_canonical_nan" => Command::AssertReturnCanonicalNan {
                    action: Action::parse(command.field("action").expect("an action")),
                    float64: nan_result_is_f64(command),
                },
                "assert_return_arithmetic_nan" => Command::AssertReturnArithmeticNan {
                    action: Action::parse(command.field("action").expect("an action")),
                    float64: nan_result_is_f64(command),
                },
                "assert_trap" => Command::AssertTrap {
                    action: Action::parse(command.field("action").expect("an action")),
                    text: command.str_field("text").to_string(),
                },
                "assert_exhaustion" => Command::AssertExhaustion {
                    action: Action::parse(command.field("action").expect("an action")),
                    text: command.str_field("text").to_string(),
                },
                "assert_invalid" => Command::AssertInvalid {
                    bytes: file_bytes("filename"),
                    text: command.str_field("text").to_string(),
                    text_module: is_text_module(command),
                },
                "assert_malformed" => Command::AssertMalformed {
                    bytes: file_bytes("filename"),
                    text: command.str_field("text").to_string(),
                    text_module: is_text_module(command),
                },
                "assert_unlinkable" => Command::AssertUnlinkable {
                    bytes: file_bytes("filename"),
                    text: command.str_field("text").to_string(),
                },
                "assert_uninstantiable" => Command::AssertUninstantiable {
                    bytes: file_bytes("filename"),
                    text: command.str_field("text").to_string(),
                },
                other => panic!("an unknown command kind {other:?}"),
            };
            CommandEntry {
                line,
                command: command_body,
            }
        })
        .collect()
}

/// The 1.0-era NaN commands carry `expected: [{"type": "f32"|"f64"}]`.
fn nan_result_is_f64(command: &Json) -> bool {
    command
        .arr_field("expected")
        .first()
        .map(|e| e.str_field("type") == "f64")
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// The spectest host module (the 1.0 suite's reference host).
// ---------------------------------------------------------------------------

/// Installs the spectest module's exports into a registry.
pub fn spectest(store: &mut Store) -> BTreeMap<String, Extern> {
    let mut out = BTreeMap::new();
    let void = || FuncType {
        params: vec![],
        results: vec![],
    };
    let mut print = |store: &mut Store, name: &str, ty: FuncType| {
        let callback: HostFn = Rc::new(|_args: &[Val]| Ok(vec![]));
        let func = store.new_host_func(ty, callback);
        out.insert(name.to_string(), func);
    };
    print(store, "print", void());
    print(
        store,
        "print_i32",
        FuncType {
            params: vec![ValType::I32],
            results: vec![],
        },
    );
    print(
        store,
        "print_i64",
        FuncType {
            params: vec![ValType::I64],
            results: vec![],
        },
    );
    print(
        store,
        "print_f32",
        FuncType {
            params: vec![ValType::F32],
            results: vec![],
        },
    );
    print(
        store,
        "print_f64",
        FuncType {
            params: vec![ValType::F64],
            results: vec![],
        },
    );
    print(
        store,
        "print_i32_f32",
        FuncType {
            params: vec![ValType::I32, ValType::F32],
            results: vec![],
        },
    );
    print(
        store,
        "print_f64_f64",
        FuncType {
            params: vec![ValType::F64, ValType::F64],
            results: vec![],
        },
    );

    let mut global = |store: &mut Store, name: &str, ty: ValType, value: Val| {
        let handle = store.define_global(
            GlobalType {
                ty,
                mutability: Mutability::Const,
            },
            value,
        );
        out.insert(name.to_string(), Extern::Global(handle));
    };
    global(store, "global_i32", ValType::I32, Val::I32(666));
    global(store, "global_i64", ValType::I64, Val::I64(666));
    global(store, "global_f32", ValType::F32, Val::F32(666.6));
    global(store, "global_f64", ValType::F64, Val::F64(666.6));

    let table = store.define_table(10, Some(20)).unwrap();
    out.insert("table".to_string(), Extern::Table(table));
    let memory = store.define_memory(1, Some(2)).unwrap();
    out.insert("memory".to_string(), Extern::Memory(memory));
    out
}

// ---------------------------------------------------------------------------
// The seeded module generator (the differential campaign's case
// source; PERMANENT — the frozen corpus replays from it without any
// oracle). Deterministic: a seed produces one module, bit-identical
// on every run (the xorshift64* PRNG, no ambient state).
// ---------------------------------------------------------------------------

/// A deterministic PRNG (xorshift64*).
pub struct Rng(u64);

impl Rng {
    /// A new generator (xorshift64* requires a nonzero state).
    pub fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    /// The next raw value.
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A value in `0..n`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Emits an i64 LEB into an emitter.
fn i64_leb_into(e: &mut Emitter, v: i64) {
    leb_signed(&mut e.bytes, v);
}

/// Emits a signed LEB128 into `out` (signed arithmetic shifts: a
/// negative value terminates when the remaining bits are all ones —
/// the canonical form at five bytes for i32, ten for i64).
fn leb_signed(out: &mut Vec<u8>, v: i64) {
    let mut v = v;
    loop {
        let byte = (v as u64 & 0x7F) as u8;
        v >>= 7;
        let done = (v == 0 && byte & 0x40 == 0) || (v == -1 && byte & 0x40 != 0);
        out.push(if done { byte } else { byte | 0x80 });
        if done {
            return;
        }
    }
}

/// The tracked value types of the generator's virtual stack.
#[derive(Clone, Copy, PartialEq)]
pub enum GenType {
    /// i32
    I32,
    /// i64
    I64,
    /// f32
    F32,
    /// f64
    F64,
}

/// The generator's binary emitter (LEB128 immediates, sections in
/// order).
pub struct Emitter {
    /// The bytes under construction.
    pub bytes: Vec<u8>,
}

impl Emitter {
    /// A new module emitter (canonical header).
    pub fn new() -> Emitter {
        Emitter {
            bytes: b"\0asm\x01\0\0\0".to_vec(),
        }
    }

    /// Appends a section (id, payload) with its LEB128 size.
    pub fn section(&mut self, id: u8, payload: &[u8]) {
        self.bytes.push(id);
        let mut size = payload.len() as u64;
        loop {
            let mut byte = (size & 0x7F) as u8;
            size >>= 7;
            if size != 0 {
                byte |= 0x80;
            }
            self.bytes.push(byte);
            if size == 0 {
                break;
            }
        }
        self.bytes.extend_from_slice(payload);
    }

    /// Appends a u32 LEB128.
    pub fn u32_leb(&mut self, v: u32) {
        let mut v = v;
        loop {
            let mut byte = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.bytes.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    /// Appends an i32 LEB (SIGNED arithmetic shifts, so negative
    /// values terminate at the canonical all-ones/zero boundary).
    pub fn i32_leb(&mut self, v: i32) {
        leb_signed(&mut self.bytes, v as i64);
    }

    /// Appends a raw byte.
    pub fn op(&mut self, byte: u8) {
        self.bytes.push(byte);
    }
}

impl Default for Emitter {
    fn default() -> Emitter {
        Emitter::new()
    }
}

/// One generated module: its bytes and its invocation plan.
pub struct Generated {
    /// The module binary.
    pub bytes: Vec<u8>,
    /// The argument pairs to invoke "test" with.
    pub args: Vec<[i32; 2]>,
}

/// Generates one module from a seed: a memory (1..=4 pages, exported
/// "mem"), two mutable globals, three functions (f0: []->[i32] with
/// locals; f1: [i32]->[i32]; f2 = "test": [i32,i32]->[i32]), bodies
/// of stack-typed random MVP instructions (by construction valid),
/// and the argument pairs for the differential run.
pub fn gen_module(seed: u64) -> Generated {
    let mut rng = Rng::new(seed);
    let memory_max = 1 + rng.below(4);
    let args: Vec<[i32; 2]> = (0..3)
        .map(|_| [rng.next() as i32, rng.next() as i32])
        .collect();

    // Types: 0 = [] -> [i32]; 1 = [i32] -> [i32]; 2 = [i32,i32] ->
    // [i32].
    let mut types = vec![
        0x03, 0x60, 0x00, 0x01, 0x7F, 0x60, 0x01, 0x7F, 0x01, 0x7F, 0x60, 0x02, 0x7F, 0x7F, 0x01,
        0x7F,
    ];
    let _ = &mut types;

    let mut bodies: Vec<Vec<u8>> = Vec::new();
    let locals = |rng: &mut Rng| -> Vec<u8> {
        // Two i32 locals, one i64, one f32, one f64 (beyond params).
        let _ = rng;
        vec![0x04, 0x02, 0x7F, 0x01, 0x7E, 0x01, 0x7D, 0x01, 0x7C]
    };

    // f0: [] -> [i32] — may call nothing (it is first).
    let mut body0 = Vec::new();
    let locals0 = locals(&mut rng);
    gen_body(&mut rng, &mut body0, &[], &[GenType::I32], 0, &[]);
    // f1: [i32] -> [i32] — may call f0.
    let mut body1 = Vec::new();
    let locals1 = locals(&mut rng);
    gen_body(
        &mut rng,
        &mut body1,
        &[GenType::I32],
        &[GenType::I32],
        1,
        &[0],
    );
    // f2 ("test"): [i32,i32] -> [i32] — may call f0, f1.
    let mut body2 = Vec::new();
    let locals2 = locals(&mut rng);
    gen_body(
        &mut rng,
        &mut body2,
        &[GenType::I32, GenType::I32],
        &[GenType::I32],
        2,
        &[0, 1],
    );

    let mut e = Emitter::new();
    e.section(1, &types);
    e.section(3, &[0x03, 0x00, 0x01, 0x02]);
    e.section(4, &[0x01, 0x70, 0x01, 0x01, memory_max as u8]); // table 1
    e.section(5, &[0x01, 0x01, 0x01, memory_max as u8]); // memory 1..max
    // globals: 0 = mut i32, 1 = mut f32 (const inits).
    e.section(
        6,
        &[
            0x02, 0x7F, 0x01, 0x41, 0x2A, 0x0B, 0x7D, 0x01, 0x43, 0x00, 0x00, 0x80, 0x3F, 0x0B,
        ],
    );
    // exports: "test" = func 2, "mem" = memory 0.
    e.section(
        7,
        &[
            0x02, 0x04, b't', b'e', b's', b't', 0x00, 0x02, 0x03, b'm', b'e', b'm', 0x02, 0x00,
        ],
    );
    // elem: table 0, func 0 at slot 0.
    e.section(9, &[0x01, 0x00, 0x41, 0x00, 0x0B, 0x01, 0x00]);
    // code: three bodies with their locals (body sizes as LEB128 —
    // the bodies exceed 255 bytes).
    let mut code = vec![0x03];
    for (body, locs) in [(body0, locals0), (body1, locals1), (body2, locals2)] {
        let mut full = locs.clone();
        full.extend_from_slice(&body);
        let mut entry = Vec::new();
        let mut size = full.len() as u32;
        loop {
            let mut byte = (size & 0x7F) as u8;
            size >>= 7;
            if size != 0 {
                byte |= 0x80;
            }
            entry.push(byte);
            if size == 0 {
                break;
            }
        }
        entry.extend_from_slice(&full);
        code.extend_from_slice(&entry);
    }
    e.section(10, &code);
    bodies.clear();
    Generated {
        bytes: e.bytes,
        args,
    }
}

/// Emits a stack-typed random body (by construction valid): the
/// virtual `stack` tracks operand types; every emitted operation's
/// preconditions hold; the epilogue reconciles to `results`.
/// `callable` lists the function indices available for calls (all
/// with result [i32]; their params are pushed first).
fn gen_body(
    rng: &mut Rng,
    out: &mut Vec<u8>,
    params: &[GenType],
    results: &[GenType],
    depth_budget: u32,
    callable: &[u8],
) {
    // The virtual operand stack starts EMPTY: params are locals
    // (accessed via local.get), not operands.
    let mut stack: Vec<GenType> = Vec::new();
    let steps = 8 + rng.below(24);
    for _ in 0..steps {
        let choice = rng.below(100);
        let top = stack.last().copied();
        match choice {
            0..=9 => {
                // Push a random constant (with edge floats).
                let which = rng.below(4);
                let (bytes, ty): (Vec<u8>, GenType) = match which {
                    0 => {
                        let mut e = Emitter { bytes: vec![0x41] };
                        e.i32_leb(rng.next() as i32);
                        (e.bytes, GenType::I32)
                    }
                    1 => {
                        let mut e = Emitter { bytes: vec![0x42] };
                        i64_leb_into(&mut e, rng.next() as i64);
                        (e.bytes, GenType::I64)
                    }
                    2 => {
                        let bits = match rng.below(5) {
                            0 => 0x7FC0_0000, // canonical NaN
                            1 => 0x7F80_0000, // +inf
                            2 => 0xFF80_0000, // -inf
                            3 => 0x8000_0000, // -0
                            _ => rng.next() as u32,
                        };
                        let f = f32::from_bits(bits);
                        let mut b = vec![0x43];
                        b.extend_from_slice(&f.to_le_bytes());
                        (b, GenType::F32)
                    }
                    _ => {
                        let bits = match rng.below(5) {
                            0 => 0x7FF8_0000_0000_0000,
                            1 => 0x7FF0_0000_0000_0000,
                            2 => 0xFFF0_0000_0000_0000,
                            3 => 0x8000_0000_0000_0000,
                            _ => rng.next(),
                        };
                        let f = f64::from_bits(bits);
                        let mut b = vec![0x44];
                        b.extend_from_slice(&f.to_le_bytes());
                        (b, GenType::F64)
                    }
                };
                out.extend_from_slice(&bytes);
                stack.push(ty);
            }
            10..=29 => {
                // A unop or binop on the top operands: a unop needs
                // one operand of its type (i64 has none in the
                // emitted set); a binop needs TWO agreeing operands.
                if let Some(ty) = top {
                    let unop_available = !matches!(ty, GenType::I64);
                    let binop_available = stack.len() >= 2 && stack[stack.len() - 2] == ty;
                    let want_unop = rng.below(4) == 0;
                    match (want_unop, unop_available, binop_available) {
                        (true, true, _) => emit_numeric(rng, out, &mut stack, ty, true),
                        (_, _, true) => emit_numeric(rng, out, &mut stack, ty, false),
                        (false, true, false) | (_, false, false) => {}
                    }
                }
            }
            30..=34 => {
                // A memory access (may trap — both engines must
                // agree).
                let offset = rng.below(0x1_0000) as u32;
                let align = 2u8;
                // A store needs [address, value] — both i32 — on the
                // stack (the real and the virtual agree).
                let can_store = stack.len() >= 2
                    && top == Some(GenType::I32)
                    && stack[stack.len() - 2] == GenType::I32;
                if rng.below(2) == 0 && can_store {
                    out.extend_from_slice(&[0x36]); // i32.store
                    out.push(align);
                    let mut e = Emitter { bytes: out.clone() };
                    e.u32_leb(offset);
                    out.clear();
                    out.extend_from_slice(&e.bytes);
                    stack.pop();
                    stack.pop();
                } else {
                    out.extend_from_slice(&[0x41]);
                    let addr = rng.below(0x1_0000) as i32;
                    let mut e = Emitter { bytes: out.clone() };
                    e.i32_leb(addr);
                    out.clear();
                    out.extend_from_slice(&e.bytes);
                    out.extend_from_slice(&[0x28, align]); // i32.load
                    let mut e = Emitter { bytes: out.clone() };
                    e.u32_leb(offset);
                    out.clear();
                    out.extend_from_slice(&e.bytes);
                    stack.push(GenType::I32);
                }
            }
            35..=44 => {
                // Local access (locals: params + 2 i32 + i64 + f32 +
                // f64 → indices are type-known).
                let which = rng.below(3);
                // The locals layout (beyond the params): 2×i32, then
                // i64, then f32, then f64 — the indices must agree
                // with the emitted locals runs.
                let index = match which {
                    0 => params.len() as u8,     // i32 local A
                    1 => params.len() as u8 + 2, // i64 local
                    _ => params.len() as u8 + 3, // f32 local
                };
                let ty = match which {
                    1 => GenType::I64,
                    2 => GenType::F32,
                    _ => GenType::I32,
                };
                match rng.below(3) {
                    0 => {
                        out.extend_from_slice(&[0x20, index]); // local.get
                        stack.push(ty);
                    }
                    1 => {
                        if top == Some(ty) {
                            out.extend_from_slice(&[0x21, index]); // local.set
                            stack.pop();
                        }
                    }
                    _ => {
                        if top == Some(ty) {
                            out.extend_from_slice(&[0x22, index]); // local.tee
                        }
                    }
                }
            }
            45..=49 => {
                // Global access (global 0 = mut i32, global 1 = mut f32).
                if rng.below(2) == 0 {
                    out.extend_from_slice(&[0x23, 0x00]); // global.get 0
                    stack.push(GenType::I32);
                } else if top == Some(GenType::I32) {
                    out.extend_from_slice(&[0x24, 0x00]); // global.set 0
                    stack.pop();
                }
            }
            50..=59 => {
                // Control: a typed block with a br_if (nesting-safe:
                // the block's own scope is generated as a short
                // inner sequence with the entry stack preserved).
                if depth_budget > 0 {
                    let has_result = rng.below(2) == 0;
                    let blockty: u8 = if has_result { 0x7F } else { 0x40 };
                    out.extend_from_slice(&[0x02, blockty]);
                    // The block body: filler constants, ALL dropped
                    // (a block must leave exactly its result types).
                    let inner = 2 + rng.below(4);
                    for _ in 0..inner {
                        out.extend_from_slice(&[0x41]);
                        let mut e = Emitter { bytes: out.clone() };
                        e.i32_leb(rng.next() as i32);
                        out.clear();
                        out.extend_from_slice(&e.bytes);
                        out.push(0x1A); // drop
                    }
                    if has_result {
                        // The result i32, then a br_if 0: BOTH paths
                        // leave the result (the taken branch
                        // transfers it; the fall-through keeps it —
                        // no trailing drop, which validation would
                        // check on the not-taken path).
                        out.extend_from_slice(&[0x41]);
                        let mut e = Emitter { bytes: out.clone() };
                        e.i32_leb(rng.next() as i32);
                        out.clear();
                        out.extend_from_slice(&e.bytes);
                        out.extend_from_slice(&[0x41, 0x01, 0x0D, 0x00]);
                        stack.push(GenType::I32);
                    } else {
                        // A not-taken br_if 0 (the condition is
                        // consumed; nothing remains).
                        out.extend_from_slice(&[0x41, 0x00, 0x0D, 0x00]);
                    }
                    out.push(0x0B); // end
                }
            }
            60..=69 => {
                // Calls (callable functions: f0 []->[i32]; f1
                // [i32]->[i32]).
                if !callable.is_empty() {
                    let f = callable[rng.below(callable.len() as u64) as usize];
                    if f == 1 {
                        if top == Some(GenType::I32) {
                            out.extend_from_slice(&[0x10, 0x01]);
                            // i32 -> i32: net stack unchanged.
                        }
                    } else {
                        out.extend_from_slice(&[0x10, 0x00]);
                        stack.push(GenType::I32);
                    }
                }
            }
            70..=79 => {
                // if/else (needs an i32 condition).
                if top == Some(GenType::I32) {
                    stack.pop();
                    out.extend_from_slice(&[0x04, 0x40]); // if (void)
                    out.extend_from_slice(&[0x41]);
                    let mut e = Emitter { bytes: out.clone() };
                    e.i32_leb(rng.next() as i32);
                    out.clear();
                    out.extend_from_slice(&e.bytes);
                    out.push(0x1A); // drop
                    out.push(0x05); // else
                    out.extend_from_slice(&[0x41]);
                    let mut e = Emitter { bytes: out.clone() };
                    e.i32_leb(rng.next() as i32);
                    out.clear();
                    out.extend_from_slice(&e.bytes);
                    out.push(0x1A); // drop
                    out.push(0x0B); // end
                }
            }
            80..=89 => {
                // select (needs two same-typed operands + i32).
                if stack.len() >= 3 && top == Some(GenType::I32) {
                    let a = stack[stack.len() - 2];
                    let b = stack[stack.len() - 3];
                    if a == b {
                        out.push(0x1B);
                        stack.truncate(stack.len() - 3);
                        stack.push(a);
                    }
                }
            }
            _ => {
                // drop / nop / misc.
                if top.is_some() && rng.below(2) == 0 {
                    out.push(0x1A);
                    stack.pop();
                } else {
                    out.push(0x01); // nop
                }
            }
        }
    }
    // The epilogue: reconcile to the result type.
    if let Some(&want) = results.last() {
        while stack.last() != Some(&want) && !stack.is_empty() {
            out.push(0x1A); // drop
            stack.pop();
        }
        if stack.is_empty() {
            match want {
                GenType::I32 => out.extend_from_slice(&[0x41, 0x00]),
                GenType::I64 => out.extend_from_slice(&[0x42, 0x00]),
                GenType::F32 => out.extend_from_slice(&[0x43, 0, 0, 0, 0]),
                GenType::F64 => out.extend_from_slice(&[0x44, 0, 0, 0, 0, 0, 0, 0, 0]),
            }
            stack.push(want);
        }
        // Drop everything (the extras below and the result), then
        // re-push one i32 of the result type.
        if stack.len() > 1 {
            for _ in 0..stack.len() {
                out.push(0x1A);
            }
            out.extend_from_slice(&[0x41, 0x00]);
            stack.truncate(1);
        }
    } else {
        while !stack.is_empty() {
            out.push(0x1A);
            stack.pop();
        }
    }
    // The function's closing end.
    out.push(0x0B);
}

/// Emits a numeric operation over the top operands (the caller has
/// verified the operand shape; the virtual stack stays in step).
fn emit_numeric(
    rng: &mut Rng,
    out: &mut Vec<u8>,
    stack: &mut Vec<GenType>,
    ty: GenType,
    unop: bool,
) {
    match (ty, unop) {
        (GenType::I32, true) => {
            let op = match rng.below(3) {
                0 => 0x67, // clz
                1 => 0x68, // ctz
                _ => 0x69, // popcnt
            };
            out.push(op);
        }
        (GenType::I32, false) => {
            let op = match rng.below(11) {
                0 => 0x6A, // add
                1 => 0x6B, // sub
                2 => 0x6C, // mul
                3 => 0x6D, // div_s
                4 => 0x6E, // div_u
                5 => 0x6F, // rem_s
                6 => 0x70, // rem_u
                7 => 0x71, // and
                8 => 0x72, // or
                9 => 0x74, // shl
                _ => 0x77, // rotl
            };
            out.push(op);
            stack.pop();
        }
        (GenType::I64, false) => {
            let op = match rng.below(5) {
                0 => 0x7C, // add
                1 => 0x7D, // sub
                2 => 0x7E, // mul
                3 => 0x7F, // div_s
                _ => 0x80, // div_u
            };
            out.push(op);
            stack.pop();
        }
        (GenType::F32, true) => {
            let op = match rng.below(3) {
                0 => 0x8B, // abs
                1 => 0x8C, // neg
                _ => 0x91, // sqrt
            };
            out.push(op);
        }
        (GenType::F32, false) => {
            let op = match rng.below(4) {
                0 => 0x92, // add
                1 => 0x93, // sub
                2 => 0x94, // mul
                _ => 0x95, // div
            };
            out.push(op);
            stack.pop();
        }
        (GenType::F64, true) => {
            let op = match rng.below(2) {
                0 => 0x99, // abs
                _ => 0x9F, // sqrt
            };
            out.push(op);
        }
        (GenType::F64, false) => {
            let op = match rng.below(2) {
                0 => 0xA0, // add
                _ => 0xA2, // mul
            };
            out.push(op);
            stack.pop();
        }
        // The caller never requests an i64 unop (none exists in the
        // emitted set).
        (GenType::I64, true) => unreachable!("no i64 unop in the emitted set"),
    }
}

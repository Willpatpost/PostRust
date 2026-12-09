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

    let table = store.define_table(10, Some(20));
    out.insert("table".to_string(), Extern::Table(table));
    let memory = store.define_memory(1, Some(2));
    out.insert("memory".to_string(), Extern::Memory(memory));
    out
}

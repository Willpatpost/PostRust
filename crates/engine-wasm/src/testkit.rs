//! The unit-test binary builder (cfg(test) only): assembles
//! WebAssembly 1.0 binaries section by section with computed LEB128
//! sizes, so the decode/validate batteries write readable structural
//! cases instead of opaque byte strings.

/// A module under construction.
pub struct Bin {
    /// The bytes so far (starting with the canonical header).
    pub bytes: Vec<u8>,
}

impl Bin {
    /// A new module with the canonical magic+version header.
    pub fn new() -> Bin {
        Bin {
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

    /// The finished binary.
    pub fn finish(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    /// The type-section payload for `n` signatures of the given
    /// param/result shape.
    pub fn type_section_payload(params: &[u8], results: &[u8]) -> Vec<u8> {
        let mut payload = vec![0x01, 0x60, params.len() as u8];
        payload.extend_from_slice(params);
        payload.push(results.len() as u8);
        payload.extend_from_slice(results);
        payload
    }

    /// The function+code section payloads for one function of type 0
    /// with the given body bytes (locals vector prepended
    /// automatically: none).
    pub fn func_code(body: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let funcs = vec![0x01, 0x00];
        let mut code = vec![0x01];
        let full_len = 1 + body.len();
        code.push(full_len as u8);
        code.push(0x00); // no local runs
        code.extend_from_slice(body);
        (funcs, code)
    }
}

impl Default for Bin {
    fn default() -> Bin {
        Bin::new()
    }
}

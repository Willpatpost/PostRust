//! Software model of the first guest-record line touched per decision.
//! Replay only. A 32 KiB, eight-way LRU with 64-byte lines and a
//! line-aligned array base. This excludes other data and instructions.
pub struct Locality {
    sets: [[usize; 8]; 64],
    pub misses: u64,
    pub accesses: u64,
}
impl Locality {
    pub fn new() -> Self {
        Self {
            sets: [[usize::MAX; 8]; 64],
            misses: 0,
            accesses: 0,
        }
    }
    pub fn visit(&mut self, offset: usize) {
        self.accesses += 1;
        let line = offset / 64;
        let set = &mut self.sets[line % 64];
        let way = set.iter().position(|&tag| tag == line).unwrap_or_else(|| {
            self.misses += 1;
            7
        });
        set[..=way].rotate_right(1);
        set[0] = line;
    }
}

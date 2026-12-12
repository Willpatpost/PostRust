//! Sparse live membership. Consecutive sequence numbers share a word.
//! Empty words leave the table so space tracks peak live work, even
//! when one old obligation remains parked through millions of ticks.

use super::RemainingDepsHasherBuilder;
use crate::sha256::Sha256;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Unfinished {
    words: HashMap<u64, u64, RemainingDepsHasherBuilder>,
    count: usize,
}

impl Unfinished {
    pub(super) fn reserve_ids(
        &mut self,
        ids: usize,
    ) -> Result<(), std::collections::TryReserveError> {
        // A dense run may straddle an extra word at the frontier.
        if ids > 0 {
            self.words.try_reserve(ids.div_ceil(64) + 1)?;
        }
        Ok(())
    }

    pub(super) fn len(&self) -> usize {
        self.count
    }

    pub(super) fn contains(&self, &seq: &u64) -> bool {
        self.words
            .get(&(seq >> 6))
            .is_some_and(|bits| bits & (1 << (seq & 63)) != 0)
    }

    pub(super) fn insert(&mut self, seq: u64) -> bool {
        let bits = self.words.entry(seq >> 6).or_default();
        let bit = 1 << (seq & 63);
        if *bits & bit != 0 {
            return false;
        }
        *bits |= bit;
        self.count += 1;
        true
    }

    pub(super) fn remove(&mut self, &seq: &u64) {
        let key = seq >> 6;
        let bits = self.words.get_mut(&key).expect("live sequence word");
        let bit = 1 << (seq & 63);
        debug_assert_ne!(*bits & bit, 0);
        *bits &= !bit;
        self.count -= 1;
        if *bits == 0 {
            self.words.remove(&key);
        }
    }

    /// Only the compacted fingerprint enumerates this index. Restore
    /// canonical seq order here, away from scheduling and execution.
    pub(super) fn digest(&self) -> [u8; 32] {
        let mut entries: Vec<_> = self.words.iter().collect();
        entries.sort_unstable_by_key(|entry| *entry.0);
        let mut hasher = Sha256::new();
        for (&key, &word) in entries {
            let mut bits = word;
            while bits != 0 {
                let seq = (key << 6) + u64::from(bits.trailing_zeros());
                hasher.update(&seq.to_le_bytes());
                bits &= bits - 1;
            }
        }
        hasher.finish()
    }
}

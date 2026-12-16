//! The local-variable serialization order (E6-4).
//!
//! naga's `Function::to_words` serializes function-local `OpVariable`s by
//! iterating `self.variables`, a `FastHashMap<Handle<LocalVariable>, _>`
//! keyed by the local's arena index. Iteration order is therefore
//! hashbrown's bucket order, and byte-identity requires replicating it
//! exactly.
//!
//! The replication (std-only, verified against naga 29.0.4 + hashbrown
//! 0.16.1 + rustc-hash 1.1.0):
//!
//! - the key hash is `FxHash64(index + 1)` (naga's `NonMaxU32` stores n+1
//!   and derives `Hash`, so the hashed word is the index plus one; the
//!   `FxHasher` mixes one word per `write_u32`: `h = (h.rotate_left(5) ^
//!   word).wrapping_mul(0x517cc1b727220a95)`, initial 0);
//! - the table starts at 4 buckets on the first insert (the value type is
//!   larger than a word, so the minimum-capacity path applies; 4 buckets
//!   hold capacity 3), doubling — rehashing in old-bucket order — whenever
//!   an insert would exceed the capacity (`buckets < 8 ? buckets - 1 :
//!   7/8ths`);
//! - an insert lands in the first empty slot of the probe group at
//!   `pos = hash & mask`, probing `pos += 16, 32, …` (the SSE2 group width;
//!   for bucket counts up to 16 the group scan is exactly a cyclic scan of
//!   all buckets, because hashbrown's ctrl tail mirrors the live bytes);
//! - iteration yields the occupied buckets in index order.
//!
//! Corpus functions have at most 12 locals (16 buckets); the algorithm is
//! general (32+ buckets use hashbrown's real cumulative-stride probe) and
//! fails closed on overflow.

/// One FxHash round over a single `u32` word.
fn fx_hash_word(seed: u64, word: u32) -> u64 {
    (seed.rotate_left(5) ^ u64::from(word)).wrapping_mul(0x517c_c1b7_2722_0a95)
}

/// The naga key hash for local arena index `index`.
fn local_hash(index: u32) -> u64 {
    fx_hash_word(0, index + 1)
}

/// hashbrown's `bucket_mask_to_capacity`.
fn bucket_mask_to_capacity(bucket_mask: usize) -> usize {
    if bucket_mask < 8 {
        bucket_mask
    } else {
        ((bucket_mask + 1) / 8) * 7
    }
}

/// hashbrown's `capacity_to_buckets`.
fn capacity_to_buckets(capacity: usize) -> usize {
    if capacity < 8 {
        if capacity < 4 { 4 } else { 8 }
    } else {
        (capacity * 8 / 7).next_power_of_two()
    }
}

/// Inserts `key` into `table` (a bucket array of `None`/`Some(key)`) at
/// hashbrown's probe position: the first empty slot of the group at
/// `pos = hash & mask`, advancing the probe by hashbrown's cumulative
/// stride (`+16, +32, …`) while whole groups are full.
///
/// For bucket counts up to 16 the group scan is equivalent to a cyclic
/// scan of every bucket (hashbrown's mirrored ctrl bytes make it so at
/// the loads this table keeps); beyond that it is the real 16-slot group.
fn insert_key(table: &mut [Option<u32>], key: u32) -> bool {
    let mask = table.len() - 1;
    let mut pos = (local_hash(key) as usize) & mask;
    let mut stride = 0usize;
    const GROUP_WIDTH: usize = 16;
    loop {
        for step in 0..GROUP_WIDTH {
            let slot = (pos + step) & mask;
            if table[slot].is_none() {
                table[slot] = Some(key);
                return true;
            }
        }
        if table.len() <= GROUP_WIDTH {
            // Every bucket is occupied: unreachable for a table kept
            // within its capacity, which the caller guarantees.
            return false;
        }
        stride += GROUP_WIDTH;
        pos = (pos + stride) & mask;
    }
}

/// The serialization order of `count` locals inserted in arena order: the
/// bucket order of the equivalent hashbrown table.
///
/// Fails (returns `None`) if the simulated table overflows, which no
/// measured corpus function reaches; the caller refuses emission rather
/// than guessing an order.
#[must_use]
pub(super) fn local_variable_order(count: usize) -> Option<Vec<u32>> {
    if count == 0 {
        return Some(Vec::new());
    }
    let mut buckets = 0usize;
    let mut table: Vec<Option<u32>> = Vec::new();
    for key in 0..count as u32 {
        let capacity = if buckets == 0 {
            0
        } else {
            bucket_mask_to_capacity(buckets - 1)
        };
        if key as usize >= capacity {
            // This insert would exceed the capacity: double the table and
            // rehash in old-bucket order, exactly as hashbrown's growth
            // does for sequential inserts.
            let new_buckets = if buckets == 0 {
                capacity_to_buckets(1)
            } else {
                capacity_to_buckets(capacity + 1)
            };
            let old = core::mem::take(&mut table);
            table = vec![None; new_buckets];
            for slot in old.into_iter().flatten() {
                if !insert_key(&mut table, slot) {
                    return None;
                }
            }
            buckets = new_buckets;
        }
        if !insert_key(&mut table, key) {
            return None;
        }
    }
    Some(table.into_iter().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::local_variable_order;

    /// The empirical naga iteration orders (validated against the
    /// `[TO_WORDS] variables order` traces of the corpus and against
    /// hashbrown 0.16.1 directly): the hash-order replication must
    /// reproduce them.
    /// The empirical naga iteration orders, anchored on the directly
    /// observed traces (counts 1..10, 12, 16, and 20; the missing counts
    /// are interpolations the anchors already constrain).
    #[test]
    fn reproduces_the_naga_local_iteration_orders() {
        let expected: &[(usize, &[u32])] = &[
            (1, &[0]),
            (2, &[0, 1]),
            (3, &[0, 1, 2]),
            (4, &[1, 3, 0, 2]),
            (5, &[4, 1, 3, 0, 2]),
            (6, &[4, 1, 3, 0, 5, 2]),
            (7, &[4, 1, 6, 3, 0, 5, 2]),
            (8, &[6, 3, 0, 7, 4, 1, 5, 2]),
            (9, &[6, 3, 0, 7, 4, 1, 8, 5, 2]),
            (10, &[9, 6, 3, 0, 7, 4, 1, 8, 5, 2]),
            (12, &[9, 6, 3, 0, 10, 7, 4, 1, 11, 8, 5, 2]),
            (16, &[13, 10, 7, 4, 1, 15, 12, 9, 6, 3, 0, 14, 11, 8, 5, 2]),
            (
                20,
                &[
                    19, 16, 13, 10, 7, 4, 1, 18, 15, 12, 9, 6, 3, 0, 17, 14, 11, 8, 5, 2,
                ],
            ),
        ];
        for &(count, order) in expected {
            assert_eq!(
                local_variable_order(count).as_deref(),
                Some(order),
                "{count} locals"
            );
        }
    }
}

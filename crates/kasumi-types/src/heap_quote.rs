//! The allocator policy shared by Kasumi's typed memory quotes. It is a
//! conservative admission charge, not an RSS bound. Requalify it with Rust,
//! Serde, serde_json or allocator changes.
use std::mem::size_of;

/// The charge for one heap allocation: `bytes` rounded up to a power of two,
/// plus 64 bytes of allocator overhead. An empty allocation is free, and `None`
/// means that no allocation of this size can exist.
pub fn allocation(bytes: u64) -> Option<u64> {
    if bytes == 0 {
        return Some(0);
    }
    if bytes > isize::MAX as u64 {
        return None;
    }
    bytes.checked_next_power_of_two()?.checked_add(64)
}

/// The charge for a `BTreeMap<K, V>` (or a set, with `V = ()`) decoded from
/// `entries` inputs. Rust's B=6 nodes hold 11 keys and values, and 12 child
/// pointers plus four pointer widths of header and alignment. One whole
/// internal node per input entry also covers sparse nodes and duplicates.
pub fn btree<K, V>(entries: usize) -> Option<u64> {
    let node = size_of::<K>()
        .checked_add(size_of::<V>())?
        .checked_mul(11)?
        .checked_add(16 * size_of::<usize>())?;
    allocation(u64::try_from(node).ok()?)?.checked_mul(u64::try_from(entries).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocations_round_up_and_refuse_impossible_sizes() {
        assert_eq!(allocation(0), Some(0));
        assert_eq!(allocation(1), Some(65));
        assert_eq!(allocation(64), Some(128));
        assert_eq!(allocation(65), Some(192));
        assert_eq!(allocation(isize::MAX as u64), Some((1 << 63) + 64));
        assert_eq!(allocation(isize::MAX as u64 + 1), None);
        assert_eq!(allocation(u64::MAX), None);
    }

    #[test]
    fn trees_charge_one_whole_node_per_entry() {
        let node = 11 * size_of::<(u64, u64)>() + 16 * size_of::<usize>();
        assert_eq!(btree::<u64, u64>(0), Some(0));
        assert_eq!(
            btree::<u64, u64>(3),
            allocation(node as u64).map(|charge| 3 * charge)
        );
        assert_eq!(btree::<u64, u64>(usize::MAX), None);
    }
}

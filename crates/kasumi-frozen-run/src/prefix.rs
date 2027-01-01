//! Block-local front coding. The cache always contains canonical complete rows.
use super::*;

/// One additional u16 per row is the largest possible encoding overhead.
pub(super) fn max_encoded_len(raw: usize) -> usize {
    raw + 2 * (raw / ROW_HEADER)
}

/// Adjacent index keys often share a long collection or account prefix.
/// Little-endian words put the first differing byte in the low bits.
fn shared_prefix(a: &[u8], b: &[u8]) -> usize {
    let len = a.len().min(b.len());
    let (left, tail) = a[..len].as_chunks::<8>();
    let (right, rest) = b[..len].as_chunks::<8>();
    for (i, (&x, &y)) in left.iter().zip(right).enumerate() {
        let diff = u64::from_le_bytes(x) ^ u64::from_le_bytes(y);
        if diff != 0 {
            return i * 8 + diff.trailing_zeros() as usize / 8;
        }
    }
    len - tail.len() + tail.iter().zip(rest).take_while(|(x, y)| x == y).count()
}

pub(super) fn encode_into(mut rows: &[u8], encoded: &mut Vec<u8>) -> io::Result<()> {
    encoded.clear();
    encoded.reserve_exact(max_encoded_len(rows.len()));
    let mut previous: &[u8] = &[];
    while !rows.is_empty() {
        let mut header = take(&mut rows, ROW_HEADER)?;
        let key_len = u16_from(&mut header)?;
        let value_len = u32_from(&mut header)?;
        if key_len > MAX_KEY || value_len > MAX_VALUE {
            return Err(invalid("sorted-run row exceeds limits"));
        }
        let row = take(&mut rows, key_len + value_len)?;
        let key = &row[..key_len];
        let shared = shared_prefix(key, previous);
        encoded.extend_from_slice(&(shared as u16).to_le_bytes());
        encoded.extend_from_slice(&((key_len - shared) as u16).to_le_bytes());
        encoded.extend_from_slice(&(value_len as u32).to_le_bytes());
        encoded.extend_from_slice(&row[shared..]);
        previous = key;
    }
    Ok(())
}

/// Expand, verify and index a prefix-coded block into the caller's buffers.
pub(super) fn decode_into(
    mut input: &[u8],
    raw_len: usize,
    first: &[u8],
    last: &[u8],
    rows: &mut Vec<u8>,
    offsets: &mut Vec<u16>,
) -> io::Result<()> {
    debug_assert!(raw_len <= BLOCK_TARGET);
    rows.clear();
    rows.reserve_exact(raw_len);
    offsets.clear();
    let mut previous_key = 0..0;
    while !input.is_empty() {
        let mut header = take(&mut input, ROW_HEADER + 2)?;
        let shared = u16_from(&mut header)?;
        let suffix_len = u16_from(&mut header)?;
        let value_len = u32_from(&mut header)?;
        let key_len = shared + suffix_len;
        if shared > previous_key.len() || key_len > MAX_KEY || value_len > MAX_VALUE {
            return Err(invalid("invalid sorted-run key prefix or row length"));
        }
        let tail = take(&mut input, suffix_len + value_len)?;
        let suffix = &tail[..suffix_len];
        if ROW_HEADER + key_len + value_len > raw_len - rows.len() {
            return Err(invalid(
                "sorted-run prefix expands past the authenticated length",
            ));
        }
        // Both keys share the copied prefix, even if the writer could have
        // copied more. Their remaining suffixes determine strict byte order.
        let ordered = if rows.is_empty() {
            suffix == first
        } else {
            suffix > &rows[previous_key.start + shared..previous_key.end]
        };
        if !ordered {
            return Err(invalid("sorted-run keys or first boundary differ"));
        }
        offsets.push(rows.len() as u16);
        rows.extend_from_slice(&(key_len as u16).to_le_bytes());
        rows.extend_from_slice(&(value_len as u32).to_le_bytes());
        let key_start = rows.len();
        rows.extend_from_within(previous_key.start..previous_key.start + shared);
        rows.extend_from_slice(tail);
        previous_key = key_start..key_start + key_len;
    }
    if rows.len() != raw_len {
        return Err(invalid("sorted-run prefix expanded length differs"));
    }
    if offsets.is_empty() || &rows[previous_key] != last {
        return Err(invalid("sorted-run last boundary differs"));
    }
    Ok(())
}

#[test]
fn shared_prefix_handles_every_byte_position_and_partial_words() {
    let a: Vec<_> = (0..MAX_KEY).map(|i| i as u8).collect();
    let mut b = a.clone();
    for n in [0, 1, 7, 8, 9, 15, 16, 17, MAX_KEY] {
        assert_eq!(shared_prefix(&a[..n], &b), n);
        assert_eq!(shared_prefix(&a, &b[..n]), n);
        for i in 0..n {
            b[i] ^= 0x80;
            assert_eq!(shared_prefix(&a[..n], &b), i);
            b[i] ^= 0x80;
        }
    }
}

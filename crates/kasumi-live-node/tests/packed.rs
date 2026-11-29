#[path = "../src/packed.rs"]
mod packed;

#[test]
fn mixed_size_rows_bound_both_complete_bytes_and_retained_vec_capacity() {
    let mut page = Vec::new();
    let large = vec![7; 20 << 20];
    for (key, value) in [
        (b"a", &large[..]),
        (b"b", &large[..]),
        (b"c", &large[..1 << 20]),
    ] {
        packed::append_row(&mut page, key, value).unwrap();
        assert!(page.capacity() <= packed::MAX_RANGE_BYTES);
    }
    assert_eq!(page.len(), (41 << 20) + 27);
    let remaining = packed::MAX_RANGE_BYTES - page.len() - 8;
    packed::append_row(&mut page, b"", &vec![1; remaining]).unwrap();
    assert_eq!(page.len(), packed::MAX_RANGE_BYTES);
    assert_eq!(page.capacity(), packed::MAX_RANGE_BYTES);
    assert!(packed::append_row(&mut page, b"", b"").is_err());
    assert_eq!(page.len(), packed::MAX_RANGE_BYTES);
}

#[test]
fn appended_rows_read_back_in_order_and_a_cut_page_ends_early() {
    let mut page = Vec::new();
    let rows: [(&[u8], &[u8]); 3] = [(b"", b""), (b"a", b"1"), (&[0xff; 5], &[7; 300])];
    for (key, value) in rows {
        packed::append_row(&mut page, key, value).unwrap();
    }
    assert_eq!(packed::rows(&page).collect::<Vec<_>>(), rows);
    assert_eq!(packed::rows(&page[..page.len() - 1]).count(), 2);
}

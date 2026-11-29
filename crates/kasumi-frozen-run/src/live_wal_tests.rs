use super::*;
use std::fs::OpenOptions;
use std::path::Path;

const BASE: u64 = 41;
const ROOT: [u8; 32] = [0x13; 32];

fn writable(path: &Path) -> File {
    OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

fn create() -> (tempfile::NamedTempFile, Wal) {
    let file = tempfile::NamedTempFile::new().unwrap();
    let wal = Wal::initialize(writable(file.path()), BASE, ROOT).unwrap();
    (file, wal)
}

#[test]
fn recovers_binary_puts_deletes_duplicates_and_empty_batches_in_order() {
    let (file, mut wal) = create();
    let value = vec![0xba; 4096];
    let first = [
        WalOp::Put(&[0xff, 0], &value),
        WalOp::Delete(b""),
        WalOp::Put(b"", b""),
        WalOp::Delete(&[0xff, 0]),
    ];
    assert_eq!(wal.syncs(), 1);
    assert_eq!(wal.append(&first).unwrap(), BASE + 1);
    assert!(wal.len() < 256);
    assert_eq!(wal.append(&[]).unwrap(), BASE + 2);
    assert_eq!(wal.syncs(), 3);
    drop(wal);
    let mut seqs = Vec::new();
    let mut wal = Wal::open(writable(file.path()), BASE, ROOT, false, |seq, ops| {
        seqs.push(seq);
        if seq == BASE + 1 {
            assert_eq!(ops, &first);
        } else {
            assert!(ops.is_empty());
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(seqs, [BASE + 1, BASE + 2]);
    assert_eq!(wal.syncs(), 1);
    assert_eq!(wal.append(&[WalOp::Delete(b"x")]).unwrap(), BASE + 3);
}

#[test]
fn every_truncated_batch_exposes_only_its_complete_predecessors() {
    let (source, mut wal) = create();
    let first = [WalOp::Put(b"alpha", b"\x01\x00\xff"), WalOp::Delete(b"x")];
    let second = [WalOp::Put(b"beta", &[7; 2048])];
    wal.append(&first).unwrap();
    let first_end = wal.len() as usize;
    wal.append(&second).unwrap();
    let image = std::fs::read(source.path()).unwrap();
    drop(wal);
    let tmp = tempfile::NamedTempFile::new().unwrap();
    for cut in WAL_HEADER..=image.len() {
        std::fs::write(tmp.path(), &image[..cut]).unwrap();
        let mut observed = Vec::new();
        let (seq, end, _, _) = read_frames(&writable(tmp.path()), BASE, ROOT, false, |seq, ops| {
            observed.push(seq);
            if seq == BASE + 1 {
                assert_eq!(ops, &first);
            } else {
                assert_eq!(ops, &second);
            }
            Ok(())
        })
        .unwrap();
        let expected = usize::from(cut >= first_end) + usize::from(cut == image.len());
        assert_eq!(observed.len(), expected, "cut {cut}");
        assert_eq!(seq, BASE + expected as u64);
        assert_eq!(end as usize, [WAL_HEADER, first_end, image.len()][expected]);
    }
    std::fs::write(tmp.path(), &image[..image.len() - 1]).unwrap();
    let mut opened = Wal::open(writable(tmp.path()), BASE, ROOT, false, |_, _| Ok(())).unwrap();
    assert_eq!(opened.len() as usize, first_end);
    assert_eq!(opened.syncs(), 1);
    assert_eq!(std::fs::metadata(tmp.path()).unwrap().len(), opened.len());
    opened.append(&[WalOp::Put(b"replacement", b"")]).unwrap();
    Wal::open(writable(tmp.path()), BASE, ROOT, false, |sequence, ops| {
        if sequence == BASE + 2 {
            assert_eq!(ops, &[WalOp::Put(b"replacement", b"")]);
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn every_single_byte_corruption_of_a_complete_file_fails_closed_without_truncating() {
    let (source, mut wal) = create();
    wal.append(&[WalOp::Delete(b"k")]).unwrap();
    wal.append(&[WalOp::Put(b"key", &[0x73; 1024])]).unwrap();
    let mut image = std::fs::read(source.path()).unwrap();
    let tmp = tempfile::NamedTempFile::new().unwrap();
    for index in 0..image.len() {
        image[index] ^= 1;
        std::fs::write(tmp.path(), &image).unwrap();
        assert!(
            Wal::open(writable(tmp.path()), BASE, ROOT, false, |_, _| Ok(())).is_err(),
            "byte {index}"
        );
        assert_eq!(
            std::fs::metadata(tmp.path()).unwrap().len(),
            image.len() as u64
        );
        image[index] ^= 1;
    }
    assert!(
        Wal::open(
            writable(source.path()),
            BASE + 1,
            ROOT,
            false,
            |_, _| Ok(())
        )
        .is_err()
    );
    assert!(Wal::open(writable(source.path()), BASE, [7; 32], false, |_, _| Ok(())).is_err());
    assert!(Wal::initialize(writable(source.path()), BASE, ROOT).is_err());
}

#[test]
fn invalid_operations_are_refused_before_effect_and_sync_failure_fences_the_writer() {
    let (file, mut wal) = create();
    let end = wal.len();
    for ops in [
        vec![WalOp::Delete(&[0; MAX_KEY + 1])],
        vec![WalOp::Delete(b""); MAX_WAL_BATCH_OPS + 1],
    ] {
        assert_eq!(
            wal.append(&ops).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
    let largest = vec![0; MAX_VALUE];
    assert_eq!(
        wal.append(&[WalOp::Put(b"a", &largest), WalOp::Put(b"b", &largest)])
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!((wal.len(), wal.syncs(), wal.is_fenced()), (end, 1, false));
    let res = wal.append_with(
        &[WalOp::Put(b"a", b"durability uncertain")],
        |_, file, _, frame| {
            file.write_all(frame)?;
            Err(io::Error::other("injected sync failure"))
        },
    );
    assert!(res.is_err());
    assert!(wal.is_fenced());
    assert!(wal.append(&[WalOp::Delete(b"a")]).is_err());
    assert_eq!(wal.sequence(), BASE);
    assert_eq!(wal.syncs(), 1);
    drop(wal);
    let opened = Wal::open(writable(file.path()), BASE, ROOT, false, |_, ops| {
        assert_eq!(ops, &[WalOp::Put(b"a", b"durability uncertain")]);
        Ok(())
    })
    .unwrap();
    assert_eq!((opened.sequence(), opened.syncs()), (BASE + 1, 1));
}

#[test]
fn authenticated_invalid_encoding_is_rejected_before_callback_or_large_allocation() {
    let (file, _) = create();
    let cases: &[(&[u8], usize, usize, bool)] = &[
        (&[0x81, 0], 1, 2, false),    // noncanonical key length
        (&[2, 3, b'a'], 1, 3, false), // incomplete value
        (&[1, 1], 1, 2, false),       // trailing op
        (&[0], 1, 300, true),         // invalid LZ4 block
        (&[1], 1, MAX_WAL_BATCH_BYTES + 1, true),
        (&[1], MAX_WAL_BATCH_OPS + 1, 1, false),
    ];
    for &(stored, count, raw, compressed) in cases {
        let head = frame_header(
            &generation_digest(&wal_header(BASE, ROOT)),
            BASE + 1,
            count,
            raw,
            stored.len(),
            compressed,
        );
        let digest = frame_digest(&head, stored);
        let mut image = wal_header(BASE, ROOT).to_vec();
        image.extend_from_slice(&head);
        image.extend_from_slice(stored);
        image.extend_from_slice(&digest);
        std::fs::write(file.path(), &image).unwrap();
        assert!(
            Wal::open(writable(file.path()), BASE, ROOT, false, |_, _| panic!(
                "invalid batch reached visitor"
            ))
            .is_err()
        );
        assert_eq!(std::fs::read(file.path()).unwrap(), image);
    }
}

#[test]
fn compressed_frame_header_rejects_impossible_expansion_lengths() {
    let previous = generation_digest(&wal_header(BASE, ROOT));
    let packed = 16;
    let header = |raw| frame_header(&previous, BASE + 1, 1, raw, packed, true);
    // The ratio is only a necessary condition. Payload validation follows
    // for any header whose lengths remain possible.
    assert!(parse_header(&header(packed * 255), &previous, BASE + 1).is_ok());
    assert!(parse_header(&header(packed * 255 + 1), &previous, BASE + 1).is_err());
}

#[test]
fn transplanted_valid_frames_fail_for_a_different_generation_or_predecessor() {
    let (source, mut left) = create();
    left.append(&[WalOp::Delete(b"left")]).unwrap();
    let left_boundary = left.len() as usize;
    left.append(&[WalOp::Put(b"large", &[17; 2048])]).unwrap();
    let image = std::fs::read(source.path()).unwrap();
    for (root, first) in [
        (ROOT, b"right".as_slice()),
        ([0x37; 32], b"left".as_slice()),
    ] {
        let target = tempfile::NamedTempFile::new().unwrap();
        let mut other = Wal::initialize(writable(target.path()), BASE, root).unwrap();
        other.append(&[WalOp::Delete(first)]).unwrap();
        drop(other);
        let before = std::fs::read(target.path()).unwrap();
        let mut writer = OpenOptions::new().append(true).open(target.path()).unwrap();
        // A checksum-valid but misplaced frame header must also fail as a short tail.
        writer
            .write_all(&image[left_boundary..left_boundary + HEADER])
            .unwrap();
        assert!(Wal::open(writable(target.path()), BASE, root, false, |_, _| Ok(())).is_err());
        writer.write_all(&image[left_boundary + HEADER..]).unwrap();
        assert!(Wal::open(writable(target.path()), BASE, root, false, |_, _| Ok(())).is_err());
        assert_eq!(
            std::fs::metadata(target.path()).unwrap().len(),
            (before.len() + image.len() - left_boundary) as u64
        );
    }
}

#[test]
fn varying_batches_write_only_their_exact_frame_and_reuse_initialized_compression_space() {
    let (file, mut wal) = create();
    let large = vec![0x61; 8192];
    let small = vec![0x55; 256];
    let mut sizes = Vec::new();
    for (i, bytes) in [&large, &small, &small].into_iter().enumerate() {
        let before = wal.len();
        wal.append(&[WalOp::Put(b"k", bytes)]).unwrap();
        sizes.push(wal.len() - before);
        if i == 0 {
            assert!(
                wal.encoder.packed.len() >= HEADER + block::get_maximum_output_size(8192) + DIGEST
            );
            // Subsequent smaller encodings must not reinitialize this region.
            wal.encoder.packed[2048] = 0x93;
        } else {
            assert_eq!(wal.encoder.packed[2048], 0x93);
        }
    }
    assert!(sizes[1] < sizes[0] && sizes[1] == sizes[2]);
    assert_eq!(wal.len(), std::fs::metadata(file.path()).unwrap().len());
    drop(wal);
    let mut count = 0;
    Wal::open(writable(file.path()), BASE, ROOT, false, |_, ops| {
        let want = if count == 0 { &large } else { &small };
        assert_eq!(ops, &[WalOp::Put(b"k", want)]);
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 3);
}

#[test]
fn a_tolerated_torn_tail_must_be_able_to_begin_a_valid_frame() {
    let (file, mut wal) = create();
    wal.append(&[WalOp::Put(b"kept", b"value")]).unwrap();
    let kept = std::fs::read(file.path()).unwrap();
    drop(wal);
    let previous: [u8; DIGEST] = kept[kept.len() - DIGEST..].try_into().unwrap();
    let read = |image: &[u8], tolerant: bool| {
        std::fs::write(file.path(), image).unwrap();
        let result = Wal::read_sealed(&writable(file.path()), BASE, ROOT, tolerant, |_, _| Ok(()));
        assert_eq!(std::fs::read(file.path()).unwrap(), image);
        result.map_err(|e| e.to_string())
    };
    let with = |tail: &[u8]| [kept.as_slice(), tail].concat();
    let header = |count, raw, stored, compressed| {
        frame_header(&previous, BASE + 2, count, raw, stored, compressed)
    };

    // Header prefixes with a complete field that no frame may carry.
    let mut too_many_ops = header(1, 2, 2, false)[..16].to_vec();
    too_many_ops[12..16].copy_from_slice(&((MAX_WAL_BATCH_OPS + 1) as u32).to_le_bytes());
    let mut ops_beyond_length = header(1, 2, 2, false)[..20].to_vec();
    ops_beyond_length[12..16].copy_from_slice(&3u32.to_le_bytes());
    let mut unpacked_length_differs = header(1, 2, 2, false)[..24].to_vec();
    unpacked_length_differs[20..24].copy_from_slice(&5u32.to_le_bytes());
    // Three low bytes of the count already exceed the operation limit.
    let mut partial_count = header(1, 2, 2, false)[..12].to_vec();
    partial_count.extend_from_slice(&[0x01, 0x00, 0x01]);
    // An empty batch cannot have a nonzero raw length, however it ends.
    let mut empty_with_length = header(0, 0, 0, false)[..17].to_vec();
    empty_with_length[16] = 1;
    // With raw length two, a stored length ending in 3 can be neither the
    // raw length nor a shorter packed one.
    let mut stored_too_long = header(1, 2, 2, false)[..21].to_vec();
    stored_too_long[20] = 3;
    // One operation cannot fill 64 MiB, whether the header is cut or whole.
    let whole = header(1, MAX_WAL_BATCH_BYTES, MAX_WAL_BATCH_BYTES, false);
    assert_eq!(
        read(&with(&whole), true).unwrap_err(),
        "WAL tail fields out of bounds"
    );
    let mut one_op_too_long = header(1, 2, 2, false)[..20].to_vec();
    one_op_too_long[16..20].copy_from_slice(&(MAX_WAL_BATCH_BYTES as u32).to_le_bytes());
    for prefix in [
        too_many_ops,
        ops_beyond_length,
        unpacked_length_differs,
        partial_count,
        empty_with_length,
        stored_too_long,
        one_op_too_long,
    ] {
        assert_eq!(
            read(&with(&prefix), true).unwrap_err(),
            "WAL tail fields out of bounds"
        );
        assert_eq!(
            read(&with(&prefix), false).unwrap_err(),
            "incomplete WAL in read-only database"
        );
    }
    // A packed stored length must also meet the frame bounds' LZ4 ratio: at
    // least a 255th of the raw length, 275 bytes for 70,000. A cut stored
    // word whose three present bytes read 274 completes only to 274 or to at
    // least 2^24 + 274, neither of them within bounds. (The ratio is only a
    // necessary condition; genuine packed prefixes are checked below.)
    let mut cut = header(1, 70_000, 70_000, false)[..23].to_vec();
    cut[20..23].copy_from_slice(&274u32.to_le_bytes()[..3]);
    assert_eq!(
        read(&with(&cut), true).unwrap_err(),
        "WAL tail fields out of bounds"
    );

    // An authenticated header whose complete payload does not decode, with no
    // trailer or part of it, cannot become a valid frame.
    let garbage = [0x81, 0];
    let head = header(1, 2, 2, false);
    let digest = frame_digest(&head, &garbage);
    for trailer in [0, 5] {
        let image = with(&[&head[..], &garbage, &digest[..trailer]].concat());
        assert_eq!(
            read(&image, true).unwrap_err(),
            "WAL tail payload is not a valid batch"
        );
    }

    // An unpacked payload cut short whose first length is already invalid:
    // no later byte can make `80 00` a canonical varint.
    let head = header(1, 3, 3, false);
    let image = with(&[&head[..], &[0x80, 0x00]].concat());
    assert_eq!(
        read(&image, true).unwrap_err(),
        "WAL tail payload is not a valid batch"
    );
    // No completion of `80 80` is a key length within the limit.
    let head = header(1, 3, 3, false);
    let image = with(&[&head[..], &[0x80, 0x80]].concat());
    assert_eq!(
        read(&image, true).unwrap_err(),
        "WAL tail payload is not a valid batch"
    );
    // Operations whose least size cannot fit their batch exactly, in (count,
    // raw length, present bytes): a complete delete of the empty key with two
    // bytes over; a four-byte key; a one-byte key that leaves a byte over; a
    // first operation that leaves no byte for the second; a key of at least
    // 64 bytes from an unfinished length; a value of at least 128 bytes.
    // A delete's unfinished `81` key length completes to 129 or more: a
    // 66-byte operation or one of 130 bytes and over, never 67. Two
    // operations cannot leave the second more than the largest one can hold.
    let largest = (varint_len(MAX_KEY * 2) + MAX_KEY + varint_len(MAX_VALUE) + MAX_VALUE) as u32;
    // A put's `80` completes to a 64-byte key and any value, so 67 bytes
    // (an empty value) is possible.
    for (raw, prefix) in [(66, 0x81), (67, 0x80)] {
        let head = header(1, raw, raw, false);
        assert_eq!(
            read(&with(&[&head[..], &[prefix]].concat()), true),
            Ok(BASE + 1)
        );
    }
    for (count, raw, prefix) in [
        (1, 3, &[0x01][..]),
        (1, 3, &[0x09][..]),
        (1, 3, &[0x03][..]),
        (2, 3, &[0x05][..]),
        (1, 2, &[0x81][..]),
        (1, 3, &[0x00, 0x80][..]),
        (1, 67, &[0x81][..]),
        (2, largest as usize + 2, &[0x01][..]),
    ] {
        let head = header(count, raw, raw, false);
        let image = with(&[&head[..], prefix].concat());
        assert_eq!(
            read(&image, true).unwrap_err(),
            "WAL tail payload is not a valid batch",
            "{count} {raw} {prefix:?}"
        );
    }
    // A key length beyond the limit is refused before its bytes arrive.
    let head = header(1, 8000, 8000, false);
    let mut long_key = Vec::new();
    put_varint(&mut long_key, (MAX_KEY + 1) * 2 + 1);
    let image = with(&[&head[..], &long_key[..]].concat());
    assert_eq!(
        read(&image, true).unwrap_err(),
        "WAL tail payload is not a valid batch"
    );

    // Genuine prefixes of a packed and of an unpacked frame are tolerated at
    // every length.
    // Digest output, which no compressor shortens.
    let noise: Vec<u8> = (0..13u8).flat_map(|n| Sha256::digest([n])).collect();
    for ops in [
        // Lengths at varint boundaries, unpacked because the bytes do not compress.
        &[
            WalOp::Put(&noise[..64], &noise[64..191]),
            WalOp::Delete(&noise[191..254]),
            WalOp::Put(b"", &noise[254..382]),
            WalOp::Put(&noise[382..383], b""),
        ][..],
        &[WalOp::Put(b"torn", &[9; 300])][..],
        &[
            WalOp::Put(b"a", b"1"),
            WalOp::Delete(b"bc"),
            WalOp::Put(b"", b""),
        ][..],
    ] {
        let (source, mut full) = create();
        full.append(&[WalOp::Put(b"kept", b"value")]).unwrap();
        full.append(ops).unwrap();
        let complete = std::fs::read(source.path()).unwrap();
        assert!(complete.starts_with(&kept));
        // Whether the frame was stored packed, from its length field's top bit.
        let encoded = &complete[kept.len() + 20..kept.len() + 24];
        let packed = u32::from_le_bytes(encoded.try_into().unwrap()) & PACKED != 0;
        assert_eq!(
            packed,
            ops.len() == 1,
            "the boundary frame must stay unpacked"
        );
        for cut in kept.len() + 1..complete.len() {
            assert_eq!(read(&complete[..cut], true), Ok(BASE + 1), "cut {cut}");
            assert_eq!(
                read(&complete[..cut], false).unwrap_err(),
                "incomplete WAL in read-only database"
            );
        }
        assert_eq!(read(&complete, true), Ok(BASE + 2));
    }
}

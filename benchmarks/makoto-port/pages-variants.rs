//! Compare hand edits of the generated page decoder with a Rust copy of the
//! store's decoder. pages-variants.py builds and runs this file.
use std::hint::black_box;

type Decoder = fn(&[u8], &[u8; 16], u8, u64, u64) -> Result<Vec<u32>, Box<str>>;

#[cold]
#[inline(never)]
fn error(message: &str) -> Box<str> {
    message.into()
}
macro_rules! ensure {
    ($condition:expr, $message:expr) => {
        if !$condition {
            return Err(error($message));
        }
    };
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], Box<str>> {
        let end = self
            .offset
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| error("truncated ordered page"))?;
        let slice = &self.bytes[self.offset..end];
        self.offset = end;
        Ok(slice)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Box<str>> {
        self.take(N)?.try_into().map_err(|_| error("length"))
    }
}

#[inline(never)]
fn rust(
    bytes: &[u8],
    tree: &[u8; 16],
    level: u8,
    count: u64,
    size: u64,
) -> Result<Vec<u32>, Box<str>> {
    ensure!(bytes.len() <= 32_768, "bound");
    let mut reader = Reader { bytes, offset: 0 };
    ensure!(reader.take(4)? == b"KOP1", "format");
    ensure!(&reader.array::<16>()? == tree, "tree");
    let found = reader.take(1)?[0];
    ensure!(found == level && found < 16, "level");
    let len = usize::from(u16::from_be_bytes(reader.array()?));
    ensure!((1..=128).contains(&len), "count");
    let mut offsets = Vec::new();
    offsets
        .try_reserve_exact(len)
        .map_err(|_| error("allocation"))?;
    let (mut entries, mut logical) = (0u64, 0u64);
    let mut previous: Option<&[u8]> = None;
    for _ in 0..len {
        offsets.push(u32::try_from(reader.offset).map_err(|_| error("offset"))?);
        let key_len = usize::from(u16::from_be_bytes(reader.array()?));
        ensure!(key_len <= 1024, "key");
        let key = reader.take(key_len)?;
        ensure!(previous.is_none_or(|previous| previous < key), "order");
        previous = Some(key);
        let (more, bytes) = if level == 0 {
            let value = match reader.take(1)?[0] {
                0 => {
                    let len = u32::from_be_bytes(reader.array()?) as usize;
                    ensure!(len <= 2048, "inline");
                    reader.take(len)?;
                    len as u64
                }
                1 => {
                    reader.array::<16>()?;
                    let len = u64::from_be_bytes(reader.array()?);
                    reader.array::<32>()?;
                    ensure!(len > 2048 && len <= 33_554_432, "overflow");
                    len
                }
                _ => return Err(error("tag")),
            };
            (1, key_len as u64 + value)
        } else {
            reader.array::<16>()?;
            reader.array::<32>()?;
            let more = u64::from_be_bytes(reader.array()?);
            let bytes = u64::from_be_bytes(reader.array()?);
            ensure!(more > 0, "empty");
            (more, bytes)
        };
        entries = entries.checked_add(more).ok_or_else(|| error("count"))?;
        logical = logical.checked_add(bytes).ok_or_else(|| error("bytes"))?;
    }
    ensure!(reader.offset == bytes.len(), "trailing");
    ensure!(entries == count && logical == size, "aggregates");
    Ok(offsets)
}

#[repr(C)]
struct Bytes {
    data: *const u8,
    len: u64,
}
#[repr(C)]
struct Offsets {
    data: *mut u32,
    len: u64,
}

macro_rules! variant {
    ($name:ident, $header:ident, $entries:ident, $rust_order:literal) => {
        unsafe extern "C" {
            fn $header(page: *const Bytes, tree: *const [u8; 16], level: u8) -> u32;
            fn $entries(
                page: *const Bytes,
                level: u8,
                count: u64,
                bytes: u64,
                offsets: *mut Offsets,
            ) -> u32;
        }
        #[inline(never)]
        fn $name(
            bytes: &[u8],
            tree: &[u8; 16],
            level: u8,
            count: u64,
            size: u64,
        ) -> Result<Vec<u32>, Box<str>> {
            let page = Bytes {
                data: bytes.as_ptr(),
                len: bytes.len() as u64,
            };
            // SAFETY: the page outlives the call, which only reads it.
            let len = unsafe { $header(&page, tree, level) } as usize;
            ensure!((1..=128).contains(&len), "header");
            let mut offsets = Vec::new();
            offsets
                .try_reserve_exact(len)
                .map_err(|_| error("allocation"))?;
            let mut out = Offsets {
                data: offsets.as_mut_ptr(),
                len: len as u64,
            };
            // SAFETY: the reservation holds the `len` offsets the call writes.
            let status = unsafe { $entries(&page, level, count, size, &mut out) };
            ensure!(status == 0, "entries");
            // SAFETY: status zero means that every offset was written.
            unsafe { offsets.set_len(len) };
            ensure!(!$rust_order || rising(bytes, &offsets), "order");
            Ok(offsets)
        }
    };
}

/// The second pass of a design in which Rust compares the keys.
fn rising(bytes: &[u8], offsets: &[u32]) -> bool {
    let key = |offset: u32| {
        let start = offset as usize;
        let len = usize::from(u16::from_be_bytes([bytes[start], bytes[start + 1]]));
        &bytes[start + 2..start + 2 + len]
    };
    offsets.windows(2).all(|pair| key(pair[0]) < key(pair[1]))
}

// One `variant!` for each C file, then `DECODERS` with the Rust decoder first.
include!(concat!(env!("PAGES_VARIANTS"), "/variants.rs"));

#[repr(C)]
struct Time {
    seconds: i64,
    nanoseconds: i64,
}
unsafe extern "C" {
    fn clock_gettime(clock: i32, time: *mut Time) -> i32;
}
/// Thread CPU nanoseconds. CLOCK_THREAD_CPUTIME_ID is 16 on macOS.
fn cpu() -> f64 {
    let mut time = Time {
        seconds: 0,
        nanoseconds: 0,
    };
    // SAFETY: `time` is valid for the write.
    assert_eq!(unsafe { clock_gettime(16, &mut time) }, 0);
    time.seconds as f64 * 1e9 + time.nanoseconds as f64
}

/// A page with the keys and values of the store's benchmark. A `mixed` page
/// adds zero to 15 bytes to each key.
fn page(
    level: u8,
    entries: usize,
    prefix: usize,
    mixed: bool,
    number: usize,
) -> (Vec<u8>, u64, u64) {
    let mut page = b"KOP1".to_vec();
    page.extend([7; 16]);
    page.push(level);
    page.extend((entries as u16).to_be_bytes());
    let (mut count, mut bytes) = (0, 0);
    for i in 0..entries {
        let id = number * 1_000_003 + i * (1 + number % 9);
        let more = if mixed {
            (i * 7 + i * i * 5 + number * 3) % 16
        } else {
            0
        };
        let len = prefix + 8 + more;
        page.extend((len as u16).to_be_bytes());
        page.extend(vec![b'p'; prefix]);
        page.extend(format!("{id:08}").bytes());
        page.extend(vec![b'x'; more]);
        if level == 0 {
            page.push(0);
            page.extend(40u32.to_be_bytes());
            page.extend([9; 40]);
            count += 1;
            bytes += len as u64 + 40;
        } else {
            page.extend([3; 48]);
            page.extend((1 + i as u64).to_be_bytes());
            page.extend(100u64.to_be_bytes());
            count += 1 + i as u64;
            bytes += 100;
        }
    }
    (page, count, bytes)
}

fn main() {
    print!("{:15} {:>9}", "page", "rust ns");
    for (name, _) in &DECODERS[1..] {
        print!(" {name:>19}");
    }
    println!();
    for (name, level, entries, prefix, mixed) in [
        ("leaf1", 0, 1, 12, false),
        ("leaf8", 0, 8, 12, false),
        ("leaf128_p0", 0, 128, 0, false),
        ("leaf128_p12", 0, 128, 12, false),
        ("leaf128_p28", 0, 128, 28, false),
        ("leaf128_p60", 0, 128, 60, false),
        ("leaf64_p200", 0, 64, 200, false),
        ("leaf24_p1016", 0, 24, 1016, false),
        ("leaf128_mixed", 0, 128, 12, true),
        ("branch128_p12", 1, 128, 12, false),
        ("branch128_p28", 1, 128, 28, false),
        ("branch128_p120", 1, 128, 120, false),
        ("branch128_mixed", 1, 128, 12, true),
    ] {
        let tree = [7; 16];
        let pages: Vec<_> = (0..64)
            .map(|n| page(level, entries, prefix, mixed, n))
            .collect();
        for (bytes, count, size) in &pages {
            let expected = rust(bytes, &tree, level, *count, *size).unwrap();
            for (_, decode) in DECODERS {
                assert_eq!(
                    decode(bytes, &tree, level, *count, *size).as_ref(),
                    Ok(&expected)
                );
            }
        }
        let time = |decode: Decoder| {
            let start = cpu();
            for _ in 0..20 {
                for (bytes, count, size) in &pages {
                    black_box(decode(black_box(bytes), &tree, level, *count, *size)).ok();
                }
            }
            (cpu() - start) / 1_280.0
        };
        let mut samples = Vec::new();
        for round in 0..34 {
            let mut sample = [0.0; DECODERS.len()];
            for step in 0..DECODERS.len() {
                let index = (round + step) % DECODERS.len();
                sample[index] = time(DECODERS[index].1);
            }
            if round >= 4 {
                samples.push(sample);
            }
        }
        let median = |value: &dyn Fn(&[f64; DECODERS.len()]) -> f64| {
            let mut values: Vec<_> = samples.iter().map(value).collect();
            values.sort_by(f64::total_cmp);
            values[values.len() / 2]
        };
        print!("{name:15} {:9.1}", median(&|sample| sample[0]));
        for index in 1..DECODERS.len() {
            print!(
                " {:11.1} {:7.3}",
                median(&|sample| sample[index]),
                median(&|sample| sample[0] / sample[index])
            );
        }
        println!();
    }
}

//! What a page means, written from the format and the Makoto specification text
//! by the checker. It shares no code with the Rust validator or the C.
use std::cmp::Ordering;

pub fn byte(s: &[u8], i: usize) -> u64 {
    s.get(i).map_or(0, |&b| u64::from(b))
}
pub fn half(s: &[u8], i: usize) -> u64 {
    byte(s, i) + 256 * byte(s, i + 1)
}
pub fn quad(s: &[u8], i: usize) -> u64 {
    half(s, i) + 65536 * half(s, i + 2)
}
pub fn word(s: &[u8], i: usize) -> u64 {
    quad(s, i) + (quad(s, i + 4) << 32)
}
fn range(s: &[u8], a: usize, n: usize) -> Vec<u8> {
    (a..a + n).map(|i| byte(s, i) as u8).collect()
}

/// Key at `at`: table bytes, kind, row bytes, end.
pub fn key(s: &[u8], at: usize) -> (Vec<u8>, u64, Vec<u8>, usize) {
    let (n, m) = (half(s, at) as usize, half(s, at + 2) as usize);
    (range(s, at + 5, n), byte(s, at + 4), range(s, at + 5 + n, m), at + 5 + n + m)
}
pub fn width(leaf: bool) -> usize {
    if leaf { 32 } else { 56 }
}

/// The status or the samples of `validate`, for a page of any length.
pub fn validate(s: &[u8], group: &[u8; 16], ceiling: u64) -> u64 {
    if s.len() < 64 || s.len() > 16384 {
        return 1;
    }
    if &s[..16] != b"KASUMI-KVDIR0002"
        || quad(s, 16) != 2
        || &s[20..36] != group
        || s[45] != 0
        || s[60..64] != [0; 4]
    {
        return 2;
    }
    let (generation, level, count) = (word(s, 36), byte(s, 44), half(s, 46) as usize);
    let (used, held) = (quad(s, 48) as usize, word(s, 52));
    if generation == 0
        || generation > ceiling
        || level > 47
        || count == 0
        || used < 64
        || used > s.len()
        || s[used..].iter().any(|&b| b != 0)
    {
        return 3;
    }
    let leaf = level == 0;
    let mut at = 64;
    let mut starts = Vec::new();
    let mut prior: Option<(Vec<u8>, u64, Vec<u8>)> = None;
    let mut total: u128 = 0;
    for _ in 0..count {
        if at + 5 > used {
            return 4;
        }
        let (n, m, kind) = (half(s, at), half(s, at + 2), byte(s, at + 4));
        let end = at + 5 + n as usize + m as usize;
        if n == 0 || n > 1024 || m > 4096 || kind > 1 || (kind == 0 && m != 0) || end > used {
            return 5;
        }
        let (table, _, row, _) = key(s, at);
        if !utf8(&table) {
            return 6;
        }
        if end + width(leaf) > used {
            return 7;
        }
        let this = (table, kind, row);
        if prior.as_ref().is_some_and(|prior| *prior >= this) {
            return 8;
        }
        prior = Some(this);
        if leaf {
            if kind == 0 {
                if s[end + 8..end + 32].iter().any(|&b| b != 0) {
                    return 9;
                }
            } else {
                let (segment, offset, len) = (word(s, end + 8), word(s, end + 16), quad(s, end + 24));
                if segment == 0
                    || len > 40 << 20
                    || offset < 116
                    || u128::from(offset) + u128::from(len) > 64 << 20
                {
                    return 10;
                }
            }
            if word(s, end) == 0 || word(s, end) > generation {
                return 11;
            }
            total += 1;
        } else {
            if word(s, end) == 0 || word(s, end) == u64::MAX || word(s, end + 8) == u64::MAX {
                return 12;
            }
            let below = word(s, end + 48);
            if below == 0 {
                return 13;
            }
            total += u128::from(below);
            if total > u128::from(u64::MAX) {
                return 14;
            }
        }
        starts.push(at as u64);
        at = end + width(leaf);
    }
    if at != used || total != u128::from(held) {
        return 15;
    }
    starts[count - 1]
        | starts[count / 4] << 16
        | starts[count / 2] << 32
        | starts[3 * count / 4] << 48
}

/// UTF-8 by the table of the Unicode standard (well-formed byte sequences).
pub fn utf8(s: &[u8]) -> bool {
    let mut i = 0;
    while i < s.len() {
        let at = |k: usize| s.get(i + k).copied().unwrap_or(0);
        let tail = |k: usize| (0x80..=0xbf).contains(&at(k));
        i += match s[i] {
            0x00..=0x7f => 1,
            0xc2..=0xdf if tail(1) => 2,
            0xe0 if (0xa0..=0xbf).contains(&at(1)) && tail(2) => 3,
            0xe1..=0xec | 0xee..=0xef if tail(1) && tail(2) => 3,
            0xed if (0x80..=0x9f).contains(&at(1)) && tail(2) => 3,
            0xf0 if (0x90..=0xbf).contains(&at(1)) && tail(2) && tail(3) => 4,
            0xf1..=0xf3 if tail(1) && tail(2) && tail(3) => 4,
            0xf4 if (0x80..=0x8f).contains(&at(1)) && tail(2) && tail(3) => 4,
            _ => return false,
        };
    }
    true
}

pub struct View<'a> {
    pub s: &'a [u8],
    pub used: usize,
    pub leaf: bool,
    pub count: usize,
}
impl<'a> View<'a> {
    pub fn of(s: &'a [u8]) -> Option<Self> {
        let used = quad(s, 48) as usize;
        (s.len() >= 64 && s.len() <= 16384 && used <= s.len()).then(|| Self {
            s,
            used,
            leaf: byte(s, 44) == 0,
            count: half(s, 46) as usize,
        })
    }
    fn next(&self, leaf: bool, at: usize) -> usize {
        at + 5 + half(self.s, at) as usize + half(self.s, at + 2) as usize + width(leaf)
    }
    fn fits(&self, leaf: bool, at: usize) -> bool {
        at + 5 <= self.used && self.next(leaf, at) <= self.used
    }
    fn sought(&self, at: usize, t: &[u8], r: &[u8], kind: u8) -> Ordering {
        let (table, k, row, _) = key(self.s, at);
        table.as_slice().cmp(t).then(k.cmp(&u64::from(kind))).then_with(|| row.as_slice().cmp(r))
    }
    #[allow(clippy::too_many_arguments)]
    fn scan(&self, mut at: usize, from: usize, stop: usize, t: &[u8], r: &[u8], k: u8, ex: bool) -> u64 {
        let mut best = 0;
        for index in from..stop {
            if !self.fits(self.leaf, at) {
                return 1;
            }
            let place = at as u64 + 65536 * index as u64;
            match self.sought(at, t, r, k) {
                Ordering::Greater => return best,
                Ordering::Equal if ex => return best,
                Ordering::Equal => return place + (1 << 32),
                Ordering::Less => best = place,
            }
            at = self.next(self.leaf, at);
        }
        best
    }
    pub fn floor(&self, sampled: u64, t: &[u8], r: &[u8], k: u8, ex: bool) -> u64 {
        if t.len() > 16384 || r.len() > 16384 {
            return 1;
        }
        let n = self.count;
        if k == 0 || n < 16 {
            return self.scan(64, 0, n, t, r, k, ex);
        }
        let sample = |k: u32| (sampled >> (16 * k)) as u16 as usize;
        let past = |at: usize| match self.sought(at, t, r, k) {
            Ordering::Less => false,
            Ordering::Equal => ex,
            Ordering::Greater => true,
        };
        if !self.fits(self.leaf, sample(2)) {
            return 1;
        }
        let (lo, lo_at, split, split_at, hi) = if past(sample(2)) {
            (0, 64, n / 4, sample(1), n / 2)
        } else {
            (n / 2, sample(2), 3 * n / 4, sample(3), n)
        };
        if !self.fits(self.leaf, split_at) {
            return 1;
        }
        if past(split_at) {
            self.scan(lo_at, lo, split, t, r, k, ex)
        } else {
            self.scan(split_at, split, hi, t, r, k, ex)
        }
    }
    pub fn nth(&self, sampled: u64, index: u64) -> u64 {
        let n = self.count as u64;
        let sample = |k: u32| (sampled >> (16 * k)) as u16 as usize;
        if index >= n {
            return 0;
        }
        if index == 0 {
            return 64;
        }
        if index == n - 1 {
            return sample(0) as u64;
        }
        let (rank, mut at) = if index >= 3 * n / 4 {
            (3 * n / 4, sample(3))
        } else if index >= n / 2 {
            (n / 2, sample(2))
        } else if index >= n / 4 {
            (n / 4, sample(1))
        } else {
            (0, 64)
        };
        for _ in rank..index {
            if !self.fits(self.leaf, at) {
                return 1;
            }
            at = self.next(self.leaf, at);
        }
        at as u64
    }
    pub fn pick(&self, mut ordinal: u64) -> (u64, u64) {
        let mut at = 64;
        for index in 0..self.count {
            if !self.fits(false, at) {
                return (1, ordinal);
            }
            let end = self.next(false, at);
            let below = word(self.s, end - 8);
            if ordinal < below {
                return (at as u64 + 65536 * index as u64, ordinal);
            }
            ordinal -= below;
            at = end;
        }
        (0, ordinal)
    }
    pub fn preceding(&self, index: u64) -> u64 {
        if index > self.count as u64 {
            return u64::MAX;
        }
        let (mut at, mut total) = (64, 0u128);
        for _ in 0..index {
            if !self.fits(false, at) {
                return u64::MAX;
            }
            let end = self.next(false, at);
            total += u128::from(word(self.s, end - 8));
            if total >= u128::from(u64::MAX) {
                return u64::MAX;
            }
            at = end;
        }
        total as u64
    }
    pub fn within(&self, sampled: u64, lower: &[u8], upper: &[u8]) -> u64 {
        if lower.len() > 16384 || upper.len() > 16384 {
            return 1;
        }
        let whole = |k: &[u8]| k.len() >= 5 && 5 + half(k, 0) + half(k, 2) == k.len() as u64;
        if !lower.is_empty() {
            if !whole(lower) {
                return 1;
            }
            if self.s.get(64..64 + lower.len()) != Some(lower) {
                return 16;
            }
        }
        if !upper.is_empty() {
            let last = sampled as u16 as usize;
            if !whole(upper) || !self.fits(self.leaf, last) {
                return 1;
            }
            let (t, k, r, _) = key(upper, 0);
            if self.sought(last, &t, &r, k as u8) != Ordering::Less {
                return 17;
            }
        }
        0
    }
}

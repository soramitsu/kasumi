//! The documents, the selections and the order in which queries use them. Everything
//! here is synthetic: the repository holds no production trace.
use kasumi_types::*;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const DOCUMENTS: usize = 16_384;
/// Rows of an ordinary selection, the size of the standing regression cases.
const ROWS: usize = 158;
/// Enough scattered selections that none repeats in a cell (34 batches of 10).
const PARTITIONS: usize = 4;
/// The collections that carry the whole reuse and size axes. The others have one
/// partition: every index of a collection makes each write of the load slower.
const MAIN: [&str; 2] = ["pre16", "hex16"];

/// SplitMix64: small, seedable, and good enough to defeat a branch predictor.
pub struct Random(u64);
impl Random {
    pub fn new(label: &str, salt: u64) -> Self {
        // FNV-1a over the label.
        let seed = label.bytes().fold(0xcbf2_9ce4_8422_2325 ^ salt, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        Self(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        ((u128::from(self.next()) * n as u128) >> 64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fields {
    /// Every document falls in a random class of the partition.
    Random,
    /// The classes are runs of neighbouring IDs.
    Contiguous,
    /// The first 158 documents of the standing regression fixture.
    Segment,
}

pub struct Corpus {
    pub name: &'static str,
    /// In ID order.
    pub ids: Vec<String>,
    regions: Vec<u8>,
    /// Field name, whether contiguous, rows of its full classes, class of each document.
    fields: Vec<(String, Fields, usize, Vec<String>)>,
    order: Vec<usize>,
}

fn identifiers(name: &str) -> Vec<String> {
    let mut random = Random::new(name, 1);
    let mut ids = BTreeSet::new();
    if name == "standing" {
        // Shape::Pair16 of group_counts/classify/word_queries.rs: 64 IDs share a first word.
        return (0..4096)
            .map(|i| format!("{:02}東京{:08}", i / 64, i % 64))
            .collect();
    }
    let mut i = 0;
    while ids.len() < DOCUMENTS {
        let (block, slot) = (i / 64, i % 64);
        let id = match name {
            // A customer and a running number: 64 orders of a customer share the first word.
            "pre16" => format!("C{block:03}-ORD{i:08}"),
            "pre9" => {
                let symbols = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz-_";
                format!("C{block:07}{}", char::from(symbols[slot]))
            }
            "pre12" => format!("C{block:07}{:04}", slot * 97 + 13),
            "pre15" => format!("C{block:07}{:07}", i * 409 + 13),
            // As pre16, with a number that is not padded to a fixed width.
            "mixed" => {
                let (digits, lead) = (slot % 8, slot / 8 + 1);
                let rest = if digits == 0 {
                    String::new()
                } else {
                    format!("{:0digits$}", random.next() % 10u64.pow(digits as u32))
                };
                format!("C{block:07}{lead}{rest}")
            }
            "hex16" => format!("{:016x}", random.next()),
            "hex8" => format!("{:08x}", random.next() as u32),
            "rand12" => {
                let symbols = b"0123456789abcdefghijklmnopqrstuvwxyz";
                (0..12)
                    .map(|_| char::from(symbols[random.below(36)]))
                    .collect()
            }
            // Milliseconds, a machine and a sequence number, about ten a second: the
            // first word is the time in units of 1.024 s.
            "time16" => {
                let time = 1_766_000_000_000u64 - 1_288_834_974_657
                    + 100 * i as u64
                    + random.next() % 100;
                let machine = random.next() % 8;
                format!("{:016x}", time << 22 | machine << 12 | random.next() % 4)
            }
            _ => unreachable!("{name}"),
        };
        ids.insert(id);
        i += 1;
    }
    ids.into_iter().collect()
}

impl Corpus {
    fn new(name: &'static str) -> Self {
        let ids = identifiers(name);
        let n = ids.len();
        let mut random = Random::new(name, 2);
        let mut order: Vec<_> = (0..n).collect();
        if name == "standing" {
            // fixture_by_id: four regions in turn, one class for the first 158 rows.
            let segments = (0..n)
                .map(|i| {
                    if i < ROWS {
                        "selected".to_owned()
                    } else {
                        format!("other-{:03}", i % 128)
                    }
                })
                .collect();
            return Self {
                name,
                regions: (0..n).map(|i| (i % 4) as u8).collect(),
                fields: vec![("segment".into(), Fields::Segment, ROWS, segments)],
                ids,
                order,
            };
        }
        if name != "time16" {
            random.shuffle(&mut order);
        }
        let regions = (0..n).map(|_| random.below(4) as u8).collect();
        let mut fields = Vec::new();
        let mut partition = |label: String, kind, rows: usize, full: usize, small: usize| {
            let mut ranks: Vec<_> = (0..n).collect();
            if kind == Fields::Random {
                random.shuffle(&mut ranks);
            }
            let classes = ranks
                .into_iter()
                .map(|rank| {
                    if rank < full * rows {
                        format!("{label}-{:04}", rank / rows)
                    } else {
                        // Enough other classes that no joint table covers the field.
                        format!("{label}-rest-{:04}", (rank - full * rows) / small)
                    }
                })
                .collect();
            fields.push((label, kind, rows, classes));
        };
        let main = MAIN.contains(&name);
        if main || name == "time16" {
            partition("c0".into(), Fields::Contiguous, ROWS, usize::MAX / ROWS, 1);
        }
        if name != "hex8" {
            for k in 0..if main { PARTITIONS } else { 1 } {
                partition(format!("r{k}"), Fields::Random, ROWS, usize::MAX / ROWS, 1);
            }
        }
        if main || name == "hex8" {
            partition("s0".into(), Fields::Random, 40, usize::MAX / 40, 1);
        }
        if main {
            for k in 0..2 {
                partition(format!("t{k}"), Fields::Random, 400, 20, 80);
            }
            for k in 0..2 {
                partition(format!("u{k}"), Fields::Random, 1000, 8, 80);
            }
        }
        Self {
            name,
            ids,
            regions,
            fields,
            order,
        }
    }

    pub fn arrival(&self) -> &[usize] {
        &self.order
    }

    pub fn definition(&self) -> CollectionDefinition {
        let indexes: Vec<_> = self
            .fields
            .iter()
            .map(|(field, ..)| field.as_str())
            .chain(["region"])
            .map(|f| json!({"name": f, "fields": [{"path": format!("/{f}"), "kind": "string"}]}))
            .collect();
        CollectionDefinition {
            name: self.name.into(),
            retention_class: CollectionRetentionClass::Operational,
            write_mode: CollectionWriteMode::Mutable,
            schema: json!({"type": "object"}),
            strict_read_audit: false,
            indexes: serde_json::from_value(Value::Array(indexes)).unwrap(),
        }
    }

    /// What the answer calls this document's group.
    pub fn region(&self, i: usize) -> &'static str {
        ["missing", "null", "\"g02\"", "\"g03\""][usize::from(self.regions[i])]
    }

    pub fn body(&self, i: usize) -> Value {
        let mut body = Map::new();
        for (field, _, _, classes) in &self.fields {
            body.insert(field.clone(), json!(classes[i]));
        }
        match self.regions[i] {
            0 => {}
            1 => _ = body.insert("region".into(), Value::Null),
            g => _ = body.insert("region".into(), json!(format!("g{g:02}"))),
        }
        Value::Object(body)
    }

    pub fn value(&self, field: &str, i: usize) -> &str {
        let (.., classes) = self.fields.iter().find(|f| f.0 == field).unwrap();
        &classes[i]
    }

    pub fn first_field(&self) -> (String, String) {
        if self.name == "standing" {
            return ("region".into(), "g02".into());
        }
        let (field, _, _, classes) = &self.fields[0];
        (field.clone(), classes[DOCUMENTS / 2].clone())
    }

    pub fn selections(&self, kind: Fields, rows: usize) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for (field, _, _, classes) in self.fields.iter().filter(|f| f.1 == kind && f.2 == rows) {
            let mut sizes = BTreeMap::<&str, usize>::new();
            for class in classes {
                *sizes.entry(class).or_default() += 1;
            }
            found.extend(
                sizes
                    .into_iter()
                    .filter(|&(class, n)| {
                        n == rows && !class.contains("rest") && !class.starts_with("other")
                    })
                    .map(|(class, _)| (field.clone(), class.to_owned())),
            );
        }
        found
    }

    pub fn request(&self, field: &str, value: &str) -> QueryRequest {
        let mut request = json!({
            "collection": self.name,
            "filter": {format!("/{field}"): value},
            "group_by": ["/region"],
            "aggregate": {"rows": {"count": "*"}},
        });
        if self.name == "standing" {
            request["sort"] = json!(["-/values/rows"]);
        }
        serde_json::from_value(request).unwrap()
    }
}

pub fn all() -> Vec<Corpus> {
    [
        "pre16", "hex16", "pre9", "pre12", "pre15", "mixed", "rand12", "time16", "hex8",
        "standing",
    ]
    .map(Corpus::new)
    .into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The worker, candidates and postings from the structured directory.
    Stored,
    /// The worker, every index resident: the state before a directory is current.
    Resident,
    /// `Database::query`, as published.
    Query,
}

#[derive(Clone, Copy, Debug)]
pub enum Reuse {
    /// Independent uniform draws from this many selections.
    Of(usize),
    /// Independent draws from 250 selections, the r-th weighted by r to the minus s.
    Zipf(f64),
    /// No selection twice in the whole cell.
    Fresh,
}

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub corpus: &'static str,
    pub level: Level,
    pub fields: Fields,
    pub size: usize,
    pub reuse: Reuse,
}

impl Cell {
    pub fn name(&self) -> String {
        let level = match self.level {
            Level::Stored => "stored",
            Level::Resident => "resident",
            Level::Query => "query",
        };
        let fields = match self.fields {
            Fields::Random => "random",
            Fields::Contiguous => "contiguous",
            Fields::Segment => "segment",
        };
        let reuse = match self.reuse {
            Reuse::Of(n) => format!("of{n}"),
            Reuse::Zipf(s) => format!("zipf{s}"),
            Reuse::Fresh => "fresh".into(),
        };
        format!("{}/{level}/{fields}/{}/{reuse}", self.corpus, self.size)
    }

    /// The selections of consecutive queries. The process number chooses them, so seven
    /// processes repeat seven different selections.
    pub fn draws(&self, corpus: &Corpus, n: usize) -> impl Iterator<Item = (String, String)> {
        let turn = crate::number("REPLAY_TURN", 0) as u64;
        // The level is left out: both posting sources get the same queries.
        let label = format!("{}/{:?}/{}/{:?}", self.corpus, self.fields, self.size, self.reuse);
        let mut random = Random::new(&label, 1000 + turn);
        let mut pool = corpus.selections(self.fields, self.size);
        random.shuffle(&mut pool);
        let draws: Vec<_> = match self.reuse {
            Reuse::Fresh => {
                assert!(pool.len() >= n, "{} has {} selections", self.name(), pool.len());
                pool.truncate(n);
                pool
            }
            Reuse::Of(k) => {
                assert!(pool.len() >= k, "{} has {} selections", self.name(), pool.len());
                (0..n).map(|_| pool[random.below(k)].clone()).collect()
            }
            Reuse::Zipf(s) => {
                let weights: Vec<f64> = (1..=250).map(|r| f64::from(r).powf(-s)).collect();
                let total: f64 = weights.iter().sum();
                (0..n)
                    .map(|_| {
                        let mut left = random.unit() * total;
                        let r = weights.iter().position(|w| {
                            left -= w;
                            left < 0.0
                        });
                        pool[r.unwrap_or(249)].clone()
                    })
                    .collect()
            }
        };
        draws.into_iter()
    }
}

pub fn cells() -> Vec<Cell> {
    use Fields::{Contiguous, Random, Segment};
    use Reuse::{Fresh, Of, Zipf};
    let mut cells = Vec::new();
    for level in [Level::Stored, Level::Resident] {
        let mut add = |corpus, fields, size, reuses: &[Reuse]| {
            cells.extend(reuses.iter().map(|&reuse| Cell {
                corpus,
                level,
                fields,
                size,
                reuse,
            }));
        };
        let all = [
            Of(1),
            Of(2),
            Of(5),
            Of(10),
            Of(25),
            Of(50),
            Of(100),
            Of(250),
            Zipf(1.5),
            Zipf(0.99),
            Fresh,
        ];
        let some = [Of(1), Of(10), Of(100)];
        for corpus in MAIN {
            add(corpus, Random, ROWS, &all);
            add(corpus, Contiguous, ROWS, &some);
            add(corpus, Random, 40, &[Of(1), Of(100), Fresh]);
            add(corpus, Random, 400, &[Of(1), Of(40)]);
            add(corpus, Random, 1000, &[Of(1), Of(16)]);
        }
        for corpus in ["pre9", "pre12", "pre15", "mixed", "rand12", "time16"] {
            add(corpus, Random, ROWS, &some);
        }
        add("time16", Contiguous, ROWS, &some);
        // Eight-byte IDs have no second word: both bindings are one code.
        add("hex8", Random, 40, &[Of(1), Of(100), Fresh]);
        add("standing", Segment, ROWS, &[Of(1)]);
    }
    for corpus in MAIN {
        for reuse in [Of(1), Of(10), Zipf(0.99), Fresh] {
            cells.push(Cell {
                corpus,
                level: Level::Query,
                fields: Random,
                size: ROWS,
                reuse,
            });
        }
    }
    cells.push(Cell {
        corpus: "standing",
        level: Level::Query,
        fields: Segment,
        size: ROWS,
        reuse: Of(1),
    });
    cells
}

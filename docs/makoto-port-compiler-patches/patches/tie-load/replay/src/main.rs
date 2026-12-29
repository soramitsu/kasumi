//! Engine replay of grouped counts over short document IDs. It decides nothing
//! itself: it runs the same requests through complete engines that were built from
//! one source and differ in the word binding, or have no Makoto at all.
//!
//!   kasumi-replay create DIR            load one database (engine `off`, or the only one built in)
//!   kasumi-replay check  DIR...         every request against the generator's own counts, untimed
//!   kasumi-replay run    DIR...         the paired measurement; one directory per instance
//!   kasumi-replay list                  the cells
//!
//! Every engine is a crate of its own, so no kernel contains a selector. Each has its
//! own database, a byte copy of one created by `create`.
use anyhow::{Context, Result, ensure};
use kasumi_types::*;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    hint::black_box,
    path::Path,
    pin::Pin,
    sync::Arc,
};

mod clock;
mod corpus;
use corpus::{Cell, Corpus, Level, Reuse};

fn context() -> RequestContext {
    RequestContext {
        authorization: RequestAuthorization::service_identity(),
        principal: "replay".into(),
        tenant: "replay".into(),
        scopes: BTreeSet::from([Action::Read, Action::Write, Action::Admin]),
        request_id: "replay".into(),
    }
}

fn policy() -> Policy {
    Policy {
        grants: vec![Grant {
            principal: "replay".into(),
            collection: None,
            actions: context().scopes,
        }],
        strict_read_audit: false,
    }
}

fn limits() -> Limits {
    Limits {
        max_mutation_receipt_bytes: 8 << 30,
        max_logical_bytes: 8 << 30,
        audit_retention: AuditRetentionBudget {
            hot_bytes: (64 << 20).max(AuditRetentionBudget::default().hot_bytes),
            ..AuditRetentionBudget::default()
        },
        ..Limits::default()
    }
}

type Reply<'a> = Pin<Box<dyn Future<Output = QueryResponse> + 'a>>;

/// One engine with one database.
trait Replica {
    fn name(&self) -> &'static str;
    /// What the engine's query worker does, on the calling thread.
    fn worker(&self, stored: bool, request: QueryRequest) -> QueryResponse;
    /// `Database::query` as a client in the same process calls it.
    fn query(&self, request: QueryRequest) -> Reply<'_>;
    fn administer(&self, operation: Operation) -> Pin<Box<dyn Future<Output = ()> + '_>>;
    fn mutate(&self, batch: MutationBatch) -> Pin<Box<dyn Future<Output = ()> + '_>>;
    fn postings(&self, stored: bool, collection: &str, value: &Value) -> (bool, usize);
    fn close(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()>>>;
}

macro_rules! implementation {
    ($module:ident, $engine:ident, $name:literal) => {
        mod $module {
            use super::*;
            use $engine as engine;
            use engine::{SecurityAudit, admission::AdmissionConfig, test_utils::FixtureStorage};
            use kasumi_store::{NodeStore, TenantStorageSet, TenantStore, test_utils};
            use test_utils::LocalKeyProvider;

            pub struct Instance {
                generations: [Arc<engine::Generation>; 2],
                database: Arc<engine::Database>,
                stores: Arc<TenantStorageSet>,
                node: NodeStore,
                audit: Arc<SecurityAudit>,
                audit_node: NodeStore,
                _storage: FixtureStorage,
                _scratch: tempfile::TempDir,
            }

            pub async fn open(directory: &Path, create: bool) -> Result<Box<dyn Replica>> {
                let scratch = test_utils::private_tempdir()?;
                let path = directory.join("node.kv");
                let mut disk = kasumi_store::NodeDisk::fixture_config(&path)?;
                // The fixture has no page cache, so every read would decrypt its pages again.
                // An installed node gets 1 GiB and 64 files (kasumi-server persistent_disk.rs).
                let cache = number("REPLAY_CACHE_MIB", 1024) as u64;
                disk.native_storage = kasumi_store::NodeStorageConfig::new(cache << 20, 64);
                let storage = FixtureStorage::open(
                    &disk,
                    &kasumi_store::ScratchDiskConfig {
                        directory: scratch.path().to_owned(),
                        max_bytes: 256 << 30,
                        min_free_bytes: 0,
                        file_allocation_policy: kasumi_store::FileAllocationPolicy::new(0).unwrap(),
                        native_cache_bytes: 8 << 20,
                    },
                    AdmissionConfig {
                        // The resident indexes of the whole corpus are charged here, and
                        // the memory sampler must not refuse work on a loaded host.
                        max_inflight_bytes: Some(16 << 30),
                        max_sample_age_ms: 60_000,
                        ..AdmissionConfig::default()
                    },
                )?;
                let id = test_utils::NODE_STORE_ID;
                let node_at = |path: &Path, create: bool| {
                    if create {
                        storage.create_new(path, id)
                    } else {
                        storage.open_existing(path, id)
                    }
                    .map_err(|e| anyhow::anyhow!("open {}: {e:?}", path.display()))
                };
                // A service audit is bound to the path it was created at, so a clone gets its
                // own new one. The replayed data is all in `node.kv`.
                let audit_path = directory.join(if create { "audit.kv" } else { "audit-run.kv" });
                let audited = audit_path.exists();
                let audit_node = node_at(&audit_path, !audited)?;
                let key = |byte| Arc::new(LocalKeyProvider::new([byte; 32]));
                let admission = storage.admission.clone();
                let audit = if !audited {
                    let store = TenantStore::initialize_catalog_fixture(
                        audit_node.clone(),
                        engine::SECURITY_TENANT.into(),
                        key(0xA7),
                    )
                    .await?;
                    SecurityAudit::initialize(store, AuditRetentionBudget::default(), admission)?
                } else {
                    let store = TenantStore::open_existing_fixture(
                        audit_node.clone(),
                        engine::SECURITY_TENANT.into(),
                        key(0xA7),
                    )
                    .await?;
                    SecurityAudit::open(store, AuditRetentionBudget::default(), admission)?
                };
                let node = node_at(&path, create)?;
                let stores = if create {
                    let store = TenantStore::initialize_catalog_fixture(
                        node.clone(),
                        "replay".into(),
                        key(0x21),
                    )
                    .await?;
                    test_utils::initialize_custody_fixture(store, key(0x7B)).await?
                } else {
                    let store = TenantStore::open_existing_fixture(
                        node.clone(),
                        "replay".into(),
                        key(0x21),
                    )
                    .await?;
                    // Name the clone's own archive directory, which was copied with it.
                    let archive = Arc::new(kasumi_store::FilesystemAuditArchive::open(
                        directory.join("tenant-audit-archives"),
                        store.persistent_disk().clone(),
                    )?);
                    let (installed, _) = store
                        .installed_tenant_audit_placement()?
                        .context("the corpus has no audit placement")?;
                    store.relocate_tenant_audit_cache(&installed, &archive)?;
                    drop(archive);
                    test_utils::open_existing_custody_fixture(store, key(0x7B)).await?
                };
                let database =
                    engine::open_local(stores.clone(), policy(), limits(), audit.clone())
                        .await
                        .map_err(|e| anyhow::anyhow!("open database: {e:?}"))?;
                Ok(Box::new(Instance {
                    generations: [
                        database.replay_generation(false)?,
                        database.replay_generation(true)?,
                    ],
                    database,
                    stores,
                    node,
                    audit,
                    audit_node,
                    _storage: storage,
                    _scratch: scratch,
                }))
            }

            impl Replica for Instance {
                fn name(&self) -> &'static str {
                    $name
                }
                fn worker(&self, stored: bool, request: QueryRequest) -> QueryResponse {
                    self.database
                        .replay_worker(&self.generations[usize::from(stored)], request)
                        .unwrap()
                }
                fn query(&self, request: QueryRequest) -> Reply<'_> {
                    Box::pin(async move {
                        self.database
                            .query(&context(), request)
                            .await
                            .unwrap()
                            .clone()
                    })
                }
                fn administer(
                    &self,
                    operation: Operation,
                ) -> Pin<Box<dyn Future<Output = ()> + '_>> {
                    Box::pin(async move {
                        loop {
                            // A loaded host can miss the write deadline and still commit.
                            match self.database.administer(context(), operation.clone()).await {
                                Err(e) if e.code == ErrorCode::UnknownOutcome => {
                                    eprintln!("retry: {}", e.message)
                                }
                                Err(e) if matches!(e.code, ErrorCode::AlreadyExists | ErrorCode::Conflict) => {
                                    return eprintln!("kept: {}", e.message);
                                }
                                other => return drop(other.unwrap()),
                            }
                        }
                    })
                }
                fn mutate(&self, batch: MutationBatch) -> Pin<Box<dyn Future<Output = ()> + '_>> {
                    Box::pin(async move {
                        loop {
                            match self.database.mutate(context(), batch.clone()).await {
                                // The idempotency key makes the retry safe.
                                Err(e) if e.code == ErrorCode::UnknownOutcome => {
                                    eprintln!("retry {}: {}", batch.idempotency_key, e.message)
                                }
                                other => return drop(other.unwrap()),
                            }
                        }
                    })
                }
                fn postings(&self, stored: bool, collection: &str, value: &Value) -> (bool, usize) {
                    self.database
                        .replay_reads_postings(
                            &self.generations[usize::from(stored)],
                            collection,
                            value,
                        )
                        .unwrap()
                }
                fn close(self: Box<Self>) -> Pin<Box<dyn Future<Output = ()>>> {
                    Box::pin(async move {
                        let this = *self;
                        drop(this.generations);
                        this.database.shutdown().await.unwrap();
                        drop(this.database);
                        this.stores.shutdown().await.unwrap();
                        this.node.shutdown().await.unwrap();
                        this.audit.shutdown().await.unwrap();
                        this.audit_node.shutdown().await.unwrap();
                    })
                }
            }
        }
    };
}

#[cfg(feature = "off")]
implementation!(off, engine_off, "off");
#[cfg(feature = "old")]
implementation!(old, engine_old, "old");
#[cfg(feature = "late")]
implementation!(late, engine_late, "late");
#[cfg(feature = "third")]
implementation!(third, engine_third, "third");
#[cfg(feature = "fourth")]
implementation!(fourth, engine_fourth, "fourth");
#[cfg(feature = "count")]
implementation!(count, engine_count, "count");

/// Comparisons that reached the word binding, and those whose first words tied.
#[cfg(feature = "count")]
fn window() -> [u64; 2] {
    unsafe extern "C" {
        static REPLAY_WINDOW: [std::sync::atomic::AtomicU64; 2];
    }
    // SAFETY: the counting copy of kasumi-query defines this static with this type.
    unsafe { &REPLAY_WINDOW }
        .each_ref()
        .map(|n| n.load(std::sync::atomic::Ordering::Relaxed))
}

async fn open(name: &str, directory: &Path, create: bool) -> Result<Box<dyn Replica>> {
    match name {
        #[cfg(feature = "off")]
        "off" => off::open(directory, create).await,
        #[cfg(feature = "old")]
        "old" => old::open(directory, create).await,
        #[cfg(feature = "late")]
        "late" => late::open(directory, create).await,
        #[cfg(feature = "third")]
        "third" => third::open(directory, create).await,
        #[cfg(feature = "fourth")]
        "fourth" => fourth::open(directory, create).await,
        #[cfg(feature = "count")]
        "count" => count::open(directory, create).await,
        _ => anyhow::bail!("engine {name} is not in this executable"),
    }
}

/// The engines of this executable. With all of them, feature-off Rust runs twice, on
/// two databases: the control, which shows what another copy of the data changes.
fn engines() -> Vec<&'static str> {
    let mut names = Vec::new();
    if cfg!(feature = "off") {
        names.push("off");
    }
    if cfg!(feature = "old") {
        names.push("old");
    }
    if cfg!(feature = "late") {
        names.push("late");
    }
    if cfg!(feature = "third") {
        names.push("third");
    }
    if cfg!(feature = "fourth") {
        names.push("fourth");
    }
    if cfg!(feature = "count") {
        names.push("count");
    }
    if let Ok(only) = std::env::var("REPLAY_ENGINES") {
        names.retain(|name| only.split_whitespace().any(|n| n == *name));
    }
    if names.len() > 1 {
        names.push("off");
    }
    names
}

async fn create(directory: &Path) -> Result<()> {
    ensure!(!directory.exists(), "{} exists", directory.display());
    kasumi_store::private_files::create_directory(directory)?;
    let replica = open(engines()[0], directory, true).await?;
    let mut batches = 0;
    let only = std::env::var("REPLAY_CORPUS").unwrap_or_default();
    for corpus in corpus::all() {
        // One database for each collection lets them load side by side.
        if !only.is_empty() && only != corpus.name {
            continue;
        }
        replica
            .administer(Operation::CreateCollection(corpus.definition()))
            .await;
        // Documents arrive in an order unrelated to their IDs, except where the
        // ID itself is a time.
        // A write of more than 2,048 index rows makes the stored directory stale
        // (application_structured.rs). A value has two rows, its presence and its
        // posting, so 64 documents with eleven indexes have at most 1,408.
        for (n, chunk) in corpus.arrival().chunks(number("REPLAY_LOAD_BATCH", 64)).enumerate() {
            let operations = chunk
                .iter()
                .map(|&i| Mutation::Put {
                    collection: corpus.name.into(),
                    id: corpus.ids[i].clone(),
                    body: corpus.body(i),
                    expected: Precondition::Absent,
                })
                .collect();
            replica
                .mutate(MutationBatch {
                    read_set: Vec::new(),
                    idempotency_key: format!("load-{}-{n}", corpus.name),
                    operations,
                })
                .await;
            batches += 1;
        }
        eprintln!("loaded {} ({} documents)", corpus.name, corpus.ids.len());
    }
    replica.close().await;
    println!("CREATED {} batches={batches}", directory.display());
    Ok(())
}

/// Open the instances in the order given by the process number, so that no engine
/// always gets the first or the last part of the heap.
async fn open_all(directories: &[String], turn: usize) -> Result<Vec<Box<dyn Replica>>> {
    let names = engines();
    ensure!(
        directories.len() == names.len(),
        "one directory for each of {names:?}"
    );
    let mut opened: Vec<Option<Box<dyn Replica>>> = names.iter().map(|_| None).collect();
    for k in 0..names.len() {
        let i = (k + turn) % names.len();
        opened[i] = Some(open(names[i], Path::new(&directories[i]), false).await?);
    }
    println!(
        "ENGINES {names:?} opened_from={} cache_mib={}",
        turn % names.len(),
        number("REPLAY_CACHE_MIB", 1024)
    );
    Ok(opened.into_iter().map(Option::unwrap).collect())
}

fn number(name: &str, default: usize) -> usize {
    std::env::var(name).map_or(default, |v| v.parse().expect(name))
}

fn expected(corpus: &Corpus, field: &str, value: &str) -> BTreeMap<String, u64> {
    let mut counts = BTreeMap::new();
    for i in 0..corpus.ids.len() {
        if corpus.value(field, i) == value {
            *counts.entry(corpus.region(i).to_owned()).or_default() += 1;
        }
    }
    counts
}

fn answered(response: &QueryResponse) -> BTreeMap<String, u64> {
    assert!(response.rows.is_empty() && response.cursor.is_none());
    response
        .aggregates
        .iter()
        .map(|row| {
            let region = row["group"]
                .get("region")
                .map_or("missing".to_owned(), Value::to_string);
            (region, row["values"]["rows"].as_u64().unwrap())
        })
        .collect()
}

/// Every selection a cell can draw, on every instance, before anything is timed.
/// This also reads every page the timed queries need.
fn verify(replicas: &[Box<dyn Replica>], corpora: &BTreeMap<&str, Corpus>, cells: &[Cell]) {
    let mut done = BTreeSet::new();
    let mut answers = 0;
    for cell in cells {
        let corpus = &corpora[cell.corpus];
        let stored = cell.level != Level::Resident;
        for (field, value) in corpus.selections(cell.fields, cell.size) {
            if !done.insert((cell.corpus, stored, field.clone(), value.clone())) {
                continue;
            }
            let request = corpus.request(&field, &value);
            let counts = expected(corpus, &field, &value);
            assert_eq!(counts.values().sum::<u64>() as usize, cell.size, "{cell:?}");
            for replica in replicas {
                let found = answered(&replica.worker(stored, request.clone()));
                assert_eq!(found, counts, "{} {cell:?} {field}={value}", replica.name());
                answers += 1;
            }
        }
    }
    println!("VERIFIED selections={} answers={answers}", done.len());
}

fn routes(replicas: &[Box<dyn Replica>], corpora: &BTreeMap<&str, Corpus>) {
    for corpus in corpora.values() {
        // Field 0 in path order is the first of the contiguous selections, or the segment.
        let (path, value) = corpus.first_field();
        for replica in replicas {
            for stored in [false, true] {
                let (read, ids) = replica.postings(stored, corpus.name, &json!(value));
                println!(
                    "SOURCE {} {} stored={stored} field={path} postings_from_storage={read} ids={ids}",
                    corpus.name,
                    replica.name(),
                );
                assert_eq!(read, stored, "the source label does not hold");
            }
        }
    }
}

fn seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn load() -> String {
    let output = std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn run(
    replicas: &[Box<dyn Replica>],
    corpora: &BTreeMap<&str, Corpus>,
    cells: &[Cell],
    runtime: &tokio::runtime::Runtime,
) {
    const WARM: usize = 4;
    let rounds = WARM + number("REPLAY_ROUNDS", 48);
    let batch = number("REPLAY_BATCH", 10);
    for cell in cells {
        println!("T {} {}", cell.name(), seconds());
        let corpus = &corpora[cell.corpus];
        let fresh = matches!(cell.reuse, Reuse::Fresh);
        let mut draws = cell.draws(corpus, rounds * batch * if fresh { 1 } else { 2 });
        let mut take = || -> Vec<QueryRequest> {
            let requests: Vec<_> = draws
                .by_ref()
                .take(batch)
                .map(|(field, value)| corpus.request(&field, &value))
                .collect();
            assert_eq!(requests.len(), batch);
            requests
        };
        let work = |replica: &dyn Replica, requests: Vec<QueryRequest>| match cell.level {
            Level::Query => runtime.block_on(async {
                let before = clock::process();
                for request in requests {
                    black_box(replica.query(black_box(request)).await);
                }
                clock::process() - before
            }),
            level => {
                let stored = level == Level::Stored;
                let before = clock::thread();
                for request in requests {
                    black_box(replica.worker(stored, black_box(request)));
                }
                clock::thread() - before
            }
        };
        let n = replicas.len();
        let mut last = Vec::new();
        for round in 0..rounds {
            // A process in production has one engine. Here others ran in between, and the
            // branch history of this one is gone. So each engine first runs a batch of the
            // same kind that is not counted: other draws from the same selections, or, where
            // no selection may repeat, those of the round before.
            let requests = take();
            let first = if fresh { std::mem::replace(&mut last, requests.clone()) } else { take() };
            // Rotate the order, and reverse it in every other round.
            let mut order: Vec<_> = (0..n).map(|k| (k + round / 2) % n).collect();
            if round % 2 == 1 {
                order.reverse();
            }
            let mut samples = vec![None; n];
            for i in order {
                black_box(work(&*replicas[i], first.clone()));
                samples[i] = Some(work(&*replicas[i], requests.clone()));
            }
            if round < WARM {
                continue;
            }
            for (i, sample) in samples.into_iter().enumerate() {
                let s = sample.unwrap();
                // Nanoseconds, cycles and instructions of a batch; the share of its time on P cores.
                println!(
                    "S {} {} {i} {} {:.0} {:.0} {:.0} {:.4}",
                    cell.name(),
                    round - WARM,
                    replicas[i].name(),
                    s.nanoseconds,
                    s.cycles,
                    s.instructions,
                    s.performance,
                );
            }
        }
    }
}

fn main() -> Result<()> {
    clock::prefer_performance_cores();
    let mut arguments = std::env::args().skip(1);
    let mode = arguments.next().context("create, check, run or list")?;
    let rest: Vec<String> = arguments.collect();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .on_thread_start(clock::prefer_performance_cores)
        .enable_all()
        .build()?;
    let filter = std::env::var("REPLAY_CELLS").unwrap_or_default();
    let cells: Vec<Cell> = corpus::cells()
        .into_iter()
        .filter(|cell| {
            filter.is_empty() || filter.split(',').any(|part| cell.name().contains(part))
        })
        .collect();
    match mode.as_str() {
        "list" => {
            for cell in &cells {
                println!("{}", cell.name());
            }
            println!("{} cells", cells.len());
        }
        "create" => runtime.block_on(create(Path::new(&rest[0])))?,
        "check" | "run" => {
            println!("LOAD start {}", load());
            let used: BTreeSet<_> = cells.iter().map(|cell| cell.corpus).collect();
            let corpora: BTreeMap<_, _> = corpus::all()
                .into_iter()
                .filter(|corpus| used.contains(corpus.name))
                .map(|corpus| (corpus.name, corpus))
                .collect();
            let replicas = runtime.block_on(open_all(&rest, number("REPLAY_TURN", 0)))?;
            routes(&replicas, &corpora);
            verify(&replicas, &corpora, &cells);
            #[cfg(feature = "count")]
            for cell in &cells {
                let corpus = &corpora[cell.corpus];
                let before = window();
                let queries = 100;
                for (field, value) in cell.draws(corpus, queries) {
                    let request = corpus.request(&field, &value);
                    if cell.level == Level::Query {
                        runtime.block_on(replicas[0].query(request));
                    } else {
                        replicas[0].worker(cell.level == Level::Stored, request);
                    }
                }
                let after = window();
                let [calls, ties] = [0, 1].map(|i| (after[i] - before[i]) as f64 / queries as f64);
                println!("W {} {calls:.1} {ties:.1} {:.3}", cell.name(), ties / calls);
            }
            if mode == "run" {
                println!("LOAD measure {}", load());
                run(&replicas, &corpora, &cells, &runtime);
            }
            println!("LOAD end {}", load());
            for replica in replicas {
                runtime.block_on(replica.close());
            }
            println!("DONE");
        }
        _ => anyhow::bail!("unknown mode {mode}"),
    }
    Ok(())
}

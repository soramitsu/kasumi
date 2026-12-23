//! Measures what the hybrid TLS policy costs on this host.
//!
//! cargo run --release --locked -p kasumi-server --example tls_cost
//!
//! The first table compares two mutually authenticated configurations that
//! differ only in their key exchange group. No Kasumi listener accepts the
//! classical one. Later sections use the shipped listener and client channel.
//! CPU figures come from the operating system's CPU clocks, so other work on
//! the host affects them less than it affects elapsed time.
#[path = "../tests/tls_support/mod.rs"]
mod tls_support;

use anyhow::{Result, ensure};
use axum::Router;
use kasumi_server::tls::{ListenerLimits, serve_tls};
use kasumi_transport::{
    CertificatePin, ClientAuthentication, TlsIdentity, grpc_channel, server_config, tls_provider,
};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
    crypto::{SupportedKxGroup, aws_lc_rs},
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    collections::BTreeSet,
    hint::black_box,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use tls_support::{Authority, Identity};
use tokio::{net::TcpListener, sync::watch, task::JoinSet};

const WARMUP: usize = 50;
const HANDSHAKES: usize = 2_000;
const CONNECTS: usize = 300;
const BURST: usize = 100;
const BURSTS: usize = 10;
const RESTARTS: usize = 30;
const IDLE: usize = 1_000;

/// Counts live Rust allocations. AWS-LC allocates through C, so resident memory
/// is reported alongside.
struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn cpu(clock: libc::clockid_t) -> Duration {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    assert_eq!(unsafe { libc::clock_gettime(clock, &mut time) }, 0);
    Duration::new(time.tv_sec as u64, time.tv_nsec as u32)
}

fn thread_cpu() -> Duration {
    cpu(libc::CLOCK_THREAD_CPUTIME_ID)
}

fn process_cpu() -> Duration {
    cpu(libc::CLOCK_PROCESS_CPUTIME_ID)
}

fn resident_bytes() -> Result<usize> {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()?;
    Ok(String::from_utf8(output.stdout)?.trim().parse::<usize>()? * 1024)
}

fn summary(mut samples: Vec<Duration>) -> String {
    samples.sort_unstable();
    let at = |percent: usize| samples[(samples.len() - 1) * percent / 100].as_secs_f64() * 1e6;
    format!(
        "median {:>9.1} us   p10 {:>9.1}   p90 {:>9.1}   p99 {:>9.1}",
        at(50),
        at(10),
        at(90),
        at(99)
    )
}

/// Both ends of one configuration, equal except for the key exchange group.
struct Pair {
    name: &'static str,
    client: Arc<ClientConfig>,
    server: Arc<ServerConfig>,
}

impl Pair {
    fn new(
        name: &'static str,
        group: &'static dyn SupportedKxGroup,
        ca: &Authority,
        server: &Identity,
        client: &Identity,
    ) -> Result<Self> {
        let mut provider = (*tls_provider()).clone();
        provider.kx_groups = vec![group];
        let provider = Arc::new(provider);
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from_pem_slice(ca.pem.as_bytes())?)?;
        let roots = Arc::new(roots);
        let chain = |identity: &Identity| -> Result<_> {
            Ok((
                vec![CertificateDer::from_pem_slice(identity.cert.as_bytes())?],
                PrivateKeyDer::from_pem_slice(identity.key.as_bytes())?,
            ))
        };
        let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
            roots.clone(),
            provider.clone(),
        )
        .build()?;
        let (certificates, key) = chain(server)?;
        let mut server = ServerConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_client_cert_verifier(verifier)
            .with_single_cert(certificates, key)?;
        // Kasumi neither issues nor accepts resumable sessions.
        server.send_tls13_tickets = 0;
        let (certificates, key) = chain(client)?;
        let mut client = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_root_certificates(roots)
            .with_client_auth_cert(certificates, key)?;
        client.resumption = rustls::client::Resumption::disabled();
        Ok(Self {
            name,
            client: Arc::new(client),
            server: Arc::new(server),
        })
    }

    fn handshake(&self) -> Result<Handshake> {
        let started = Instant::now();
        let mut cost = [Duration::ZERO; 2];
        let mut bytes = [0; 2];
        let mut hello = 0;
        let mark = thread_cpu();
        let mut client =
            ClientConnection::new(self.client.clone(), "127.0.0.1".try_into().unwrap())?;
        cost[0] += thread_cpu() - mark;
        let mark = thread_cpu();
        let mut server = ServerConnection::new(self.server.clone())?;
        cost[1] += thread_cpu() - mark;
        let mut wire = Vec::with_capacity(16 << 10);
        while client.is_handshaking() || server.is_handshaking() {
            wire.clear();
            let mark = thread_cpu();
            while client.wants_write() {
                client.write_tls(&mut wire)?;
            }
            cost[0] += thread_cpu() - mark;
            bytes[0] += wire.len();
            if hello == 0 {
                hello = wire.len();
            }
            let mark = thread_cpu();
            let mut input = wire.as_slice();
            while !input.is_empty() {
                server.read_tls(&mut input)?;
                server.process_new_packets()?;
            }
            wire.clear();
            while server.wants_write() {
                server.write_tls(&mut wire)?;
            }
            cost[1] += thread_cpu() - mark;
            bytes[1] += wire.len();
            let mark = thread_cpu();
            let mut input = wire.as_slice();
            while !input.is_empty() {
                client.read_tls(&mut input)?;
                client.process_new_packets()?;
            }
            cost[0] += thread_cpu() - mark;
        }
        Ok(Handshake {
            elapsed: started.elapsed(),
            cpu: cost,
            bytes,
            hello,
            ends: (client, server),
        })
    }
}

struct Handshake {
    elapsed: Duration,
    cpu: [Duration; 2],
    bytes: [usize; 2],
    hello: usize,
    ends: (ClientConnection, ServerConnection),
}

fn compare_key_exchange(pairs: &[Pair]) -> Result<()> {
    println!("\nIn-memory mutual handshakes, {HANDSHAKES} of each, interleaved");
    let mut samples = vec![<[Vec<Duration>; 4]>::default(); pairs.len()];
    let mut wire = vec![([0; 2], 0); pairs.len()];
    for round in 0..WARMUP + HANDSHAKES {
        for step in 0..pairs.len() {
            // Alternate the order so neither always follows the other.
            let index = (round + step) % pairs.len();
            let one = pairs[index].handshake()?;
            wire[index] = (one.bytes, one.hello);
            if round >= WARMUP {
                samples[index][0].push(one.cpu[0]);
                samples[index][1].push(one.cpu[1]);
                samples[index][2].push(one.cpu[0] + one.cpu[1]);
                samples[index][3].push(one.elapsed);
            }
        }
    }
    for ((pair, samples), (bytes, hello)) in pairs.iter().zip(samples).zip(wire) {
        println!(
            "{:<16} client sends {} bytes (first flight {hello}), server sends {} bytes",
            pair.name, bytes[0], bytes[1]
        );
        for (label, samples) in ["client CPU", "server CPU", "total CPU", "elapsed"]
            .iter()
            .zip(samples)
        {
            println!("  {label:<11} {}", summary(samples));
        }
    }
    println!("\nMemory per idle connection, client and server ends together, {IDLE} held");
    for pair in pairs {
        let (heap, resident) = (LIVE.load(Ordering::Relaxed), resident_bytes()?);
        let held = (0..IDLE)
            .map(|_| Ok(pair.handshake()?.ends))
            .collect::<Result<Vec<_>>>()?;
        println!(
            "{:<16} Rust heap {:>7.1} KiB   resident growth {:>7.1} KiB",
            pair.name,
            (LIVE.load(Ordering::Relaxed) - heap) as f64 / IDLE as f64 / 1024.0,
            resident_bytes()?.saturating_sub(resident) as f64 / IDLE as f64 / 1024.0,
        );
        black_box(held);
    }
    Ok(())
}

/// The shipped listener with the shipped policy.
struct Listener {
    stop: watch::Sender<bool>,
    task: tokio::task::JoinHandle<Result<()>>,
}

impl Listener {
    fn start(socket: TcpListener, ca: &Authority, server: &Identity) -> Result<Self> {
        let config = server_config(
            &server.tls()?,
            ClientAuthentication::Required {
                trusted_ca_pem: ca.pem.as_bytes(),
            },
        )?;
        let (stop, stopped) = watch::channel(false);
        let router = Router::new().fallback(|| async { "ready" });
        let limits = ListenerLimits::default();
        let audit = tls_support::audit();
        let task = tokio::spawn(serve_tls(socket, config, router, limits, audit, stopped));
        Ok(Self { stop, task })
    }
    async fn stop(self) -> Result<()> {
        self.stop.send(true)?;
        self.task.await?
    }
}

async fn request(channel: &tonic::transport::Channel, endpoint: &str) -> Result<()> {
    use tower::{Service, ServiceExt};
    let mut channel = channel.clone();
    let request = axum::http::Request::post(endpoint).body(tonic::body::Body::empty())?;
    let response = channel.ready().await?.call(request).await?;
    ensure!(response.status().is_success(), "request failed");
    Ok(())
}

async fn shipped_paths(ca: &Authority, server: &Identity, caller: &TlsIdentity) -> Result<()> {
    let socket = TcpListener::bind("127.0.0.1:0").await?;
    let address = socket.local_addr()?;
    let endpoint = format!("https://{address}");
    let pins: BTreeSet<CertificatePin> = [server.tls()?.certificate_pin()].into();
    let trusted = ca.pem.as_bytes();
    let listener = Listener::start(socket, ca, server)?;

    println!("\nNative channel to the shipped listener over loopback TCP");
    let (mut opened, mut first, mut reused) = (Vec::new(), Vec::new(), Vec::new());
    let mut spent = Duration::ZERO;
    for round in 0..WARMUP + CONNECTS {
        let (mark, started) = (process_cpu(), Instant::now());
        let channel = grpc_channel(&endpoint, caller, trusted, pins.clone()).await?;
        let connected = started.elapsed();
        request(&channel, &endpoint).await?;
        let answered = started.elapsed();
        let used = process_cpu() - mark;
        let started = Instant::now();
        request(&channel, &endpoint).await?;
        if round >= WARMUP {
            opened.push(connected);
            first.push(answered);
            reused.push(started.elapsed());
            spent += used;
        }
    }
    println!("  connect            {}", summary(opened));
    println!("  connect + request  {}", summary(first));
    println!("  pooled request     {}", summary(reused));
    println!(
        "  process CPU per connect + request, both ends: {:.1} us",
        spent.as_secs_f64() * 1e6 / CONNECTS as f64
    );

    println!("\n{BURST} clients connecting at once, each sending one request, {BURSTS} bursts");
    let (mut elapsed, mut used) = (Vec::new(), Vec::new());
    for _ in 0..BURSTS {
        let (mark, started) = (process_cpu(), Instant::now());
        let mut clients = JoinSet::new();
        for _ in 0..BURST {
            let (endpoint, caller, pins) = (endpoint.clone(), caller.clone(), pins.clone());
            let trusted = trusted.to_vec();
            clients.spawn(async move {
                let channel = grpc_channel(&endpoint, &caller, &trusted, pins).await?;
                request(&channel, &endpoint).await
            });
        }
        while let Some(client) = clients.join_next().await {
            client??;
        }
        elapsed.push(started.elapsed());
        used.push(process_cpu() - mark);
        // The listener admits 128 connections. Let it retire this burst.
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    println!("  whole burst        {}", summary(elapsed));
    println!("  process CPU        {}", summary(used));

    println!("\nPooled channel recovering after its listener restarts, {RESTARTS} times");
    let channel = grpc_channel(&endpoint, caller, trusted, pins).await?;
    request(&channel, &endpoint).await?;
    let mut listener = listener;
    let mut recovered = Vec::new();
    for _ in 0..RESTARTS {
        listener.stop().await?;
        let socket = TcpListener::bind(address).await?;
        listener = Listener::start(socket, ca, server)?;
        let started = Instant::now();
        // The first call may only report the connection that was closed.
        while request(&channel, &endpoint).await.is_err() {
            ensure!(started.elapsed() < Duration::from_secs(30), "no recovery");
        }
        recovered.push(started.elapsed());
    }
    println!("  first answer       {}", summary(recovered));
    drop(channel);
    listener.stop().await
}

fn main() -> Result<()> {
    let ca = Authority::new()?;
    let server = ca.issue("127.0.0.1")?;
    let caller = ca.issue("service.example")?;
    let pairs = [
        ("X25519", aws_lc_rs::kx_group::X25519),
        ("X25519MLKEM768", aws_lc_rs::kx_group::X25519MLKEM768),
    ]
    .map(|(name, group)| Pair::new(name, group, &ca, &server, &caller))
    .into_iter()
    .collect::<Result<Vec<_>>>()?;
    println!(
        "{} {}, {} logical CPUs, {} build",
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::thread::available_parallelism()?,
        if cfg!(debug_assertions) {
            "UNOPTIMIZED"
        } else {
            "optimized"
        }
    );
    compare_key_exchange(&pairs)?;
    tokio::runtime::Runtime::new()?.block_on(shipped_paths(&ca, &server, &caller.tls()?))
}

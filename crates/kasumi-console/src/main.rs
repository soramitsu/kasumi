//! `kasumi-console`: a loopback web console for a running Kasumi instance.

use anyhow::{Context, Result};
use kasumi_console::{
    http::{Console, router},
    options::{Options, USAGE},
};
use std::{net::Ipv4Addr, process::ExitCode, sync::Arc};

fn main() -> ExitCode {
    // This process reads client private keys and bearer tokens.
    if let Err(error) = kasumi_server::process_limits::disable_core_files() {
        eprintln!("Error: cannot disable core files: {error}");
        return ExitCode::FAILURE;
    }
    kasumi_server::process_runtime::block_on(|| async {
        match run().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("Error: {error:#}");
                ExitCode::FAILURE
            }
        }
    })
}

async fn run() -> Result<()> {
    let arguments = std::env::args_os()
        .skip(1)
        .map(|argument| argument.into_string().ok())
        .collect::<Option<Vec<_>>>()
        .context("arguments must be UTF-8")?;
    let Some(options) = Options::parse(&arguments)? else {
        println!("{USAGE}");
        return Ok(());
    };
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, options.port))
        .await
        .with_context(|| format!("cannot listen on 127.0.0.1:{}; try --port 0", options.port))?;
    let port = listener.local_addr()?.port();
    let token = Console::random_token();
    let console = Arc::new(Console::new(port, options.read_only, &token));
    for source in &options.sources {
        let path = std::path::absolute(source)?;
        console.instances.add(&path)?;
    }
    // The token follows `#`, which a browser never sends to a server. It is
    // printed rather than passed to a browser command, whose arguments other
    // local users could read.
    println!("Kasumi console: http://127.0.0.1:{port}/#{token}");
    if options.read_only {
        println!("Read-only: operations that change the instance are refused.");
    }
    println!("Press Ctrl-C to stop.");
    axum::serve(listener, router(console))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

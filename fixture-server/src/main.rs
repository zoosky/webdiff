//! Serves one fixture site on a fixed port, for manual runs.
//!
//! ```text
//! cargo run -p webdiff-fixture-server -- --site site-b --port 9000
//! ```
//!
//! Tests use the library API (`FixtureServer::start`) instead, which binds a
//! free port for each test.

use std::net::IpAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use webdiff_fixture_server::{FixtureServer, Options, default_sites_dir};

/// Serve a webdiff fixture site on a local port.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// The fixture site to serve: a directory in the sites directory, for
    /// example site-a, site-b, or staging.
    #[arg(long, default_value = "site-a")]
    site: String,

    /// The port to listen on. 0 selects a free port.
    #[arg(long, default_value_t = 9000)]
    port: u16,

    /// The address to listen on.
    #[arg(long, default_value = "127.0.0.1")]
    address: IpAddr,

    /// A delay before each response of the site, in milliseconds.
    #[arg(long, env = "DELAY_MS", default_value_t = 0)]
    delay_ms: u64,

    /// The directory that contains the fixture sites. The default is the
    /// sites directory of this repository.
    #[arg(long)]
    sites_dir: Option<PathBuf>,

    /// Serve HTTPS with a new self-signed certificate, which a client
    /// refuses by default.
    #[arg(long)]
    tls: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let options = Options {
        sites_dir: args.sites_dir.unwrap_or_else(default_sites_dir),
        address: args.address,
        port: args.port,
        delay: Duration::from_millis(args.delay_ms),
        tls: args.tls,
    };
    match FixtureServer::start_with(&args.site, options) {
        Ok(server) => {
            println!(
                "Serving {} at {} (press Ctrl-C to stop)",
                args.site,
                server.url()
            );
            loop {
                std::thread::park();
            }
        }
        Err(error) => {
            eprintln!("webdiff-fixture-server: {error}");
            ExitCode::from(2)
        }
    }
}

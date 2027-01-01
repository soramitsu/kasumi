//! Command line.

use anyhow::{Context, Result, bail, ensure};
use std::path::PathBuf;

pub const DEFAULT_PORT: u16 = 9460;
pub const USAGE: &str = "usage: kasumi-console [--profiles DIRECTORY]... [--profile FILE]... [--config FILE]... [--port PORT] [--read-only]

Serves a web console on 127.0.0.1 for administering a running Kasumi instance.

  --profiles DIRECTORY  an installation, or its profiles directory; uses every
                        client profile in it as one instance
  --profile FILE        one installed client profile
  --config FILE         one administrative client file (kasumictl example-config)
  --port PORT           loopback port (default 9460; 0 picks a free port)
  --read-only           refuse every operation that changes the instance

You can also add an instance from the console itself. The printed address
contains this run's access token: open it in a browser on this machine and do
not share it.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Instances to open at start, in order.
    pub sources: Vec<PathBuf>,
    pub port: u16,
    pub read_only: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            port: DEFAULT_PORT,
            read_only: false,
        }
    }
}

impl Options {
    /// `None` asks for the usage text.
    pub fn parse(arguments: &[String]) -> Result<Option<Self>> {
        let mut options = Self::default();
        let mut port = None;
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            match argument.as_str() {
                "help" | "--help" | "-h" => return Ok(None),
                "--read-only" => options.read_only = true,
                "--port" => {
                    ensure!(port.is_none(), "--port was given twice");
                    let value = rest.next().context("--port needs a number")?;
                    port = Some(value.parse().context("--port must be 0 to 65535")?);
                }
                // A source says what it is once it is read; the three names
                // exist so that a command line reads like kasumictl's.
                "--profiles" | "--profile" | "--config" => {
                    let path = rest
                        .next()
                        .with_context(|| format!("{argument} needs a path"))?;
                    options.sources.push(PathBuf::from(path));
                }
                _ => bail!("unknown argument {argument}\n\n{USAGE}"),
            }
        }
        options.port = port.unwrap_or(DEFAULT_PORT);
        Ok(Some(options))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Option<Options>> {
        Options::parse(
            &arguments
                .iter()
                .map(|a| (*a).to_owned())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn sources_keep_their_order_and_defaults_apply() {
        let options = parse(&["--profiles", "/a", "--config", "/b", "--read-only"])
            .unwrap()
            .unwrap();
        assert_eq!(options.sources, [PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(options.port, DEFAULT_PORT);
        assert!(options.read_only);
        assert_eq!(parse(&[]).unwrap().unwrap(), Options::default());
        assert!(parse(&["--help"]).unwrap().is_none());
    }

    #[test]
    fn malformed_arguments_are_refused() {
        for bad in [
            &["--port"][..],
            &["--port", "70000"],
            &["--port", "1", "--port", "2"],
            &["--profile"],
            &["--listen", "0.0.0.0"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}

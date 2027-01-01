//! A web console for one operator, on the operator's own machine.
//!
//! A browser cannot use Kasumi's pinned mutual TLS or its owner-only credential
//! files, so this process does. It listens on loopback, serves the page, and
//! turns each request from that page into one typed administrative call.
//! Private keys and bearer tokens stay in this process: no response contains
//! one, and operations that would return one are not offered.

// The loopback fixture awaits the complete server startup future.
#![cfg_attr(all(test, feature = "reuse-data-channel"), recursion_limit = "256")]

pub mod bridge;
mod data_channel;
pub mod http;
pub mod instances;
pub mod options;

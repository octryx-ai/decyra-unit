//! Allowed server and stream keys.

mod input;
mod server;
#[cfg(feature = "project-docs")]
pub(crate) mod steps;
mod stream;

pub(crate) use input::{BACKGROUND, FALLBACK, FEED, INPUT, NAMES};
pub(crate) use server::{HTTP, KEEP_ALIVE, LIMITS, ROOT as SERVER, TENANTS, TLS};
pub(crate) use stream::{OUTPUT, PIPELINE, ROOT as STREAM, SYNC_RESPONSE};

pub(crate) use decyra_model::reference::{Key, Section, key};

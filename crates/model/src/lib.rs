//! Data model of dojo: the registry of repositories, a repository's `dojo.toml`,
//! check ids, findings and reports.
//!
//! Pure: no I/O. Every parser refuses input larger than [`MAX_INPUT`] and unknown
//! fields, and never panics on hostile input.

mod allow;
mod assets;
mod check;
mod config;
mod error;
mod finding;
mod parse;
mod registry;
mod tier;

pub use allow::{Allow, AllowOutcome, apply_allows};
pub use assets::{Assets, RULES_HEADER};
pub use check::CheckId;
pub use config::{ChecksSection, RepoConfig, RepoSection};
pub use error::ModelError;
pub use finding::{Finding, Report, Severity};
pub use registry::{Registry, RepoEntry, Status};
pub use tier::Tier;

/// Largest registry or `dojo.toml` accepted, in bytes (1 MiB).
pub const MAX_INPUT: usize = 1024 * 1024;

/// License expression of open repositories unless the registry overrides it.
pub const OPEN_LICENSE: &str = "MIT OR Apache-2.0";

/// SPDX identifier of the noncommercial tier.
pub const NONCOMMERCIAL_LICENSE: &str = "PolyForm-Noncommercial-1.0.0";

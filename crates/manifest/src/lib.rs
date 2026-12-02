//! Bounded parsers for the manifests dojo inspects: `Cargo.toml` (packages and
//! workspace roots), `.cargo/config.toml` flags, the `check` task of `mise.toml`, `package.json`, `siblings.toml` and GitHub workflows, plus path resolution and member globs.
//!
//! Pure: no I/O. Every parser refuses input over [`MAX_MANIFEST`], malformed or too
//! deeply nested input, and fields of the wrong type with a [`ManifestError`]; none
//! panics. Fields dojo does not read are ignored, as Cargo and npm have many.

mod cargo;
mod cargo_config;
mod error;
mod members;
mod mise;
mod npm;
mod resolve;
mod siblings;
mod value;
mod workflow;

pub use cargo::{
    CargoManifest, DepKind, Dependency, DojoMetadata, Inheritable, Kind, Lints, Package, Publish,
    Target, Workspace, WorkspacePackage,
};
pub use cargo_config::CargoConfig;
pub use error::ManifestError;
pub use members::{MemberPattern, expand_members};
pub use mise::{MiseConfig, MiseTask};
pub use npm::{NpmDepKind, NpmDependency, NpmSpec, PackageJson};
pub use resolve::{PathTarget, resolve_path};
pub use siblings::{SIBLINGS_HEADER, Siblings, is_commit_sha, is_sibling_name};
pub use workflow::{Job, Step, Workflow, unquote_value};

/// Largest manifest accepted, in bytes (1 MiB).
pub const MAX_MANIFEST: usize = 1024 * 1024;

use std::collections::BTreeMap;

use toml::{Table, Value};

use crate::ManifestError;
use crate::error::invalid;
use crate::value::{boolean, join, parse_toml, string, string_array, strings, table};

/// A field that may be set directly or inherited with `field.workspace = true`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Inheritable<T> {
    /// Not set.
    #[default]
    Absent,
    /// Set in this manifest.
    Value(T),
    /// `{ workspace = true }`: taken from `[workspace.package]`.
    Workspace,
}

impl<T> Inheritable<T> {
    /// The direct value, `None` when absent or inherited.
    pub fn value(&self) -> Option<&T> {
        match self {
            Inheritable::Value(v) => Some(v),
            _ => None,
        }
    }

    /// Whether the field is `{ workspace = true }`.
    pub fn is_workspace(&self) -> bool {
        matches!(self, Inheritable::Workspace)
    }
}

/// `publish` of a package or `[workspace.package]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Publish {
    /// `publish = true`.
    Allowed,
    /// `publish = false` or `publish = []`.
    Forbidden,
    /// `publish = ["registry", ...]`, non-empty.
    Registries(Vec<String>),
}

/// `[package.metadata.dojo] kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Traits, their types and their error; no I/O.
    Contract,
    /// One implementation of a contract (`implements` names it).
    Implementation,
    /// A pure library that is neither a contract nor an implementation.
    Library,
    /// A binary or composition root.
    App,
    /// Test support or test-only crate.
    Test,
    /// Fuzz targets.
    Fuzz,
}

impl Kind {
    fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "contract" => Kind::Contract,
            "implementation" => Kind::Implementation,
            "library" => Kind::Library,
            "app" => Kind::App,
            "test" => Kind::Test,
            "fuzz" => Kind::Fuzz,
            _ => return None,
        })
    }

    /// The name as written in `Cargo.toml`.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Contract => "contract",
            Kind::Implementation => "implementation",
            Kind::Library => "library",
            Kind::App => "app",
            Kind::Test => "test",
            Kind::Fuzz => "fuzz",
        }
    }
}

/// `[package.metadata.dojo]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DojoMetadata {
    /// The package's role; `None` when not declared.
    pub kind: Option<Kind>,
    /// For implementations: the contract crate implemented.
    pub implements: Option<String>,
}

/// `[package]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Package name (required).
    pub name: String,
    /// `publish`.
    pub publish: Inheritable<Publish>,
    /// `license` (SPDX expression).
    pub license: Inheritable<String>,
    /// `license-file`.
    pub license_file: Inheritable<String>,
    /// `[package.metadata.dojo]`.
    pub dojo: DojoMetadata,
}

/// A `[lib]` or `[[bin]]` target as declared (auto-discovered targets are not listed).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    /// `name`.
    pub name: Option<String>,
    /// `path`.
    pub path: Option<String>,
}

/// Which `[lints]` a package uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lints {
    /// No `[lints]` table.
    Absent,
    /// `[lints] workspace = true`.
    Workspace,
    /// Lints set locally instead of inherited.
    Local,
}

/// Which dependency table an entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DepKind {
    /// `[dependencies]`.
    Normal,
    /// `[dev-dependencies]`.
    Dev,
    /// `[build-dependencies]`.
    Build,
}

/// One dependency entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The key in the table (the name the code uses).
    pub name: String,
    /// `package`, when the crate is renamed.
    pub package: Option<String>,
    /// Table it came from.
    pub kind: DepKind,
    /// The `cfg(...)` or triple of a `[target.*.dependencies]` table.
    pub target: Option<String>,
    /// `workspace = true`.
    pub workspace: bool,
    /// `path`, relative to the manifest's directory.
    pub path: Option<String>,
    /// `git` URL.
    pub git: Option<String>,
    /// `version` requirement (a bare string entry is a version).
    pub version: Option<String>,
    /// `features`.
    pub features: Vec<String>,
    /// `optional`.
    pub optional: bool,
    /// `default-features`.
    pub default_features: Option<bool>,
}

impl Dependency {
    /// The crate's real name: `package` when renamed, else the key.
    pub fn crate_name(&self) -> &str {
        self.package.as_deref().unwrap_or(&self.name)
    }

    /// Whether this entry pulls the crate from a registry by an inline version
    /// (not `workspace = true`, no `path`, no `git`).
    pub fn is_inline_registry(&self) -> bool {
        !self.workspace && self.path.is_none() && self.git.is_none()
    }
}

/// `[workspace.package]` fields dojo reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspacePackage {
    /// `license`.
    pub license: Option<String>,
    /// `license-file`.
    pub license_file: Option<String>,
    /// `publish`.
    pub publish: Option<Publish>,
}

/// `[workspace]` of a root manifest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workspace {
    /// `members` patterns as written.
    pub members: Vec<String>,
    /// `exclude` paths as written.
    pub exclude: Vec<String>,
    /// `[workspace.package]`.
    pub package: WorkspacePackage,
    /// `[workspace.dependencies]` (kind `Normal`).
    pub dependencies: Vec<Dependency>,
    /// `[workspace.lints.rust]`: lint name to level.
    pub lints_rust: BTreeMap<String, String>,
    /// `[workspace.lints.clippy]`: lint name to level.
    pub lints_clippy: BTreeMap<String, String>,
}

/// A parsed `Cargo.toml`: a package, a workspace root, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoManifest {
    /// `[package]`; `None` for a virtual workspace root.
    pub package: Option<Package>,
    /// `[lib]` when declared.
    pub lib: Option<Target>,
    /// `[[bin]]` entries.
    pub bins: Vec<Target>,
    /// `[lints]`.
    pub lints: Lints,
    /// `[lints.rust]` of a package that sets its lints locally: lint name to level.
    pub lints_rust: BTreeMap<String, String>,
    /// `[features]`.
    pub features: BTreeMap<String, Vec<String>>,
    /// Every dependency of every kind and target.
    pub dependencies: Vec<Dependency>,
    /// `[workspace]` when this is a workspace root.
    pub workspace: Option<Workspace>,
    /// Entries of every `[patch.<source>]` table and of `[replace]` (kind `Normal`);
    /// they swap crates into the build like dependencies.
    pub patches: Vec<Dependency>,
}

impl CargoManifest {
    /// Parses a `Cargo.toml`.
    ///
    /// Refuses input over [`crate::MAX_MANIFEST`], TOML errors (nesting beyond the
    /// parser's recursion limit included), a `[package]` without a string `name`, an
    /// unknown `kind`, and wrong types in any field listed on this type.
    pub fn parse(input: &str) -> Result<CargoManifest, ManifestError> {
        let root = parse_toml(input)?;
        let package = table(&root, "package", "")?
            .map(parse_package)
            .transpose()?;
        let lib = table(&root, "lib", "")?
            .map(|t| parse_target(t, "lib"))
            .transpose()?;
        let bins = match root.get("bin") {
            None => Vec::new(),
            Some(Value::Array(items)) => items
                .iter()
                .map(|i| match i {
                    Value::Table(t) => parse_target(t, "bin"),
                    _ => Err(invalid("bin", "expected an array of tables")),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(invalid("bin", "expected an array of tables")),
        };
        let (lints, lints_rust) = match table(&root, "lints", "")? {
            None => (Lints::Absent, BTreeMap::new()),
            Some(t) if boolean(t, "workspace", "lints")? == Some(true) => {
                (Lints::Workspace, BTreeMap::new())
            }
            Some(t) => (Lints::Local, lint_levels(t, "rust", "lints")?),
        };
        let mut features = BTreeMap::new();
        if let Some(t) = table(&root, "features", "")? {
            for (k, v) in t {
                features.insert(k.clone(), string_array(v, &join("features", k))?);
            }
        }
        let mut dependencies = Vec::new();
        collect_deps(&root, "", None, &mut dependencies)?;
        if let Some(targets) = table(&root, "target", "")? {
            for (cfg, t) in targets {
                let Value::Table(t) = t else {
                    return Err(invalid(join("target", cfg), "expected a table"));
                };
                collect_deps(t, &join("target", cfg), Some(cfg), &mut dependencies)?;
            }
        }
        let workspace = table(&root, "workspace", "")?
            .map(parse_workspace)
            .transpose()?;
        let mut patches = Vec::new();
        if let Some(sources) = table(&root, "patch", "")? {
            for (source, t) in sources {
                let at = join("patch", source);
                let Value::Table(t) = t else {
                    return Err(invalid(at, "expected a table"));
                };
                for (name, v) in t {
                    patches.push(parse_dep(name, v, DepKind::Normal, None, &join(&at, name))?);
                }
            }
        }
        if let Some(t) = table(&root, "replace", "")? {
            for (spec, v) in t {
                patches.push(parse_dep(
                    spec,
                    v,
                    DepKind::Normal,
                    None,
                    &join("replace", spec),
                )?);
            }
        }
        Ok(CargoManifest {
            package,
            lib,
            bins,
            lints,
            lints_rust,
            features,
            dependencies,
            workspace,
            patches,
        })
    }

    /// Dependencies from one table kind, every target included.
    pub fn deps(&self, kind: DepKind) -> impl Iterator<Item = &Dependency> {
        self.dependencies.iter().filter(move |d| d.kind == kind)
    }

    /// Whether `[features]` declares `name`.
    pub fn has_feature(&self, name: &str) -> bool {
        self.features.contains_key(name)
    }
}

fn parse_package(t: &Table) -> Result<Package, ManifestError> {
    let name = string(t, "name", "package")?.ok_or_else(|| invalid("package.name", "missing"))?;
    let publish = match t.get("publish") {
        None => Inheritable::Absent,
        Some(v) if is_workspace_ref(v, "package.publish")? => Inheritable::Workspace,
        Some(v) => Inheritable::Value(parse_publish(v, "package.publish")?),
    };
    let license = inheritable_string(t, "license", "package")?;
    let license_file = inheritable_string(t, "license-file", "package")?;
    let mut dojo = DojoMetadata::default();
    if let Some(meta) = table(t, "metadata", "package")?
        && let Some(d) = table(meta, "dojo", "package.metadata")?
    {
        dojo.kind = match string(d, "kind", "package.metadata.dojo")? {
            None => None,
            Some(k) => Some(Kind::parse(&k).ok_or_else(|| {
                invalid(
                    "package.metadata.dojo.kind",
                    format!(
                        "unknown kind `{}` (contract, implementation, library, app, test, fuzz)",
                        k.chars().take(64).collect::<String>()
                    ),
                )
            })?),
        };
        dojo.implements = string(d, "implements", "package.metadata.dojo")?;
    }
    Ok(Package {
        name,
        publish,
        license,
        license_file,
        dojo,
    })
}

fn is_workspace_ref(v: &Value, at: &str) -> Result<bool, ManifestError> {
    let Value::Table(t) = v else {
        return Ok(false);
    };
    match boolean(t, "workspace", at)? {
        Some(true) => Ok(true),
        _ => Err(invalid(at, "a table here must be `{ workspace = true }`")),
    }
}

fn inheritable_string(
    t: &Table,
    key: &str,
    at: &str,
) -> Result<Inheritable<String>, ManifestError> {
    let field = join(at, key);
    match t.get(key) {
        None => Ok(Inheritable::Absent),
        Some(Value::String(s)) => Ok(Inheritable::Value(s.clone())),
        Some(v) if is_workspace_ref(v, &field)? => Ok(Inheritable::Workspace),
        Some(_) => Err(invalid(
            field,
            "expected a string or `{ workspace = true }`",
        )),
    }
}

fn parse_publish(v: &Value, at: &str) -> Result<Publish, ManifestError> {
    match v {
        Value::Boolean(true) => Ok(Publish::Allowed),
        Value::Boolean(false) => Ok(Publish::Forbidden),
        Value::Array(_) => {
            let regs = string_array(v, at)?;
            Ok(if regs.is_empty() {
                Publish::Forbidden
            } else {
                Publish::Registries(regs)
            })
        }
        _ => Err(invalid(
            at,
            "expected a boolean or an array of registry names",
        )),
    }
}

fn parse_target(t: &Table, at: &str) -> Result<Target, ManifestError> {
    Ok(Target {
        name: string(t, "name", at)?,
        path: string(t, "path", at)?,
    })
}

const DEP_TABLES: [(&str, DepKind); 5] = [
    ("dependencies", DepKind::Normal),
    ("dev-dependencies", DepKind::Dev),
    ("dev_dependencies", DepKind::Dev),
    ("build-dependencies", DepKind::Build),
    ("build_dependencies", DepKind::Build),
];

fn collect_deps(
    t: &Table,
    at: &str,
    target: Option<&str>,
    out: &mut Vec<Dependency>,
) -> Result<(), ManifestError> {
    for (key, kind) in DEP_TABLES {
        if let Some(deps) = table(t, key, at)? {
            for (name, v) in deps {
                out.push(parse_dep(
                    name,
                    v,
                    kind,
                    target,
                    &join(&join(at, key), name),
                )?);
            }
        }
    }
    Ok(())
}

fn parse_dep(
    name: &str,
    v: &Value,
    kind: DepKind,
    target: Option<&str>,
    at: &str,
) -> Result<Dependency, ManifestError> {
    let mut dep = Dependency {
        name: name.to_owned(),
        package: None,
        kind,
        target: target.map(str::to_owned),
        workspace: false,
        path: None,
        git: None,
        version: None,
        features: Vec::new(),
        optional: false,
        default_features: None,
    };
    match v {
        Value::String(s) => dep.version = Some(s.clone()),
        Value::Table(t) => {
            dep.package = string(t, "package", at)?;
            dep.workspace = boolean(t, "workspace", at)?.unwrap_or(false);
            dep.path = string(t, "path", at)?;
            dep.git = string(t, "git", at)?;
            dep.version = string(t, "version", at)?;
            dep.features = strings(t, "features", at)?;
            dep.optional = boolean(t, "optional", at)?.unwrap_or(false);
            dep.default_features = match boolean(t, "default-features", at)? {
                Some(b) => Some(b),
                None => boolean(t, "default_features", at)?,
            };
        }
        _ => return Err(invalid(at, "expected a version string or a table")),
    }
    Ok(dep)
}

fn parse_workspace(t: &Table) -> Result<Workspace, ManifestError> {
    let mut ws = Workspace {
        members: strings(t, "members", "workspace")?,
        exclude: strings(t, "exclude", "workspace")?,
        ..Workspace::default()
    };
    if let Some(p) = table(t, "package", "workspace")? {
        ws.package.license = string(p, "license", "workspace.package")?;
        ws.package.license_file = string(p, "license-file", "workspace.package")?;
        ws.package.publish = p
            .get("publish")
            .map(|v| parse_publish(v, "workspace.package.publish"))
            .transpose()?;
    }
    if let Some(deps) = table(t, "dependencies", "workspace")? {
        for (name, v) in deps {
            ws.dependencies.push(parse_dep(
                name,
                v,
                DepKind::Normal,
                None,
                &join("workspace.dependencies", name),
            )?);
        }
    }
    if let Some(lints) = table(t, "lints", "workspace")? {
        ws.lints_rust = lint_levels(lints, "rust", "workspace.lints")?;
        ws.lints_clippy = lint_levels(lints, "clippy", "workspace.lints")?;
    }
    Ok(ws)
}

fn lint_levels(
    lints: &Table,
    tool: &str,
    prefix: &str,
) -> Result<BTreeMap<String, String>, ManifestError> {
    let at = join(prefix, tool);
    let mut out = BTreeMap::new();
    if let Some(t) = table(lints, tool, prefix)? {
        for (name, v) in t {
            let field = join(&at, name);
            let level = match v {
                Value::String(s) => s.clone(),
                Value::Table(l) => {
                    string(l, "level", &field)?.ok_or_else(|| invalid(&field, "missing `level`"))?
                }
                _ => return Err(invalid(field, "expected a level string or a table")),
            };
            out.insert(name.clone(), level);
        }
    }
    Ok(out)
}

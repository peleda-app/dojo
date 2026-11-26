use serde_json::{Map, Value};

use crate::ManifestError;
use crate::error::{check_size, invalid};

/// Which `package.json` dependency table an entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NpmDepKind {
    /// `dependencies`.
    Normal,
    /// `devDependencies`.
    Dev,
    /// `peerDependencies`.
    Peer,
    /// `optionalDependencies`.
    Optional,
}

/// A dependency specifier, classified by protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NpmSpec {
    /// `link:<path>`, or bun's `link:<package name>` when the value names a package.
    Link(String),
    /// `file:<path>`.
    File(String),
    /// `portal:<path>`.
    Portal(String),
    /// A bare `./`, `../`, `/` or `~/` path.
    Path(String),
    /// A git source: `git+<url>`, `git://`, `github:`, `gitlab:`, `bitbucket:` or the
    /// `owner/repo` shorthand, as written.
    Git(String),
    /// `workspace:<range>`.
    Workspace(String),
    /// Anything else (a version range, a URL, a tag), as written.
    Other(String),
}

fn path_like(s: &str) -> bool {
    s.starts_with('.') || s.starts_with('/') || (s.contains('/') && !s.starts_with('@'))
}

fn shorthand(s: &str) -> bool {
    let mut parts = s.split('/');
    let (Some(owner), Some(repo), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let ok = |p: &str| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    ok(owner) && ok(repo.split('#').next().unwrap_or(repo)) && !owner.starts_with('.')
}

impl NpmSpec {
    fn parse(s: &str) -> NpmSpec {
        if let Some(p) = s.strip_prefix("link:") {
            NpmSpec::Link(p.to_owned())
        } else if let Some(p) = s.strip_prefix("file:") {
            NpmSpec::File(p.to_owned())
        } else if let Some(p) = s.strip_prefix("portal:") {
            NpmSpec::Portal(p.to_owned())
        } else if let Some(r) = s.strip_prefix("workspace:") {
            NpmSpec::Workspace(r.to_owned())
        } else if s.starts_with("./")
            || s.starts_with("../")
            || s.starts_with('/')
            || s.starts_with("~/")
            || s == "."
            || s == ".."
        {
            NpmSpec::Path(s.to_owned())
        } else if ["git+", "git://", "github:", "gitlab:", "bitbucket:"]
            .iter()
            .any(|p| s.starts_with(p))
            || shorthand(s)
        {
            NpmSpec::Git(s.to_owned())
        } else {
            NpmSpec::Other(s.to_owned())
        }
    }

    /// The local path of a `link:`, `file:`, `portal:` or bare path specifier; `None`
    /// for a `link:` that names a package instead of a path.
    pub fn local_path(&self) -> Option<&str> {
        match self {
            NpmSpec::Link(p) if path_like(p) => Some(p),
            NpmSpec::File(p) | NpmSpec::Portal(p) | NpmSpec::Path(p) => Some(p),
            _ => None,
        }
    }

    /// The package a `link:` names when it is not a path (bun's `link:<name>`, which
    /// resolves through a global registry of linked packages).
    pub fn linked_package(&self) -> Option<&str> {
        match self {
            NpmSpec::Link(p) if !path_like(p) => Some(p),
            _ => None,
        }
    }
}

/// One dependency of a `package.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpmDependency {
    /// Package name (the key).
    pub name: String,
    /// Table it came from.
    pub kind: NpmDepKind,
    /// The specifier.
    pub spec: NpmSpec,
}

/// The fields of a `package.json` dojo reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageJson {
    /// `name`.
    pub name: Option<String>,
    /// `private`.
    pub private: Option<bool>,
    /// `license` (the legacy `{ "type": ... }` object is read as its `type`).
    pub license: Option<String>,
    /// `workspaces` (array, or the `packages` of the object form).
    pub workspaces: Vec<String>,
    /// Every dependency of every table.
    pub dependencies: Vec<NpmDependency>,
}

const TABLES: [(&str, NpmDepKind); 4] = [
    ("dependencies", NpmDepKind::Normal),
    ("devDependencies", NpmDepKind::Dev),
    ("peerDependencies", NpmDepKind::Peer),
    ("optionalDependencies", NpmDepKind::Optional),
];

impl PackageJson {
    /// Parses a `package.json`.
    ///
    /// Refuses input over [`crate::MAX_MANIFEST`], invalid JSON, nesting beyond 128
    /// levels, a top level that is not an object, and wrong types in the fields read.
    pub fn parse(input: &str) -> Result<PackageJson, ManifestError> {
        check_size(input)?;
        let v: Value = serde_json::from_str(input).map_err(|e| {
            ManifestError::Syntax(format!("line {}: {}", e.line(), short(&e.to_string())))
        })?;
        let Value::Object(o) = v else {
            return Err(invalid("", "the top level must be an object"));
        };
        let license = match o.get("license") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(l)) => Some(
                str_field(l, "type", "license")?
                    .ok_or_else(|| invalid("license.type", "missing"))?,
            ),
            Some(_) => return Err(invalid("license", "expected a string")),
        };
        let workspaces = match o.get("workspaces") {
            None => Vec::new(),
            Some(v @ Value::Array(_)) => str_array(v, "workspaces")?,
            Some(Value::Object(w)) => match w.get("packages") {
                None => Vec::new(),
                Some(v) => str_array(v, "workspaces.packages")?,
            },
            Some(_) => return Err(invalid("workspaces", "expected an array or an object")),
        };
        let mut dependencies = Vec::new();
        for (key, kind) in TABLES {
            match o.get(key) {
                None | Some(Value::Null) => {}
                Some(Value::Object(deps)) => {
                    for (name, spec) in deps {
                        let Value::String(spec) = spec else {
                            return Err(invalid(format!("{key}.{name}"), "expected a string"));
                        };
                        dependencies.push(NpmDependency {
                            name: name.clone(),
                            kind,
                            spec: NpmSpec::parse(spec),
                        });
                    }
                }
                Some(_) => return Err(invalid(key, "expected an object")),
            }
        }
        Ok(PackageJson {
            name: str_field(&o, "name", "")?,
            private: match o.get("private") {
                None | Some(Value::Null) => None,
                Some(Value::Bool(b)) => Some(*b),
                Some(_) => return Err(invalid("private", "expected a boolean")),
            },
            license,
            workspaces,
            dependencies,
        })
    }
}

fn short(s: &str) -> String {
    s.chars().take(300).collect()
}

fn str_field(o: &Map<String, Value>, key: &str, at: &str) -> Result<Option<String>, ManifestError> {
    let field = if at.is_empty() {
        key.to_owned()
    } else {
        format!("{at}.{key}")
    };
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(invalid(field, "expected a string")),
    }
}

fn str_array(v: &Value, at: &str) -> Result<Vec<String>, ManifestError> {
    let Value::Array(items) = v else {
        return Err(invalid(at, "expected an array of strings"));
    };
    items
        .iter()
        .map(|i| match i {
            Value::String(s) => Ok(s.clone()),
            _ => Err(invalid(at, "expected an array of strings")),
        })
        .collect()
}

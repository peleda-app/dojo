use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::parse::{self, valid_repo_name};
use crate::{ModelError, NONCOMMERCIAL_LICENSE, OPEN_LICENSE, Tier};

/// Lifecycle of a repository in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// In use.
    Active,
    /// Being merged into the repository named by [`RepoEntry::into`].
    Merging,
    /// Decided but not created yet.
    Planned,
    /// Gone; nothing may depend on it.
    Retired,
}

/// One repository of the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoEntry {
    /// Directory and repository name: `[a-z][a-z0-9-]*`, at most 64 bytes.
    pub name: String,
    /// License tier.
    pub tier: Tier,
    /// Lifecycle status.
    pub status: Status,
    /// Target repository of a merge; set exactly when `status` is `merging`.
    pub into: Option<String>,
    /// License override; only open repositories may set it.
    pub license: Option<String>,
}

impl RepoEntry {
    /// The SPDX expression the repository's manifests must carry, `None` for private ones.
    pub fn license(&self) -> Option<&str> {
        match self.tier {
            Tier::Open => Some(self.license.as_deref().unwrap_or(OPEN_LICENSE)),
            Tier::Noncommercial => Some(NONCOMMERCIAL_LICENSE),
            Tier::Private => None,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRegistry {
    #[serde(default)]
    repos: BTreeMap<String, RawEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    tier: Tier,
    status: Status,
    into: Option<String>,
    license: Option<String>,
}

/// The validated `registry.toml`: every repository with its tier and status.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registry {
    repos: BTreeMap<String, RepoEntry>,
}

impl Registry {
    /// Parses and validates a registry.
    ///
    /// Refuses input over [`crate::MAX_INPUT`], unknown fields, invalid names, a
    /// `merging` entry without `into` (or `into` on any other status), `into` naming
    /// itself, a missing repository or a retired one, and `license` on a non-open
    /// repository or with characters outside an SPDX expression.
    pub fn parse(input: &str) -> Result<Registry, ModelError> {
        let raw: RawRegistry = parse::toml(input)?;
        let mut repos = BTreeMap::new();
        for (name, e) in &raw.repos {
            if !valid_repo_name(name) {
                return Err(invalid(format!("repository name `{}`", shown(name))));
            }
            match (e.status, &e.into) {
                (Status::Merging, None) => {
                    return Err(invalid(format!("`{name}` is merging but has no `into`")));
                }
                (Status::Merging, Some(target)) => {
                    let Some(t) = raw.repos.get(target) else {
                        return Err(invalid(format!(
                            "`{name}` merges into unknown `{}`",
                            shown(target)
                        )));
                    };
                    if target == name {
                        return Err(invalid(format!("`{name}` merges into itself")));
                    }
                    if t.status == Status::Retired {
                        return Err(invalid(format!("`{name}` merges into retired `{target}`")));
                    }
                }
                (_, Some(_)) => {
                    return Err(invalid(format!("`{name}` has `into` but is not merging")));
                }
                (_, None) => {}
            }
            if let Some(license) = &e.license {
                if e.tier != Tier::Open {
                    return Err(invalid(format!(
                        "`{name}` overrides its license but is not open"
                    )));
                }
                if !valid_spdx(license) {
                    return Err(invalid(format!(
                        "`{name}` license `{}` is not an SPDX expression",
                        shown(license)
                    )));
                }
            }
            repos.insert(
                name.clone(),
                RepoEntry {
                    name: name.clone(),
                    tier: e.tier,
                    status: e.status,
                    into: e.into.clone(),
                    license: e.license.clone(),
                },
            );
        }
        Ok(Registry { repos })
    }

    /// The repository named `name`.
    pub fn get(&self, name: &str) -> Option<&RepoEntry> {
        self.repos.get(name)
    }

    /// Every repository in name order.
    pub fn iter(&self) -> impl Iterator<Item = &RepoEntry> {
        self.repos.values()
    }

    /// Number of repositories.
    pub fn len(&self) -> usize {
        self.repos.len()
    }

    /// Whether the registry lists no repository.
    pub fn is_empty(&self) -> bool {
        self.repos.is_empty()
    }
}

fn invalid(message: String) -> ModelError {
    ModelError::Invalid(message)
}

fn shown(s: &str) -> String {
    s.chars().take(64).collect()
}

fn valid_spdx(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 256
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .-+()".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_INPUT;

    const SAMPLE: &str = r#"
# tier: open | noncommercial | private
[repos.dojo]
tier = "open"
status = "active"

[repos.favicons]
tier = "open"
status = "active"
license = "MIT"

[repos.rowboat]
tier = "noncommercial"
status = "planned"

[repos.baton]
tier = "noncommercial"
status = "merging"
into = "rowboat"

[repos.peleda]
tier = "private"
status = "retired"
"#;

    #[test]
    fn parses_sample() {
        let r = Registry::parse(SAMPLE).unwrap();
        assert_eq!(r.len(), 5);
        let baton = r.get("baton").unwrap();
        assert_eq!(baton.tier, Tier::Noncommercial);
        assert_eq!(baton.into.as_deref(), Some("rowboat"));
        assert_eq!(baton.license(), Some(NONCOMMERCIAL_LICENSE));
        assert_eq!(r.get("dojo").unwrap().license(), Some(OPEN_LICENSE));
        assert_eq!(r.get("favicons").unwrap().license(), Some("MIT"));
        assert_eq!(r.get("peleda").unwrap().license(), None);
        assert_eq!(r.get("peleda").unwrap().status, Status::Retired);
        assert!(r.get("nope").is_none());
        let names: Vec<_> = r.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["baton", "dojo", "favicons", "peleda", "rowboat"]);
    }

    #[test]
    fn empty_registry_is_valid() {
        assert!(Registry::parse("").unwrap().is_empty());
    }

    fn refused(input: &str) -> ModelError {
        Registry::parse(input).expect_err(input)
    }

    #[test]
    fn unknown_fields_are_refused() {
        assert!(matches!(
            refused("[repos.a]\ntier = \"open\"\nstatus = \"active\"\nowner = \"x\"\n"),
            ModelError::Syntax(_)
        ));
        assert!(matches!(refused("extra = 1\n"), ModelError::Syntax(_)));
        assert!(matches!(
            refused("[repos.a]\ntier = \"public\"\nstatus = \"active\"\n"),
            ModelError::Syntax(_)
        ));
    }

    #[test]
    fn rule_violations_are_refused() {
        let cases = [
            "[repos.Bad]\ntier = \"open\"\nstatus = \"active\"\n",
            "[repos.\"../etc\"]\ntier = \"open\"\nstatus = \"active\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"merging\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"merging\"\ninto = \"b\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"merging\"\ninto = \"a\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"active\"\ninto = \"a\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"merging\"\ninto = \"b\"\n[repos.b]\ntier = \"open\"\nstatus = \"retired\"\n",
            "[repos.a]\ntier = \"private\"\nstatus = \"active\"\nlicense = \"MIT\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"active\"\nlicense = \"MIT; rm -rf\"\n",
            "[repos.a]\ntier = \"open\"\nstatus = \"active\"\nlicense = \"\"\n",
        ];
        for c in cases {
            assert!(matches!(refused(c), ModelError::Invalid(_)), "{c}");
        }
    }

    #[test]
    fn hostile_input() {
        let big = format!("# {}\n", "x".repeat(MAX_INPUT));
        assert!(matches!(refused(&big), ModelError::TooLarge { .. }));
        let deep = format!(
            "[repos.a]\ntier = {}{}\n",
            "[".repeat(50_000),
            "]".repeat(50_000)
        );
        assert!(matches!(refused(&deep), ModelError::Syntax(_)));
        let dotted = format!("{} = 1\n", vec!["a"; 100_000].join("."));
        assert!(matches!(refused(&dotted), ModelError::Syntax(_)));
        let huge_name = format!(
            "[repos.{}]\ntier = \"open\"\nstatus = \"active\"\n",
            "a".repeat(900_000)
        );
        match refused(&huge_name) {
            ModelError::Invalid(m) => assert!(m.len() < 200),
            e => panic!("{e:?}"),
        }
        assert!(matches!(refused("[repos.a\n"), ModelError::Syntax(_)));
        assert!(matches!(refused("\u{feff}\u{0}"), ModelError::Syntax(_)));
        let dup = "[repos.a]\ntier = \"open\"\nstatus = \"active\"\n[repos.a]\ntier = \"open\"\nstatus = \"active\"\n";
        assert!(matches!(refused(dup), ModelError::Syntax(_)));
    }

    #[test]
    fn syntax_errors_name_the_line() {
        match refused("\n\n[repos.a]\ntier = open\n") {
            ModelError::Syntax(m) => assert!(m.starts_with("line 4"), "{m}"),
            e => panic!("{e:?}"),
        }
    }
}

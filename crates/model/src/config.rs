use serde::Deserialize;

use crate::parse::{self, valid_repo_name};
use crate::{Allow, ModelError, Registry, RepoEntry, Tier};

/// A repository's `dojo.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoConfig {
    /// `[repo]`.
    pub repo: RepoSection,
    /// `[checks]`.
    #[serde(default)]
    pub checks: ChecksSection,
    /// `[[allow]]` exceptions.
    #[serde(default)]
    pub allow: Vec<Allow>,
}

/// `[repo]` of `dojo.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoSection {
    /// Registry name of the repository.
    pub name: String,
    /// Optional restatement of the tier; must equal the registry's.
    pub tier: Option<Tier>,
}

/// `[checks]` of `dojo.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChecksSection {
    /// Whether fuzz targets are required; defaults to whether the repository has Rust crates.
    pub fuzz: Option<bool>,
}

impl RepoConfig {
    /// Parses a `dojo.toml`.
    ///
    /// Refuses input over [`crate::MAX_INPUT`], unknown fields, unknown check ids, an
    /// invalid repository name, and `[[allow]]` entries with an empty reason or a path
    /// that is not `.` or a clean relative path (no `..`, `.`, empty components,
    /// leading `/`, backslashes or NUL).
    pub fn parse(input: &str) -> Result<RepoConfig, ModelError> {
        let config: RepoConfig = parse::toml(input)?;
        if !valid_repo_name(&config.repo.name) {
            return Err(ModelError::Invalid(format!(
                "repository name `{}`",
                config.repo.name.chars().take(64).collect::<String>()
            )));
        }
        for a in &config.allow {
            a.validate()?;
        }
        Ok(config)
    }

    /// A configuration naming `name` with every default, used when a repository has no `dojo.toml`.
    pub fn implicit(name: impl Into<String>) -> RepoConfig {
        RepoConfig {
            repo: RepoSection {
                name: name.into(),
                tier: None,
            },
            checks: ChecksSection::default(),
            allow: Vec::new(),
        }
    }

    /// The registry entry of this repository.
    ///
    /// Fails when the name is not in the registry or a stated tier differs from the registry's.
    pub fn resolve<'r>(&self, registry: &'r Registry) -> Result<&'r RepoEntry, ModelError> {
        let entry = registry.get(&self.repo.name).ok_or_else(|| {
            ModelError::Invalid(format!(
                "repository `{}` is not in the registry",
                self.repo.name
            ))
        })?;
        if let Some(tier) = self.repo.tier
            && tier != entry.tier
        {
            return Err(ModelError::Invalid(format!(
                "tier `{tier}` differs from the registry's `{}`",
                entry.tier
            )));
        }
        Ok(entry)
    }

    /// Whether fuzz targets are required for a repository that has (or has not) Rust crates.
    pub fn fuzz_required(&self, has_rust: bool) -> bool {
        self.checks.fuzz.unwrap_or(has_rust)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CheckId, MAX_INPUT};

    const REGISTRY: &str = "[repos.rinse]\ntier = \"open\"\nstatus = \"planned\"\n";

    #[test]
    fn parses_full_config() {
        let c = RepoConfig::parse(
            r#"
[repo]
name = "rinse"
tier = "open"
[checks]
fuzz = false
[[allow]]
check = "MOD-ANYHOW"
path = "crates/foo"
reason = "test helper binary"
"#,
        )
        .unwrap();
        assert_eq!(c.repo.name, "rinse");
        assert!(!c.fuzz_required(true));
        assert_eq!(c.allow.len(), 1);
        assert_eq!(c.allow[0].check, CheckId::MOD_ANYHOW);
        let registry = Registry::parse(REGISTRY).unwrap();
        assert_eq!(c.resolve(&registry).unwrap().tier, Tier::Open);
    }

    #[test]
    fn defaults() {
        let c = RepoConfig::parse("[repo]\nname = \"rinse\"\n").unwrap();
        assert!(c.fuzz_required(true));
        assert!(!c.fuzz_required(false));
        assert!(c.allow.is_empty());
        assert_eq!(c, RepoConfig::implicit("rinse"));
    }

    #[test]
    fn registry_mismatches() {
        let registry = Registry::parse(REGISTRY).unwrap();
        let unknown = RepoConfig::parse("[repo]\nname = \"other\"\n").unwrap();
        assert!(matches!(
            unknown.resolve(&registry),
            Err(ModelError::Invalid(_))
        ));
        let tier = RepoConfig::parse("[repo]\nname = \"rinse\"\ntier = \"private\"\n").unwrap();
        assert!(matches!(
            tier.resolve(&registry),
            Err(ModelError::Invalid(_))
        ));
    }

    #[test]
    fn refused_inputs() {
        let syntax = [
            "",
            "[repo]\nname = \"rinse\"\nowner = \"x\"\n",
            "[repo]\nname = \"rinse\"\n[checks]\nlint = true\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"NOPE\"\npath = \".\"\nreason = \"r\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \".\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \".\"\nreason = \"r\"\nexpires = 1\n",
            "[repo]\nname = \"rinse\"\nextra = { a = 1 }\n",
        ];
        for s in syntax {
            assert!(
                matches!(RepoConfig::parse(s), Err(ModelError::Syntax(_))),
                "{s}"
            );
        }
        let invalid = [
            "[repo]\nname = \"Rinse\"\n",
            "[repo]\nname = \"../x\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \"../x\"\nreason = \"r\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \"/etc\"\nreason = \"r\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \"\"\nreason = \"r\"\n",
            "[repo]\nname = \"rinse\"\n[[allow]]\ncheck = \"MOD-KIND\"\npath = \".\"\nreason = \"   \"\n",
        ];
        for s in invalid {
            assert!(
                matches!(RepoConfig::parse(s), Err(ModelError::Invalid(_))),
                "{s}"
            );
        }
    }

    #[test]
    fn hostile_input() {
        let big = format!("[repo]\nname = \"{}\"\n", "a".repeat(MAX_INPUT));
        assert!(matches!(
            RepoConfig::parse(&big),
            Err(ModelError::TooLarge { .. })
        ));
        let many = "[[allow]]\ncheck = \"MOD-KIND\"\npath = \".\"\nreason = \"r\"\n".repeat(10_000);
        let c = RepoConfig::parse(&format!("[repo]\nname = \"rinse\"\n{many}")).unwrap();
        assert_eq!(c.allow.len(), 10_000);
        let deep = format!(
            "[repo]\nname = {}\"a\"{}\n",
            "[".repeat(10_000),
            "]".repeat(10_000)
        );
        assert!(matches!(
            RepoConfig::parse(&deep),
            Err(ModelError::Syntax(_))
        ));
    }
}

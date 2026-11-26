use serde::Deserialize;

use crate::parse::valid_relative_path;
use crate::{CheckId, Finding, ModelError};

/// An exception from `dojo.toml`: findings of `check` at or under `path` are dropped.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    /// The check excused.
    pub check: CheckId,
    /// `.` for the whole repository, or a repository-relative path covering itself and everything under it.
    pub path: String,
    /// Why; reviewed like code, never empty.
    pub reason: String,
}

impl Allow {
    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if self.reason.trim().is_empty() {
            return Err(ModelError::Invalid(format!(
                "allow for {} at `{}` has no reason",
                self.check,
                self.path.chars().take(64).collect::<String>()
            )));
        }
        if !valid_relative_path(&self.path) {
            return Err(ModelError::Invalid(format!(
                "allow for {} has an invalid path `{}`",
                self.check,
                self.path.chars().take(64).collect::<String>()
            )));
        }
        Ok(())
    }

    /// Whether this exception covers `finding`.
    ///
    /// `.` covers every finding of the check; any other path covers findings at that
    /// path or under it by whole components (`crates/a` covers `crates/a/src/lib.rs`,
    /// not `crates/ab`). A finding without a path is covered only by `.`.
    pub fn matches(&self, finding: &Finding) -> bool {
        if finding.check != self.check {
            return false;
        }
        if self.path == "." {
            return true;
        }
        let Some(path) = finding.path.as_deref() else {
            return false;
        };
        let prefix = self.path.trim_end_matches('/');
        path == prefix
            || path
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

/// Result of [`apply_allows`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowOutcome {
    /// Findings no exception covers, in their original order.
    pub kept: Vec<Finding>,
    /// Number of findings dropped.
    pub excused: usize,
    /// Indices into the `allows` slice of exceptions that covered nothing.
    pub unused: Vec<usize>,
}

/// Drops every finding an exception covers and reports which exceptions covered nothing.
pub fn apply_allows(findings: Vec<Finding>, allows: &[Allow]) -> AllowOutcome {
    let mut used = vec![false; allows.len()];
    let mut kept = Vec::with_capacity(findings.len());
    let mut excused = 0;
    for f in findings {
        let mut covered = false;
        for (i, a) in allows.iter().enumerate() {
            if a.matches(&f) {
                used[i] = true;
                covered = true;
            }
        }
        if covered {
            excused += 1;
        } else {
            kept.push(f);
        }
    }
    let unused = used
        .iter()
        .enumerate()
        .filter(|(_, u)| !**u)
        .map(|(i, _)| i)
        .collect();
    AllowOutcome {
        kept,
        excused,
        unused,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allow(check: CheckId, path: &str) -> Allow {
        Allow {
            check,
            path: path.into(),
            reason: "r".into(),
        }
    }

    #[test]
    fn matching_by_component() {
        let f = Finding::new(CheckId::MOD_ANYHOW, "m").at("crates/a/Cargo.toml");
        assert!(allow(CheckId::MOD_ANYHOW, "crates/a").matches(&f));
        assert!(allow(CheckId::MOD_ANYHOW, "crates/a/").matches(&f));
        assert!(allow(CheckId::MOD_ANYHOW, "crates/a/Cargo.toml").matches(&f));
        assert!(allow(CheckId::MOD_ANYHOW, ".").matches(&f));
        assert!(!allow(CheckId::MOD_ANYHOW, "crates/ab").matches(&f));
        assert!(!allow(CheckId::MOD_ANYHOW, "crates/a/Cargo").matches(&f));
        assert!(!allow(CheckId::MOD_KIND, "crates/a").matches(&f));
        let whole = Finding::new(CheckId::SHARED_DENY, "m");
        assert!(allow(CheckId::SHARED_DENY, ".").matches(&whole));
        assert!(!allow(CheckId::SHARED_DENY, "deny.toml").matches(&whole));
    }

    #[test]
    fn apply_reports_unused() {
        let findings = vec![
            Finding::new(CheckId::MOD_ANYHOW, "1").at("crates/a"),
            Finding::new(CheckId::MOD_ANYHOW, "2").at("crates/b"),
            Finding::new(CheckId::MOD_KIND, "3").at("crates/a"),
        ];
        let allows = [
            allow(CheckId::MOD_ANYHOW, "crates/a"),
            allow(CheckId::TEST_FUZZ, "."),
            allow(CheckId::MOD_KIND, "."),
        ];
        let out = apply_allows(findings, &allows);
        assert_eq!(out.excused, 2);
        assert_eq!(out.kept.len(), 1);
        assert_eq!(out.kept[0].message, "2");
        assert_eq!(out.unused, [1]);
    }
}

use serde::{Deserialize, Serialize};

use crate::CheckId;

/// How serious a finding is: errors fail `dojo check`, warnings do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Breaks a rule; `dojo check` exits non-zero.
    Error,
    /// Worth fixing; never fails the check.
    Warning,
}

/// One rule violation found in a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// The check that produced it.
    pub check: CheckId,
    /// Severity; the check's default unless overridden.
    pub severity: Severity,
    /// Repository-relative path the finding is about, `None` for the repository as a whole.
    pub path: Option<String>,
    /// What is wrong, one sentence.
    pub message: String,
    /// A short hint how to fix it.
    pub fix: Option<String>,
}

impl Finding {
    /// A finding of `check` with its default severity, no path and no fix hint.
    pub fn new(check: CheckId, message: impl Into<String>) -> Self {
        Finding {
            check,
            severity: check.default_severity(),
            path: None,
            message: message.into(),
            fix: None,
        }
    }

    /// The same finding about `path` (repository-relative).
    pub fn at(mut self, path: impl Into<String>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// The same finding with a fix hint.
    pub fn fix(mut self, hint: impl Into<String>) -> Self {
        self.fix = Some(hint.into());
        self
    }

    /// The same finding with another severity.
    pub fn severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }
}

/// Every finding for one repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// Repository name.
    pub repo: String,
    /// Findings, in the order [`Report::sort`] leaves them once called.
    pub findings: Vec<Finding>,
}

impl Report {
    /// An empty report for `repo`.
    pub fn new(repo: impl Into<String>) -> Self {
        Report {
            repo: repo.into(),
            findings: Vec::new(),
        }
    }

    /// Number of error findings.
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    /// Number of warning findings.
    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    /// Whether any finding is an error.
    pub fn has_errors(&self) -> bool {
        self.errors() > 0
    }

    /// Sorts findings by severity (errors first), check id, path and message: stable output for diffs.
    pub fn sort(&mut self) {
        self.findings.sort_by(|a, b| {
            (a.severity, a.check.as_str(), &a.path, &a.message).cmp(&(
                b.severity,
                b.check.as_str(),
                &b.path,
                &b.message,
            ))
        });
    }

    fn count(&self, severity: Severity) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == severity)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_and_counts() {
        let mut r = Report::new("x");
        r.findings
            .push(Finding::new(CheckId::SHARED_DENY, "no deny.toml").fix("add deny.toml"));
        r.findings
            .push(Finding::new(CheckId::LIC_CLA, "no CLA").at("CLA.md"));
        r.findings.push(
            Finding::new(CheckId::MOD_KIND, "escalated")
                .severity(Severity::Error)
                .at("crates/a"),
        );
        assert_eq!(r.errors(), 2);
        assert_eq!(r.warnings(), 1);
        assert!(r.has_errors());
        r.sort();
        let order: Vec<_> = r.findings.iter().map(|f| f.check.as_str()).collect();
        assert_eq!(order, ["LIC-CLA", "MOD-KIND", "SHARED-DENY"]);
    }

    #[test]
    fn json_shape() {
        let f = Finding::new(CheckId::LIC_FILES, "missing").at("LICENSE-MIT");
        let v: serde_json::Value = serde_json::to_value(&f).unwrap();
        assert_eq!(v["check"], "LIC-FILES");
        assert_eq!(v["severity"], "error");
        assert_eq!(v["path"], "LICENSE-MIT");
        assert!(v["fix"].is_null());
        let back: Finding = serde_json::from_value(v).unwrap();
        assert_eq!(back, f);
    }
}

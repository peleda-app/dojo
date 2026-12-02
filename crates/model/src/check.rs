use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Severity;

/// Identifier of a check, such as `LIC-FILES`.
///
/// Only ids listed in [`CheckId::ALL`] exist: parsing any other string fails, so a
/// `dojo.toml` exception can never name a check that does not exist.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CheckId(&'static str, Severity);

macro_rules! ids {
    ($($konst:ident = $name:literal, $sev:ident;)*) => {
        impl CheckId {
            $(
                #[doc = concat!("`", $name, "`")]
                pub const $konst: CheckId = CheckId($name, Severity::$sev);
            )*
            /// Every known check, in catalog order.
            pub const ALL: &'static [CheckId] = &[$(CheckId::$konst),*];
        }
    };
}

ids! {
    CFG_MISSING = "CFG-MISSING", Warning;
    CFG_INVALID = "CFG-INVALID", Error;
    CFG_UNUSED_ALLOW = "CFG-UNUSED-ALLOW", Warning;
    LIC_FILES = "LIC-FILES", Error;
    LIC_MANIFEST = "LIC-MANIFEST", Error;
    LIC_PUBLISH = "LIC-PUBLISH", Error;
    LIC_CLA = "LIC-CLA", Error;
    DEP_DIRECTION = "DEP-DIRECTION", Error;
    DEP_UNKNOWN = "DEP-UNKNOWN", Warning;
    DEP_PINS = "DEP-PINS", Error;
    MOD_MANIFEST = "MOD-MANIFEST", Error;
    MOD_DOCS = "MOD-DOCS", Error;
    MOD_LINTS = "MOD-LINTS", Error;
    MOD_ANYHOW = "MOD-ANYHOW", Error;
    MOD_KIND = "MOD-KIND", Warning;
    MOD_CONTRACT_TESTING = "MOD-CONTRACT-TESTING", Error;
    MOD_WORKSPACE_DEPS = "MOD-WORKSPACE-DEPS", Warning;
    SEC_UNSAFE = "SEC-UNSAFE", Error;
    TEST_PRESENT = "TEST-PRESENT", Warning;
    TEST_FUZZ = "TEST-FUZZ", Error;
    RULES_COPY = "RULES-COPY", Error;
    RULES_AGENTS = "RULES-AGENTS", Error;
    SHARED_SCRIPTS = "SHARED-SCRIPTS", Error;
    SHARED_DENY = "SHARED-DENY", Warning;
    SHARED_GATE = "SHARED-GATE", Warning;
    REPO_READ = "REPO-READ", Error;
}

impl CheckId {
    /// The known check with this id, or `None`.
    pub fn parse(id: &str) -> Option<CheckId> {
        CheckId::ALL.iter().copied().find(|c| c.0 == id)
    }

    /// The id as written in reports and `dojo.toml`.
    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// Severity of findings of this check unless a finding overrides it.
    pub fn default_severity(self) -> Severity {
        self.1
    }
}

impl fmt::Debug for CheckId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl fmt::Display for CheckId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for CheckId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for CheckId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        CheckId::parse(&s).ok_or_else(|| {
            let shown: String = s.chars().take(64).collect();
            serde::de::Error::custom(format!("unknown check id `{shown}`"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_well_formed() {
        let mut seen = std::collections::BTreeSet::new();
        for id in CheckId::ALL {
            assert!(seen.insert(id.as_str()), "duplicate {id}");
            assert!(
                id.as_str()
                    .split('-')
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_uppercase()))
            );
            assert_eq!(CheckId::parse(id.as_str()), Some(*id));
        }
    }

    #[test]
    fn unknown_ids_are_refused() {
        assert_eq!(CheckId::parse("NOPE"), None);
        assert_eq!(CheckId::parse("lic-files"), None);
        assert_eq!(CheckId::parse(""), None);
    }

    #[test]
    fn severities_follow_the_catalog() {
        assert_eq!(CheckId::CFG_MISSING.default_severity(), Severity::Warning);
        assert_eq!(CheckId::DEP_DIRECTION.default_severity(), Severity::Error);
        assert_eq!(CheckId::SHARED_DENY.default_severity(), Severity::Warning);
    }

    #[test]
    fn serde_round_trip() {
        let json = serde_json::to_string(&CheckId::LIC_CLA).unwrap();
        assert_eq!(json, "\"LIC-CLA\"");
        let back: CheckId = serde_json::from_str(&json).unwrap();
        assert_eq!(back, CheckId::LIC_CLA);
        assert!(serde_json::from_str::<CheckId>("\"LIC-NOPE\"").is_err());
    }
}

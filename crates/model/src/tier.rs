use std::fmt;

use serde::{Deserialize, Serialize};

/// License tier of a repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    /// Open source (`MIT OR Apache-2.0` unless the registry says otherwise); contributions under DCO.
    Open,
    /// Public source under PolyForm Noncommercial 1.0.0; contributions under the CLA.
    Noncommercial,
    /// Private; never published.
    Private,
}

impl Tier {
    /// Whether a repository of tier `self` may depend on one of tier `other`.
    ///
    /// Open depends on open only; noncommercial on open or noncommercial; private on anything.
    pub fn may_depend_on(self, other: Tier) -> bool {
        match self {
            Tier::Open => other == Tier::Open,
            Tier::Noncommercial => other != Tier::Private,
            Tier::Private => true,
        }
    }

    /// Lowercase name as written in TOML.
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Open => "open",
            Tier::Noncommercial => "noncommercial",
            Tier::Private => "private",
        }
    }
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::Tier::{self, *};

    #[test]
    fn dependency_direction_matrix() {
        let allowed = [
            (Open, Open, true),
            (Open, Noncommercial, false),
            (Open, Private, false),
            (Noncommercial, Open, true),
            (Noncommercial, Noncommercial, true),
            (Noncommercial, Private, false),
            (Private, Open, true),
            (Private, Noncommercial, true),
            (Private, Private, true),
        ];
        for (from, to, expected) in allowed {
            assert_eq!(from.may_depend_on(to), expected, "{from} -> {to}");
        }
    }

    #[test]
    fn display_matches_serde() {
        for t in [Open, Noncommercial, Private] {
            let json = serde_json_like(t);
            assert_eq!(json, t.to_string());
        }
    }

    fn serde_json_like(t: Tier) -> String {
        #[derive(serde::Serialize)]
        struct W {
            t: Tier,
        }
        let s = toml::to_string(&W { t }).unwrap();
        s.trim()
            .trim_start_matches("t = ")
            .trim_matches('"')
            .to_owned()
    }
}

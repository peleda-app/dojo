use std::collections::BTreeSet;

use crate::ManifestError;

/// A workspace `members` or `exclude` entry dojo understands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberPattern {
    /// An exact repository-relative directory such as `apps/dojo` (`.` is the root).
    Exact(String),
    /// `dir/*`: every child directory of `dir` (`*` alone: of the root).
    Children(String),
}

impl MemberPattern {
    /// Parses a pattern; anything but an exact path or a trailing `/*` is
    /// [`ManifestError::UnsupportedGlob`], and a path leaving the repository
    /// (`..`, absolute, backslash) is [`ManifestError::Invalid`].
    pub fn parse(pattern: &str) -> Result<MemberPattern, ManifestError> {
        let shown: String = pattern.chars().take(128).collect();
        let p = pattern.trim_end_matches('/');
        let p = p.strip_prefix("./").unwrap_or(p);
        if p.is_empty() || p == "." {
            return Ok(MemberPattern::Exact(".".to_owned()));
        }
        let (dir, children) = match p.strip_suffix("/*") {
            Some(d) => (d, true),
            None if p == "*" => ("", true),
            None => (p, false),
        };
        if dir.contains(['*', '?', '[', ']', '{', '}', '!']) {
            return Err(ManifestError::UnsupportedGlob(shown));
        }
        if pattern.starts_with('/')
            || dir.contains(['\\', '\0'])
            || dir.split('/').any(|c| c == ".." || c == ".")
            || (!dir.is_empty() && dir.split('/').any(str::is_empty))
        {
            return Err(crate::error::invalid(
                "workspace.members",
                format!("`{shown}` is not a path inside the repository"),
            ));
        }
        Ok(if children {
            MemberPattern::Children(dir.to_owned())
        } else {
            MemberPattern::Exact(dir.to_owned())
        })
    }
}

/// Expands `members` minus `exclude` into sorted, unique repository-relative directories.
///
/// `children(dir)` returns the names of the child directories of `dir` (`""` is the
/// root) that hold a `Cargo.toml`; it is only called for `dir/*` patterns. Exact
/// members are returned as written, whether or not they exist.
pub fn expand_members(
    members: &[String],
    exclude: &[String],
    children: impl Fn(&str) -> Vec<String>,
) -> Result<Vec<String>, ManifestError> {
    let expand = |patterns: &[String]| -> Result<BTreeSet<String>, ManifestError> {
        let mut out = BTreeSet::new();
        for p in patterns {
            match MemberPattern::parse(p)? {
                MemberPattern::Exact(d) => {
                    out.insert(d);
                }
                MemberPattern::Children(d) => {
                    for c in children(&d) {
                        if c.is_empty() || c.contains(['/', '\\']) || c == "." || c == ".." {
                            continue;
                        }
                        out.insert(if d.is_empty() { c } else { format!("{d}/{c}") });
                    }
                }
            }
        }
        Ok(out)
    };
    let included = expand(members)?;
    let excluded = expand(exclude)?;
    Ok(included.difference(&excluded).cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        use MemberPattern::*;
        assert_eq!(
            MemberPattern::parse("crates/*").unwrap(),
            Children("crates".into())
        );
        assert_eq!(
            MemberPattern::parse("./crates/*/").unwrap(),
            Children("crates".into())
        );
        assert_eq!(MemberPattern::parse("*").unwrap(), Children("".into()));
        assert_eq!(
            MemberPattern::parse("apps/dojo").unwrap(),
            Exact("apps/dojo".into())
        );
        assert_eq!(MemberPattern::parse(".").unwrap(), Exact(".".into()));
        for unsupported in [
            "crates/foo-*",
            "**",
            "crates/**",
            "c?ates/*",
            "crates/[ab]",
            "{a,b}",
            "*/x",
        ] {
            assert!(
                matches!(
                    MemberPattern::parse(unsupported),
                    Err(ManifestError::UnsupportedGlob(_))
                ),
                "{unsupported}"
            );
        }
        for outside in ["../x", "a/../../b", "/abs", "a\\b", "a//b", "../*"] {
            assert!(
                matches!(
                    MemberPattern::parse(outside),
                    Err(ManifestError::Invalid { .. })
                ),
                "{outside}"
            );
        }
    }

    #[test]
    fn expansion() {
        let children = |d: &str| match d {
            "crates" => vec!["b".into(), "a".into(), "../evil".into(), "".into()],
            "tests" => vec!["load".into()],
            _ => vec![],
        };
        let got = expand_members(
            &[
                "crates/*".into(),
                "apps/dojo".into(),
                "tests/*".into(),
                "crates/a".into(),
            ],
            &["crates/b".into()],
            children,
        )
        .unwrap();
        assert_eq!(got, ["apps/dojo", "crates/a", "tests/load"]);
        assert!(expand_members(&["x/**".into()], &[], children).is_err());
        assert!(expand_members(&[], &["x/**".into()], children).is_err());
    }
}

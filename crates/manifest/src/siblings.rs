use std::collections::BTreeMap;

use crate::ManifestError;
use crate::error::{check_size, invalid};

/// The comment `dojo siblings bump` writes as the first line of `siblings.toml`.
pub const SIBLINGS_HEADER: &str = "# Commits of the sibling repositories CI checks out beside this one. Change them with `dojo siblings bump`.";

/// `siblings.toml`: the commit of every sibling repository CI checks out, by name.
///
/// The format is strict so a shell script can read it line by line: comments and blank
/// lines, one `[siblings]` table, then `name = "<40 lowercase hex>"` lines with names
/// sorted by bytes and unique. Nothing else is accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Siblings {
    pins: BTreeMap<String, String>,
}

/// Whether `name` can be a sibling: `[a-z0-9][a-z0-9_-]*`.
pub fn is_sibling_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Whether `sha` is a full commit id: 40 lowercase hexadecimal digits.
pub fn is_commit_sha(sha: &str) -> bool {
    sha.len() == 40 && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\x0b')
}

fn after_value(rest: &str) -> bool {
    let rest = trim(rest);
    rest.is_empty() || rest.starts_with('#')
}

impl Siblings {
    /// Parses `siblings.toml`.
    ///
    /// Refuses input over [`crate::MAX_MANIFEST`]; a missing or repeated `[siblings]`
    /// table, any other table, an entry before the table, a malformed name or commit,
    /// and names out of order or repeated are `Invalid` naming the line. Never panics.
    pub fn parse(input: &str) -> Result<Siblings, ManifestError> {
        check_size(input)?;
        let mut pins = BTreeMap::new();
        let mut table = false;
        let mut last: Option<&str> = None;
        for (i, raw) in input.split('\n').enumerate() {
            let line = trim(raw.strip_suffix('\r').unwrap_or(raw));
            let field = format!("line {}", i + 1);
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("[siblings]")
                && after_value(rest)
            {
                if table {
                    return Err(invalid(field, "`[siblings]` appears twice"));
                }
                table = true;
                continue;
            }
            if line.starts_with('[') {
                return Err(invalid(field, "only the `[siblings]` table is allowed"));
            }
            if !table {
                return Err(invalid(field, "an entry before `[siblings]`"));
            }
            let Some((name, value)) = line.split_once('=') else {
                return Err(invalid(field, "expected `name = \"<commit>\"`"));
            };
            let name = trim(name);
            if !is_sibling_name(name) {
                return Err(invalid(
                    field,
                    "a sibling name is lowercase letters, digits, `-` and `_`",
                ));
            }
            let value = trim(value);
            let sha = value
                .strip_prefix('"')
                .and_then(|v| v.get(..40).map(|sha| (sha, &v[40..])))
                .and_then(|(sha, rest)| rest.strip_prefix('"').map(|rest| (sha, rest)));
            let Some((sha, _)) = sha.filter(|(sha, rest)| is_commit_sha(sha) && after_value(rest))
            else {
                return Err(invalid(
                    field,
                    "the commit must be a quoted 40-digit lowercase hexadecimal id",
                ));
            };
            if let Some(prev) = last
                && prev >= name
            {
                return Err(invalid(
                    field,
                    if prev == name {
                        "a sibling appears twice"
                    } else {
                        "siblings must be sorted by name"
                    },
                ));
            }
            last = Some(name);
            pins.insert(name.to_owned(), sha.to_owned());
        }
        if !table {
            return Err(invalid("siblings", "the `[siblings]` table is missing"));
        }
        Ok(Siblings { pins })
    }

    /// The pinned commit of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.pins.get(name).map(String::as_str)
    }

    /// Every pin, sorted by name.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.pins.iter().map(|(n, s)| (n.as_str(), s.as_str()))
    }

    /// Number of pins.
    pub fn len(&self) -> usize {
        self.pins.len()
    }

    /// Whether there are no pins.
    pub fn is_empty(&self) -> bool {
        self.pins.is_empty()
    }

    /// Sets or adds the pin of `name`; refuses a malformed name or commit without changing anything.
    pub fn set(&mut self, name: &str, sha: &str) -> Result<(), ManifestError> {
        if !is_sibling_name(name) {
            return Err(invalid("name", "not a sibling name"));
        }
        if !is_commit_sha(sha) {
            return Err(invalid(name, "not a 40-digit lowercase commit id"));
        }
        self.pins.insert(name.to_owned(), sha.to_owned());
        Ok(())
    }

    /// The canonical file: [`SIBLINGS_HEADER`], `[siblings]` and one sorted line per pin.
    /// [`Siblings::parse`] reads it back unchanged.
    pub fn render(&self) -> String {
        let mut out = format!("{SIBLINGS_HEADER}\n[siblings]\n");
        for (name, sha) in &self.pins {
            out.push_str(&format!("{name} = \"{sha}\"\n"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const B: &str = "fedcba9876543210fedcba9876543210fedcba98";

    #[test]
    fn reads_the_canonical_form_and_variations() {
        let mut s = Siblings::default();
        s.set("rowboat", A).unwrap();
        s.set("dojo", B).unwrap();
        let text = s.render();
        assert!(text.starts_with(SIBLINGS_HEADER));
        assert_eq!(Siblings::parse(&text).unwrap(), s);
        let loose = format!(
            "\r\n# c\n  [siblings]  # t\r\n\n  dojo=\"{B}\" # why\n rowboat   =   \"{A}\"\n"
        );
        assert_eq!(Siblings::parse(&loose).unwrap(), s);
        assert_eq!(s.iter().collect::<Vec<_>>(), [("dojo", B), ("rowboat", A)]);
        assert_eq!(s.get("dojo"), Some(B));
        assert_eq!(s.get("nope"), None);
        assert_eq!(s.len(), 2);
        assert!(Siblings::parse("[siblings]\n").unwrap().is_empty());
    }

    #[test]
    fn refuses_everything_else() {
        let upper = A.to_uppercase();
        let short = &A[..39];
        for bad in [
            String::new(),
            "# only a comment\n".to_owned(),
            format!("dojo = \"{A}\"\n[siblings]\n"),
            "[siblings]\n[siblings]\n".to_owned(),
            "[siblings]\n[other]\n".to_owned(),
            "[siblings.extra]\n".to_owned(),
            "[[siblings]]\n".to_owned(),
            format!("[siblings]\ndojo = \"{upper}\"\n"),
            format!("[siblings]\ndojo = \"{short}\"\n"),
            format!("[siblings]\ndojo = \"{A}0\"\n"),
            format!("[siblings]\ndojo = '{A}'\n"),
            format!("[siblings]\ndojo = {A}\n"),
            format!("[siblings]\ndojo = \"{A}\" x\n"),
            format!("[siblings]\nDojo = \"{A}\"\n"),
            format!("[siblings]\n\"dojo\" = \"{A}\"\n"),
            format!("[siblings]\n../x = \"{A}\"\n"),
            format!("[siblings]\n-x = \"{A}\"\n"),
            format!("[siblings]\n = \"{A}\"\n"),
            "[siblings]\ndojo\n".to_owned(),
            format!("[siblings]\nrowboat = \"{A}\"\ndojo = \"{B}\"\n"),
            format!("[siblings]\ndojo = \"{A}\"\ndojo = \"{B}\"\n"),
            format!("[siblings]\ndojo = \"{A}\u{e9}\"\n"),
            format!("[siblings]\ndojo = \"\u{e9}{A}\"\n"),
            format!("[siblings]\n\u{a0}dojo = \"{A}\"\n"),
        ] {
            assert!(
                matches!(Siblings::parse(&bad), Err(ManifestError::Invalid { .. })),
                "{bad:?}"
            );
        }
        assert!(matches!(
            Siblings::parse(&" ".repeat(crate::MAX_MANIFEST + 1)),
            Err(ManifestError::TooLarge { .. })
        ));
    }

    #[test]
    fn set_validates() {
        let mut s = Siblings::default();
        assert!(s.set("Bad", A).is_err());
        assert!(s.set("ok", "abc").is_err());
        assert!(s.is_empty());
        assert!(is_sibling_name("a-b_1"));
        assert!(!is_sibling_name(""));
        assert!(!is_sibling_name("_a"));
        assert!(is_commit_sha(A));
        assert!(!is_commit_sha(&A.to_uppercase()));
    }
}

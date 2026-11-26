/// Where a relative path from a manifest points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathTarget {
    /// Inside this repository: the normalized repository-relative path (`.` for the root).
    Inside(String),
    /// Inside the sibling directory `repo` of the workspace (`../<repo>/...`); `rest`
    /// is the normalized path inside it (`.` for its root). `repo` may equal this
    /// repository's own directory name.
    Sibling {
        /// Directory name of the sibling repository.
        repo: String,
        /// Path inside it.
        rest: String,
    },
    /// Above the workspace directory, absolute, or not a plain relative path.
    Outside,
}

/// Resolves `rel` (a `path =` or `link:` value) against `base`, the repository-relative
/// directory of the manifest (`""` or `.` for the root), purely lexically.
///
/// Nothing is read: `path = "../../../etc"` is `Outside`, never a file to open.
/// Absolute paths, Windows drive or UNC prefixes, backslashes and NUL are `Outside`.
pub fn resolve_path(base: &str, rel: &str) -> PathTarget {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains(['\\', '\0'])
        || rel.as_bytes().get(1) == Some(&b':')
        || base.starts_with('/')
        || base.contains(['\\', '\0'])
    {
        return PathTarget::Outside;
    }
    let mut stack: Vec<Option<&str>> = vec![None];
    for c in base.split('/').chain(rel.split('/')) {
        match c {
            "" | "." => {}
            ".." => {
                if stack.pop().is_none() {
                    return PathTarget::Outside;
                }
            }
            name => stack.push(Some(name)),
        }
    }
    let join = |parts: &[Option<&str>]| {
        let s = parts
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>()
            .join("/");
        if s.is_empty() { ".".to_owned() } else { s }
    };
    match stack.first() {
        None => PathTarget::Outside,
        Some(None) => PathTarget::Inside(join(&stack[1..])),
        Some(Some(repo)) => PathTarget::Sibling {
            repo: (*repo).to_owned(),
            rest: join(&stack[1..]),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::PathTarget::*;
    use super::*;

    fn sib(repo: &str, rest: &str) -> PathTarget {
        Sibling {
            repo: repo.into(),
            rest: rest.into(),
        }
    }

    #[test]
    fn inside() {
        assert_eq!(resolve_path("", "crates/a"), Inside("crates/a".into()));
        assert_eq!(resolve_path("crates/b", "../a"), Inside("crates/a".into()));
        assert_eq!(resolve_path("crates/b", "../.."), Inside(".".into()));
        assert_eq!(resolve_path(".", "./x/./y/"), Inside("x/y".into()));
    }

    #[test]
    fn siblings() {
        assert_eq!(
            resolve_path("", "../rowboat/skein/crates/core"),
            sib("rowboat", "skein/crates/core")
        );
        assert_eq!(
            resolve_path("crates/a", "../../../rinse"),
            sib("rinse", ".")
        );
        assert_eq!(resolve_path("", "../x/../y/z"), sib("y", "z"));
        assert_eq!(resolve_path("", "../rowboat/../../etc"), Outside);
    }

    #[test]
    fn outside() {
        for (base, rel) in [
            ("", "../../../etc"),
            ("", ".."),
            ("crates/a", "../../../../etc/passwd"),
            ("", "/etc"),
            ("", "C:/Windows"),
            ("", "c:x"),
            ("", "..\\..\\x"),
            ("", "\\\\server\\share"),
            ("", "a\0b"),
            ("", ""),
            ("/abs", "x"),
        ] {
            assert_eq!(resolve_path(base, rel), Outside, "{base} + {rel}");
        }
    }

    #[test]
    fn hostile_depth_is_linear() {
        let deep = "a/".repeat(100_000) + &"../".repeat(100_001) + "x";
        assert_eq!(resolve_path("", &deep), sib("x", "."));
    }
}

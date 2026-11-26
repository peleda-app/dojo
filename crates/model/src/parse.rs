use serde::de::DeserializeOwned;

use crate::{MAX_INPUT, ModelError};

pub(crate) fn toml<T: DeserializeOwned>(input: &str) -> Result<T, ModelError> {
    if input.len() > MAX_INPUT {
        return Err(ModelError::TooLarge {
            len: input.len(),
            max: MAX_INPUT,
        });
    }
    toml::from_str(input).map_err(|e| {
        let line = e
            .span()
            .map(|s| bytecount_newlines(&input.as_bytes()[..s.start.min(input.len())]) + 1);
        let message: String = e.message().chars().take(300).collect();
        match line {
            Some(line) => ModelError::Syntax(format!("line {line}: {message}")),
            None => ModelError::Syntax(message),
        }
    })
}

fn bytecount_newlines(bytes: &[u8]) -> usize {
    bytes.iter().filter(|b| **b == b'\n').count()
}

pub(crate) fn valid_repo_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && !name.ends_with('-')
        && !name.contains("--")
}

pub(crate) fn valid_relative_path(path: &str) -> bool {
    if path == "." {
        return true;
    }
    !path.is_empty()
        && path.len() <= 1024
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains('\0')
        && path
            .trim_end_matches('/')
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_names() {
        for ok in ["dojo", "rowboat", "favicons-deploy", "a1"] {
            assert!(valid_repo_name(ok), "{ok}");
        }
        for bad in [
            "", "Dojo", "-a", "a-", "a--b", "a_b", "a.b", "1a", "a/b", "../x",
        ] {
            assert!(!valid_repo_name(bad), "{bad}");
        }
        assert!(!valid_repo_name(&"a".repeat(65)));
    }

    #[test]
    fn relative_paths() {
        for ok in [".", "crates/foo", "crates/foo/", "a"] {
            assert!(valid_relative_path(ok), "{ok}");
        }
        for bad in ["", "/etc", "../x", "a/../b", "a//b", "./a", "a\\b", "a\0"] {
            assert!(!valid_relative_path(bad), "{bad:?}");
        }
    }
}

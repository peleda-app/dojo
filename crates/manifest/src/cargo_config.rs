use toml::{Table, Value};

use crate::ManifestError;
use crate::error::invalid;
use crate::value::{join, parse_toml};

/// The compiler flags a `.cargo/config.toml` (or legacy `.cargo/config`) passes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CargoConfig {
    /// Every entry of every `rustflags` and `rustdocflags` key at any depth (`[build]`,
    /// `[target.<triple>]`, `[host]`, profiles), a string value split on whitespace.
    pub flags: Vec<String>,
}

impl CargoConfig {
    /// Parses a Cargo configuration file.
    ///
    /// Refuses input over [`crate::MAX_MANIFEST`], TOML errors, and a flags key that is
    /// neither a string nor an array of strings.
    pub fn parse(input: &str) -> Result<CargoConfig, ManifestError> {
        let root = parse_toml(input)?;
        let mut flags = Vec::new();
        collect(&root, "", &mut flags)?;
        Ok(CargoConfig { flags })
    }

    /// Whether the flags can lower lint levels: `--cap-lints`, or any flag naming
    /// `unsafe_code` or `missing_docs`.
    pub fn lowers_lints(&self) -> bool {
        self.flags.iter().any(|f| {
            f.contains("cap-lints")
                || f.contains("unsafe_code")
                || f.contains("unsafe-code")
                || f.contains("missing_docs")
                || f.contains("missing-docs")
        })
    }
}

fn collect(t: &Table, at: &str, out: &mut Vec<String>) -> Result<(), ManifestError> {
    for (key, v) in t {
        let field = join(at, key);
        if key == "rustflags" || key == "rustdocflags" {
            match v {
                Value::String(s) => out.extend(s.split_whitespace().map(str::to_owned)),
                Value::Array(items) => {
                    for i in items {
                        let Value::String(s) = i else {
                            return Err(invalid(field, "expected an array of strings"));
                        };
                        out.push(s.clone());
                    }
                }
                _ => return Err(invalid(field, "expected a string or an array of strings")),
            }
        } else if let Value::Table(inner) = v {
            collect(inner, &field, out)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_flags_everywhere() {
        let c = CargoConfig::parse(
            "[build]\nrustflags = \"-C a  --cap-lints allow\"\n[target.'cfg(unix)']\nrustflags = [\"-Aunsafe_code\"]\n[profile.dev]\nrustdocflags = [\"-x\"]\n",
        )
        .unwrap();
        assert_eq!(
            c.flags,
            ["-C", "a", "--cap-lints", "allow", "-x", "-Aunsafe_code"]
        );
        assert!(c.lowers_lints());
        assert!(
            !CargoConfig::parse("[build]\nrustflags = [\"-Ctarget-cpu=native\"]\n")
                .unwrap()
                .lowers_lints()
        );
        assert!(CargoConfig::parse("[build]\nrustflags = 1\n").is_err());
        assert!(CargoConfig::parse("[build\n").is_err());
    }
}

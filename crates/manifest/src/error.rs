use thiserror::Error;

/// Why a manifest was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManifestError {
    /// The input is larger than [`crate::MAX_MANIFEST`]; nothing was parsed.
    #[error("manifest of {len} bytes exceeds the limit of {max} bytes")]
    TooLarge {
        /// Size of the refused input.
        len: usize,
        /// The limit.
        max: usize,
    },
    /// Not valid TOML or JSON, or nested too deeply.
    #[error("syntax: {0}")]
    Syntax(String),
    /// Valid syntax, but a field dojo reads has the wrong shape.
    #[error("`{field}`: {message}")]
    Invalid {
        /// Dotted path of the field, such as `package.metadata.dojo.kind`.
        field: String,
        /// What is wrong.
        message: String,
    },
    /// A workspace member pattern other than an exact path or `dir/*`.
    #[error("unsupported member pattern `{0}`: only exact paths and `dir/*` are understood")]
    UnsupportedGlob(String),
}

pub(crate) fn invalid(field: impl Into<String>, message: impl Into<String>) -> ManifestError {
    let field: String = field.into();
    ManifestError::Invalid {
        field: field.chars().take(128).collect(),
        message: message.into(),
    }
}

pub(crate) fn check_size(input: &str) -> Result<(), ManifestError> {
    if input.len() > crate::MAX_MANIFEST {
        return Err(ManifestError::TooLarge {
            len: input.len(),
            max: crate::MAX_MANIFEST,
        });
    }
    Ok(())
}

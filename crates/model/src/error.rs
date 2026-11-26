use thiserror::Error;

/// Why a registry or `dojo.toml` was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModelError {
    /// The input is larger than [`crate::MAX_INPUT`]; nothing was parsed.
    #[error("input of {len} bytes exceeds the limit of {max} bytes")]
    TooLarge {
        /// Size of the refused input.
        len: usize,
        /// The limit.
        max: usize,
    },
    /// The input is not valid TOML of the expected shape (includes unknown fields).
    #[error("syntax: {0}")]
    Syntax(String),
    /// The input parsed but breaks a rule (bad name, dangling reference, tier mismatch).
    #[error("invalid: {0}")]
    Invalid(String),
}

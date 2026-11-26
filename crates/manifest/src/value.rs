use toml::{Table, Value};

use crate::ManifestError;
use crate::error::invalid;

pub(crate) fn join(prefix: &str, key: &str) -> String {
    if prefix.is_empty() {
        key.to_owned()
    } else {
        format!("{prefix}.{key}")
    }
}

pub(crate) fn table<'a>(
    t: &'a Table,
    key: &str,
    at: &str,
) -> Result<Option<&'a Table>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::Table(v)) => Ok(Some(v)),
        Some(_) => Err(invalid(join(at, key), "expected a table")),
    }
}

pub(crate) fn string(t: &Table, key: &str, at: &str) -> Result<Option<String>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(invalid(join(at, key), "expected a string")),
    }
}

pub(crate) fn boolean(t: &Table, key: &str, at: &str) -> Result<Option<bool>, ManifestError> {
    match t.get(key) {
        None => Ok(None),
        Some(Value::Boolean(b)) => Ok(Some(*b)),
        Some(_) => Err(invalid(join(at, key), "expected a boolean")),
    }
}

pub(crate) fn strings(t: &Table, key: &str, at: &str) -> Result<Vec<String>, ManifestError> {
    match t.get(key) {
        None => Ok(Vec::new()),
        Some(v) => string_array(v, &join(at, key)),
    }
}

pub(crate) fn string_array(v: &Value, at: &str) -> Result<Vec<String>, ManifestError> {
    let Value::Array(items) = v else {
        return Err(invalid(at, "expected an array of strings"));
    };
    items
        .iter()
        .map(|i| match i {
            Value::String(s) => Ok(s.clone()),
            _ => Err(invalid(at, "expected an array of strings")),
        })
        .collect()
}

pub(crate) fn parse_toml(input: &str) -> Result<Table, ManifestError> {
    crate::error::check_size(input)?;
    input.parse::<Table>().map_err(|e| {
        let line = e.span().map(|s| {
            input.as_bytes()[..s.start.min(input.len())]
                .iter()
                .filter(|b| **b == b'\n')
                .count()
                + 1
        });
        let message: String = e.message().chars().take(300).collect();
        match line {
            Some(l) => ManifestError::Syntax(format!("line {l}: {message}")),
            None => ManifestError::Syntax(message),
        }
    })
}

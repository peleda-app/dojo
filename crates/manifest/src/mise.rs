use toml::{Table, Value};

use crate::ManifestError;
use crate::value::parse_toml;

/// The part of a `mise.toml` dojo reads: its `check` task.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MiseConfig {
    /// `[tasks.check]`, or `None` when the file defines no such task.
    pub check: Option<MiseTask>,
}

/// One mise task, reduced to what it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MiseTask {
    /// Its `run` steps; a `{ task = "x" }` step is recorded as `mise run x`.
    pub run: Vec<String>,
    /// The tasks named by `depends`, without their arguments.
    pub depends: Vec<String>,
}

impl MiseConfig {
    /// Parses a `mise.toml`.
    ///
    /// Refuses input over [`crate::MAX_MANIFEST`] and TOML errors. Fields of a shape dojo
    /// does not know are skipped, never refused, since mise accepts more than dojo reads.
    pub fn parse(input: &str) -> Result<MiseConfig, ManifestError> {
        let root = parse_toml(input)?;
        let check = match root.get("tasks") {
            Some(Value::Table(tasks)) => tasks.get("check").map(task),
            _ => None,
        };
        Ok(MiseConfig { check })
    }
}

impl MiseTask {
    /// Whether the task runs `dojo`: a step naming it, or a dependency on a task named `dojo`.
    pub fn runs_dojo(&self) -> bool {
        self.run.iter().any(|s| s.contains("dojo")) || self.depends.iter().any(|d| d == "dojo")
    }
}

fn task(v: &Value) -> MiseTask {
    let mut t = MiseTask::default();
    match v {
        Value::String(s) => t.run.push(s.clone()),
        Value::Table(table) => {
            steps(table.get("run"), &mut t.run);
            for d in list(table.get("depends")) {
                if let Some(name) = d.split_whitespace().next() {
                    t.depends.push(name.to_owned());
                }
            }
        }
        _ => {}
    }
    t
}

fn steps(v: Option<&Value>, out: &mut Vec<String>) {
    let items: &[Value] = match v {
        Some(Value::Array(items)) => items,
        Some(single) => std::slice::from_ref(single),
        None => &[],
    };
    for item in items {
        match item {
            Value::String(s) => out.push(s.clone()),
            Value::Table(step) => step_task(step, out),
            _ => {}
        }
    }
}

fn step_task(step: &Table, out: &mut Vec<String>) {
    if let Some(Value::String(name)) = step.get("task") {
        out.push(format!("mise run {name}"));
    }
}

fn list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(input: &str) -> Option<MiseTask> {
        MiseConfig::parse(input).unwrap().check
    }

    #[test]
    fn reads_the_check_task_in_every_shape() {
        let t = check("[tasks.check]\nrun = [\"cargo test\", \"mise run dojo\"]\n").unwrap();
        assert_eq!(t.run, ["cargo test", "mise run dojo"]);
        assert!(t.runs_dojo());
        assert!(
            check("[tasks]\ncheck = \"dojo check .\"\n")
                .unwrap()
                .runs_dojo()
        );
        assert!(
            check("[tasks.check]\nrun = \"cargo test\"\ndepends = [\"dojo --x\"]\n")
                .unwrap()
                .runs_dojo()
        );
        assert!(
            check("[tasks.check]\nrun = [{ task = \"dojo\" }]\n")
                .unwrap()
                .runs_dojo()
        );
        assert!(
            !check("[tasks.check]\nrun = \"cargo test\"\ndepends = \"lint\"\n")
                .unwrap()
                .runs_dojo()
        );
        assert!(
            !check("[tasks.check]\nrun = \"cargo test\"\n[tasks.dojo]\nrun = \"dojo check .\"\n")
                .unwrap()
                .runs_dojo()
        );
    }

    #[test]
    fn templates_run_dojo_in_the_check_task() {
        for template in [
            include_str!("../../../templates/mise.toml"),
            include_str!("../../../templates/mise-plain.toml"),
        ] {
            assert!(check(template).unwrap().runs_dojo());
        }
    }

    #[test]
    fn unknown_shapes_are_skipped_and_syntax_errors_refused() {
        assert_eq!(check("[tools]\nrust = \"1.99\"\n"), None);
        assert_eq!(check("tasks = 1\n"), None);
        assert_eq!(
            check("[tasks.check]\nrun = 1\ndepends = {}\n"),
            Some(MiseTask::default())
        );
        assert!(MiseConfig::parse("[tasks\n").is_err());
        assert!(MiseConfig::parse(&"#".repeat(crate::MAX_MANIFEST + 1)).is_err());
    }
}

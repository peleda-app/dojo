use std::collections::BTreeMap;

use crate::ManifestError;
use crate::error::check_size;

/// The part of a GitHub Actions workflow dojo reads: its triggers and every job's steps.
///
/// A line scanner for block-style YAML as GitHub workflows are written, not a YAML
/// parser: anchors, aliases and multi-document files are not understood, and a flow
/// mapping (`with: { ... }`) is only flagged on the step. Linear in the input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workflow {
    /// Every `cron` value under `on:`, unquoted.
    pub crons: Vec<String>,
    /// Whether `on:` names `workflow_dispatch`.
    pub workflow_dispatch: bool,
    /// Every job, in file order.
    pub jobs: Vec<Job>,
}

/// One job of a workflow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Job {
    /// Its key under `jobs:`.
    pub name: String,
    /// 1-based line of the key.
    pub line: usize,
    /// Its steps, in order.
    pub steps: Vec<Step>,
}

/// One step of a job.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    /// 1-based line of the step's `-`.
    pub line: usize,
    /// `id`, unquoted.
    pub id: Option<String>,
    /// `uses`, unquoted, without a trailing comment.
    pub uses: Option<String>,
    /// `run`; a block scalar is joined with newlines.
    pub run: Option<String>,
    /// Keys under `with:`, values unquoted.
    pub with: BTreeMap<String, String>,
    /// Keys under `env:`, values unquoted.
    pub env: BTreeMap<String, String>,
    /// `with:` or `env:` is a flow mapping dojo does not read.
    pub flow: bool,
}

impl Step {
    /// Whether the step runs `actions/checkout`.
    pub fn is_checkout(&self) -> bool {
        self.uses
            .as_deref()
            .is_some_and(|u| u.starts_with("actions/checkout@") || u == "actions/checkout")
    }
}

struct Line<'a> {
    no: usize,
    indent: usize,
    text: &'a str,
}

fn lines(input: &str) -> Vec<Line<'_>> {
    input
        .split('\n')
        .enumerate()
        .map(|(i, raw)| {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            let text = raw.trim_start_matches(' ');
            Line {
                no: i + 1,
                indent: raw.len() - text.len(),
                text: text.trim_end(),
            }
        })
        .collect()
}

fn is_blank(l: &Line) -> bool {
    l.text.is_empty() || l.text.starts_with('#')
}

fn is_item(l: &Line) -> bool {
    l.text == "-" || l.text.starts_with("- ")
}

fn unquote_key(k: &str) -> &str {
    let k = k.trim();
    for q in ['"', '\''] {
        if let Some(inner) = k.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner;
        }
    }
    k
}

fn split_key(text: &str) -> Option<(&str, &str)> {
    let bytes = text.as_bytes();
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if i == 0 && (b == b'"' || b == b'\'') => quote = Some(b),
            None if b == b':' && (i + 1 == bytes.len() || bytes[i + 1] == b' ') => {
                let key = unquote_key(&text[..i]);
                if key.is_empty() {
                    return None;
                }
                let v = text[i + 1..].trim();
                return Some((key, if v.starts_with('#') { "" } else { v }));
            }
            None if b == b' ' && bytes.get(i + 1) == Some(&b'#') => return None,
            None => {}
        }
    }
    None
}

/// The scalar a value spells, quotes removed and a trailing comment dropped.
pub fn unquote_value(v: &str) -> String {
    let v = v.trim();
    if let Some(rest) = v.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return out,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(o) => out.push(o),
                    None => {}
                },
                c => out.push(c),
            }
        }
        return out;
    }
    if let Some(rest) = v.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                } else {
                    return out;
                }
            } else {
                out.push(c);
            }
        }
        return out;
    }
    let cut = v.find(" #").unwrap_or(v.len());
    v[..cut].trim_end().to_owned()
}

fn is_block_scalar(v: &str) -> bool {
    let v = unquote_value(v);
    let mut c = v.chars();
    matches!(c.next(), Some('|' | '>')) && c.all(|x| matches!(x, '-' | '+' | '0'..='9'))
}

/// End (exclusive) of the block scalar starting after line `i` whose key sits at `indent`.
fn block_end(ls: &[Line], i: usize, indent: usize) -> usize {
    let mut j = i + 1;
    while j < ls.len() && (ls[j].text.is_empty() || ls[j].indent > indent) {
        j += 1;
    }
    j
}

fn block_text(ls: &[Line], from: usize, to: usize) -> String {
    let base = ls[from..to]
        .iter()
        .filter(|l| !l.text.is_empty())
        .map(|l| l.indent)
        .min()
        .unwrap_or(0);
    ls[from..to]
        .iter()
        .map(|l| {
            if l.text.is_empty() {
                String::new()
            } else {
                format!("{}{}", " ".repeat(l.indent - base), l.text)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn flow_words(v: &str) -> Vec<String> {
    v.trim_matches(|c| c == '[' || c == ']' || c == '{' || c == '}')
        .split(',')
        .map(|w| unquote_value(w.split(':').next().unwrap_or("")))
        .filter(|w| !w.is_empty())
        .collect()
}

impl Workflow {
    /// Scans a workflow file.
    ///
    /// Refuses only input over [`crate::MAX_MANIFEST`]; anything it does not understand is
    /// skipped. Never panics.
    pub fn parse(input: &str) -> Result<Workflow, ManifestError> {
        check_size(input)?;
        let ls = lines(input);
        let mut wf = Workflow::default();
        let mut i = 0;
        while i < ls.len() {
            let l = &ls[i];
            if is_blank(l) || l.indent != 0 {
                i += 1;
                continue;
            }
            let end = (i + 1..ls.len())
                .find(|&j| !is_blank(&ls[j]) && ls[j].indent == 0)
                .unwrap_or(ls.len());
            match split_key(l.text) {
                Some(("on" | "true", v)) => wf.read_on(v, &ls[i + 1..end]),
                Some(("jobs", _)) => wf.read_jobs(&ls, i + 1, end),
                _ => {}
            }
            i = end;
        }
        Ok(wf)
    }

    fn read_on(&mut self, inline: &str, body: &[Line]) {
        if !inline.is_empty() {
            let words = flow_words(inline);
            self.workflow_dispatch |= words.iter().any(|w| w == "workflow_dispatch");
            return;
        }
        let mut skip_until = None;
        for (k, l) in body.iter().enumerate() {
            if let Some(end) = skip_until {
                if k < end {
                    continue;
                }
                skip_until = None;
            }
            if is_blank(l) {
                continue;
            }
            let text = l.text.strip_prefix("- ").unwrap_or(l.text).trim_start();
            if let Some((key, v)) = split_key(text) {
                if key == "workflow_dispatch" {
                    self.workflow_dispatch = true;
                }
                if key == "cron" {
                    self.crons.push(unquote_value(v));
                }
                if is_block_scalar(v) {
                    skip_until = Some(block_end(body, k, l.indent));
                }
            } else if l.indent > 0 && unquote_value(text) == "workflow_dispatch" {
                self.workflow_dispatch = true;
            }
        }
    }

    fn read_jobs(&mut self, ls: &[Line], from: usize, to: usize) {
        let Some(job_indent) = ls[from..to].iter().find(|l| !is_blank(l)).map(|l| l.indent) else {
            return;
        };
        let mut i = from;
        while i < to {
            let l = &ls[i];
            if is_blank(l) || l.indent != job_indent {
                i += 1;
                continue;
            }
            let end = (i + 1..to)
                .find(|&j| !is_blank(&ls[j]) && ls[j].indent <= job_indent)
                .unwrap_or(to);
            if let Some((name, _)) = split_key(l.text) {
                let mut job = Job {
                    name: name.to_owned(),
                    line: l.no,
                    steps: Vec::new(),
                };
                read_job(ls, i + 1, end, &mut job);
                self.jobs.push(job);
            }
            i = end;
        }
    }
}

fn read_job(ls: &[Line], from: usize, to: usize, job: &mut Job) {
    let mut i = from;
    let mut key_indent = None;
    while i < to {
        let l = &ls[i];
        if is_blank(l) {
            i += 1;
            continue;
        }
        let ki = *key_indent.get_or_insert(l.indent);
        if l.indent != ki {
            i += 1;
            continue;
        }
        let Some((key, v)) = split_key(l.text) else {
            i += 1;
            continue;
        };
        let end = (i + 1..to)
            .find(|&j| !is_blank(&ls[j]) && ls[j].indent <= ki && !is_item(&ls[j]))
            .unwrap_or(to);
        if key == "steps" && v.is_empty() {
            read_steps(ls, i + 1, end, job);
        }
        i = end.max(i + 1);
    }
}

fn read_steps(ls: &[Line], from: usize, to: usize, job: &mut Job) {
    let Some(dash) = ls[from..to]
        .iter()
        .find(|l| !is_blank(l))
        .filter(|l| l.text.starts_with('-'))
        .map(|l| l.indent)
    else {
        return;
    };
    let mut i = from;
    while i < to {
        let l = &ls[i];
        if is_blank(l) || l.indent != dash || !is_item(l) {
            i += 1;
            continue;
        }
        let end = (i + 1..to)
            .find(|&j| !is_blank(&ls[j]) && ls[j].indent <= dash)
            .unwrap_or(to);
        job.steps.push(read_step(ls, i, end, dash));
        i = end;
    }
}

fn read_step(ls: &[Line], start: usize, end: usize, dash: usize) -> Step {
    let mut step = Step {
        line: ls[start].no,
        ..Step::default()
    };
    let first = ls[start].text[1..].trim_start();
    let mut entries: Vec<(usize, usize, &str)> = Vec::new();
    if !first.is_empty() {
        entries.push((start, dash + (ls[start].text.len() - first.len()), first));
    }
    for (j, l) in ls.iter().enumerate().take(end).skip(start + 1) {
        if !is_blank(l) {
            entries.push((j, l.indent, l.text));
        }
    }
    let content = entries.first().map_or(dash + 2, |e| e.1);
    let mut parent: Option<(&str, usize)> = None;
    let mut skip_to = 0;
    for &(j, indent, text) in &entries {
        if j < skip_to {
            continue;
        }
        let Some((key, v)) = split_key(text) else {
            continue;
        };
        let block = is_block_scalar(v);
        let value = if block {
            skip_to = block_end(ls, j, indent).min(end);
            block_text(ls, j + 1, skip_to)
        } else {
            unquote_value(v)
        };
        if indent <= content {
            parent = None;
            match key {
                "id" => step.id = Some(value),
                "uses" => step.uses = Some(value),
                "run" => step.run = Some(value),
                "with" | "env" if v.starts_with('{') => step.flow = true,
                "with" | "env" if v.is_empty() => parent = Some((key, indent)),
                _ => {}
            }
        } else if let Some((p, pi)) = parent
            && indent > pi
        {
            let map = if p == "with" {
                &mut step.with
            } else {
                &mut step.env
            };
            map.entry(key.to_owned()).or_insert(value);
        }
    }
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    const CI: &str = r#"name: CI

on:
  push:
    branches: [main]
  pull_request:
  schedule:
    - cron: "41 2 * * *"
    - cron: '23 2 * * *'
  workflow_dispatch:
    inputs:
      seconds:
        default: "300"

defaults:
  run:
    shell: bash

jobs:
  check:
    name: mise run check
    if: github.event_name != 'schedule'
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          path: "relay"
          persist-credentials: false
      - id: siblings
        env:
          SIBLINGS: ${{ github.event_name == 'schedule' && 'head' || 'pinned' }}
        run: relay/scripts/siblings-refs.sh >> "$GITHUB_OUTPUT"
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          repository: peleda-app/dojo
          ref: ${{ steps.siblings.outputs.dojo }}
          path: dojo
      - name: Many lines
        run: |
          echo one
          - uses: actions/checkout@v1
            with:
              repository: peleda-app/fake
      - name: after
        uses: "actions/cache@abc"
  "fuzz":
    steps:
    - uses: actions/checkout@v7
      with: { repository: peleda-app/x }
    -
      uses: actions/checkout@v7
      with:
        repository: 'peleda-app/rowboat'
"#;

    #[test]
    fn reads_triggers_jobs_and_steps() {
        let wf = Workflow::parse(CI).unwrap();
        assert_eq!(wf.crons, ["41 2 * * *", "23 2 * * *"]);
        assert!(wf.workflow_dispatch);
        assert_eq!(wf.jobs.len(), 2);
        let check = &wf.jobs[0];
        assert_eq!(check.name, "check");
        assert_eq!(check.steps.len(), 5);
        assert!(check.steps[0].is_checkout());
        assert_eq!(check.steps[0].with["path"], "relay");
        assert_eq!(check.steps[1].id.as_deref(), Some("siblings"));
        assert_eq!(
            check.steps[1].env["SIBLINGS"],
            "${{ github.event_name == 'schedule' && 'head' || 'pinned' }}"
        );
        assert_eq!(
            check.steps[1].run.as_deref(),
            Some("relay/scripts/siblings-refs.sh >> \"$GITHUB_OUTPUT\"")
        );
        assert_eq!(check.steps[2].with["repository"], "peleda-app/dojo");
        assert_eq!(
            check.steps[2].with["ref"],
            "${{ steps.siblings.outputs.dojo }}"
        );
        assert!(
            check.steps[3]
                .run
                .as_deref()
                .unwrap()
                .contains("peleda-app/fake")
        );
        assert!(check.steps[3].with.is_empty());
        assert_eq!(check.steps[4].uses.as_deref(), Some("actions/cache@abc"));
        let fuzz = &wf.jobs[1];
        assert_eq!(fuzz.name, "fuzz");
        assert_eq!(fuzz.steps.len(), 2);
        assert!(fuzz.steps[0].flow);
        assert_eq!(fuzz.steps[1].with["repository"], "peleda-app/rowboat");
    }

    #[test]
    fn inline_triggers() {
        let wf = Workflow::parse("on: [push, workflow_dispatch]\njobs: {}\n").unwrap();
        assert!(wf.workflow_dispatch);
        let wf = Workflow::parse("\"on\": push\n").unwrap();
        assert!(!wf.workflow_dispatch);
        let wf = Workflow::parse("on:\n  - push\n  - workflow_dispatch\n").unwrap();
        assert!(wf.workflow_dispatch);
    }

    #[test]
    fn hostile_input_never_panics() {
        for s in [
            "",
            "-",
            "jobs:",
            "jobs:\n  a:\n    steps:\n      -\n",
            "jobs:\n  a:\n    steps:\n      - run: |\n",
            "jobs:\n a:\n  steps:\n  - with:\n     x: 'unterminated\n",
            "jobs:\n  a:\n    steps: [x]\n",
            "on:\n  schedule:\n    - cron: \"\\",
            ":\n::\n- : x\n\u{e9}: \u{e9}\n",
            "jobs:\n\t a:\n",
        ] {
            let _ = Workflow::parse(s).unwrap();
        }
        let deep: String = (6..600)
            .map(|i| format!("{}- a:\n", " ".repeat(i)))
            .collect();
        let _ = Workflow::parse(&format!("jobs:\n  j:\n    steps:\n{deep}")).unwrap();
        assert!(Workflow::parse(&" ".repeat(crate::MAX_MANIFEST + 1)).is_err());
    }

    #[test]
    fn trailing_comments_open_blocks() {
        let wf = Workflow::parse(
            "on: # triggers\n  schedule:\n    - cron: '23 2 * * *'\n  workflow_dispatch:\njobs: # all\n  a:\n    steps: # c\n      - uses: actions/checkout@v7\n        with: # c\n          repository: peleda-app/rowboat\n        env: # c\n          X: y\n",
        )
        .unwrap();
        assert_eq!(wf.crons, ["23 2 * * *"]);
        assert!(wf.workflow_dispatch);
        assert_eq!(wf.jobs.len(), 1);
        let step = &wf.jobs[0].steps[0];
        assert_eq!(step.with["repository"], "peleda-app/rowboat");
        assert_eq!(step.env["X"], "y");
    }

    #[test]
    fn unquoting() {
        assert_eq!(unquote_value("a # c"), "a");
        assert_eq!(unquote_value("\"a # c\" # d"), "a # c");
        assert_eq!(unquote_value("'it''s'"), "it's");
        assert_eq!(unquote_value("\"a\\\"b\""), "a\"b");
        assert_eq!(unquote_value("a#b"), "a#b");
    }
}

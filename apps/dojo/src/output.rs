use std::fmt::Write as _;

use dojo_model::{Registry, Report, Severity};
use dojo_sync::{Change, Plan};

use crate::WorkspaceSummary;

fn clean(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            let escaped: Box<dyn Iterator<Item = char>> = if c.is_control() {
                Box::new(c.escape_default())
            } else {
                Box::new(std::iter::once(c))
            };
            escaped
        })
        .collect()
}

fn findings_text(out: &mut String, report: &Report) {
    for f in &report.findings {
        let sev = match f.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let at = clean(f.path.as_deref().unwrap_or("."));
        let _ = writeln!(out, "{sev:<7} {:<20} {at}: {}", f.check, clean(&f.message));
        if let Some(fix) = &f.fix {
            let _ = writeln!(out, "{:<28} fix: {}", "", clean(fix));
        }
    }
}

pub fn report_text(report: &Report, registry: &Registry) -> String {
    let mut out = String::new();
    let tier = registry
        .get(&report.repo)
        .map_or("unregistered".to_owned(), |e| e.tier.to_string());
    let _ = writeln!(
        out,
        "{} ({tier}): {} error(s), {} warning(s)",
        report.repo,
        report.errors(),
        report.warnings()
    );
    findings_text(&mut out, report);
    out
}

pub fn plan_text(plan: &Plan, dry_run: bool) -> String {
    let mut out = String::new();
    let verb = if dry_run { "would write" } else { "writes" };
    let _ = writeln!(out, "{} ({}): dojo sync {verb}:", plan.repo, plan.tier);
    for w in &plan.writes {
        let change = match w.change {
            Change::Create => "create",
            Change::Update => "update",
            Change::Unchanged => "unchanged",
        };
        let _ = writeln!(out, "  {change:<9} {}", w.path);
    }
    for n in &plan.notes {
        let _ = writeln!(out, "by hand: {n}");
    }
    out
}

pub fn workspace_text(summary: &WorkspaceSummary) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<18} {:<14} {:<9} {:>6} {:>8}",
        "repository", "tier", "status", "errors", "warnings"
    );
    for r in &summary.repos {
        let status = format!("{:?}", r.entry.status).to_lowercase();
        let _ = writeln!(
            out,
            "{:<18} {:<14} {:<9} {:>6} {:>8}{}",
            r.entry.name,
            r.entry.tier.to_string(),
            status,
            r.errors,
            r.warnings,
            r.failure
                .as_deref()
                .map_or(String::new(), |f| format!("  ({f})"))
        );
    }
    let mut footer = Vec::new();
    if !summary.absent.is_empty() {
        footer.push(format!("not present: {}", summary.absent.join(", ")));
    }
    if !summary.retired.is_empty() {
        footer.push(format!(
            "retired, still on disk: {}",
            summary.retired.join(", ")
        ));
    }
    if !summary.unregistered.is_empty() {
        footer.push(format!(
            "not in the registry: {}",
            summary.unregistered.join(", ")
        ));
    }
    if !footer.is_empty() {
        let _ = writeln!(out, "\n{}", footer.join("\n"));
    }
    for r in &summary.repos {
        if r.report.findings.is_empty() {
            continue;
        }
        let _ = writeln!(out, "\n## {} ({})", r.entry.name, r.entry.tier);
        findings_text(&mut out, &r.report);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use dojo_model::{CheckId, Finding};

    #[test]
    fn text_output_escapes_control_characters() {
        let mut report = Report::new("r");
        report.findings.push(
            Finding::new(
                CheckId::MOD_MANIFEST,
                "x\n::error file=src/main.rs,line=1::injected\n\u{1b}[2K\u{9b}ok",
            )
            .at("a\rb\u{7f}")
            .fix("f\n::add-mask::x"),
        );
        let mut out = String::new();
        findings_text(&mut out, &report);
        assert_eq!(out.lines().count(), 2, "{out}");
        assert!(out.lines().all(|l| !l.starts_with("::")));
        assert!(!out.chars().any(|c| c.is_control() && c != '\n'), "{out:?}");
        assert!(out.contains("\\n::error"));
    }
}

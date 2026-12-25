//! `aspc adopt`: moves the hand-written text of AGENTS.md into the spec as
//! `guide:` lines, so the agent's instructions live in one place.
//!
//! Nothing is lost. Without `--write` it only shows the plan. With `--write`
//! it first copies AGENTS.md to `.aspc/AGENTS.md.bak`, then adds the guides to
//! the spec, checks that the spec still loads, and only then takes the adopted
//! text out of AGENTS.md. Text that can't become a guide (code blocks, tables,
//! HTML, `@file` imports) stays in AGENTS.md as it is.

use crate::ast::Spec;
use crate::exporter;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// One piece of the adopted text, in the order it appeared.
#[derive(Debug, PartialEq)]
pub enum Item {
    /// A markdown heading, kept as a comment above its guides.
    Heading(String),
    /// A paragraph or list item, which becomes one `guide:` line.
    Guide(String),
}

/// What `adopt` would do with one AGENTS.md.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub items: Vec<Item>,
    /// Hand-written text that stays in AGENTS.md before aspc's block.
    pub kept_before: String,
    /// Hand-written text that stays in AGENTS.md after aspc's block.
    pub kept_after: String,
}

impl Plan {
    pub fn guides(&self) -> impl Iterator<Item = &str> {
        self.items.iter().filter_map(|i| match i {
            Item::Guide(g) => Some(g.as_str()),
            Item::Heading(_) => None,
        })
    }

    /// The lines added to the spec.
    pub fn spec_text(&self) -> String {
        let mut out = String::from(
            "# From AGENTS.md (`aspc adopt`). These are advice only; a line you\n# want checked can become a rule.\n",
        );
        for item in &self.items {
            match item {
                Item::Heading(h) => out.push_str(&format!("\n# {h}\n")),
                Item::Guide(g) => out.push_str(&format!("guide: {}\n", quote(g).unwrap_or_default())),
            }
        }
        out
    }

    /// AGENTS.md's hand-written text once the adopted parts are out.
    pub fn kept(&self) -> String {
        let (b, a) = (self.kept_before.trim(), self.kept_after.trim());
        match (b.is_empty(), a.is_empty()) {
            (true, true) => String::new(),
            (false, true) => format!("{b}\n"),
            (true, false) => format!("{a}\n"),
            // The block goes back between them.
            (false, false) => format!("{b}\n\n{a}\n"),
        }
    }
}

/// Quotes `text` as a `guide:` value, or None when no quoting reads back as
/// the same text.
fn quote(text: &str) -> Option<String> {
    for q in ['"', '\''] {
        let line = format!("guide: {q}{text}{q}\n");
        if let Ok(spec) = crate::parser::parse_spec(&line, "adopt")
            && spec.guides == [text]
        {
            return Some(format!("{q}{text}{q}"));
        }
    }
    None
}

fn heading(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let hashes = t.len() - t.trim_start_matches('#').len();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &t[hashes..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    Some(rest.trim().trim_end_matches('#').trim())
}

/// The text of a list item, without its `-`, `*`, `+` or `1.` marker.
fn list_item(line: &str) -> Option<&str> {
    let t = line.trim_start();
    for m in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(m) {
            return Some(r.trim());
        }
    }
    let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=9).contains(&digits) {
        let r = &t[digits..];
        if let Some(r) = r.strip_prefix(". ").or_else(|| r.strip_prefix(") ")) {
            return Some(r.trim());
        }
    }
    None
}

fn is_rule(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

fn fence(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with("```") {
        Some("```")
    } else if t.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

/// A line that must stay in AGENTS.md as it is: a table row, HTML, or a
/// Claude Code `@file` import.
fn keep_line(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') || t.starts_with('<') || (t.starts_with('@') && !t.contains(' '))
}

/// Reads one stretch of hand-written markdown into items and the text that
/// stays.
fn read_part(text: &str, items: &mut Vec<Item>) -> String {
    // Sections by heading, so a heading whose text stays in AGENTS.md stays
    // there too.
    let mut kept = String::new();
    let mut section_items: Vec<Item> = Vec::new();
    let mut section_kept = String::new();
    let mut section_head: Option<&str> = None;
    let mut current: Option<String> = None;
    let mut in_fence: Option<&str> = None;
    let mut in_comment = false;

    let flush = |current: &mut Option<String>, section_items: &mut Vec<Item>, section_kept: &mut String| {
        if let Some(g) = current.take() {
            let g = g.trim().to_string();
            if g.is_empty() {
                return;
            }
            if quote(&g).is_some() {
                section_items.push(Item::Guide(g));
            } else {
                section_kept.push_str(&g);
                section_kept.push_str("\n\n");
            }
        }
    };
    let end_section = |head: Option<&str>, section_items: &mut Vec<Item>, section_kept: &mut String, kept: &mut String, items: &mut Vec<Item>| {
        let has_guides = section_items.iter().any(|i| matches!(i, Item::Guide(_)));
        if let Some(h) = head {
            if !section_kept.trim().is_empty() {
                kept.push_str(&format!("{h}\n\n"));
            }
            let text = heading(h).unwrap_or(h);
            // A title that only names the file says nothing in the spec.
            if has_guides && !text.eq_ignore_ascii_case("agents.md") {
                items.push(Item::Heading(text.to_string()));
            }
        }
        items.append(section_items);
        if !section_kept.trim().is_empty() {
            kept.push_str(section_kept.trim_end());
            kept.push_str("\n\n");
        }
        section_kept.clear();
    };

    for line in text.lines() {
        if let Some(f) = in_fence {
            section_kept.push_str(line);
            section_kept.push('\n');
            let t = line.trim();
            if t.starts_with(f) && t.trim_start_matches(f.as_bytes()[0] as char).is_empty() {
                in_fence = None;
                section_kept.push('\n');
            }
            continue;
        }
        if in_comment {
            section_kept.push_str(line);
            section_kept.push('\n');
            if line.contains("-->") {
                in_comment = false;
                section_kept.push('\n');
            }
            continue;
        }
        if let Some(f) = fence(line) {
            flush(&mut current, &mut section_items, &mut section_kept);
            in_fence = Some(f);
            section_kept.push_str(line);
            section_kept.push('\n');
            continue;
        }
        if line.trim_start().starts_with("<!--") {
            flush(&mut current, &mut section_items, &mut section_kept);
            section_kept.push_str(line);
            section_kept.push('\n');
            if !line.contains("-->") {
                in_comment = true;
            } else {
                section_kept.push('\n');
            }
            continue;
        }
        if heading(line).is_some() {
            flush(&mut current, &mut section_items, &mut section_kept);
            end_section(section_head, &mut section_items, &mut section_kept, &mut kept, items);
            section_head = Some(line.trim());
            continue;
        }
        if line.trim().is_empty() || is_rule(line) {
            flush(&mut current, &mut section_items, &mut section_kept);
            // Keep the gap between a table and what follows it.
            if !section_kept.is_empty() && !section_kept.ends_with("\n\n") {
                section_kept.push('\n');
            }
            continue;
        }
        if keep_line(line) {
            flush(&mut current, &mut section_items, &mut section_kept);
            section_kept.push_str(line);
            section_kept.push('\n');
            // A table or an import list stays together.
            continue;
        }
        if let Some(item) = list_item(line) {
            flush(&mut current, &mut section_items, &mut section_kept);
            current = Some(item.to_string());
            continue;
        }
        match current.as_mut() {
            Some(g) => {
                g.push(' ');
                g.push_str(line.trim());
            }
            None => {
                current = Some(line.trim().to_string());
                }
        }
    }
    flush(&mut current, &mut section_items, &mut section_kept);
    end_section(section_head, &mut section_items, &mut section_kept, &mut kept, items);
    kept
}

/// Works out what `adopt` would do with `agents_md`. Guides the spec already
/// has are left out of the plan and taken out of AGENTS.md all the same.
pub fn plan(agents_md: &str, spec: Option<&Spec>) -> Plan {
    let (before, after) = exporter::split_agents_md(agents_md);
    let mut items = Vec::new();
    let kept_before = read_part(before, &mut items);
    let kept_after = read_part(after, &mut items);
    if let Some(spec) = spec {
        items.retain(|i| match i {
            Item::Guide(g) => !spec.guides.iter().any(|s| s == g),
            Item::Heading(_) => true,
        });
    }
    // A heading with no guides left under it says nothing.
    let mut cleaned: Vec<Item> = Vec::new();
    for item in items {
        if matches!(item, Item::Heading(_)) && matches!(cleaned.last(), Some(Item::Heading(_))) {
            cleaned.pop();
        }
        cleaned.push(item);
    }
    if matches!(cleaned.last(), Some(Item::Heading(_))) {
        cleaned.pop();
    }
    Plan { items: cleaned, kept_before, kept_after }
}

/// Copies AGENTS.md to a new file under `.aspc`, never over an older copy.
fn backup(root: &Path, text: &str) -> Result<PathBuf, String> {
    let dir = root.join(".aspc");
    match fs::symlink_metadata(&dir) {
        Ok(m) if m.file_type().is_dir() => {}
        Ok(_) => return Err(".aspc is not a folder; move it away first".into()),
        Err(_) => fs::create_dir(&dir).map_err(|e| format!("can't make .aspc: {e}"))?,
    }
    for n in 0..1000 {
        let name = if n == 0 { "AGENTS.md.bak".to_string() } else { format!("AGENTS.md.bak.{n}") };
        let path = dir.join(&name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(text.as_bytes()).map_err(|e| format!("can't write .aspc/{name}: {e}"))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("can't write .aspc/{name}: {e}")),
        }
    }
    Err("too many AGENTS.md backups in .aspc; delete old ones first".into())
}

/// Applies `plan`: backs up AGENTS.md, adds the guides to the spec file, loads
/// the spec again and then rewrites AGENTS.md. On any failure before AGENTS.md
/// is written, the spec goes back to how it was. Returns what was written.
pub fn write(plan: &Plan, agents_md: &str, spec_path: &Path, root: &Path) -> Result<Vec<String>, String> {
    let mut written = Vec::new();
    let bak = backup(root, agents_md)?;
    written.push(format!(
        "{} (a copy of the old AGENTS.md; delete it once you're happy)",
        bak.strip_prefix(root).unwrap_or(&bak).display()
    ));

    let old_spec = match fs::read_to_string(spec_path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("can't read {}: {e}", spec_path.display())),
    };
    if plan.guides().next().is_some() {
        let mut new_spec = old_spec.clone().unwrap_or_default();
        if !new_spec.is_empty() {
            if !new_spec.ends_with('\n') {
                new_spec.push('\n');
            }
            new_spec.push('\n');
        }
        new_spec.push_str(&plan.spec_text());
        fs::write(spec_path, &new_spec).map_err(|e| format!("can't write {}: {e}", spec_path.display()))?;
    }
    let restore = |why: String| -> String {
        let back = match &old_spec {
            Some(t) => fs::write(spec_path, t),
            None => fs::remove_file(spec_path),
        };
        match back {
            Ok(()) => format!("{why}; {} is back as it was and AGENTS.md wasn't changed", spec_path.display()),
            Err(e) => format!("{why}; also couldn't put {} back ({e}); the old AGENTS.md is in {}", spec_path.display(), bak.display()),
        }
    };
    let spec = crate::parser::load_repo_spec(spec_path, root)
        .map_err(|e| restore(format!("the spec doesn't load with the adopted guides: {e}")))?;
    if plan.guides().next().is_some() {
        let n = plan.guides().count();
        let name = spec_path.file_name().unwrap_or_default().to_string_lossy();
        written.push(format!("{name} (+{n} guide{})", if n == 1 { "" } else { "s" }));
    }
    // Every adopted guide must be in the spec before its text leaves AGENTS.md.
    if let Some(missing) = plan.guides().find(|g| !spec.guides.iter().any(|s| s == g)) {
        return Err(restore(format!("the guide \"{missing}\" didn't load back")));
    }
    if let Some(label) = exporter::write_agents_md(&spec, root, &plan.kept_with_block_slot())? {
        written.push(label);
    }
    Ok(written)
}

impl Plan {
    /// The kept text with an empty block in the old block's place, so
    /// `write_agents_md` puts the new block between the two parts.
    fn kept_with_block_slot(&self) -> String {
        let (b, a) = (self.kept_before.trim(), self.kept_after.trim());
        if a.is_empty() {
            return self.kept();
        }
        let slot = format!("{}\n{}\n", exporter::BEGIN_MD, exporter::END_MD);
        if b.is_empty() {
            format!("{slot}\n{a}\n")
        } else {
            format!("{b}\n\n{slot}\n{a}\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guides(p: &Plan) -> Vec<&str> {
        p.guides().collect()
    }

    #[test]
    fn lists_and_paragraphs_become_guides() {
        let md = "# AGENTS.md\n\n# Project notes\n\nWe use pnpm.\nNever npm.\n\n## Style\n\n- Keep functions small.\n- Name things\n  for what they do.\n1. Tests first\n\n---\n";
        let p = plan(md, None);
        assert_eq!(guides(&p), ["We use pnpm. Never npm.", "Keep functions small.", "Name things for what they do.", "Tests first"]);
        assert_eq!(
            p.items[0],
            Item::Heading("Project notes".into()),
        );
        assert_eq!(p.items[2], Item::Heading("Style".into()));
        assert_eq!(p.kept(), "");
    }

    #[test]
    fn code_tables_html_and_imports_stay() {
        let md = "# Setup\n\nRun this:\n\n```sh\npnpm i\n# not a heading\n```\n\n| a | b |\n|---|---|\n\n<!-- note\nstill note -->\n\n@docs/rules.md\n\n# Other\n\nPlain advice.\n";
        let p = plan(md, None);
        assert_eq!(guides(&p), ["Run this:", "Plain advice."]);
        let kept = p.kept();
        assert!(kept.starts_with("# Setup\n\n```sh\npnpm i\n# not a heading\n```"), "{kept}");
        assert!(kept.contains("| a | b |\n|---|---|"), "{kept}");
        assert!(kept.contains("<!-- note\nstill note -->"), "{kept}");
        assert!(kept.contains("|---|---|\n\n<!-- note"), "the gap stays: {kept}");
        assert!(kept.contains("@docs/rules.md"), "{kept}");
        assert!(!kept.contains("# Other"), "{kept}");
        assert!(!kept.contains("Plain advice"), "{kept}");
    }

    #[test]
    fn aspc_block_is_left_out_and_text_after_it_is_read() {
        let md = format!("Mine first.\n\n{}\n```aspc\nold\n```\n{}\n\nMine after.\n", exporter::BEGIN_MD, exporter::END_MD);
        let p = plan(&md, None);
        assert_eq!(guides(&p), ["Mine first.", "Mine after."]);
        assert_eq!(p.kept(), "");
    }

    #[test]
    fn quotes_and_hashes_survive_or_stay() {
        let md = "Say \"why\" in commit messages.\n\nUse # for comments.\n";
        let p = plan(md, None);
        assert_eq!(guides(&p), ["Say \"why\" in commit messages.", "Use # for comments."]);
        // Each one reads back from the spec text as the same guide.
        let spec = crate::parser::parse_spec(&p.spec_text(), "t").unwrap();
        assert_eq!(spec.guides, guides(&p));
    }

    #[test]
    fn guides_the_spec_has_are_not_added_twice() {
        let spec = crate::parser::parse_spec("guide: \"Keep functions small.\"\n", "t").unwrap();
        let p = plan("## Style\n\n- Keep functions small.\n", Some(&spec));
        assert!(p.items.is_empty());
        assert_eq!(p.kept(), "");
    }

    #[test]
    fn spec_text_parses() {
        let p = plan("# A\n\n- one\n- two\n\n# B\n\nthree\n", None);
        let spec = crate::parser::parse_spec(&p.spec_text(), "t").unwrap();
        assert_eq!(spec.guides, ["one", "two", "three"]);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aspc-adopt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_moves_text_and_keeps_a_backup() {
        let d = tmp("write");
        let md = "# Notes\n\n- Keep functions small.\n\n```sh\nmake\n```\n";
        fs::write(d.join("AGENTS.md"), md).unwrap();
        fs::write(d.join("repo.aspc"), "guide: \"Old advice.\"\n").unwrap();
        let spec = crate::parser::load_repo_spec(&d.join("repo.aspc"), &d).unwrap();
        let p = plan(md, Some(&spec));
        write(&p, md, &d.join("repo.aspc"), &d).unwrap();

        assert_eq!(fs::read_to_string(d.join(".aspc/AGENTS.md.bak")).unwrap(), md);
        let spec_text = fs::read_to_string(d.join("repo.aspc")).unwrap();
        assert!(spec_text.starts_with("guide: \"Old advice.\"\n\n# From AGENTS.md"), "{spec_text}");
        assert!(spec_text.contains("guide: \"Keep functions small.\""), "{spec_text}");
        let agents = fs::read_to_string(d.join("AGENTS.md")).unwrap();
        assert!(agents.starts_with("# Notes\n\n```sh\nmake\n```\n\n<!-- BEGIN ASPC -->"), "{agents}");
        assert!(agents.contains("Keep functions small."), "the block has it: {agents}");
        assert!(!agents[..agents.find("<!-- BEGIN").unwrap()].contains("Keep functions"), "{agents}");

        // A second run finds nothing more and never overwrites the backup.
        let spec = crate::parser::load_repo_spec(&d.join("repo.aspc"), &d).unwrap();
        let again = plan(&agents, Some(&spec));
        assert!(again.items.is_empty());
        assert_eq!(backup(&d, "x").unwrap(), d.join(".aspc/AGENTS.md.bak.1"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_spec_that_does_not_load_is_put_back() {
        let d = tmp("restore");
        let md = "- Keep functions small.\n";
        fs::write(d.join("AGENTS.md"), md).unwrap();
        let broken = "this is not aspc\n";
        fs::write(d.join("repo.aspc"), broken).unwrap();
        let p = plan(md, None);
        let err = write(&p, md, &d.join("repo.aspc"), &d).unwrap_err();
        assert!(err.contains("back as it was"), "{err}");
        assert_eq!(fs::read_to_string(d.join("repo.aspc")).unwrap(), broken);
        assert_eq!(fs::read_to_string(d.join("AGENTS.md")).unwrap(), md);
        assert_eq!(fs::read_to_string(d.join(".aspc/AGENTS.md.bak")).unwrap(), md);
        let _ = fs::remove_dir_all(&d);
    }
}

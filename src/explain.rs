//! Short, per-keyword help for agents: `aspc explain <keyword>` and the
//! `aspc_explain` MCP tool. Each entry covers only what an agent reading the
//! compiled rules needs: what the rule means, an example, and what to do when
//! it reports a violation. Built into the binary, so there is no file to find.

pub struct Entry {
    pub keyword: &'static str,
    pub summary: &'static str,
    pub body: &'static str,
}

pub const ENTRIES: &[Entry] = &[
    Entry {
        keyword: "layer",
        summary: "a named set of files that the rules under it apply to",
        body: "layer <name> <glob>, <glob>, not <glob>:
  The indented rules apply to every file matching a glob, except files
  matching a `not` glob. `*` stays in one folder, `**` crosses folders.
Example:
  layer features src/features/**, not **/*.test.ts:
  -> the rules below apply to src/features/a/b.ts but not to a.test.ts.",
    },
    Entry {
        keyword: "uses",
        summary: "which other layers this layer's files may import from",
        body: "uses <layer>, <layer>    or    uses none
  Files in this layer may import files of the listed layers and of their own
  layer. Files that belong to no layer are always fine. Packages (react,
  serde, os) are not affected; `import` and `!import` cover those.
Example:
  layer features src/features/**:
    uses ui
  -> src/features/card.ts may import src/ui/button.ts, but not a file in the
     `app` layer.
If violated: get what you need through a layer that is listed, or move the
code. Don't change the `uses` line; ask the user.",
    },
    Entry {
        keyword: "import",
        summary: "allowlist: the only modules this layer's files may import",
        body: "import <module>, <module> [-> what to do instead]
  Every import must match one entry. An entry matches the module and
  anything under it: `react` matches `react/jsx-runtime` but not
  `react-dom`. `./` and `../` allow relative imports. Globs (`@scope/*`)
  match the whole name. An import whose module isn't written out
  (`import(name)`) can't be checked and counts as a violation.
Example:
  import solid-js, ./, ../ -> ask before adding a dependency
  -> `import clsx from \"clsx\"` is a violation.
If violated: use an allowed module, or follow the text after `->`.",
    },
    Entry {
        keyword: "!import",
        summary: "blocklist: modules this layer's files must not import",
        body: "!import <module>, <module> [-> what to use instead]
  Any import matching an entry is a violation, matched the same way as
  `import`. In Rust, paths written inline (`std::process::Command::new`)
  count as imports too.
Example:
  !import @kobalte/core, motion -> primitives/*
  -> import a component from primitives/ instead of @kobalte/core.
If violated: use what the text after `->` names.",
    },
    Entry {
        keyword: "!ast",
        summary: "code this layer's files must not contain (JSX tags, calls, names)",
        body: "!ast <pattern>, <pattern> [-> what to use instead]
  Matched against the parsed code, so comments and strings never match.
    <button          a JSX element with that tag
    fetch(           a call to that function or method
    dbg!             a Rust macro
    document.cookie  that name or path used in code
  Anything else is matched as text on a line.
Example:
  !ast <button -> ui/Button
  -> render the Button component from ui/ instead of a raw <button>.
If violated: use what the text after `->` names.",
    },
    Entry {
        keyword: "!regex",
        summary: "text this layer's files must not contain, as a regular expression",
        body: "!regex <regex> [-> what to use instead]
  Checked line by line, comments and strings included.
Example:
  !regex #[0-9a-f]{3,8} -> tokens.css
  -> use a color token from tokens.css instead of a hex color.
If violated: use what the text after `->` names.",
    },
    Entry {
        keyword: "lock",
        summary: "signatures that must not change without approval",
        body: "lock \"<prefix> *\", ...
  Every declaration starting with a prefix (for example
  `export function *`) is recorded in .aspc/.lock. Changing, adding or
  removing one is reported until a human approves it with `aspc lock`.
Example:
  lock \"export function *\"
  -> changing the parameters of `export function Card(...)` is reported.
If violated: keep the existing signature, or tell the user the change needs
approval. You can't approve it yourself.",
    },
    Entry {
        keyword: "test",
        summary: "a test file this layer must have",
        body: "test <path>
  Reported if the file doesn't exist while the layer has any files.
Example:
  test tests/features.test.ts
If violated: create the test file, or ask the user.",
    },
    Entry {
        keyword: "guide",
        summary: "advice to keep in mind; not checked",
        body: "guide: \"<advice>\"
  At the top level it applies to the whole repository; under a layer, only to
  that layer's files. Nothing checks it: follow it as the user's preference,
  and use judgement where it conflicts with a rule (rules win).
Example:
  layer features src/features/**:
    guide: \"Keep functions small and named for what they do.\"",
    },
    Entry {
        keyword: "limit",
        summary: "size limits on this layer's functions or files, by file type if needed",
        body: "limit functions:  lines / params / chars: <max>   (files: lines / chars)
  Lines include comments and blanks. `params` skips self, cls and this.
Exceptions: `limit functions unless name in render*, main or path in gen/**:`
  skips matching names (* is a wildcard) or files. Files take path only.
By file type, inside a block:
  limit files:
    if type in tsx, jsx:
      chars: 8000 -> \"move parts into smaller components\"
    elif type in ts:
      lines: 200
    else:
      lines: 300
  -> a .tsx over 8000 chars is reported; .ts over 200 lines; others over 300.
If violated: split it up. Never raise a limit or add an exception; ask the user.",
    },
    Entry {
        keyword: "id",
        summary: "`as <id>` names a rule so a human can allow one break of it",
        body: "<rule> as <id>    then in code:    // aspc-allow <id>: <reason>
  A violation of a rule with an id ends in `(id: <id>)`. An `aspc-allow`
  comment on the same line or the line above allows that one break, and
  only with a reason after `:`. Rules without an id can't be allowed.
Example:
  !ast <button -> ui/Button as raw-button
  // aspc-allow raw-button: the payment embed needs a native button
  -> `aspc check` passes; `aspc diff` in CI lists it as a new exception.
If violated: fix the code. Don't add `aspc-allow` yourself; ask the user.",
    },
    Entry {
        keyword: "fails",
        summary: "`fails:` / `passes:` examples under a rule, run when the spec loads",
        body: "<rule>
    fails: \"<code that must break the rule>\"
    passes: \"<code that must not>\"
  Each example is checked as its own file against that rule alone, every
  time the spec loads. A wrong result stops the spec loading, so a rule
  that quietly matches nothing is caught. Works on import, !import, !ast
  and !regex. The file type comes from the layer's glob, or write it:
  `fails tsx: \"...\"`. In the quotes, \\n starts a new line.
Example:
  !ast <button -> ui/Button
    fails: \"const A = () => <button/>;\"
If violated: the rule or the example is wrong; ask the user which.",
    },
    Entry {
        keyword: "cmds",
        summary: "named commands the hooks run, such as tests",
        body: "cmds:
  <name>: <command>
  Commands the hooks can run after your edits. If one fails, its output
  comes back to you as a block.
Example:
  test: npm test",
    },
    Entry {
        keyword: "->",
        summary: "what to do instead when a rule is broken",
        body: "<rule> -> <replacement>
  The text after `->` names the alternative: a module, a component, a file,
  or an instruction. It appears after the violation as `-> use <it>`, or as
  written when it is a sentence.",
    },
];

fn normalize(k: &str) -> String {
    let k = k.trim().trim_matches('`').to_ascii_lowercase();
    match k.as_str() {
        "ast" | "!ast" => "!ast".into(),
        "regex" | "!regex" => "!regex".into(),
        "not import" | "!import" | "blocklist" => "!import".into(),
        "allowlist" | "import" => "import".into(),
        "arrow" | "replacement" | "->" => "->".into(),
        "uses none" => "uses".into(),
        "guides" => "guide".into(),
        "passes" | "examples" | "example" | "self-test" | "self-tests" | "selftest" => "fails".into(),
        "as" | "ids" | "aspc-allow" | "allow" | "exception" | "exceptions" => "id".into(),
        "limits" | "limit functions" | "limit files" | "lines" | "params" | "chars" | "unless" | "type" | "elif" => "limit".into(),
        other => other.to_string(),
    }
}

pub fn index() -> String {
    let mut out = String::from("aspc keywords (`aspc explain <keyword>` for one):\n");
    for e in ENTRIES {
        out.push_str(&format!("  {:<8} {}\n", e.keyword, e.summary));
    }
    out
}

/// The entry for `keyword`, or `Err` with the index.
pub fn explain(keyword: &str) -> Result<String, String> {
    let k = normalize(keyword);
    ENTRIES
        .iter()
        .find(|e| e.keyword == k)
        .map(|e| format!("{} — {}\n{}\n", e.keyword, e.summary, e.body))
        .ok_or_else(|| format!("no keyword `{keyword}`.\n{}", index()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::RuleKind;

    #[test]
    fn every_rule_keyword_has_an_entry() {
        for k in [
            RuleKind::Import,
            RuleKind::AllowImport,
            RuleKind::Ast,
            RuleKind::Regex,
            RuleKind::Lock,
            RuleKind::Test,
            RuleKind::Uses,
        ] {
            assert!(explain(k.keyword()).is_ok(), "{}", k.keyword());
        }
        assert!(explain("ast").unwrap().starts_with("!ast — "));
        assert!(explain("guide").is_ok());
        assert!(explain("limit functions").unwrap().starts_with("limit — "));
        assert!(explain("nope").unwrap_err().contains("uses "));
        for e in ENTRIES {
            assert!(e.body.lines().count() <= 14, "{} is too long", e.keyword);
        }
    }
}

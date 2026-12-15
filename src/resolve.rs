//! Resolves an import to the repository file it points at, for `uses` rules.
//!
//! Only imports of the repository's own code are resolved; packages and
//! standard libraries come back as `None` and are left to `import`/`!import`.
//!
//! - JS/TS: relative imports (`./a`, `../b`) and `compilerOptions.paths` from
//!   the nearest `tsconfig.json` or `jsconfig.json` (with `baseUrl`), trying the
//!   usual extensions and `index` files, and `.js` written for a `.ts` file.
//! - Rust: `crate::`, `self::` and `super::` paths, through `name.rs` and
//!   `name/mod.rs` files under the crate's `src/` folder.
//! - Python: relative imports (`.a`, `..b`) and absolute ones whose first
//!   part is a package or module at the root or under `src/`.

use crate::paths;
use crate::syntax::Family;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const JS_EXTS: &[&str] = &["ts", "tsx", "mts", "cts", "d.ts", "js", "jsx", "mjs", "cjs"];

/// `compilerOptions.paths` of one tsconfig, with targets made root-relative.
#[derive(Debug, Default)]
struct TsPaths {
    /// (pattern, root-relative targets); a pattern has at most one `*`.
    entries: Vec<(String, Vec<String>)>,
    /// Root-relative `baseUrl`, for bare imports like `components/x`.
    base: Option<String>,
}

pub struct Resolver {
    root: PathBuf,
    /// Folder (root-relative) -> config that applies to files in it.
    ts_cache: Mutex<HashMap<String, Option<Arc<TsPaths>>>>,
    /// Config files read once up front (root-relative path -> bytes, or
    /// `None` when absent). When set, the resolver uses these instead of
    /// reading the disk again, so a check and its cache key see the same
    /// config even if a file changes mid-run.
    snapshot: HashMap<String, Option<Vec<u8>>>,
}

/// Config files the resolver reads in each folder.
pub const CONFIG_FILES: [&str; 3] = ["tsconfig.json", "jsconfig.json", "Cargo.toml"];

fn parent_rel(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

fn join_rel(dir: &str, rest: &str) -> String {
    if dir.is_empty() {
        rest.to_string()
    } else {
        format!("{dir}/{rest}")
    }
}

/// Cleans `a/./b/../c` to `a/c`; `None` if it climbs out of the root.
fn norm(rel: &str) -> Option<String> {
    let cleaned = paths::clean(Path::new(rel));
    if cleaned.is_absolute() || cleaned.starts_with("..") {
        return None;
    }
    let s = paths::to_posix(&cleaned);
    Some(if s == "." { String::new() } else { s })
}

/// Drops `//` and `/* */` comments and trailing commas outside strings, so a
/// tsconfig (JSON with comments) parses as JSON.
fn jsonc_to_json(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == '\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                out.push(c);
                i += 1;
            }
            '/' if b.get(i + 1) == Some(&'/') => {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
            '/' if b.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            ',' => {
                let mut j = i + 1;
                while j < b.len() && b[j].is_whitespace() {
                    j += 1;
                }
                if !matches!(b.get(j), Some('}') | Some(']')) {
                    out.push(c);
                }
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

impl Resolver {
    pub fn new(root: &Path) -> Self {
        Resolver { root: root.to_path_buf(), ts_cache: Mutex::new(HashMap::new()), snapshot: HashMap::new() }
    }

    /// A resolver that answers config lookups from `snapshot` (see
    /// [`CONFIG_FILES`]); paths missing from it are read from disk.
    pub fn with_snapshot(root: &Path, snapshot: HashMap<String, Option<Vec<u8>>>) -> Self {
        Resolver { snapshot, ..Resolver::new(root) }
    }

    fn config(&self, rel: &str) -> Option<Vec<u8>> {
        match self.snapshot.get(rel) {
            Some(bytes) => bytes.clone(),
            None => std::fs::read(self.root.join(rel)).ok(),
        }
    }

    fn config_exists(&self, rel: &str) -> bool {
        match self.snapshot.get(rel) {
            Some(bytes) => bytes.is_some(),
            None => self.is_file(rel),
        }
    }

    fn is_file(&self, rel: &str) -> bool {
        !rel.is_empty() && self.root.join(rel).is_file()
    }

    fn is_dir(&self, rel: &str) -> bool {
        self.root.join(rel).is_dir()
    }

    /// The repository file `target` (as written in `from_rel`) points at.
    pub fn resolve(&self, from_rel: &str, target: &str, family: Family) -> Option<String> {
        match family {
            Family::Js => self.resolve_js(from_rel, target),
            Family::Rust => self.resolve_rust(from_rel, target),
            Family::Python => self.resolve_py(from_rel, target),
        }
    }

    // -- JS / TS -------------------------------------------------------------

    fn js_file(&self, base: &str) -> Option<String> {
        let base = norm(base)?;
        if self.is_file(&base) {
            return Some(base);
        }
        // `./a.js` written for `a.ts` (TypeScript ESM style).
        for (from, tos) in [("js", &["ts", "tsx"][..]), ("jsx", &["tsx"]), ("mjs", &["mts"]), ("cjs", &["cts"])] {
            if let Some(stem) = base.strip_suffix(&format!(".{from}")) {
                for to in tos {
                    let cand = format!("{stem}.{to}");
                    if self.is_file(&cand) {
                        return Some(cand);
                    }
                }
            }
        }
        for ext in JS_EXTS {
            let cand = format!("{base}.{ext}");
            if self.is_file(&cand) {
                return Some(cand);
            }
        }
        if self.is_dir(&base) {
            for ext in JS_EXTS {
                let cand = join_rel(&base, &format!("index.{ext}"));
                if self.is_file(&cand) {
                    return Some(cand);
                }
            }
        }
        None
    }

    fn ts_paths_for(&self, dir: &str) -> Option<Arc<TsPaths>> {
        if let Some(hit) = self.ts_cache.lock().ok()?.get(dir) {
            return hit.clone();
        }
        let found = ["tsconfig.json", "jsconfig.json"]
            .iter()
            .find_map(|name| {
                let rel = join_rel(dir, name);
                let text = String::from_utf8(self.config(&rel)?).ok()?;
                let json: serde_json::Value = serde_json::from_str(&jsonc_to_json(&text)).ok()?;
                Some(Arc::new(self.read_ts_paths(dir, &json)))
            })
            .or_else(|| if dir.is_empty() { None } else { self.ts_paths_for(parent_rel(dir)) });
        if let Ok(mut cache) = self.ts_cache.lock() {
            cache.insert(dir.to_string(), found.clone());
        }
        found
    }

    fn read_ts_paths(&self, dir: &str, json: &serde_json::Value) -> TsPaths {
        let opts = &json["compilerOptions"];
        let base = opts["baseUrl"].as_str().and_then(|b| norm(&join_rel(dir, b)));
        let anchor = base.clone().unwrap_or_else(|| dir.to_string());
        let mut entries = Vec::new();
        if let Some(map) = opts["paths"].as_object() {
            for (pat, targets) in map {
                let targets: Vec<String> = targets
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| t.as_str())
                    .map(|t| join_rel(&anchor, t))
                    .collect();
                entries.push((pat.clone(), targets));
            }
        }
        // Longest prefix first, as TypeScript does.
        entries.sort_by_key(|(p, _)| std::cmp::Reverse(p.split('*').next().unwrap_or("").len()));
        TsPaths { entries, base }
    }

    fn resolve_js(&self, from_rel: &str, target: &str) -> Option<String> {
        let dir = parent_rel(from_rel);
        if target == "." || target == ".." || target.starts_with("./") || target.starts_with("../") {
            return self.js_file(&join_rel(dir, target));
        }
        if target.starts_with('/') {
            return None;
        }
        let cfg = self.ts_paths_for(dir)?;
        for (pat, targets) in &cfg.entries {
            let star = match pat.split_once('*') {
                Some((pre, post)) => {
                    let Some(mid) = target.strip_prefix(pre).and_then(|r| r.strip_suffix(post)) else { continue };
                    Some(mid)
                }
                None if pat == target => None,
                None => continue,
            };
            for t in targets {
                let path = match star {
                    Some(mid) => t.replacen('*', mid, 1),
                    None => t.clone(),
                };
                if let Some(hit) = self.js_file(&path) {
                    return Some(hit);
                }
            }
        }
        cfg.base.as_ref().and_then(|b| self.js_file(&join_rel(b, target)))
    }

    // -- Rust ----------------------------------------------------------------

    /// (crate `src` folder, module path of the file) for a file under `src/`.
    fn rust_module_of(&self, from_rel: &str) -> Option<(String, Vec<String>)> {
        let mut dir = parent_rel(from_rel).to_string();
        loop {
            if self.config_exists(&join_rel(&dir, "Cargo.toml")) {
                break;
            }
            if dir.is_empty() {
                return None;
            }
            dir = parent_rel(&dir).to_string();
        }
        let src = join_rel(&dir, "src");
        let inner = from_rel.strip_prefix(&format!("{src}/"))?;
        if inner.starts_with("bin/") {
            return None; // each bin is its own crate root
        }
        let stem = inner.strip_suffix(".rs")?;
        let mut parts: Vec<String> = stem.split('/').map(str::to_string).collect();
        match parts.last().map(String::as_str) {
            Some("lib") | Some("main") if parts.len() == 1 => parts.clear(),
            Some("mod") => {
                parts.pop();
            }
            _ => {}
        }
        Some((src, parts))
    }

    fn rust_module_file(&self, src: &str, module: &[String]) -> Option<String> {
        if module.is_empty() {
            return ["lib.rs", "main.rs"].iter().map(|f| join_rel(src, f)).find(|f| self.is_file(f));
        }
        let path = join_rel(src, &module.join("/"));
        [format!("{path}.rs"), format!("{path}/mod.rs")].into_iter().find(|f| self.is_file(f))
    }

    fn resolve_rust(&self, from_rel: &str, target: &str) -> Option<String> {
        let mut segs = target.split("::").filter(|s| !s.is_empty());
        let first = segs.next()?;
        if !matches!(first, "crate" | "self" | "super") {
            return None;
        }
        let (src, here) = self.rust_module_of(from_rel)?;
        let mut module: Vec<String> = match first {
            "crate" => Vec::new(),
            "self" => here.clone(),
            _ => {
                let mut m = here.clone();
                m.pop()?;
                m
            }
        };
        let rest: Vec<&str> = segs.collect();
        let mut i = 0;
        while i < rest.len() && rest[i] == "super" {
            module.pop()?;
            i += 1;
        }
        // Walk into submodules as far as files exist; the rest are items.
        let mut best = self.rust_module_file(&src, &module)?;
        for seg in &rest[i..] {
            module.push(seg.to_string());
            match self.rust_module_file(&src, &module) {
                Some(f) => best = f,
                None => break,
            }
        }
        Some(best)
    }

    // -- Python --------------------------------------------------------------

    fn py_module_file(&self, base: &str, parts: &[&str]) -> Option<String> {
        let path = join_rel(base, &parts.join("/"));
        if parts.is_empty() {
            let init = join_rel(base, "__init__.py");
            return self.is_file(&init).then_some(init);
        }
        [format!("{path}.py"), format!("{path}.pyi"), join_rel(&path, "__init__.py")]
            .into_iter()
            .find(|f| self.is_file(f))
    }

    /// The deepest existing module along `parts`, starting at folder `base`.
    /// Folders without `__init__.py` (namespace packages) are walked through.
    fn py_walk(&self, base: &str, parts: &[&str]) -> Option<String> {
        let mut best = None;
        for n in 1..=parts.len() {
            if let Some(f) = self.py_module_file(base, &parts[..n]) {
                best = Some(f);
            } else if !self.is_dir(&join_rel(base, &parts[..n].join("/"))) {
                break;
            }
        }
        best
    }

    fn resolve_py(&self, from_rel: &str, target: &str) -> Option<String> {
        let dots = target.chars().take_while(|&c| c == '.').count();
        let rest = &target[dots..];
        let parts: Vec<&str> = rest.split('.').filter(|s| !s.is_empty()).collect();
        if dots > 0 {
            let mut dir = parent_rel(from_rel).to_string();
            for _ in 1..dots {
                if dir.is_empty() {
                    return None;
                }
                dir = parent_rel(&dir).to_string();
            }
            if parts.is_empty() {
                return self.py_module_file(&dir, &[]);
            }
            return self.py_walk(&dir, &parts);
        }
        if parts.is_empty() {
            return None;
        }
        ["", "src"].iter().find_map(|base| self.py_walk(base, &parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("aspc-resolve-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (rel, text) in files {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        root
    }

    #[test]
    fn js_relative_index_and_ts_paths() {
        let root = tree(
            "js",
            &[
                ("tsconfig.json", "{\n  // comment\n  \"compilerOptions\": {\n    \"baseUrl\": \".\",\n    \"paths\": { \"@/*\": [\"src/*\"], \"#ui\": [\"src/ui/index.ts\"], },\n  },\n}\n"),
                ("src/features/a.ts", ""),
                ("src/features/b.tsx", ""),
                ("src/ui/index.ts", ""),
                ("src/ui/button.ts", ""),
                ("src/lib/util.js", ""),
            ],
        );
        let r = Resolver::new(&root);
        let res = |t: &str| r.resolve("src/features/a.ts", t, Family::Js);
        assert_eq!(res("./b").as_deref(), Some("src/features/b.tsx"));
        assert_eq!(res("../ui").as_deref(), Some("src/ui/index.ts"));
        assert_eq!(res("../ui/button.js").as_deref(), Some("src/ui/button.ts"));
        assert_eq!(res("@/ui/button").as_deref(), Some("src/ui/button.ts"));
        assert_eq!(res("#ui").as_deref(), Some("src/ui/index.ts"));
        assert_eq!(res("src/lib/util").as_deref(), Some("src/lib/util.js"));
        assert_eq!(res("react"), None);
        assert_eq!(res("../../../outside"), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_wins_over_later_disk_changes() {
        let a = "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"src/a/*\"] } } }";
        let root = tree(
            "snapshot",
            &[("tsconfig.json", a), ("src/a/x.ts", ""), ("src/b/x.ts", ""), ("src/main.ts", "")],
        );
        let mut snap = HashMap::new();
        snap.insert("tsconfig.json".to_string(), Some(a.as_bytes().to_vec()));
        snap.insert("src/tsconfig.json".to_string(), None);
        // The config changes on disk after the snapshot was taken.
        fs::write(root.join("tsconfig.json"), a.replace("src/a/*", "src/b/*")).unwrap();
        fs::write(root.join("src/tsconfig.json"), a.replace("src/a/*", "b/*")).unwrap();
        let r = Resolver::with_snapshot(&root, snap);
        assert_eq!(r.resolve("src/main.ts", "@/x", Family::Js).as_deref(), Some("src/a/x.ts"));
        assert_eq!(Resolver::new(&root).resolve("src/main.ts", "@/x", Family::Js).as_deref(), Some("src/b/x.ts"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rust_crate_self_and_super() {
        let root = tree(
            "rs",
            &[
                ("Cargo.toml", "[package]\nname = \"x\"\n"),
                ("src/lib.rs", ""),
                ("src/ui/mod.rs", ""),
                ("src/ui/button.rs", ""),
                ("src/features/card.rs", ""),
                ("src/features.rs", ""),
            ],
        );
        let r = Resolver::new(&root);
        let res = |from: &str, t: &str| r.resolve(from, t, Family::Rust);
        assert_eq!(res("src/features/card.rs", "crate::ui::button::Button").as_deref(), Some("src/ui/button.rs"));
        assert_eq!(res("src/features/card.rs", "crate::ui::Theme").as_deref(), Some("src/ui/mod.rs"));
        assert_eq!(res("src/features/card.rs", "super::super::ui").as_deref(), Some("src/ui/mod.rs"));
        assert_eq!(res("src/features/card.rs", "super::helpers").as_deref(), Some("src/features.rs"));
        assert_eq!(res("src/features/card.rs", "crate::Config").as_deref(), Some("src/lib.rs"));
        assert_eq!(res("src/features/card.rs", "std::fs"), None);
        // A Cargo.toml the snapshot saw but couldn't read still marks the crate.
        let mut snap = HashMap::new();
        snap.insert("Cargo.toml".to_string(), Some(Vec::new()));
        snap.insert("src/Cargo.toml".to_string(), None);
        snap.insert("src/features/Cargo.toml".to_string(), None);
        let r = Resolver::with_snapshot(&root, snap);
        assert_eq!(r.resolve("src/features/card.rs", "crate::ui::Theme", Family::Rust).as_deref(), Some("src/ui/mod.rs"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn python_relative_and_absolute() {
        let root = tree(
            "py",
            &[
                ("src/app/__init__.py", ""),
                ("src/app/ui/__init__.py", ""),
                ("src/app/ui/button.py", ""),
                ("src/app/features/card.py", ""),
                ("tools/gen.py", ""),
            ],
        );
        let r = Resolver::new(&root);
        let res = |t: &str| r.resolve("src/app/features/card.py", t, Family::Python);
        assert_eq!(res("..ui.button").as_deref(), Some("src/app/ui/button.py"));
        assert_eq!(res("..ui").as_deref(), Some("src/app/ui/__init__.py"));
        assert_eq!(res("app.ui.button").as_deref(), Some("src/app/ui/button.py"));
        assert_eq!(res("tools.gen").as_deref(), Some("tools/gen.py"));
        assert_eq!(res("os.path"), None);
        let _ = fs::remove_dir_all(&root);
    }
}

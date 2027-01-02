//! TypeScript import shortcuts such as `@/components/Button`, read from the
//! `paths` and `baseUrl` options of `tsconfig.json` or `jsconfig.json`.
//!
//! The nearest config above the importing file applies, as in the compiler.
//! `extends` and `references` are followed inside the repository; configs from
//! npm packages and bundler-only aliases are not.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// How many `extends` links are followed from one config.
const MAX_EXTENDS: usize = 8;

/// The options of one config, with every path relative to the repository root.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Options {
    base_url: Option<String>,
    /// Pattern and its targets, in order.
    paths: Vec<(String, Vec<String>)>,
    /// Directory of the config that declares `paths`.
    paths_dir: String,
}

pub(crate) struct Configs {
    /// Directory to the options that apply to files in it.
    by_directory: BTreeMap<String, Vec<Options>>,
}

impl Configs {
    /// `files` yields a path and its content for every retained JSON file.
    pub(crate) fn new<'a>(files: impl Iterator<Item = (&'a str, &'a [u8])>) -> Self {
        let json: BTreeMap<&str, &[u8]> =
            files.filter(|(path, _)| path.ends_with(".json")).collect();
        let mut by_directory = BTreeMap::new();
        // `tsconfig.json` comes after `jsconfig.json` and replaces it.
        for name in ["jsconfig.json", "tsconfig.json"] {
            for path in json.keys().filter(|path| file_name(path) == name) {
                let mut options = vec![load(path, &json, MAX_EXTENDS)];
                for reference in references(path, &json) {
                    options.push(load(&reference, &json, MAX_EXTENDS));
                }
                by_directory.insert(directory(path).to_string(), options);
            }
        }
        Self { by_directory }
    }

    /// Paths, without an added extension, that `target` may name when imported
    /// from `source`, in the order the compiler tries them.
    pub(crate) fn candidates(&self, source: &str, target: &str) -> Vec<String> {
        let mut current = directory(source);
        let options = loop {
            if let Some(options) = self.by_directory.get(current) {
                break options;
            }
            if current.is_empty() {
                return Vec::new();
            }
            current = directory(current);
        };
        options
            .iter()
            .flat_map(|options| options.candidates(target))
            .collect()
    }
}

impl Options {
    fn candidates(&self, target: &str) -> Vec<String> {
        let base = self.base_url.as_deref();
        let paths_base = base.unwrap_or(&self.paths_dir);
        let best = self
            .paths
            .iter()
            .filter_map(|(pattern, targets)| {
                let (prefix, rest) = match_pattern(pattern, target)?;
                // An exact pattern wins, then the longest prefix.
                Some(((!pattern.contains('*'), prefix), rest, targets))
            })
            .max_by_key(|(rank, _, _)| *rank);
        let mut candidates = Vec::new();
        if let Some((_, rest, targets)) = best {
            candidates.extend(
                targets
                    .iter()
                    .filter_map(|to| join(paths_base, &to.replacen('*', rest, 1))),
            );
        }
        candidates.extend(base.and_then(|base| join(base, target)));
        candidates
    }
}

/// The length of the matched prefix and the text that `*` stands for.
fn match_pattern<'a>(pattern: &str, target: &'a str) -> Option<(usize, &'a str)> {
    match pattern.split_once('*') {
        None => (pattern == target).then_some((pattern.len(), "")),
        Some((prefix, suffix)) => target
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .map(|rest| (prefix.len(), rest)),
    }
}

fn load(path: &str, json: &BTreeMap<&str, &[u8]>, extends_left: usize) -> Options {
    let mut options = Options::default();
    let Some(config) = json.get(path).and_then(|content| parse(content)) else {
        return options;
    };
    let here = directory(path);
    if extends_left > 0 {
        // Later entries override earlier ones.
        for parent in strings(config.get("extends")) {
            let Some(parent) = config_path(here, parent, json) else {
                continue;
            };
            let parent = load(&parent, json, extends_left - 1);
            if parent.base_url.is_some() {
                options.base_url = parent.base_url;
            }
            if !parent.paths.is_empty() {
                options.paths = parent.paths;
                options.paths_dir = parent.paths_dir;
            }
        }
    }
    let Some(compiler) = config.get("compilerOptions") else {
        return options;
    };
    if let Some(base) = compiler.get("baseUrl").and_then(Value::as_str) {
        options.base_url = join(here, base);
    }
    if let Some(paths) = compiler.get("paths").and_then(Value::as_object) {
        options.paths = paths
            .iter()
            .map(|(pattern, targets)| {
                let targets = strings(Some(targets)).map(str::to_string).collect();
                (pattern.clone(), targets)
            })
            .collect();
        options.paths_dir = here.to_string();
    }
    options
}

fn references(path: &str, json: &BTreeMap<&str, &[u8]>) -> BTreeSet<String> {
    let Some(config) = json.get(path).and_then(|content| parse(content)) else {
        return BTreeSet::new();
    };
    config
        .get("references")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|reference| reference.get("path")?.as_str())
        .filter_map(|target| {
            let joined = join(directory(path), target)?;
            [joined.clone(), format!("{joined}/tsconfig.json")]
                .into_iter()
                .find(|candidate| json.contains_key(candidate.as_str()))
        })
        // A reference to another directory is a project of its own.
        .filter(|found| directory(found) == directory(path) && found != path)
        .collect()
}

fn config_path(here: &str, target: &str, json: &BTreeMap<&str, &[u8]>) -> Option<String> {
    if !target.starts_with('.') {
        return None;
    }
    let joined = join(here, target)?;
    [joined.clone(), format!("{joined}.json")]
        .into_iter()
        .find(|candidate| json.contains_key(candidate.as_str()))
}

/// A string, or every string in an array.
fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    let (one, many) = match value {
        Some(Value::String(text)) => (Some(text.as_str()), None),
        Some(Value::Array(items)) => (None, Some(items)),
        _ => (None, None),
    };
    one.into_iter()
        .chain(many.into_iter().flatten().filter_map(Value::as_str))
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

/// Join a relative path onto a directory. `None` when it is absolute or leaves
/// the repository.
fn join(base: &str, target: &str) -> Option<String> {
    if target.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

/// Parse JSON that may hold comments and trailing commas, as tsconfig files do.
fn parse(content: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(content).ok()?;
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text)
        .ok()
        .or_else(|| serde_json::from_str(&plain_json(text)).ok())
}

fn plain_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(character) = chars.next() {
        if in_string {
            out.push(character);
            match character {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (character, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|next| *next != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            ('}' | ']', _) => {
                let kept = out.trim_end().len();
                if out[..kept].ends_with(',') {
                    out.truncate(kept - 1);
                }
                out.push(character);
            }
            _ => {
                in_string = character == '"';
                out.push(character);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configs(files: &[(&str, &str)]) -> Configs {
        Configs::new(files.iter().map(|(path, text)| (*path, text.as_bytes())))
    }

    #[test]
    fn nearest_config_maps_aliases_and_reads_comments() {
        let configs = configs(&[
            (
                "web/tsconfig.json",
                "{ // \"not\" a setting\n \"compilerOptions\": { /* a */ \"paths\": {\"@/*\": [\"./src/*\",],}, },\n}",
            ),
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"paths":{"@/*":["other/*"]}}}"#,
            ),
        ]);
        assert_eq!(configs.candidates("web/src/a.ts", "@/b/c"), ["web/src/b/c"]);
        assert_eq!(configs.candidates("tools/a.ts", "@/b"), ["other/b"]);
        assert!(configs.candidates("web/src/a.ts", "react").is_empty());
    }

    #[test]
    fn base_url_exact_and_longest_patterns_follow_the_compiler() {
        let configs = configs(&[(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":"src","paths":{
                "*":["any/*"],"lib/*":["x/*","y/*"],"lib/one":["exact"]}}}"#,
        )]);
        assert_eq!(
            configs.candidates("src/a.ts", "lib/two"),
            ["src/x/two", "src/y/two", "src/lib/two"]
        );
        assert_eq!(
            configs.candidates("src/a.ts", "lib/one"),
            ["src/exact", "src/lib/one"]
        );
    }

    #[test]
    fn follows_extends_and_sibling_references_but_not_cycles_or_escapes() {
        let configs = configs(&[
            (
                "base.json",
                r#"{"extends":"./base","compilerOptions":{"paths":{"~/*":["shared/*"]}}}"#,
            ),
            (
                "app/tsconfig.json",
                r#"{"extends":["pkg/config","../base.json"]}"#,
            ),
            (
                "vite/tsconfig.json",
                r#"{"files":[],"references":[{"path":"./tsconfig.app.json"}]}"#,
            ),
            (
                "vite/tsconfig.app.json",
                r#"{"compilerOptions":{"paths":{"@/*":["./src/*"]}}}"#,
            ),
            (
                "bad/tsconfig.json",
                r#"{"compilerOptions":{"paths":{"@/*":["../../*"],"$/*":["/etc/*"]}}}"#,
            ),
        ]);
        assert_eq!(configs.candidates("app/a.ts", "~/b"), ["shared/b"]);
        assert_eq!(configs.candidates("vite/src/a.ts", "@/b"), ["vite/src/b"]);
        assert!(configs.candidates("bad/a.ts", "@/b").is_empty());
        assert!(configs.candidates("bad/a.ts", "$/b").is_empty());
    }
}

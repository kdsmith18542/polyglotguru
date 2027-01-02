//! HTTP requests and Tauri command calls in TypeScript and JavaScript.
//!
//! Projects rarely call `fetch` directly for every request. A helper such as
//! `apiFetch(path)` is followed when its body shows that it passes its first
//! parameter on to `fetch`, to `invoke` or to another such helper.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use crate::code::{Code, Syntax};
use crate::{object_string_property, SourceFile};

/// How many helpers deep a call is followed.
const MAX_HELPER_DEPTH: usize = 4;
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
const CLIENTS: [&str; 5] = ["axios", "api", "client", "http", "request"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Channel {
    Http,
    Tauri,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct JsCall {
    pub(crate) channel: Channel,
    pub(crate) callee: String,
    /// `None` for a Tauri call, and when the method is not written as a string.
    pub(crate) method: Option<String>,
    /// A path, with `{param}` for interpolated parts, or a command name.
    pub(crate) target: String,
    pub(crate) offset: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Helper {
    channel: Channel,
    /// The method used when a call does not name one.
    method: Option<String>,
    /// Whether the helper works out the method from its other arguments.
    computes_method: bool,
    /// What the helper puts before the path it is given, such as `/api`.
    prefix: String,
}

struct Function<'c> {
    name: &'c str,
    /// Called as `this.name(...)`, and only inside its own file.
    is_member: bool,
    parameter: &'c str,
    body: Range<usize>,
}

struct Module<'s, 'a> {
    path: &'s str,
    code: &'s Code<'a>,
    /// Local name to the name it was exported under.
    imports: BTreeMap<String, String>,
    /// Constants holding a path or an address, such as `API_BASE`.
    bases: BTreeMap<String, String>,
    uses_tauri: bool,
}

/// Helper by file (`None` for one that other files can import) and name.
type Helpers = BTreeMap<(Option<String>, String), Helper>;

static CALL: LazyLock<Regex> = LazyLock::new(|| {
    // Type arguments may be nested once, as in `get<Page<User>>(`.
    Regex::new(r"([A-Za-z_$][\w$]*(?:\??\.[A-Za-z_$][\w$]*)*)\s*(?:<[^()<>&=]*(?:<[^()<>&=]*>[^()<>&=]*)*>\s*)?\(")
        .expect("regex")
});
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bfunction\s+([A-Za-z_$][\w$]*)\s*(?:<[^()]*>\s*)?\(").expect("regex")
});
static ARROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:const|let)\s+([A-Za-z_$][\w$]*)\s*=\s*(?:async\s*)?(?:<[^()]*>\s*)?\(")
        .expect("regex")
});
static MEMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*(?:(?:public|private|protected|static|override|async)\s+)*([A-Za-z_$][\w$]*)\s*(?:<[^()]*>\s*)?\(")
        .expect("regex")
});
static PARAMETER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z_$][\w$]*)\s*[?:,)=]").expect("regex"));
static IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bimport\s+([^;'()]*?)\s*\bfrom\b").expect("regex"));
static CONSTANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bconst\s+([A-Za-z_$][\w$]*)\s*(?::\s*string\s*)?=\s*([^;\n]*(?:\n\s*(?:\?\?|\|\||[?:])[^;\n]*)*)")
        .expect("regex")
});
static METHOD_KEY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmethod\b").expect("regex"));

fn is_script(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".ts", ".tsx", ".js", ".jsx"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Every recognized call, by file path.
pub(crate) fn extract_calls(sources: &[SourceFile<'_>]) -> BTreeMap<String, Vec<JsCall>> {
    let codes: Vec<(&str, Code<'_>)> = sources
        .iter()
        .filter(|source| is_script(source.path))
        .filter_map(|source| {
            let text = std::str::from_utf8(source.content).ok()?;
            Some((source.path, Code::new(text, Syntax::JavaScript)))
        })
        .collect();
    let mut modules: Vec<Module<'_, '_>> = codes
        .iter()
        .map(|(path, code)| Module {
            path,
            code,
            imports: imports(code),
            bases: bases(code),
            uses_tauri: code.text.contains("@tauri-apps/") || code.text.contains("__TAURI"),
        })
        .collect();
    import_bases(&mut modules);
    let helpers = find_helpers(&modules);
    modules
        .iter()
        .map(|module| (module.path.to_string(), module_calls(module, &helpers)))
        .filter(|(_, calls)| !calls.is_empty())
        .collect()
}

fn imports(code: &Code<'_>) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for captures in IMPORT.captures_iter(&code.masked) {
        for item in captures[1].split(['{', '}', ',']) {
            let words: Vec<&str> = item.split_whitespace().filter(|w| *w != "type").collect();
            match words.as_slice() {
                [name] => names.insert((*name).to_string(), (*name).to_string()),
                [name, "as", local] => names.insert((*local).to_string(), (*name).to_string()),
                _ => None,
            };
        }
    }
    names
}

/// Constants whose value is a path or an address, also behind a fallback as in
/// `process.env.API ?? '/api'`.
fn bases(code: &Code<'_>) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for captures in CONSTANT.captures_iter(&code.masked) {
        let Some(value) = captures.get(2) else {
            continue;
        };
        // A call or function is not a plain address.
        if value.as_str().contains(['(', '{', '[']) {
            continue;
        }
        let Some(quote) = value.as_str().find(['\'', '"', '`']) else {
            continue;
        };
        if let Some((text, _)) = code.string_at(value.start() + quote) {
            if text.starts_with('/') || text.contains("://") {
                found.insert(captures[1].to_string(), address_path(text).to_string());
            }
        }
    }
    found
}

/// Give each module the address constants it imports. A name that two files
/// define differently is left out.
fn import_bases(modules: &mut [Module<'_, '_>]) {
    let mut shared: BTreeMap<String, Option<String>> = BTreeMap::new();
    for module in modules.iter() {
        for (name, value) in &module.bases {
            shared
                .entry(name.clone())
                .and_modify(|known| {
                    if known.as_ref() != Some(value) {
                        *known = None;
                    }
                })
                .or_insert_with(|| Some(value.clone()));
        }
    }
    for module in modules {
        for (local, name) in &module.imports {
            if let Some(Some(value)) = shared.get(name) {
                module
                    .bases
                    .entry(local.clone())
                    .or_insert_with(|| value.clone());
            }
        }
    }
}

/// The path of an address, without a trailing slash.
fn address_path(address: &str) -> &str {
    let path = match address.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |start| &rest[start..]),
        None => address,
    };
    path.trim_end_matches('/')
}

fn functions<'c>(code: &'c Code<'_>) -> Vec<Function<'c>> {
    let mut found = Vec::new();
    for (pattern, arrow, is_member) in [
        (&*FUNCTION, false, false),
        (&*ARROW, true, false),
        (&*MEMBER, false, true),
    ] {
        for captures in pattern.captures_iter(&code.masked) {
            let (Some(whole), Some(name)) = (captures.get(0), captures.get(1)) else {
                continue;
            };
            if matches!(
                name.as_str(),
                "if" | "for" | "while" | "switch" | "catch" | "function" | "return" | "await"
            ) {
                continue;
            }
            let Some(parameter) = PARAMETER
                .captures(&code.masked[whole.end()..])
                .and_then(|captures| captures.get(1))
            else {
                continue;
            };
            let Some(body) = code
                .matching(whole.end() - 1)
                .and_then(|close| body(code, close + 1, arrow))
            else {
                continue;
            };
            found.push(Function {
                name: name.as_str(),
                is_member,
                parameter: parameter.as_str(),
                body,
            });
        }
    }
    found
}

/// The body that follows a parameter list, past any return type.
fn body(code: &Code<'_>, after: usize, arrow: bool) -> Option<Range<usize>> {
    let rest = code.masked.get(after..)?;
    if arrow {
        let start = after + rest.find("=>")? + 2;
        // Only a type may stand between the parameters and the arrow.
        if code.masked[after..start].contains([';', '(']) {
            return None;
        }
        let first = start + code.masked[start..].find(|c: char| !c.is_whitespace())?;
        if code.masked.as_bytes()[first] == b'{' {
            return Some(first..code.matching(first)?);
        }
        let end = code.masked[first..]
            .find(';')
            .map_or(code.masked.len(), |end| first + end);
        return Some(first..end);
    }
    if !rest.trim_start().starts_with([':', '{']) {
        return None;
    }
    let mut from = after;
    loop {
        let open = from + code.masked[from..].find('{')?;
        if code.masked[from..open].contains([';', '=']) {
            return None;
        }
        let close = code.matching(open)?;
        let next = code.masked[close + 1..].trim_start();
        // `Promise<{ ... }> {` and `{ ... }[] {` are still the return type.
        if next.starts_with(['>', '[', '|', '&']) {
            from = close + 1;
        } else {
            return Some(open..close);
        }
    }
}

fn find_helpers(modules: &[Module<'_, '_>]) -> Helpers {
    let functions: Vec<Vec<Function<'_>>> = modules
        .iter()
        .map(|module| functions(module.code))
        .collect();
    let mut helpers = Helpers::new();
    for _ in 0..MAX_HELPER_DEPTH {
        let mut added = Helpers::new();
        for (module, functions) in modules.iter().zip(&functions) {
            for function in functions {
                let local = member_name(function);
                let own = (Some(module.path.to_string()), local.clone());
                if helpers.contains_key(&own) {
                    continue;
                }
                let Some(helper) = as_helper(module, function, &helpers) else {
                    continue;
                };
                if !function.is_member {
                    added.insert((None, local), helper.clone());
                }
                added.insert(own, helper);
            }
        }
        if added.is_empty() {
            break;
        }
        for (key, helper) in added {
            helpers.entry(key).or_insert(helper);
        }
    }
    helpers
}

fn member_name(function: &Function<'_>) -> String {
    if function.is_member {
        format!("this.{}", function.name)
    } else {
        function.name.to_string()
    }
}

fn visible<'h>(module: &Module<'_, '_>, callee: &str, helpers: &'h Helpers) -> Option<&'h Helper> {
    helpers
        .get(&(Some(module.path.to_string()), callee.to_string()))
        .or_else(|| helpers.get(&(None, module.imports.get(callee)?.clone())))
}

/// Whether a function hands its first parameter to a request or a command.
fn as_helper(
    module: &Module<'_, '_>,
    function: &Function<'_>,
    helpers: &Helpers,
) -> Option<Helper> {
    let code = module.code;
    let text = code.text.get(function.body.clone())?;
    let masked = code.masked.get(function.body.clone())?;
    // `${base}${path}`, whether inside the call or in a variable before it.
    let prefix = template_prefix(text, function.parameter)
        .and_then(|raw| request_path(raw, &module.bases).or_else(|| bare_base(raw, &module.bases)));
    let mut found: Option<Helper> = None;
    for captures in CALL.captures_iter(masked) {
        let (Some(whole), Some(callee)) = (captures.get(0), captures.get(1)) else {
            continue;
        };
        let callee = callee.as_str();
        let inner = if is_fetch(callee) {
            Helper {
                channel: Channel::Http,
                method: None,
                computes_method: false,
                prefix: String::new(),
            }
        } else if module.uses_tauri && is_invoke(callee) {
            Helper {
                channel: Channel::Tauri,
                method: None,
                computes_method: false,
                prefix: String::new(),
            }
        } else if let Some(helper) = visible(module, callee, helpers) {
            helper.clone()
        } else {
            continue;
        };
        let passes_parameter = PARAMETER
            .captures(&masked[whole.end()..])
            .is_some_and(|found| &found[1] == function.parameter);
        if passes_parameter {
            found = Some(inner);
            break;
        }
        if let (Channel::Http, Some(prefix)) = (inner.channel, &prefix) {
            found.get_or_insert(Helper {
                prefix: format!("{}{prefix}", inner.prefix),
                ..inner
            });
        }
    }
    let mut helper = found?;
    if helper.channel == Channel::Http {
        if let Some(method) = object_string_property(text, "method") {
            helper.method = Some(method.to_ascii_uppercase());
        } else if METHOD_KEY.is_match(masked) {
            helper.computes_method = true;
        }
    }
    Some(helper)
}

/// The start of a template that ends with `${parameter}`.
fn template_prefix<'t>(text: &'t str, parameter: &str) -> Option<&'t str> {
    let end = text.find(&format!("${{{parameter}}}`"))?;
    let start = text[..end].rfind('`')? + 1;
    Some(&text[start..end])
}

/// The path held by a base such as `${API_BASE}`, or nothing when it is only
/// known at run time.
fn bare_base(raw: &str, bases: &BTreeMap<String, String>) -> Option<String> {
    if raw.is_empty() {
        return Some(String::new());
    }
    let inner = raw.strip_prefix("${")?;
    let end = interpolation_end(inner)?;
    (end + 1 == inner.len()).then(|| bases.get(inner[..end].trim()).cloned().unwrap_or_default())
}

fn last_segment(callee: &str) -> &str {
    callee.rsplit('.').next().unwrap_or(callee)
}

fn is_fetch(callee: &str) -> bool {
    last_segment(callee) == "fetch"
}

fn is_invoke(callee: &str) -> bool {
    last_segment(callee) == "invoke"
}

/// `axios.get`, `this.api.post` and the like: the client and HTTP method.
fn client_method(callee: &str) -> Option<(&'static str, String)> {
    let (object, method) = callee.rsplit_once('.')?;
    let object = object.trim_end_matches('?');
    let client = CLIENTS.iter().find(|client| object.ends_with(**client))?;
    METHODS
        .contains(&method)
        .then(|| (*client, method.to_ascii_uppercase()))
}

fn module_calls(module: &Module<'_, '_>, helpers: &Helpers) -> Vec<JsCall> {
    let code = module.code;
    let mut calls = Vec::new();
    let mut from = 0usize;
    while let Some(captures) = CALL.captures_at(&code.masked, from) {
        let (Some(whole), Some(callee)) = (captures.get(0), captures.get(1)) else {
            break;
        };
        // Arguments are searched too, for calls nested in this one.
        from = whole.end();
        let callee = callee.as_str();
        let fixed = client_method(callee);
        let (channel, default, prefix) = if let Some((_, method)) = &fixed {
            (Channel::Http, Some(method.clone()), "")
        } else if is_fetch(callee) {
            (Channel::Http, Some("GET".to_string()), "")
        } else if module.uses_tauri && is_invoke(callee) {
            (Channel::Tauri, None, "")
        } else if let Some(helper) = visible(module, callee, helpers) {
            let method = helper
                .method
                .clone()
                .or_else(|| (!helper.computes_method).then(|| "GET".to_string()));
            (helper.channel, method, helper.prefix.as_str())
        } else {
            continue;
        };
        let close = code
            .matching(whole.end() - 1)
            .unwrap_or_else(|| line_end(code.text, whole.end()));
        let first_end = code.argument_end(whole.end(), close);
        let first = code.masked.get(whole.end()..first_end).unwrap_or("");
        let literal = match first.find(['\'', '"', '`']) {
            Some(quote) => Some(whole.end() + quote),
            None => variable_literal(code, first.trim(), whole.start()),
        };
        let Some((raw, _)) = literal.and_then(|start| code.string_at(start)) else {
            continue;
        };
        let (target, method) = match channel {
            Channel::Tauri => {
                let is_name =
                    !raw.is_empty() && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !is_name || literal != Some(whole.end() + leading_space(first)) {
                    continue;
                }
                (raw.to_string(), None)
            }
            Channel::Http => {
                let Some(target) = request_path(raw, &module.bases) else {
                    continue;
                };
                let target = format!("{prefix}{target}");
                let options = code.text.get(first_end..close).unwrap_or("");
                let method = if fixed.is_some() {
                    default
                } else if let Some(method) = object_string_property(options, "method") {
                    Some(method.to_ascii_uppercase())
                } else if METHOD_KEY.is_match(code.masked.get(first_end..close).unwrap_or("")) {
                    // Set from a variable, so it is not known.
                    None
                } else {
                    default.or_else(|| method_argument(code, first_end, close))
                };
                (target, method)
            }
        };
        calls.push(JsCall {
            channel,
            callee: fixed.map_or(callee, |(client, _)| client).to_string(),
            method,
            target,
            offset: whole.start(),
        });
    }
    calls
}

/// The string a variable holds at `offset`, when it is declared with one and
/// only a query is added to it, as in `let path = '/users'; path += '?page=2'`.
fn variable_literal(code: &Code<'_>, name: &str, offset: usize) -> Option<usize> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    if name.is_empty() || !name.chars().all(is_word) {
        return None;
    }
    let before = &code.masked[..offset];
    let (declared, _) = before
        .rmatch_indices(name)
        .filter(|(start, _)| {
            let after = before[start + name.len()..].chars().next();
            !after.is_some_and(is_word)
        })
        .find(|(start, _)| {
            let head = before[..*start].trim_end();
            head.len() < *start
                && ["let", "const", "var"]
                    .iter()
                    .any(|word| head.ends_with(word))
        })?;
    let rest = &before[declared + name.len()..];
    // The declaration is out of scope once its block has closed.
    let mut depth = 0i32;
    for byte in rest.bytes() {
        match byte {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
    }
    let equals = rest.find('=')?;
    if !matches!(rest[..equals].trim(), "" | ": string") {
        return None;
    }
    let value = declared + name.len() + equals + 1;
    let start = value + leading_space(&code.masked[value..]);
    let (_, end) = code.string_at(start)?;
    for (found, _) in code.masked[end..offset].match_indices(name) {
        let after = code.masked[end + found + name.len()..].trim_start();
        let at = code.masked.len() - after.len();
        if after.starts_with("+=") {
            let added = code.string_at(at + 2).map(|(text, _)| text);
            if !added.is_some_and(|text| text.starts_with(['?', '&'])) {
                return None;
            }
        } else if after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=>") {
            return None;
        }
    }
    Some(start)
}

/// A method given as the second argument, as in `request('/users', 'POST')`.
fn method_argument(code: &Code<'_>, first_end: usize, close: usize) -> Option<String> {
    if first_end >= close {
        return None;
    }
    let (value, _) = code.string_at(first_end + 1)?;
    METHODS
        .contains(&value.to_ascii_lowercase().as_str())
        .then(|| value.to_ascii_uppercase())
}

fn leading_space(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

fn line_end(text: &str, from: usize) -> usize {
    text[from..].find('\n').map_or(text.len(), |end| from + end)
}

/// The path of a URL literal: interpolated parts become `{param}`, and a base
/// address held in a variable and the query string are dropped.
fn request_path(raw: &str, bases: &BTreeMap<String, String>) -> Option<String> {
    let mut target = String::new();
    let mut rest = raw;
    while let Some(open) = rest.find("${") {
        target.push_str(&rest[..open]);
        let inner = &rest[open + 2..];
        let end = interpolation_end(inner)?;
        // `/users${query ? `?${query}` : ''}` adds a query, not a path.
        let is_query = ["`?", "'?", "\"?"]
            .iter()
            .any(|start| inner[..end].contains(start));
        match bases.get(inner[..end].trim()) {
            Some(base) if target.is_empty() => target.push_str(base),
            _ if is_query => target.push('?'),
            _ => target.push_str("{param}"),
        }
        rest = &inner[end + 1..];
    }
    target.push_str(rest);
    target.truncate(target.find(['?', '#']).unwrap_or(target.len()));
    if let Some(path) = target.strip_prefix("{param}") {
        target = path.to_string();
    }
    (target.starts_with('/') || target.starts_with("http://") || target.starts_with("https://"))
        .then_some(target)
}

/// The brace closing an interpolation, given the text after its `${`.
fn interpolation_end(text: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn targets(calls: &[JsCall]) -> BTreeSet<(Option<&str>, &str)> {
        calls
            .iter()
            .map(|call| (call.method.as_deref(), call.target.as_str()))
            .collect()
    }

    fn calls(files: &[(&str, &str)]) -> BTreeMap<String, Vec<JsCall>> {
        let sources: Vec<SourceFile<'_>> = files
            .iter()
            .map(|(path, text)| SourceFile {
                path,
                content: text.as_bytes(),
            })
            .collect();
        extract_calls(&sources)
    }

    #[test]
    fn reads_base_addresses_queries_and_calls_over_several_lines() {
        let found = calls(&[(
            "a.ts",
            "fetch(\n  `${API}/v1/chains/${encodeURIComponent(id)}/x?limit=${n}`\n);\n\
             fetch(`${cfg.url}/items${q ? `?${q}` : ''}`, { method: 'put' });\n\
             fetch(`/up`, { method });\n\
             // fetch('/commented')\n\
             fetch(`${a}${b}`);\n\
             this.api.get<Page<User>>('/users');\n\
             cache.get('/not-a-request');\n",
        )]);
        assert_eq!(
            targets(&found["a.ts"]),
            BTreeSet::from([
                (Some("GET"), "/v1/chains/{param}/x"),
                (Some("PUT"), "/items"),
                (None, "/up"),
                (Some("GET"), "/users"),
            ])
        );
    }

    #[test]
    fn follows_helpers_across_files_but_not_lookalikes() {
        let lib = "export async function send(path: string, init: RequestInit = {}): Promise<{ ok: boolean }> {\n\
                     return await fetch(`${base}${path}`, init);\n}\n\
                   export const getJson = async <T>(path: string): Promise<T> => (await send(path)).json();\n\
                   export function remove(path: string) { return send(path, { method: 'DELETE' }); }\n\
                   export function log(path: string) { fetch('/log'); console.log(path); }\n";
        let found = calls(&[
            ("lib.ts", lib),
            (
                "use.ts",
                "import { getJson, remove as del, send, log } from './lib';\n\
                 getJson<User[]>('/users'); del(`/users/${id}`);\n\
                 send('/users', { method: 'POST' }); log('/nothing');\n",
            ),
            ("other.ts", "getJson('/not-imported');\n"),
        ]);
        assert_eq!(
            targets(&found["use.ts"]),
            BTreeSet::from([
                (Some("GET"), "/users"),
                (Some("POST"), "/users"),
                (Some("DELETE"), "/users/{param}"),
            ])
        );
        assert!(!found.contains_key("other.ts"));
        assert_eq!(
            targets(&found["lib.ts"]),
            BTreeSet::from([(Some("GET"), "/log")])
        );
    }

    #[test]
    fn applies_base_paths_from_constants_and_helpers() {
        let found = calls(&[
            (
                "api.ts",
                "export const BASE = process.env.API ?? 'http://localhost:80/api/';\n\
                 export const get = (path: string) => fetch(`${BASE}${path}`);\n\
                 const send = (path: string, method: string) => fetch(path, { method });\n\
                 send('/d', 'POST'); send('/e', verb);\n\
                 const v1 = (path: string) => get(`/v1${path}`);\nv1('/a');\n",
            ),
            (
                "use.ts",
                "import { BASE, get } from './api';\nfetch(`${BASE}/b`); get('/c');\n",
            ),
        ]);
        assert_eq!(
            targets(&found["api.ts"]),
            BTreeSet::from([
                (Some("GET"), "/api/v1/a"),
                // The helpers' own calls, whose paths are not complete.
                (Some("GET"), "/api{param}"),
                (Some("GET"), "/api/v1{param}"),
                (Some("POST"), "/d"),
                (None, "/e"),
            ])
        );
        assert_eq!(
            targets(&found["use.ts"]),
            BTreeSet::from([(Some("GET"), "/api/b"), (Some("GET"), "/api/c")])
        );
    }

    #[test]
    fn reads_a_path_held_in_a_variable_unless_it_may_have_changed() {
        let found = calls(&[(
            "a.ts",
            "function a() { let path = '/a'; if (q) { path += '?q=' + q; } fetch(path); }\n\
             function b() { let path = '/b'; path += '/more'; fetch(path); }\n\
             function c() { let path: string = '/c'; path = other; fetch(path); }\n\
             function d(path) { fetch(path); }\n\
             function e() { const url = `${base}/e/${id}`; return fetch(url, { method: 'POST' }); }\n",
        )]);
        assert_eq!(
            targets(&found["a.ts"]),
            BTreeSet::from([(Some("GET"), "/a"), (Some("POST"), "/e/{param}")])
        );
    }

    #[test]
    fn follows_class_members_and_tauri_helpers() {
        let found = calls(&[
            (
                "sdk.ts",
                "class Client {\n  private async request(path: string, o = {}): Promise<any> {\n\
                     const url = `${this.base}${path}`;\n    return fetch(url, o);\n  }\n\
                   health() {\n    return this.request('/health');\n  }\n}\n",
            ),
            (
                "ui.ts",
                "async function call<T>(command: string): Promise<T> {\n\
                   const { invoke } = await import('@tauri-apps/api/core');\n  return invoke<T>(command);\n}\n\
                 call<Result>('check_update'); invoke('plugin:os|name');\n",
            ),
            ("plain.ts", "emitter.invoke('not_tauri');\n"),
        ]);
        assert_eq!(
            targets(&found["sdk.ts"]),
            BTreeSet::from([(Some("GET"), "/health")])
        );
        assert_eq!(found["ui.ts"].len(), 1);
        assert_eq!(found["ui.ts"][0].channel, Channel::Tauri);
        assert_eq!(found["ui.ts"][0].target, "check_update");
        assert!(!found.contains_key("plain.ts"));
    }
}

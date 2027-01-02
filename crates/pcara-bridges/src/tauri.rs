//! Tauri commands: Rust functions that a desktop app's web page calls by name.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use pcara_semantic::{BridgeKind, BridgeState, Confidence};
use regex::Regex;

use crate::code::{Code, Syntax};
use crate::js_calls::{Channel, JsCall};
use crate::{
    build_bridge, call_record, endpoint_record, line_range, symbol_for_line, EndpointRecord,
    ExtractedBridge, SourceFile, SymbolLocation,
};

static COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"#\[\s*(?:tauri::)?command\s*(?:\([^\]]*\))?\s*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_]\w*)",
    )
    .expect("regex")
});
static HANDLERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bgenerate_handler!\s*[\[({]").expect("regex"));

/// Link `invoke('name')` to the command of that name. The link is confirmed
/// when the name is registered with `generate_handler!` and is the only
/// command so called.
pub(crate) fn extract_tauri_bridges(
    sources: &[SourceFile<'_>],
    symbols: &[SymbolLocation<'_>],
    calls: &BTreeMap<String, Vec<JsCall>>,
) -> Vec<ExtractedBridge> {
    let has_calls = |path: &str| {
        calls
            .get(path)
            .is_some_and(|calls| calls.iter().any(|call| call.channel == Channel::Tauri))
    };
    if !sources.iter().any(|source| has_calls(source.path)) {
        return Vec::new();
    }
    let mut commands: BTreeMap<String, Vec<EndpointRecord>> = BTreeMap::new();
    let mut registered = BTreeSet::new();
    for source in sources.iter().filter(|source| source.path.ends_with(".rs")) {
        let Ok(text) = std::str::from_utf8(source.content) else {
            continue;
        };
        if !text.contains("tauri") {
            continue;
        }
        let code = Code::new(text, Syntax::Rust);
        for found in HANDLERS.find_iter(&code.masked) {
            let Some(close) = code.matching(found.end() - 1) else {
                continue;
            };
            registered.extend(
                code.masked[found.end()..close]
                    .split(',')
                    .filter_map(|name| name.trim().rsplit("::").next())
                    .map(|name| name.trim().to_string()),
            );
        }
        for captures in COMMAND.captures_iter(&code.masked) {
            let Some(name) = captures.get(1) else {
                continue;
            };
            let range = line_range(source.content, name.start());
            let symbol_id = symbol_for_line(symbols, source.path, name.as_str(), range.start_line);
            commands
                .entry(name.as_str().to_string())
                .or_default()
                .push(endpoint_record(
                    source.path,
                    "server",
                    symbol_id,
                    None,
                    name.as_str().to_string(),
                    range,
                    "rust-tauri-command",
                    &[],
                ));
        }
    }

    let mut bridges = Vec::new();
    for source in sources {
        for call in calls.get(source.path).into_iter().flatten() {
            if call.channel != Channel::Tauri {
                continue;
            }
            let Some(candidates) = commands.get(&call.target) else {
                continue;
            };
            let client = call_record(source, symbols, call, "typescript-tauri-invoke");
            let (strength, relation) = if !registered.contains(&call.target) {
                (
                    (BridgeState::Candidate, Confidence::Medium),
                    "command_name_match_not_registered",
                )
            } else if candidates.len() > 1 {
                (
                    (BridgeState::Candidate, Confidence::Medium),
                    "command_name_match_ambiguous",
                )
            } else {
                (
                    (BridgeState::Confirmed, Confidence::High),
                    "registered_command_name_match",
                )
            };
            let facts = [("relation", relation), ("command", call.target.as_str())];
            bridges.extend(candidates.iter().map(|command| {
                // The published schema has no kind of its own for Tauri.
                build_bridge(command, &client, BridgeKind::Other, strength, &facts)
            }));
        }
    }
    bridges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(files: &[(&str, &str)]) -> Vec<(String, String, BridgeState)> {
        let sources: Vec<SourceFile<'_>> = files
            .iter()
            .map(|(path, text)| SourceFile {
                path,
                content: text.as_bytes(),
            })
            .collect();
        let calls = crate::js_calls::extract_calls(&sources);
        extract_tauri_bridges(&sources, &[], &calls)
            .into_iter()
            .map(|bridge| (bridge.source.file_path, bridge.source.target, bridge.state))
            .collect()
    }

    const UI: (&str, &str) = (
        "ui.ts",
        "import { invoke } from '@tauri-apps/api/core';\n\
         invoke<Saved>('save_file', { path }); invoke('old'); invoke('absent');\n",
    );

    #[test]
    fn confirms_registered_commands_only() {
        let rust = "#[tauri::command(async)]\n#[allow(unused)]\npub async fn save_file() {}\n\
                    #[tauri::command]\nfn old() {}\n// #[tauri::command]\n// fn absent() {}\n\
                    fn main() { b.invoke_handler(tauri::generate_handler![files::save_file]); }\n";
        assert_eq!(
            links(&[UI, ("main.rs", rust)]),
            vec![
                ("main.rs".into(), "save_file".into(), BridgeState::Confirmed),
                ("main.rs".into(), "old".into(), BridgeState::Candidate),
            ]
        );
    }

    #[test]
    fn the_same_command_in_two_apps_stays_a_candidate() {
        let rust = "#[tauri::command]\nfn save_file() {}\n\
                    fn main() { tauri::generate_handler![save_file]; }\n";
        let found = links(&[UI, ("a/main.rs", rust), ("b/main.rs", rust)]);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|link| link.2 == BridgeState::Candidate));
    }
}

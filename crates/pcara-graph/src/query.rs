//! Deterministic read-only graph queries and blast-radius traversal.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use pcara_semantic::{EdgeKind, Graph, GraphEdge, GraphNode, NodeKind, Resolution};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryResult {
    pub expression: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<Vec<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycles: Option<Vec<Vec<String>>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactEntry {
    pub node: GraphNode,
    pub distance: usize,
    pub via_edge_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReport {
    pub changed: String,
    pub max_depth: usize,
    pub seeds: Vec<String>,
    pub impacted: Vec<ImpactEntry>,
    /// Known reasons why dependents may be missing from `impacted`. An empty
    /// list does not prove that the report is complete.
    #[serde(default)]
    pub warnings: Vec<ImpactWarning>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactWarning {
    pub code: String,
    pub message: String,
}

/// Resolve a node selector: exact node id, exact path (file or symbol path),
/// exact label, or "path:label" style qualified name.
pub fn matching_nodes<'a>(graph: &'a Graph, selector: &str) -> Vec<&'a GraphNode> {
    graph
        .nodes
        .iter()
        .filter(|node| {
            node.node_id == selector
                || node.path.as_deref() == Some(selector)
                || node.label == selector
        })
        .collect()
}

fn graph_maps(graph: &Graph) -> (BTreeMap<&str, &GraphNode>, BTreeMap<&str, Vec<&GraphEdge>>) {
    let mut nodes = BTreeMap::new();
    for node in &graph.nodes {
        nodes.insert(node.node_id.as_str(), node);
    }
    let mut outgoing: BTreeMap<&str, Vec<&GraphEdge>> = BTreeMap::new();
    for edge in &graph.edges {
        outgoing.entry(edge.source.as_str()).or_default().push(edge);
    }
    for edges in outgoing.values_mut() {
        edges.sort_by(|a, b| {
            (a.target.as_str(), a.kind.as_str(), a.edge_id.as_str()).cmp(&(
                b.target.as_str(),
                b.kind.as_str(),
                b.edge_id.as_str(),
            ))
        });
    }
    (nodes, outgoing)
}

fn incoming_map(graph: &Graph) -> BTreeMap<&str, Vec<&GraphEdge>> {
    let mut incoming: BTreeMap<&str, Vec<&GraphEdge>> = BTreeMap::new();
    for edge in &graph.edges {
        incoming.entry(edge.target.as_str()).or_default().push(edge);
    }
    for edges in incoming.values_mut() {
        edges.sort_by(|a, b| {
            (a.source.as_str(), a.kind.as_str(), a.edge_id.as_str()).cmp(&(
                b.source.as_str(),
                b.kind.as_str(),
                b.edge_id.as_str(),
            ))
        });
    }
    incoming
}

/// Shortest directed path between two node selectors (BFS, deterministic).
pub fn path_between(
    graph: &Graph,
    from_selector: &str,
    to_selector: &str,
    max_depth: Option<usize>,
) -> Result<Option<Vec<String>>, String> {
    let from_nodes = matching_nodes(graph, from_selector);
    if from_nodes.is_empty() {
        return Err(format!(
            "no graph node matches start selector {from_selector:?}"
        ));
    }
    let to_ids: BTreeSet<&str> = matching_nodes(graph, to_selector)
        .into_iter()
        .map(|node| node.node_id.as_str())
        .collect();
    if to_ids.is_empty() {
        return Err(format!(
            "no graph node matches target selector {to_selector:?}"
        ));
    }
    let (_, outgoing) = graph_maps(graph);
    let mut queue: VecDeque<(String, Vec<String>)> = VecDeque::new();
    let mut visited: BTreeSet<String> = BTreeSet::new();
    for start in from_nodes {
        if visited.insert(start.node_id.clone()) {
            let path = vec![start.node_id.clone()];
            if to_ids.contains(start.node_id.as_str()) {
                return Ok(Some(path));
            }
            queue.push_back((start.node_id.clone(), path));
        }
    }
    while let Some((current, path)) = queue.pop_front() {
        if max_depth.is_some_and(|limit| path.len().saturating_sub(1) >= limit) {
            continue;
        }
        if let Some(edges) = outgoing.get(current.as_str()) {
            for edge in edges {
                if visited.insert(edge.target.clone()) {
                    let mut next_path = path.clone();
                    next_path.push(edge.target.clone());
                    if to_ids.contains(edge.target.as_str()) {
                        return Ok(Some(next_path));
                    }
                    queue.push_back((edge.target.clone(), next_path));
                }
            }
        }
    }
    Ok(None)
}

/// Connected components of the graph treated as undirected.
pub fn connected_components(graph: &Graph) -> Vec<Vec<String>> {
    let mut adjacency: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for node in &graph.nodes {
        adjacency.entry(node.node_id.as_str()).or_default();
    }
    for edge in &graph.edges {
        adjacency
            .entry(edge.source.as_str())
            .or_default()
            .insert(edge.target.as_str());
        adjacency
            .entry(edge.target.as_str())
            .or_default()
            .insert(edge.source.as_str());
    }
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    let mut components = Vec::new();
    for node in &graph.nodes {
        let start = node.node_id.as_str();
        if !visited.insert(start) {
            continue;
        }
        let mut component = Vec::new();
        let mut queue = VecDeque::new();
        queue.push_back(start);
        while let Some(current) = queue.pop_front() {
            component.push(current.to_string());
            if let Some(neighbors) = adjacency.get(current) {
                for neighbor in neighbors {
                    if visited.insert(*neighbor) {
                        queue.push_back(*neighbor);
                    }
                }
            }
        }
        component.sort();
        components.push(component);
    }
    components.sort_by(|a, b| a.first().cmp(&b.first()));
    components
}

/// Strongly connected components that represent cycles (size > 1 or self-loop).
pub fn cycles(graph: &Graph) -> Vec<Vec<String>> {
    let (nodes, outgoing) = graph_maps(graph);
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    let mut finish_order: Vec<&str> = Vec::new();
    // Iterative DFS to avoid recursion depth issues on large graphs.
    for node in &graph.nodes {
        let start = node.node_id.as_str();
        if visited.contains(start) {
            continue;
        }
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        visited.insert(start);
        while let Some((current, index)) = stack.pop() {
            let neighbors = outgoing
                .get(current)
                .map(|edges| edges.as_slice())
                .unwrap_or(&[]);
            if index < neighbors.len() {
                stack.push((current, index + 1));
                let next = neighbors[index].target.as_str();
                if visited.insert(next) {
                    stack.push((next, 0));
                }
            } else {
                finish_order.push(current);
            }
        }
    }
    let incoming = incoming_map(graph);
    let mut assigned: BTreeSet<&str> = BTreeSet::new();
    let mut cycles = Vec::new();
    for start in finish_order.iter().rev() {
        if !assigned.insert(*start) {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![*start];
        while let Some(current) = stack.pop() {
            component.push(current.to_string());
            if let Some(edges) = incoming.get(current) {
                for edge in edges {
                    let source = edge.source.as_str();
                    if assigned.insert(source) {
                        stack.push(source);
                    }
                }
            }
        }
        component.sort();
        let is_self_loop = graph
            .edges
            .iter()
            .any(|edge| edge.source == component[0] && edge.target == component[0]);
        if component.len() > 1 || is_self_loop {
            debug_assert!(component.iter().all(|id| nodes.contains_key(id.as_str())));
            cycles.push(component);
        }
    }
    cycles.sort_by(|a, b| a.first().cmp(&b.first()));
    cycles
}

/// Reverse blast-radius traversal from a changed file or symbol.
pub fn impact(graph: &Graph, changed: &str, max_depth: usize) -> Result<ImpactReport, String> {
    let direct = matching_nodes(graph, changed);
    if direct.is_empty() {
        return Err(format!(
            "no graph node matches changed selector {changed:?}"
        ));
    }
    let mut distances: BTreeMap<String, usize> = BTreeMap::new();
    let mut via: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut seeds: BTreeSet<String> = BTreeSet::new();
    for node in &direct {
        seeds.insert(node.node_id.clone());
        distances.insert(node.node_id.clone(), 0);
        via.insert(node.node_id.clone(), None);
        // A changed file impacts every symbol declared in that file.
        if node.kind == pcara_semantic::NodeKind::File {
            for candidate in &graph.nodes {
                if candidate.path == node.path && candidate.node_id != node.node_id {
                    seeds.insert(candidate.node_id.clone());
                    distances.entry(candidate.node_id.clone()).or_insert(0);
                    via.entry(candidate.node_id.clone()).or_insert(None);
                }
            }
        }
    }
    let incoming = incoming_map(graph);
    let mut frontier: Vec<(String, usize)> = seeds.iter().map(|id| (id.clone(), 0)).collect();
    frontier.sort();
    let mut queue: VecDeque<(String, usize)> = frontier.into_iter().collect();
    while let Some((current, distance)) = queue.pop_front() {
        if distance >= max_depth {
            continue;
        }
        if let Some(edges) = incoming.get(current.as_str()) {
            for edge in edges {
                if distances.contains_key(&edge.source) {
                    continue;
                }
                let next_distance = distance + 1;
                distances.insert(edge.source.clone(), next_distance);
                via.insert(edge.source.clone(), Some(edge.edge_id.clone()));
                queue.push_back((edge.source.clone(), next_distance));
            }
        }
    }
    let node_map: BTreeMap<&str, &GraphNode> = graph
        .nodes
        .iter()
        .map(|node| (node.node_id.as_str(), node))
        .collect();
    let mut impacted: Vec<ImpactEntry> = distances
        .into_iter()
        .filter_map(|(node_id, distance)| {
            node_map.get(node_id.as_str()).map(|node| ImpactEntry {
                node: (*node).clone(),
                distance,
                via_edge_id: via.get(&node_id).cloned().flatten(),
            })
        })
        .collect();
    impacted.sort_by(|a, b| {
        (a.distance, a.node.node_id.as_str()).cmp(&(b.distance, b.node.node_id.as_str()))
    });
    let warnings = impact_warnings(graph, &seeds);
    Ok(ImpactReport {
        changed: changed.to_string(),
        max_depth,
        warnings,
        seeds: seeds.into_iter().collect(),
        impacted,
    })
}

/// Source files by extension: the language's name, and whether PCARA parses
/// it. Languages that are not parsed are only read for cross-language links.
fn code_language(path: &str) -> Option<(&'static str, bool)> {
    let extension = path.rsplit('/').next()?.rsplit_once('.')?.1;
    Some(match extension.to_ascii_lowercase().as_str() {
        "py" => ("Python", true),
        "ts" | "tsx" => ("TypeScript", true),
        "rs" => ("Rust", true),
        "sol" => ("Solidity", true),
        "js" | "jsx" | "mjs" | "cjs" => ("JavaScript", false),
        "go" => ("Go", false),
        "cs" => ("C#", false),
        "c" | "h" => ("C", false),
        "cc" | "cpp" | "cxx" | "hh" | "hpp" => ("C++", false),
        "java" => ("Java", false),
        "kt" => ("Kotlin", false),
        "swift" => ("Swift", false),
        "rb" => ("Ruby", false),
        "php" => ("PHP", false),
        _ => return None,
    })
}

/// How many importing files an `unresolved-import` warning names.
const NAMED_IMPORTERS: usize = 3;

fn impact_warnings(graph: &Graph, seeds: &BTreeSet<String>) -> Vec<ImpactWarning> {
    let nodes: BTreeMap<&str, &GraphNode> = graph
        .nodes
        .iter()
        .map(|node| (node.node_id.as_str(), node))
        .collect();
    let changed: BTreeSet<&str> = seeds
        .iter()
        .filter_map(|seed| nodes.get(seed.as_str())?.path.as_deref())
        .collect();
    let changed_languages: BTreeMap<&str, bool> = changed
        .iter()
        .filter_map(|path| code_language(path))
        .collect();
    let mut warnings = Vec::new();
    let mut warn = |code: &str, message: String| {
        warnings.push(ImpactWarning {
            code: code.to_string(),
            message,
        });
    };

    for (language, _) in changed_languages.iter().filter(|(_, parsed)| !**parsed) {
        warn(
            "language-not-parsed",
            format!(
                "PCARA does not parse {language}, so {language} files that use this one are not listed."
            ),
        );
    }

    let importers: BTreeSet<&str> = graph
        .edges
        .iter()
        .filter(|edge| edge.kind == EdgeKind::Imports && edge.resolution == Resolution::Unresolved)
        .filter_map(|edge| {
            let importer = nodes.get(edge.source.as_str())?.path.as_deref()?;
            let target = nodes.get(edge.target.as_str())?;
            (!changed.contains(importer)
                && changed
                    .iter()
                    .any(|path| may_name(&target.label, importer, path)))
            .then_some(importer)
        })
        .collect();
    if !importers.is_empty() {
        let mut named: Vec<&str> = importers.iter().copied().take(NAMED_IMPORTERS).collect();
        let more = format!("{} more", importers.len().saturating_sub(NAMED_IMPORTERS));
        if importers.len() > NAMED_IMPORTERS {
            named.push(&more);
        }
        warn(
            "unresolved-import",
            format!(
                "Imports with a matching name could not be resolved and may point here, in: {}.",
                named.join(", ")
            ),
        );
    }

    // Once a language has one working link, a file without any is ordinary. With
    // none at all, PCARA probably does not read how the languages are connected.
    let linked: BTreeSet<&str> = graph
        .edges
        .iter()
        .filter(|edge| edge.kind == EdgeKind::BridgesTo)
        .filter_map(|edge| {
            let path = |id: &str| nodes.get(id)?.path.as_deref();
            Some((path(&edge.source)?, path(&edge.target)?))
        })
        .flat_map(|(source, target)| {
            let language = |path| code_language(path).map(|(language, _)| language);
            let (from, to) = (language(source), language(target));
            let is_schema = |path: &str| path.ends_with(".proto");
            let crosses = (from.is_some() && to.is_some() && from != to)
                || is_schema(source)
                || is_schema(target);
            [from, to].into_iter().flatten().filter(move |_| crosses)
        })
        .collect();
    let present: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter(|node| node.kind == NodeKind::File)
        .filter_map(|node| code_language(node.path.as_deref()?))
        .map(|(language, _)| language)
        .collect();
    for language in changed_languages.keys() {
        let others: Vec<&str> = present
            .iter()
            .copied()
            .filter(|other| other != language)
            .collect();
        if !linked.contains(language) && !others.is_empty() {
            warn(
                "no-cross-language-links",
                format!(
                    "No links between {language} and the repository's other languages ({}) were found in any file. If they call each other, PCARA does not read how, and those callers are missing.",
                    others.join(", ")
                ),
            );
        }
    }
    warnings
}

/// Whether an unresolved import could mean the file at `path`, judged by name.
/// A single bare name, such as `react`, is taken to be an external package.
fn may_name(import: &str, importer: &str, path: &str) -> bool {
    let Some((language, _)) = code_language(path) else {
        return false;
    };
    let family = |language| match language {
        "JavaScript" => "TypeScript",
        other => other,
    };
    if code_language(importer).map(|(other, _)| family(other)) != Some(family(language)) {
        return false;
    }
    let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    // `index.ts`, `__init__.py` and `mod.rs` are imported by directory.
    let stem = match stem {
        "index" | "__init__" | "mod" => directory.rsplit('/').next().unwrap_or(directory),
        other => other,
    };
    if stem.is_empty() {
        return false;
    }
    match family(language) {
        "Rust" => {
            ["crate::", "self::", "super::"]
                .iter()
                .any(|prefix| import.starts_with(prefix))
                && import.split("::").any(|segment| segment == stem)
        }
        "Python" => import
            .rsplit_once('.')
            .is_some_and(|(_, last)| last == stem),
        _ => import.rsplit_once('/').is_some_and(|(_, last)| {
            last == stem
                || last
                    .strip_prefix(stem)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|extension| code_language(&format!("x.{extension}")).is_some())
        }),
    }
}

/// Minimal read-only query language:
/// - `nodes [kind=<kind>] [path=<prefix>] [language=<lang>] [label=<substring>]`
/// - `edges [kind=<kind>] [source=<id>] [target=<id>]`
/// - `cycles`
/// - `components`
/// - `path from=<selector> to=<selector> [max_depth=<n>]`
pub fn query(graph: &Graph, expression: &str) -> Result<QueryResult, String> {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return Err("query expression is empty".to_string());
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() == 1 && tokens[0] == "cycles" {
        return Ok(QueryResult {
            expression: trimmed.to_string(),
            nodes: Vec::new(),
            edges: Vec::new(),
            path: None,
            components: None,
            cycles: Some(cycles(graph)),
        });
    }
    if tokens.len() == 1 && tokens[0] == "components" {
        return Ok(QueryResult {
            expression: trimmed.to_string(),
            nodes: Vec::new(),
            edges: Vec::new(),
            path: None,
            components: Some(connected_components(graph)),
            cycles: None,
        });
    }
    if tokens[0] == "path" {
        let mut from = None;
        let mut to = None;
        let mut max_depth = None;
        for token in &tokens[1..] {
            let Some((key, value)) = token.split_once('=') else {
                return Err(format!("invalid path clause {token:?}"));
            };
            match key {
                "from" => from = Some(value),
                "to" => to = Some(value),
                "max_depth" => {
                    max_depth = Some(
                        value
                            .parse::<usize>()
                            .map_err(|_| format!("invalid max_depth {value:?}"))?,
                    );
                }
                other => return Err(format!("unknown path clause {other:?}")),
            }
        }
        let from = from.ok_or_else(|| "path query requires from=<selector>".to_string())?;
        let to = to.ok_or_else(|| "path query requires to=<selector>".to_string())?;
        let path = path_between(graph, from, to, max_depth)?;
        let mut nodes = Vec::new();
        let mut edges = Vec::new();
        if let Some(path) = &path {
            let node_ids: BTreeSet<&str> = path.iter().map(String::as_str).collect();
            nodes = graph
                .nodes
                .iter()
                .filter(|node| node_ids.contains(node.node_id.as_str()))
                .cloned()
                .collect();
            for pair in path.windows(2) {
                if let Some(edge) = graph
                    .edges
                    .iter()
                    .find(|edge| edge.source == pair[0] && edge.target == pair[1])
                {
                    edges.push(edge.clone());
                }
            }
        }
        return Ok(QueryResult {
            expression: trimmed.to_string(),
            nodes,
            edges,
            path,
            components: None,
            cycles: None,
        });
    }
    if tokens[0] == "nodes" {
        let mut kind = None;
        let mut path_prefix = None;
        let mut language = None;
        let mut label = None;
        for token in &tokens[1..] {
            let Some((key, value)) = token.split_once('=') else {
                return Err(format!("invalid node clause {token:?}"));
            };
            match key {
                "kind" => kind = Some(value),
                "path" => path_prefix = Some(value),
                "language" => language = Some(value),
                "label" => label = Some(value),
                other => return Err(format!("unknown node clause {other:?}")),
            }
        }
        let nodes: Vec<GraphNode> = graph
            .nodes
            .iter()
            .filter(|node| {
                kind.is_none_or(|value| node.kind.as_str() == value)
                    && path_prefix.is_none_or(|value| {
                        node.path
                            .as_deref()
                            .is_some_and(|path| path.starts_with(value))
                    })
                    && language.is_none_or(|value| node.language.as_deref() == Some(value))
                    && label.is_none_or(|value| node.label.contains(value))
            })
            .cloned()
            .collect();
        return Ok(QueryResult {
            expression: trimmed.to_string(),
            nodes,
            edges: Vec::new(),
            path: None,
            components: None,
            cycles: None,
        });
    }
    if tokens[0] == "edges" {
        let mut kind = None;
        let mut source = None;
        let mut target = None;
        for token in &tokens[1..] {
            let Some((key, value)) = token.split_once('=') else {
                return Err(format!("invalid edge clause {token:?}"));
            };
            match key {
                "kind" => kind = Some(value),
                "source" => source = Some(value),
                "target" => target = Some(value),
                other => return Err(format!("unknown edge clause {other:?}")),
            }
        }
        let edges: Vec<GraphEdge> = graph
            .edges
            .iter()
            .filter(|edge| {
                kind.is_none_or(|value| edge.kind.as_str() == value)
                    && source.is_none_or(|value| edge.source == value)
                    && target.is_none_or(|value| edge.target == value)
            })
            .cloned()
            .collect();
        return Ok(QueryResult {
            expression: trimmed.to_string(),
            nodes: Vec::new(),
            edges,
            path: None,
            components: None,
            cycles: None,
        });
    }
    Err(format!(
        "unsupported query {trimmed:?}; expected nodes/edges/cycles/components/path"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcara_semantic::{
        stable_id, Confidence, EdgeKind, Evidence, GraphEdge, GraphNode, NodeKind, Resolution,
        SCHEMA_VERSION,
    };

    fn node(id: &str, kind: NodeKind, label: &str, path: Option<&str>) -> GraphNode {
        GraphNode {
            node_id: id.to_string(),
            kind,
            label: label.to_string(),
            path: path.map(str::to_string),
            language: Some("python".to_string()),
            symbol_kind: None,
            external: false,
        }
    }

    fn edge(id: &str, source: &str, target: &str, kind: EdgeKind) -> GraphEdge {
        GraphEdge {
            edge_id: id.to_string(),
            source: source.to_string(),
            target: target.to_string(),
            kind,
            confidence: Confidence::High,
            resolution: Resolution::Resolved,
            evidence: vec![Evidence::derived()],
        }
    }

    fn graph() -> Graph {
        Graph {
            schema_version: SCHEMA_VERSION.to_string(),
            snapshot_id:
                "pcara:sha256:0000000000000000000000000000000000000000000000000000000000000000"
                    .to_string(),
            producer: pcara_semantic::Producer::default(),
            nodes: vec![
                node("a", NodeKind::File, "a.py", Some("a.py")),
                node("b", NodeKind::File, "b.py", Some("b.py")),
                node("c", NodeKind::File, "c.py", Some("c.py")),
                node("sym_a", NodeKind::Symbol, "a.fn", Some("a.py")),
            ],
            edges: vec![
                edge("e_ab", "a", "b", EdgeKind::Imports),
                edge("e_bc", "b", "c", EdgeKind::Imports),
                edge("e_ca", "c", "a", EdgeKind::Imports),
                edge("e_cont", "a", "sym_a", EdgeKind::Contains),
            ],
        }
    }

    #[test]
    fn finds_paths_components_and_cycles() {
        let graph = graph();
        let path = path_between(&graph, "a", "c", None)
            .expect("path")
            .expect("exists");
        assert_eq!(path, vec!["a", "b", "c"]);
        assert!(path_between(&graph, "c", "b", Some(0))
            .expect("path")
            .is_none());
        assert_eq!(
            connected_components(&graph),
            vec![vec!["a", "b", "c", "sym_a"]]
        );
        let cycles = cycles(&graph);
        assert_eq!(cycles, vec![vec!["a", "b", "c"]]);
        let result = query(&graph, "cycles").expect("cycles query");
        assert_eq!(result.cycles, Some(cycles));
        let files = query(&graph, "nodes kind=file path=a").expect("nodes query");
        assert_eq!(files.nodes.len(), 1);
        assert_eq!(files.nodes[0].node_id, "a");
        let edges = query(&graph, "edges kind=imports source=b").expect("edges query");
        assert_eq!(edges.edges.len(), 1);
    }

    #[test]
    fn impact_traverses_reverse_dependencies_and_file_symbols() {
        let graph = graph();
        let report = impact(&graph, "c", 1).expect("impact");
        let ids: Vec<&str> = report
            .impacted
            .iter()
            .map(|entry| entry.node.node_id.as_str())
            .collect();
        assert!(ids.contains(&"c"));
        assert!(ids.contains(&"b"));
        assert_eq!(report.impacted.last().expect("entry").distance, 1);
        let file_report = impact(&graph, "a.py", 1).expect("impact file");
        assert!(file_report.seeds.contains(&"a".to_string()));
        assert!(file_report.seeds.contains(&"sym_a".to_string()));
        assert!(file_report
            .impacted
            .iter()
            .any(|entry| entry.node.node_id == "c" && entry.distance == 1));
        assert!(impact(&graph, "missing", 1).is_err());
    }

    fn warning_codes(graph: &Graph, changed: &str) -> Vec<String> {
        let report = impact(graph, changed, 1).expect("impact");
        report
            .warnings
            .into_iter()
            .map(|warning| warning.code)
            .collect()
    }

    #[test]
    fn impact_warns_about_gaps_it_can_see() {
        let file = |path: &str| node(path, NodeKind::File, path, Some(path));
        let module = |label: &str| node(label, NodeKind::Module, label, None);
        let unresolved = |source: &str, target: &str| GraphEdge {
            resolution: Resolution::Unresolved,
            ..edge(
                &format!("{source}>{target}"),
                source,
                target,
                EdgeKind::Imports,
            )
        };
        let mut graph = graph();
        graph.nodes = vec![
            file("web/api.ts"),
            file("web/page.tsx"),
            file("web/react.ts"),
            module("@app/api"),
            module("react"),
        ];
        graph.edges = vec![
            unresolved("web/page.tsx", "@app/api"),
            unresolved("web/page.tsx", "react"),
        ];
        assert_eq!(warning_codes(&graph, "web/api.ts"), ["unresolved-import"]);
        // A bare name is an external package, and one language needs no links.
        assert!(warning_codes(&graph, "web/react.ts").is_empty());

        graph.nodes.push(file("server/main.go"));
        assert_eq!(
            warning_codes(&graph, "server/main.go"),
            ["language-not-parsed", "no-cross-language-links"]
        );
        assert_eq!(
            warning_codes(&graph, "web/react.ts"),
            ["no-cross-language-links"]
        );
        graph.edges.push(edge(
            "bridge",
            "web/react.ts",
            "server/main.go",
            EdgeKind::BridgesTo,
        ));
        // One working link shows that the languages' connection is understood.
        assert!(warning_codes(&graph, "web/react.ts").is_empty());
        assert!(warning_codes(&graph, "web/page.tsx").is_empty());
        assert_eq!(
            warning_codes(&graph, "server/main.go"),
            ["language-not-parsed"]
        );
    }

    #[test]
    fn unresolved_imports_match_by_module_name() {
        assert!(may_name("./store.js", "a.ts", "src/store.ts"));
        assert!(may_name("@/ui", "a.tsx", "src/ui/index.ts"));
        assert!(may_name("pkg.auth", "a.py", "x/pkg/auth.py"));
        assert!(may_name("crate::ledger::Account", "a.rs", "src/ledger.rs"));
        assert!(!may_name("serde::ledger", "a.rs", "src/ledger.rs"));
        assert!(!may_name("./store.css", "a.ts", "src/store.ts"));
        assert!(!may_name("pkg.auth", "a.py", "src/auth.ts"));
        assert!(!may_name("redis", "a.py", "src/redis.py"));
    }

    #[test]
    fn stable_ids_helper_is_still_reachable() {
        assert!(stable_id("x", &["a"]).starts_with("x:sha256:"));
    }
}

//! Rust rules for work that outside input can multiply: verification jobs
//! started without a limit, peer message loops that never yield, and chain
//! state copied whole for each new entry.

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

use crate::bounds::EXTERNAL_WORDS;
use crate::flow::callee_name;
use crate::syntax::{identifiers, range_of, snippet, text, walk, words};
use crate::{properties, Confidence, Hit, Severity};

pub(crate) const JOBS: &str = "RUST-JOBS-001";
pub(crate) const STARVE: &str = "RUST-STARVE-001";
pub(crate) const COPY: &str = "RUST-COPY-001";

/// Calls that hand a closure to a thread pool.
const POOL_SPAWNS: &[&str] = &["spawn_fifo", "spawn_blocking", "spawn_rayon"];

/// Callee words for expensive checks a peer can ask for.
const COSTLY_WORDS: &[&str] = &["verify", "validate", "prove", "verification"];

/// Words that show the number of running jobs is limited.
const PERMIT_WORDS: &[&str] = &[
    "permit",
    "permits",
    "semaphore",
    "acquire",
    "buffered",
    "limiter",
    "throttle",
];

/// Path words for code that talks to peers.
const PEER_PATH_WORDS: &[&str] = &[
    "peer",
    "peers",
    "network",
    "net",
    "p2p",
    "connection",
    "conn",
    "session",
    "wire",
    "gossip",
    "transport",
];

/// Collections that copy every entry when cloned.
const COPIED_COLLECTIONS: &[&str] = &["HashMap", "HashSet", "BTreeMap", "BTreeSet", "IndexMap"];

/// Calls that add entries to a map or set.
const ADDING_CALLS: &[&str] = &["insert", "entry", "extend", "append"];

pub(crate) fn check(path: &str, root: Node<'_>, source: &str, hits: &mut Vec<Hit>) {
    unlimited_jobs(root, source, hits);
    if words(path)
        .iter()
        .any(|word| PEER_PATH_WORDS.contains(&word.as_str()))
    {
        starving_loops(root, source, hits);
    }
    copied_state(root, source, hits);
}

/// Leaves of `node` in source order, without comments. Macro bodies such as
/// `select!` are token trees, so patterns inside them are matched on leaves.
fn tokens<'s>(node: Node<'_>, source: &'s str) -> Vec<&'s str> {
    let mut out = Vec::new();
    walk(node, |child, _| {
        if matches!(child.kind(), "line_comment" | "block_comment") {
            return false;
        }
        if child.child_count() == 0 {
            out.push(text(child, source));
        }
        true
    });
    out
}

/// Parameter names of `function` with their type text, `self` left out.
fn typed_parameters<'s>(function: Node<'_>, source: &'s str) -> Vec<(&'s str, &'s str)> {
    let Some(parameters) = function.child_by_field_name("parameters") else {
        return Vec::new();
    };
    let mut cursor = parameters.walk();
    parameters
        .children(&mut cursor)
        .filter(|parameter| parameter.kind() == "parameter")
        .filter_map(|parameter| {
            Some((
                identifiers(parameter.child_by_field_name("pattern")?, source)
                    .first()
                    .copied()?,
                text(parameter.child_by_field_name("type")?, source),
            ))
        })
        .collect()
}

/// `spawn_fifo(move || item.verify(..))` for a parameter, with no permit.
fn unlimited_jobs(root: Node<'_>, source: &str, hits: &mut Vec<Hit>) {
    walk(root, |function, _| {
        if function.kind() != "function_item" {
            return true;
        }
        let Some(body) = function.child_by_field_name("body") else {
            return true;
        };
        // A batch is one job for many items, so the batcher sets the pace.
        let inputs: BTreeSet<&str> = typed_parameters(function, source)
            .into_iter()
            .filter(|(name, kind)| {
                let about = words(&format!("{name} {kind}"));
                !about
                    .iter()
                    .any(|word| matches!(word.as_str(), "batch" | "batches"))
                    && !kind.contains("'static")
            })
            .map(|(name, _)| name)
            .collect();
        if inputs.is_empty() {
            return true;
        }
        let limited = identifiers(function, source).iter().any(|name| {
            words(name)
                .iter()
                .any(|word| PERMIT_WORDS.contains(&word.as_str()))
        });
        if limited {
            return true;
        }
        walk(body, |call, _| {
            if call.kind() == "function_item" {
                return false;
            }
            let spawns = call.kind() == "call_expression"
                && callee_name(call, source).is_some_and(|name| POOL_SPAWNS.contains(&name));
            if !spawns {
                return true;
            }
            let Some(arguments) = call.child_by_field_name("arguments") else {
                return true;
            };
            let mut job = None;
            walk(arguments, |node, _| {
                if job.is_none() && node.kind() == "call_expression" {
                    let costly = callee_name(node, source).filter(|name| {
                        words(name)
                            .iter()
                            .any(|word| COSTLY_WORDS.contains(&word.as_str()))
                    });
                    if let Some(costly) = costly {
                        let input = identifiers(node, source)
                            .into_iter()
                            .find(|name| inputs.contains(name));
                        job = input.map(|input| (costly, input));
                    }
                }
                job.is_none()
            });
            let Some((costly, input)) = job else {
                return true;
            };
            hits.push(Hit {
                rule_id: JOBS,
                severity: Severity::Low,
                confidence: Confidence::Candidate,
                message: format!(
                    "Each `{input}` starts its own thread-pool job for `{costly}`, and nothing here limits how many run or wait at once. Many invalid items at the same time can fill the pool, and on a work-stealing pool such as Rayon a job that waits for its own parallel work can pick up the next one on the same stack until it overflows. Take a semaphore permit before spawning and hold it inside the job."
                ),
                range: range_of(call),
                snippet: snippet(call, source),
                key: format!("unlimited-job: {costly}"),
                properties: properties([
                    ("input", input.to_string()),
                    ("job", costly.to_string()),
                ]),
            });
            false
        });
        true
    });
}

fn is_stream_type(kind: &str) -> bool {
    words(kind).iter().any(|word| word == "stream")
        || kind.contains("Framed")
        || kind.contains("SplitStream")
}

/// A loop over a peer's message stream that never yields to the scheduler.
/// Framed readers return buffered messages without touching the socket, so
/// the runtime's cooperative budget does not apply to them.
fn starving_loops(root: Node<'_>, source: &str, hits: &mut Vec<Hit>) {
    walk(root, |function, _| {
        if function.kind() != "function_item" {
            return true;
        }
        let Some(body) = function.child_by_field_name("body") else {
            return true;
        };
        // Everything between the parameters and the body: bounds and `where`.
        let header = source
            .get(function.start_byte()..body.start_byte())
            .unwrap_or_default();
        let streams: BTreeSet<&str> = typed_parameters(function, source)
            .into_iter()
            .filter(|(_, kind)| {
                let bare = kind
                    .trim_start_matches('&')
                    .trim_start_matches("mut ")
                    .trim();
                is_stream_type(kind) || generic_is_stream(header, bare)
            })
            .map(|(name, _)| name)
            .collect();
        if streams.is_empty() {
            return true;
        }
        walk(body, |node, _| {
            if !matches!(node.kind(), "loop_expression" | "while_expression") {
                return true;
            }
            let leaves = tokens(node, source);
            let Some(stream) = leaves.windows(4).find_map(|window| {
                (window[1] == "." && window[2] == "next" && window[3] == "(")
                    .then(|| streams.get(window[0]).copied())
                    .flatten()
            }) else {
                return true;
            };
            if leaves
                .iter()
                .any(|leaf| matches!(*leaf, "consume_budget" | "yield_now" | "poll_proceed"))
            {
                return false;
            }
            hits.push(Hit {
                rule_id: STARVE,
                severity: Severity::Low,
                confidence: Confidence::Candidate,
                message: format!(
                    "This loop takes messages from `{stream}` and never yields to the scheduler. A framed reader hands out messages it already buffered without touching the socket, so a peer that floods messages needing no reply can keep this task running and delay the others on its thread. Call `tokio::task::coop::consume_budget().await` once per iteration."
                ),
                range: range_of(node.child(0).unwrap_or(node)),
                snippet: format!("loop {{ {stream}.next() }}"),
                key: format!("starving-loop: {stream}"),
                properties: properties([("stream", stream.to_string())]),
            });
            false
        });
        true
    });
}

/// Is generic `name` bound to `Stream` in a function header?
fn generic_is_stream(header: &str, name: &str) -> bool {
    if name.is_empty() || !name.chars().all(char::is_alphanumeric) {
        return false;
    }
    header.match_indices(name).any(|(at, _)| {
        let starts_word = !header[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        starts_word
            && header[at + name.len()..]
                .trim_start()
                .strip_prefix(':')
                .is_some_and(|bound| words(bound).first().is_some_and(|word| word == "stream"))
    })
}

/// A `Clone` struct whose maps gain an entry per item of each input, copied
/// whole by `self.clone()` in a function that handles that input.
fn copied_state(root: Node<'_>, source: &str, hits: &mut Vec<Hit>) {
    let structs = copied_structs(root, source);
    if structs.is_empty() {
        return;
    }
    let grown = loop_grown_fields(root, source);
    // Maps of a struct, also through a field that holds another struct by value.
    let heavy = |name: &str| {
        let mut maps = BTreeSet::new();
        let mut pending = vec![name];
        let mut seen = BTreeSet::new();
        while let Some(current) = pending.pop() {
            if !seen.insert(current) {
                continue;
            }
            for (field, kind) in structs.get(current).into_iter().flatten() {
                if is_copied_collection(kind) && grown.contains(field.as_str()) {
                    maps.insert(field.clone());
                }
                if let Some((inner, _)) = structs.get_key_value(kind.as_str()) {
                    pending.push(inner);
                }
            }
        }
        maps
    };
    walk(root, |implementation, _| {
        if implementation.kind() != "impl_item" {
            return true;
        }
        let Some(name) = implementation
            .child_by_field_name("type")
            .map(|kind| text(kind, source))
            .map(|kind| kind.split('<').next().unwrap_or(kind).trim())
        else {
            return true;
        };
        let maps = heavy(name);
        if maps.len() < 2 {
            return true;
        }
        walk(implementation, |call, _| {
            let clones_self = call.kind() == "call_expression"
                && call.child_by_field_name("function").is_some_and(|callee| {
                    let compact: String = text(callee, source)
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect();
                    compact == "self.clone" || compact == "(*self).clone"
                });
            if !clones_self {
                return true;
            }
            let listed = maps
                .iter()
                .map(|field| format!("`{field}`"))
                .collect::<Vec<_>>()
                .join(", ");
            hits.push(Hit {
                rule_id: COPY,
                severity: Severity::Low,
                confidence: Confidence::Candidate,
                message: format!(
                    "This copies a whole `{name}`, including {listed}, which gain one entry per item in each input. If copies are kept for forks or snapshots, one large input is stored once per copy and memory grows with their product. Share the entries (an immutable map or `Arc`), or cap the total entries across copies."
                ),
                range: range_of(call),
                snippet: snippet(call, source),
                key: format!("copied-state: {name}"),
                properties: properties([
                    ("type", name.to_string()),
                    ("collections", maps.iter().cloned().collect::<Vec<_>>().join(",")),
                ]),
            });
            true
        });
        false
    });
}

fn is_copied_collection(kind: &str) -> bool {
    let head = kind.split('<').next().unwrap_or(kind).trim();
    let shared = ["imbl", "im", "rpds", "im_rc"]
        .iter()
        .any(|library| head.starts_with(&format!("{library}::")));
    !shared
        && head
            .rsplit("::")
            .next()
            .is_some_and(|name| COPIED_COLLECTIONS.contains(&name))
}

/// Structs in this file that derive `Clone`: name -> (field, type).
fn copied_structs(root: Node<'_>, source: &str) -> BTreeMap<String, Vec<(String, String)>> {
    let mut out = BTreeMap::new();
    walk(root, |node, _| {
        if node.kind() != "struct_item" {
            return true;
        }
        if !crate::rust::derives(node, source).contains("Clone") {
            return false;
        }
        let Some(name) = node.child_by_field_name("name") else {
            return false;
        };
        let mut fields = Vec::new();
        walk(node, |field, _| {
            if field.kind() == "field_declaration" {
                if let (Some(name), Some(kind)) = (
                    field.child_by_field_name("name"),
                    field.child_by_field_name("type"),
                ) {
                    fields.push((
                        text(name, source).to_string(),
                        text(kind, source).to_string(),
                    ));
                }
                return false;
            }
            true
        });
        out.insert(text(name, source).to_string(), fields);
        false
    });
    out
}

/// Fields that gain entries inside a loop in a function fed from outside.
fn loop_grown_fields<'s>(root: Node<'_>, source: &'s str) -> BTreeSet<&'s str> {
    let mut out = BTreeSet::new();
    walk(root, |function, _| {
        if function.kind() != "function_item" {
            return true;
        }
        let external = typed_parameters(function, source)
            .iter()
            .any(|(name, kind)| {
                words(&format!("{name} {kind}"))
                    .iter()
                    .any(|word| EXTERNAL_WORDS.contains(&word.as_str()))
            });
        if !external {
            return true;
        }
        walk(function, |outer, _| {
            if !matches!(outer.kind(), "for_expression" | "while_expression") {
                return true;
            }
            walk(outer, |call, _| {
                if call.kind() == "call_expression" {
                    let field = call
                        .child_by_field_name("function")
                        .filter(|callee| callee.kind() == "field_expression")
                        .filter(|callee| {
                            callee
                                .child_by_field_name("field")
                                .is_some_and(|name| ADDING_CALLS.contains(&text(name, source)))
                        })
                        .and_then(|callee| callee.child_by_field_name("value"))
                        .filter(|receiver| receiver.kind() == "field_expression")
                        .and_then(|receiver| receiver.child_by_field_name("field"));
                    if let Some(field) = field {
                        out.insert(text(field, source));
                    }
                }
                true
            });
            false
        });
        true
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::{parse, rust_language};

    fn run(path: &str, source: &str) -> Vec<Hit> {
        let tree = parse(source, rust_language()).expect("parse");
        let mut hits = Vec::new();
        check(path, tree.root_node(), source, &mut hits);
        hits
    }

    #[test]
    fn one_verification_job_per_item_without_a_permit_is_flagged() {
        let hits = run(
            "src/proofs.rs",
            "async fn check_one(proof: Proof) -> bool { spawn_blocking(move || proof.verify()).await.unwrap() }",
        );
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, JOBS);
        assert_eq!(hits[0].properties["input"], "proof");
    }

    #[test]
    fn limited_batched_or_cheap_jobs_are_quiet() {
        for source in [
            "async fn f(proof: Proof, permits: Arc<Semaphore>) { let p = permits.acquire_owned().await; spawn_blocking(move || { let _p = p; proof.verify() }).await; }",
            "async fn f(batch: Batch) { spawn_fifo(move || batch.verify()).await; }",
            "async fn f(row: Row) { spawn_blocking(move || store.write(row)).await; }",
            "async fn f(proof: Proof) { proof.verify(); }",
        ] {
            assert!(run("src/proofs.rs", source).is_empty(), "{source}");
        }
    }

    const LOOP: &str = "async fn run<Rx>(mut self, mut rx: Rx) where Rx: Stream<Item = Message> + Unpin { loop { BUDGET select! { biased; msg = rx.next() => self.handle(msg), _ = self.timer.tick() => {} } } }";

    #[test]
    fn a_peer_loop_that_never_yields_is_flagged() {
        let hits = run("src/peer/session.rs", &LOOP.replace("BUDGET", ""));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, STARVE);
        let framed = run(
            "src/net.rs",
            "async fn read(mut frames: Framed<TcpStream, Codec>) { while let Some(m) = frames.next().await { on(m); } }",
        );
        assert_eq!(framed.len(), 1);
    }

    #[test]
    fn yielding_loops_channels_and_local_streams_are_quiet() {
        let budget = LOOP.replace("BUDGET", "tokio::task::coop::consume_budget().await;");
        assert!(run("src/peer/session.rs", &budget).is_empty());
        // Not code that talks to peers.
        assert!(run("src/report.rs", &LOOP.replace("BUDGET", "")).is_empty());
        // Channels are charged to the task's budget.
        assert!(run(
            "src/peer/session.rs",
            "async fn run(mut rx: Receiver<Message>) { while let Some(m) = rx.recv().await { on(m); } }"
        )
        .is_empty());
    }

    fn state(map: &str) -> String {
        format!(
            "#[derive(Clone, Debug)] struct View {{ inner: Maps }}\n#[derive(Clone)] struct Maps {{ outputs: {map}, spends: {map}, tips: BTreeMap<u32, Hash> }}\nimpl View {{ fn add(&mut self, block: Block) {{ for tx in block.txs() {{ self.outputs.insert(tx.id(), 1); self.spends.insert(tx.id(), 2); }} self.tips.insert(1, block.hash()); }} fn fork(&self) -> Self {{ let mut next = self.clone(); next }} }}"
        )
    }

    #[test]
    fn chain_state_copied_whole_is_flagged() {
        let hits = run("src/state.rs", &state("HashMap<Id, u64>"));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, COPY);
        assert_eq!(hits[0].properties["collections"], "outputs,spends");
    }

    #[test]
    fn shared_maps_are_quiet() {
        assert!(run("src/state.rs", &state("imbl::HashMap<Id, u64>")).is_empty());
        assert!(run("src/state.rs", &state("Arc<HashMap<Id, u64>>")).is_empty());
    }
}

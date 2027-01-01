//! Solidity rules for three protocol-level bug classes: proof elements that a
//! verifier never has to consume, proxy admin functions that shadow the
//! implementation, and records whose first writer becomes the owner although
//! the key does not name the caller. Each looks inside one contract file.

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

use crate::solidity::{
    call_arguments, length_aliases, length_target, operator, unwrap, Function, COMPARISONS,
};
use crate::syntax::{identifiers, range_of, snippet, text, walk, words};
use crate::{properties, Confidence, Hit, Severity};

pub(crate) const PROOF: &str = "SOL-PROOF-001";
pub(crate) const PROXY: &str = "SOL-PROXY-001";
pub(crate) const FIRST_WRITER: &str = "SOL-FRONTRUN-001";

/// Array names that hold the sibling nodes of a proof.
const PROOF_WORDS: &[&str] = &["proof", "proofs", "sibling", "siblings", "witness"];

/// Field and parameter words for the account that controls a record.
const OWNER_WORDS: &[&str] = &[
    "proposer",
    "owner",
    "creator",
    "author",
    "admin",
    "depositor",
    "registrant",
    "initiator",
];

pub(crate) fn check(root: Node<'_>, functions: &[Function<'_>], source: &str, hits: &mut Vec<Hit>) {
    for function in functions {
        unconsumed_proof(function, source, hits);
        first_writer_owns(function, source, hits);
    }
    shadowing_admin_functions(root, source, hits);
}

/// `proof[cursor++]` in a function that never compares `cursor` with the
/// proof's length, so a proof can be accepted with elements left over.
fn unconsumed_proof(function: &Function<'_>, source: &str, hits: &mut Vec<Hit>) {
    let aliases = length_aliases(function.body, source);
    let mut reported = BTreeSet::new();
    walk(function.body, |node, _| {
        if node.kind() != "array_access" {
            return true;
        }
        let (Some(base), Some(index)) = (
            node.child_by_field_name("base").map(indexed_array),
            node.child_by_field_name("index").map(unwrap),
        ) else {
            return true;
        };
        let array = text(base, source);
        let is_proof = function.arrays.contains(array)
            && words(array)
                .iter()
                .any(|word| PROOF_WORDS.contains(&word.as_str()));
        if !is_proof || index.kind() != "update_expression" || reported.contains(array) {
            return true;
        }
        let Some(cursor) = index
            .child_by_field_name("argument")
            .map(unwrap)
            .filter(|cursor| cursor.kind() == "identifier")
            .map(|cursor| text(cursor, source))
        else {
            return true;
        };
        if compared_with_length(function.body, cursor, array, source, &aliases) {
            return true;
        }
        reported.insert(array.to_string());
        hits.push(Hit {
            rule_id: PROOF,
            severity: Severity::Medium,
            confidence: Confidence::Likely,
            message: format!(
                "`{array}` is consumed through `{cursor}`, but nothing checks that `{cursor}` ends at `{array}.length`. A prover who steers how many elements are used can leave some unread and have a root accepted for leaves that are not in the tree. Require `{cursor} == {array}.length` before returning."
            ),
            range: range_of(node),
            snippet: snippet(node, source),
            key: format!("unconsumed-proof: {} {array}", function.name),
            properties: properties([
                ("function", function.name.clone()),
                ("proof", array.to_string()),
                ("cursor", cursor.to_string()),
            ]),
        });
        true
    });
}

/// The array an index applies to. The grammar reads `c ? a : proof[i]` as
/// `(c ? a : proof)[i]`, so the last operand of a conditional is meant.
fn indexed_array(base: Node<'_>) -> Node<'_> {
    let mut node = unwrap(base);
    while node.kind() == "ternary_expression" {
        match node.named_child(node.named_child_count().saturating_sub(1) as u32) {
            Some(last) => node = unwrap(last),
            None => break,
        }
    }
    node
}

fn compared_with_length(
    body: Node<'_>,
    cursor: &str,
    array: &str,
    source: &str,
    aliases: &BTreeMap<String, String>,
) -> bool {
    let mut compared = false;
    walk(body, |node, _| {
        if node.kind() == "binary_expression" && COMPARISONS.contains(&operator(node, source)) {
            if let (Some(left), Some(right)) = (
                node.child_by_field_name("left"),
                node.child_by_field_name("right"),
            ) {
                let pair = |a: Node<'_>, b: Node<'_>| {
                    identifiers(a, source).contains(&cursor)
                        && length_target(b, source, aliases).as_deref() == Some(array)
                };
                compared |= pair(left, right) || pair(right, left);
            }
        }
        !compared
    });
    compared
}

/// Does `node` contain a call that hands the call to the implementation?
fn delegates(node: Node<'_>, source: &str) -> bool {
    let mut found = false;
    walk(node, |child, _| {
        if child.kind() == "call_expression" {
            found |= child.child_by_field_name("function").is_some_and(|callee| {
                let callee = text(callee, source).trim();
                matches!(
                    callee.strip_prefix("super.").unwrap_or(callee),
                    "_fallback" | "_delegate" | "fallback" | "_fallbackToImplementation"
                )
            });
        }
        !found
    });
    found
}

/// A modifier that runs the function for the admin and delegates for everyone
/// else, used on external functions that take arguments.
fn shadowing_admin_functions(root: Node<'_>, source: &str, hits: &mut Vec<Hit>) {
    walk(root, |contract, _| {
        if contract.kind() != "contract_declaration" {
            return true;
        }
        let mut modifiers = Vec::new();
        let mut users: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        walk(contract, |node, _| match node.kind() {
            "modifier_definition" => {
                let body = node.child_by_field_name("body");
                let name = node.child_by_field_name("name");
                if let (Some(name), Some(body)) = (name, body) {
                    let branches = text(body, source).contains("_;") && {
                        let mut conditional = false;
                        walk(body, |child, _| {
                            conditional |= child.kind() == "if_statement";
                            !conditional
                        });
                        conditional
                    };
                    if branches && delegates(body, source) {
                        modifiers.push(name);
                    }
                }
                false
            }
            "function_definition" => {
                let mut cursor = node.walk();
                let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
                let external = children.iter().any(|child| {
                    child.kind() == "visibility"
                        && matches!(text(*child, source).trim(), "external" | "public")
                });
                let takes_arguments = children.iter().any(|child| child.kind() == "parameter");
                if let (true, true, Some(name)) =
                    (external, takes_arguments, node.child_by_field_name("name"))
                {
                    for child in &children {
                        if child.kind() == "modifier_invocation" {
                            if let Some(modifier) = child.named_child(0) {
                                users
                                    .entry(text(modifier, source))
                                    .or_default()
                                    .push(text(name, source));
                            }
                        }
                    }
                }
                false
            }
            _ => true,
        });
        for modifier in modifiers {
            let name = text(modifier, source);
            let Some(functions) = users.get(name) else {
                continue;
            };
            let listed = functions
                .iter()
                .map(|function| format!("`{function}`"))
                .collect::<Vec<_>>()
                .join(", ");
            hits.push(Hit {
                rule_id: PROXY,
                severity: Severity::Low,
                confidence: Confidence::Likely,
                message: format!(
                    "`{name}` passes calls from anyone but the admin to the implementation, but {listed} decode their arguments before the modifier runs. If the implementation has a function with the same selector and different arguments, calls to it revert in the proxy and never reach it. Dispatch the admin functions on `msg.sig` inside the fallback, and decode only for the admin."
                ),
                range: range_of(modifier),
                snippet: format!("modifier {name}"),
                key: format!("shadowing-admin-functions: {name}"),
                properties: properties([
                    ("modifier", name.to_string()),
                    ("functions", functions.join(",")),
                ]),
            });
        }
        false
    });
}

fn is_owner_name(name: &str) -> bool {
    words(name)
        .iter()
        .any(|word| OWNER_WORDS.contains(&word.strip_suffix('s').unwrap_or(word)))
}

fn is_sender_text(value: &str) -> bool {
    value.contains("msg.sender") || value.contains("_msgSender()") || value.contains("tx.origin")
}

/// One local: its name, the text of its value and the value node.
struct Local<'t> {
    name: String,
    value: Node<'t>,
}

fn locals<'t>(body: Node<'t>, source: &str) -> Vec<Local<'t>> {
    let mut out = Vec::new();
    walk(body, |node, _| {
        if node.kind() == "variable_declaration_statement" {
            let mut name = None;
            walk(node, |child, _| {
                if name.is_none() && child.kind() == "variable_declaration" {
                    name = child
                        .child_by_field_name("name")
                        .map(|name| text(name, source).to_string());
                }
                name.is_none()
            });
            if let (Some(name), Some(value)) = (name, node.child_by_field_name("value")) {
                out.push(Local { name, value });
            }
        }
        true
    });
    out
}

/// A call that hashes its arguments: `keccak256(..)` or a helper named so.
fn is_hash_call(node: Node<'_>, source: &str) -> bool {
    let node = unwrap(node);
    node.kind() == "call_expression"
        && node.child_by_field_name("function").is_some_and(|callee| {
            let callee = text(callee, source);
            callee == "keccak256" || words(callee).iter().any(|word| word.starts_with("hash"))
        })
}

fn is_zero(value: &str) -> bool {
    let compact: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    matches!(
        compact.as_str(),
        "0" | "address(0)" | "bytes32(0)" | "address(0x0)" | "false" | "0x0"
    )
}

/// `id = hash(inputs)` without the caller, then "if the record at `id` is
/// empty, make the caller its owner".
fn first_writer_owns(function: &Function<'_>, source: &str, hits: &mut Vec<Hit>) {
    let body = function.body;
    let locals = locals(body, source);
    // Names that hold the caller's address.
    let mut callers: BTreeSet<String> = locals
        .iter()
        .filter(|local| is_sender_text(text(local.value, source)))
        .map(|local| local.name.clone())
        .collect();
    if !function.entry_point {
        // An internal helper is handed the caller by its callers.
        callers.extend(
            function
                .parameters
                .iter()
                .flatten()
                .filter(|name| is_owner_name(name) && !function.arrays.contains(*name))
                .cloned(),
        );
    }
    let names_caller = |node: Node<'_>| {
        is_sender_text(text(node, source))
            || identifiers(node, source)
                .iter()
                .any(|name| callers.contains(*name))
    };
    // Keys hashed from inputs that do not include the caller, even indirectly.
    let mut keys: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for local in &locals {
        if !is_hash_call(local.value, source) {
            continue;
        }
        let mut inputs: BTreeSet<String> = BTreeSet::new();
        let mut pending: Vec<Node<'_>> = vec![unwrap(local.value)];
        let mut bound = false;
        while let Some(value) = pending.pop() {
            bound |= names_caller(value)
                || words(text(value, source))
                    .iter()
                    .any(|word| matches!(word.as_str(), "nonce" | "nonces"));
            for name in identifiers(value, source) {
                if inputs.insert(name.to_string()) {
                    pending.extend(
                        locals
                            .iter()
                            .filter(|other| other.name == name && other.name != local.name)
                            .map(|other| other.value),
                    );
                }
            }
        }
        if !bound {
            keys.insert(local.name.clone(), inputs);
        }
    }
    if keys.is_empty() {
        return;
    }
    // `Record storage details = records[key];`
    let mut records: BTreeMap<String, String> = BTreeMap::new();
    let indexed_by = |node: Node<'_>| {
        let mut key = None;
        walk(node, |child, _| {
            if child.kind() == "array_access" {
                if let Some(index) = child.child_by_field_name("index").map(unwrap) {
                    let index = text(index, source);
                    if keys.contains_key(index) {
                        key = Some(index.to_string());
                    }
                }
            }
            key.is_none()
        });
        key
    };
    for local in &locals {
        if unwrap(local.value).kind() == "array_access" {
            if let Some(key) = indexed_by(local.value) {
                records.insert(local.name.clone(), key);
            }
        }
    }
    let record_of = |node: Node<'_>| {
        indexed_by(node).or_else(|| {
            identifiers(node, source)
                .iter()
                .find_map(|name| records.get(*name).cloned())
        })
    };
    let mut checked_empty = BTreeSet::new();
    walk(body, |node, _| {
        if node.kind() == "binary_expression" && matches!(operator(node, source), "==" | "!=") {
            if let (Some(left), Some(right)) = (
                node.child_by_field_name("left"),
                node.child_by_field_name("right"),
            ) {
                for (value, zero) in [(left, right), (right, left)] {
                    if is_zero(text(zero, source)) {
                        checked_empty.extend(record_of(value));
                    }
                }
            }
        }
        true
    });
    let mut reported = BTreeSet::new();
    walk(body, |node, _| {
        if node.kind() != "assignment_expression" {
            return true;
        }
        let (Some(left), Some(right)) = (
            node.child_by_field_name("left").map(unwrap),
            node.child_by_field_name("right"),
        ) else {
            return true;
        };
        let owner_target = match left.kind() {
            "member_expression" => left
                .child_by_field_name("property")
                .is_some_and(|property| is_owner_name(text(property, source))),
            "array_access" => left
                .child_by_field_name("base")
                .is_some_and(|base| is_owner_name(text(base, source))),
            _ => false,
        };
        if !owner_target || !names_caller(right) {
            return true;
        }
        let Some(key) = record_of(left) else {
            return true;
        };
        if !checked_empty.contains(&key)
            || reported.contains(&key)
            || caller_checked_against_inputs(body, &keys[&key], &names_caller, source)
        {
            return true;
        }
        reported.insert(key.clone());
        hits.push(Hit {
            rule_id: FIRST_WRITER,
            severity: Severity::Medium,
            confidence: Confidence::Candidate,
            message: format!(
                "The first account to submit these inputs becomes the record's owner (`{}`), but `{key}` is a hash that does not include the caller. Anyone who sees the transaction in the mempool can send the same inputs first, take the record and, for example, cancel it. Put the caller in the hash, or check that the inputs name the caller.",
                snippet(left, source)
            ),
            range: range_of(node),
            snippet: snippet(node, source),
            key: format!("first-writer-owns: {} {key}", function.name),
            properties: properties([
                ("function", function.name.clone()),
                ("record_key", key),
            ]),
        });
        true
    });
}

/// A call such as `isValidDescriptionForProposer(proposer, description)` that
/// takes the caller and one of the hashed inputs ties the record to the caller.
fn caller_checked_against_inputs(
    body: Node<'_>,
    inputs: &BTreeSet<String>,
    names_caller: &dyn Fn(Node<'_>) -> bool,
    source: &str,
) -> bool {
    let mut checked = false;
    walk(body, |node, _| {
        if node.kind() == "call_expression" {
            let callee = node
                .child_by_field_name("function")
                .map(|callee| text(callee, source))
                .unwrap_or_default();
            let checks = words(callee)
                .iter()
                .any(|word| matches!(word.as_str(), "valid" | "check" | "verify" | "validate"));
            let arguments = call_arguments(node, source);
            checked |= checks
                && names_caller(node)
                && arguments.iter().any(|argument| inputs.contains(argument));
        }
        !checked
    });
    checked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solidity::functions;
    use crate::syntax::{parse, solidity_language};

    fn run(source: &str) -> Vec<Hit> {
        let tree = parse(source, solidity_language()).expect("parse");
        let functions = functions(tree.root_node(), source);
        let mut hits = Vec::new();
        check(tree.root_node(), &functions, source, &mut hits);
        hits
    }

    fn tree_walk(end: &str) -> String {
        format!(
            "library Tree {{ function root(bytes32[] memory siblings, bool[] memory flags, bytes32 leaf) internal pure returns (bytes32 acc) {{ uint256 n = siblings.length; uint256 at = 0; acc = leaf; for (uint256 i = 0; i < flags.length; i++) {{ acc = flags[i] ? pair(acc, acc) : pair(acc, siblings[at++]); }} {end} }} }}"
        )
    }

    #[test]
    fn a_proof_with_unread_elements_is_flagged() {
        let hits = run(&tree_walk(""));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, PROOF);
        assert_eq!(hits[0].properties["cursor"], "at");
    }

    #[test]
    fn a_proof_read_to_its_end_is_quiet() {
        assert!(run(&tree_walk("require(at == n);")).is_empty());
        assert!(run(&tree_walk("require(siblings.length == at);")).is_empty());
        // The element comes from the last branch of a conditional.
        let conditional = "library T { function r(bytes32[] memory proof, bool[] memory f, bytes32 a) internal pure returns (bytes32) { uint at; for (uint i = 0; i < f.length; i++) { bytes32 b = f[i] ? a : proof[at++]; a = pair(a, b); } CHECK return a; } }";
        assert_eq!(run(&conditional.replace("CHECK", "")).len(), 1);
        assert!(run(&conditional.replace("CHECK", "require(at == proof.length);")).is_empty());
        // A plain loop over the proof reads every element.
        assert!(run("library T { function r(bytes32[] memory proof, bytes32 a) internal pure returns (bytes32) { for (uint i = 0; i < proof.length; i++) { a = pair(a, proof[i]); } return a; } }").is_empty());
        // Cursors over arrays that are not proofs are out of scope.
        assert!(run(
            "library T { function r(uint[] memory items) internal pure { uint at; items[at++]; } }"
        )
        .is_empty());
    }

    const GATE: &str =
        "modifier adminOnly() { if (msg.sender == boss()) { _; } else { _fallback(); } }";

    #[test]
    fn admin_functions_with_arguments_behind_a_delegating_modifier_are_flagged() {
        let hits = run(&format!(
            "contract P is Proxy {{ {GATE} function boss() internal view returns (address) {{}} function setLogic(address a) external adminOnly {{ set(a); }} function who() external adminOnly returns (address) {{}} }}"
        ));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, PROXY);
        assert_eq!(hits[0].properties["functions"], "setLogic");
    }

    #[test]
    fn unused_or_reverting_modifiers_are_quiet() {
        // Dispatched inside the fallback: the modifier guards nothing.
        assert!(run(&format!("contract P is Proxy {{ {GATE} }}")).is_empty());
        assert!(run("contract P { modifier onlyOwner() { require(msg.sender == owner); _; } function set(address a) external onlyOwner { x = a; } }").is_empty());
    }

    fn registry(key: &str, guard: &str) -> String {
        format!(
            "contract R {{ struct Item {{ address creator; bytes data; }} mapping(bytes32 => Item) items; function open(bytes calldata data) external {{ bytes32 id = keccak256({key}); {guard} Item storage item = items[id]; require(item.creator == address(0)); item.creator = msg.sender; item.data = data; }} }}"
        )
    }

    #[test]
    fn a_record_keyed_without_its_owner_is_flagged() {
        let hits = run(&registry("data", ""));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].rule_id, FIRST_WRITER);
        assert_eq!(hits[0].properties["record_key"], "id");
        // Handed the caller through an internal helper, stored in a mapping.
        let helper = run("contract R { mapping(bytes32 => address) owners; function put(address owner, bytes memory data) private { bytes32 digest = keccak256(data); if (owners[digest] == address(0)) { owners[digest] = owner; } } }");
        assert_eq!(helper.len(), 1, "{helper:?}");
    }

    #[test]
    fn a_key_or_check_that_names_the_caller_is_quiet() {
        assert!(run(&registry("abi.encode(msg.sender, data)", "")).is_empty());
        assert!(run(&registry("abi.encode(nonce, data)", "")).is_empty());
        assert!(run(&registry("data", "require(isValidFor(msg.sender, data));")).is_empty());
        // The caller reaches the hash through a local.
        assert!(run("contract R { mapping(bytes32 => address) owners; function put(bytes memory data) external { bytes memory full = abi.encode(msg.sender, data); bytes32 id = keccak256(full); require(owners[id] == address(0)); owners[id] = msg.sender; } }").is_empty());
        // Overwriting without an emptiness check is a different question.
        assert!(run("contract R { mapping(bytes32 => address) owners; function put(bytes memory data) external { bytes32 id = keccak256(data); owners[id] = msg.sender; } }").is_empty());
    }
}

//! Proof that an index expression cannot panic. Everything here answers "yes"
//! only when the function itself shows it; anything unclear stays reported.

use tree_sitter::Node;

use crate::syntax::{identifiers, text, walk};

/// How a local name was introduced.
struct Binding<'t> {
    declared: Option<Node<'t>>,
    value: Option<Node<'t>>,
    mutable: bool,
    start: usize,
}

pub(crate) fn cannot_panic(node: Node<'_>, function: Node<'_>, source: &str) -> bool {
    let (Some(base), Some(index)) = (node.named_child(0), node.named_child(1)) else {
        return false;
    };
    is_json(base, function, source, node.start_byte())
        || clamped_to_length(base, index, function, source)
        || length_was_checked(node, base, index, function, source)
}

fn compact(node: Node<'_>, source: &str) -> String {
    text(node, source)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Every `let` and parameter of `function` that introduces `name`, or `None`
/// when a pattern without a type of its own (a closure, `match`, `for`) does.
fn bindings<'t>(function: Node<'t>, name: &str, source: &str) -> Option<Vec<Binding<'t>>> {
    let mut found = Vec::new();
    let mut clear = true;
    walk(function, |node, _| {
        let pattern = match node.kind() {
            "closure_parameters" => Some(node),
            "parameter" | "let_declaration" | "let_condition" | "for_expression" | "match_arm" => {
                node.child_by_field_name("pattern")
            }
            _ => None,
        };
        let Some(pattern) = pattern.filter(|p| identifiers(*p, source).contains(&name)) else {
            return true;
        };
        let mut cursor = node.walk();
        let mutable = text(pattern, source).starts_with("mut ")
            || node
                .children(&mut cursor)
                .any(|child| child.kind() == "mutable_specifier");
        let plain = text(pattern, source).trim_start_matches("mut ") == name;
        if plain && matches!(node.kind(), "parameter" | "let_declaration") {
            found.push(Binding {
                declared: node.child_by_field_name("type"),
                value: node.child_by_field_name("value"),
                mutable,
                start: node.start_byte(),
            });
        } else {
            clear = false;
        }
        true
    });
    (clear && !found.is_empty()).then_some(found)
}

/// Is `Value` in this file the one from `serde_json`?
fn imports_json_value(source: &str) -> bool {
    source.split("use serde_json::").skip(1).any(|rest| {
        let import = rest.split(';').next().unwrap_or_default();
        !import.contains("Value as")
            && import
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| word == "Value")
    })
}

/// Reading a `serde_json::Value` by key or position gives `Null` when the entry
/// is missing. Maps and TOML values panic instead, so the type must be known.
/// Writing through an index can panic, so mutable values do not count.
fn is_json(node: Node<'_>, function: Node<'_>, source: &str, before: usize) -> bool {
    match node.kind() {
        "index_expression" | "parenthesized_expression" => node
            .named_child(0)
            .is_some_and(|inner| is_json(inner, function, source, before)),
        "reference_expression" => {
            !text(node, source).starts_with("&mut")
                && node
                    .child_by_field_name("value")
                    .is_some_and(|inner| is_json(inner, function, source, before))
        }
        "identifier" => {
            let Some(mut all) = bindings(function, text(node, source), source) else {
                return false;
            };
            all.retain(|binding| binding.start < before);
            !all.is_empty()
                && all.iter().all(|binding| {
                    if binding.mutable {
                        return false;
                    }
                    match (binding.declared, binding.value) {
                        (Some(declared), _) => {
                            let declared = compact(declared, source);
                            let declared = declared.trim_start_matches('&');
                            declared == "serde_json::Value"
                                || (declared == "Value" && imports_json_value(source))
                        }
                        (None, Some(value)) => is_json(value, function, source, binding.start),
                        (None, None) => false,
                    }
                })
        }
        _ => false,
    }
}

/// Is `base` declared as a slice, array or `Vec`? Ranges on a `str` can also
/// panic inside a character, which no length check rules out.
fn is_sequence(base: Node<'_>, function: Node<'_>, source: &str) -> bool {
    base.kind() == "identifier"
        && bindings(function, text(base, source), source).is_some_and(|all| {
            all.iter().all(|binding| {
                binding.declared.is_some_and(|declared| {
                    let declared = compact(declared, source);
                    let declared = declared.trim_start_matches('&');
                    declared.starts_with('[') || declared.starts_with("Vec<")
                })
            })
        })
}

/// `x[..n.min(x.len())]`, or the same with the range open at the other end.
fn clamped_to_length(base: Node<'_>, index: Node<'_>, function: Node<'_>, source: &str) -> bool {
    if index.kind() != "range_expression"
        || index.named_child_count() != 1
        || text(index, source).contains("..=")
    {
        return false;
    }
    let length = format!("{}.len()", text(base, source));
    let clamped = index.named_child(0).is_some_and(|end| {
        let (Some(called), Some(arguments)) = (
            end.child_by_field_name("function"),
            end.child_by_field_name("arguments"),
        ) else {
            return false;
        };
        called
            .child_by_field_name("field")
            .is_some_and(|method| text(method, source) == "min")
            && (compact(arguments, source) == format!("({length})")
                || called
                    .child_by_field_name("value")
                    .is_some_and(|value| compact(value, source) == length))
    });
    clamped && is_sequence(base, function, source)
}

/// The length that a constant index (`3`, `1..`, `2..4`) needs.
pub(crate) fn needed_length(index: &str) -> Option<usize> {
    let mut needed = None;
    for part in index.split("..") {
        let inclusive = part.starts_with('=');
        let part = part.trim_start_matches('=');
        if part.is_empty() {
            continue;
        }
        let value = part.parse::<usize>().ok()?;
        let length = if index.contains("..") && !inclusive {
            value
        } else {
            value.checked_add(1)?
        };
        needed = needed.max(Some(length));
    }
    needed
}

/// A constant index after a test of the same value's length, as in
/// `x.len() < 3 || x[2] == 0` or `if x.is_empty() { return; } x[0]`.
fn length_was_checked(
    node: Node<'_>,
    base: Node<'_>,
    index: Node<'_>,
    function: Node<'_>,
    source: &str,
) -> bool {
    if base.kind() != "identifier" {
        return false;
    }
    let Some(needed) = needed_length(&compact(index, source)) else {
        return false;
    };
    let name = text(base, source);
    // One binding that cannot change, so the test still holds at the index.
    let fixed = bindings(function, name, source).is_some_and(|all| {
        matches!(&all[..], [only] if !only.mutable
            && only.declared.is_none_or(|kind| !text(kind, source).contains("mut ")))
    });
    if !fixed || (index.kind() == "range_expression" && !is_sequence(base, function, source)) {
        return false;
    }
    let holds =
        |condition: Node<'_>, outcome: bool| implies(condition, outcome, name, needed, source);

    let mut current = node;
    while let Some(parent) = current.parent().filter(|_| current.id() != function.id()) {
        let is_field = |field: &str| {
            parent
                .child_by_field_name(field)
                .is_some_and(|child| child.id() == current.id())
        };
        let known = match parent.kind() {
            "binary_expression" if is_field("right") => {
                let operator = parent
                    .child_by_field_name("operator")
                    .map(|operator| text(operator, source));
                parent
                    .child_by_field_name("left")
                    .is_some_and(|left| match operator {
                        Some("&&") => holds(left, true),
                        Some("||") => holds(left, false),
                        _ => false,
                    })
            }
            "if_expression" | "while_expression" => parent
                .child_by_field_name("condition")
                .is_some_and(|condition| {
                    if is_field("consequence") || is_field("body") {
                        holds(condition, true)
                    } else {
                        is_field("alternative") && holds(condition, false)
                    }
                }),
            "block" => {
                let mut cursor = parent.walk();
                let earlier: Vec<Node<'_>> = parent
                    .named_children(&mut cursor)
                    .take_while(|child| child.id() != current.id())
                    .collect();
                earlier.into_iter().any(|statement| {
                    early_exit(statement).is_some_and(|condition| holds(condition, false))
                })
            }
            _ => false,
        };
        if known {
            return true;
        }
        current = parent;
    }
    false
}

/// The condition of `if condition { ...; return }` with no `else`.
fn early_exit(statement: Node<'_>) -> Option<Node<'_>> {
    let branch = if statement.kind() == "expression_statement" {
        statement.named_child(0)?
    } else {
        statement
    };
    if branch.kind() != "if_expression" || branch.child_by_field_name("alternative").is_some() {
        return None;
    }
    let body = branch.child_by_field_name("consequence")?;
    let mut cursor = body.walk();
    let last = body
        .named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .last()?;
    let last = if last.kind() == "expression_statement" {
        last.named_child(0)?
    } else {
        last
    };
    matches!(
        last.kind(),
        "return_expression" | "break_expression" | "continue_expression"
    )
    .then(|| branch.child_by_field_name("condition"))
    .flatten()
}

/// Does `condition` being `outcome` mean that `name` has `needed` elements?
fn implies(condition: Node<'_>, outcome: bool, name: &str, needed: usize, source: &str) -> bool {
    match condition.kind() {
        "parenthesized_expression" => condition
            .named_child(0)
            .is_some_and(|inner| implies(inner, outcome, name, needed, source)),
        "unary_expression" if text(condition, source).starts_with('!') => condition
            .named_child(0)
            .is_some_and(|inner| implies(inner, !outcome, name, needed, source)),
        "call_expression" => {
            !outcome && needed <= 1 && compact(condition, source) == format!("{name}.is_empty()")
        }
        "binary_expression" => {
            let (Some(left), Some(operator), Some(right)) = (
                condition.child_by_field_name("left"),
                condition.child_by_field_name("operator"),
                condition.child_by_field_name("right"),
            ) else {
                return false;
            };
            let operator = text(operator, source);
            if operator == if outcome { "&&" } else { "||" } {
                return [left, right]
                    .into_iter()
                    .any(|side| implies(side, outcome, name, needed, source));
            }
            let (left, right) = (compact(left, source), compact(right, source));
            if outcome
                && needed <= 1
                && operator == "=="
                && left == format!("{name}.first()")
                && right.starts_with("Some(")
            {
                return true;
            }
            let length = format!("{name}.len()");
            let (operator, bound) = if left == length {
                (operator, right)
            } else if right == length {
                let mirrored = match operator {
                    "<" => ">",
                    "<=" => ">=",
                    ">" => "<",
                    ">=" => "<=",
                    other => other,
                };
                (mirrored, left)
            } else {
                return false;
            };
            let Ok(bound) = bound.parse::<usize>() else {
                return false;
            };
            let at_least = match (operator, outcome) {
                (">=" | "==", true) | ("<" | "!=", false) => bound,
                (">", true) | ("<=", false) => bound.saturating_add(1),
                _ => return false,
            };
            at_least >= needed
        }
        _ => false,
    }
}

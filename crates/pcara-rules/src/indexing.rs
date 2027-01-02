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
        || position_was_checked(node, base, index, function, source)
        || position_was_derived(node, base, index, function, source)
}

fn compact(node: Node<'_>, source: &str) -> String {
    text(node, source)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// The pattern of a `let`, parameter, `for` or match arm, without the guard
/// that follows it in `pattern if guard => ...`.
fn pattern_of(node: Node<'_>) -> Option<Node<'_>> {
    let pattern = node.child_by_field_name("pattern")?;
    if pattern.kind() == "match_pattern" {
        pattern.named_child(0)
    } else {
        Some(pattern)
    }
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
                pattern_of(node)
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
    if !is_fixed(name, function, source)
        || (index.kind() == "range_expression" && !is_sequence(base, function, source))
    {
        return false;
    }
    guarded(node, function, source, &|condition, outcome, _| {
        implies(condition, outcome, source, &|leaf, outcome| {
            shows_length(leaf, outcome, name, needed, source)
        })
    })
}

/// Does `name` have one binding whose length cannot change? Then whatever a
/// test showed about its length still holds at the index.
fn is_fixed(name: &str, function: Node<'_>, source: &str) -> bool {
    bindings(function, name, source).is_some_and(|all| {
        matches!(&all[..], [only] if !only.mutable
        && only.declared.is_none_or(|kind| !text(kind, source).contains("mut "))
        && only.value.is_none_or(|value| {
            let value_text = text(value, source);
            !value_text.contains("&mut ")
                && !value_text.contains("_mut(")
                // `let y = x` can hand over a `&mut` that `x` holds.
                && (value.kind() != "identifier"
                    || (value_text != name && is_fixed(value_text, function, source)))
        }))
    })
}

/// Is `node` only reached after a condition that `shows` accepts? It gets the
/// condition, its outcome, and the outermost repeated code around `node`.
fn guarded(
    node: Node<'_>,
    function: Node<'_>,
    source: &str,
    shows: &dyn Fn(Node<'_>, bool, Option<Node<'_>>) -> bool,
) -> bool {
    let mut repeated = None;
    let mut current = node;
    while let Some(parent) = current.parent().filter(|_| current.id() != function.id()) {
        let is_field = |field: &str| {
            parent
                .child_by_field_name(field)
                .is_some_and(|child| child.id() == current.id())
        };
        let holds = |condition: Node<'_>, outcome: bool| shows(condition, outcome, repeated);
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
            "match_arm" if is_field("value") => parent
                .child_by_field_name("pattern")
                .and_then(|pattern| pattern.child_by_field_name("condition"))
                .is_some_and(|condition| holds(condition, true)),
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
        if matches!(
            parent.kind(),
            "while_expression" | "loop_expression" | "for_expression" | "closure_expression"
        ) {
            repeated = Some(parent);
        }
        current = parent;
    }
    false
}

/// A position plus a constant: `i`, `i + 2` or `i as usize`.
struct Position<'s> {
    name: &'s str,
    expression: String,
    plus: usize,
}

fn position<'s>(node: Node<'_>, source: &'s str) -> Option<Position<'s>> {
    match node.kind() {
        "identifier" => Some(Position {
            name: text(node, source),
            expression: compact(node, source),
            plus: 0,
        }),
        "parenthesized_expression" => position(node.named_child(0)?, source),
        "type_cast_expression" => {
            let value = node.child_by_field_name("value")?;
            (value.kind() == "identifier").then(|| Position {
                name: text(value, source),
                expression: compact(node, source),
                plus: 0,
            })
        }
        "binary_expression" => {
            if text(node.child_by_field_name("operator")?, source) != "+" {
                return None;
            }
            let mut left = position(node.child_by_field_name("left")?, source)?;
            let right = text(node.child_by_field_name("right")?, source);
            left.plus = left.plus.checked_add(right.parse().ok()?)?;
            Some(left)
        }
        _ => None,
    }
}

/// The position in `x[i]`, or in the one-sided ranges `x[i..]` and `x[..i]`,
/// and whether it is a range.
fn indexed_position<'s>(index: Node<'_>, source: &'s str) -> Option<(Position<'s>, bool)> {
    if index.kind() != "range_expression" {
        return Some((position(index, source)?, false));
    }
    if index.named_child_count() != 1 || text(index, source).contains("..=") {
        return None;
    }
    Some((position(index.named_child(0)?, source)?, true))
}

/// `x[i]` where `i` was compared with `x.len()` and has not changed since, as
/// in `while i < x.len() { x[i] }`.
fn position_was_checked(
    node: Node<'_>,
    base: Node<'_>,
    index: Node<'_>,
    function: Node<'_>,
    source: &str,
) -> bool {
    let Some((wanted, is_range)) = indexed_position(index, source) else {
        return false;
    };
    if base.kind() != "identifier"
        || !is_fixed(text(base, source), function, source)
        || (is_range && !is_sequence(base, function, source))
    {
        return false;
    }
    let length = format!("{}.len()", text(base, source));
    // `tested` picks which `i + n` in a condition counts as proof.
    let shown = |allow_equal: bool, tested: &dyn Fn(usize) -> bool| {
        guarded(node, function, source, &|condition, outcome, repeated| {
            implies(condition, outcome, source, &|leaf, outcome| {
                below_length(leaf, outcome, &length, allow_equal, source).is_some_and(|found| {
                    found.expression == wanted.expression && tested(found.plus)
                })
            }) && !may_change(wanted.name, condition, node, repeated, function, source)
        })
    };
    // `i + 4 <= x.len()` also holds when `i + 4` wraps around to 0, so a larger
    // sum says something about a smaller one only once `i` itself is known.
    shown(is_range, &|plus| plus == wanted.plus)
        || (shown(false, &|plus| plus == 0) && shown(is_range, &|plus| plus >= wanted.plus))
}

/// The position that `condition` being `outcome` puts below `length`, or at
/// most at `length` when `allow_equal`.
fn below_length<'s>(
    condition: Node<'_>,
    outcome: bool,
    length: &str,
    allow_equal: bool,
    source: &'s str,
) -> Option<Position<'s>> {
    if condition.kind() != "binary_expression" {
        return None;
    }
    let left = condition.child_by_field_name("left")?;
    let right = condition.child_by_field_name("right")?;
    let operator = text(condition.child_by_field_name("operator")?, source);
    let (operator, tested) = if compact(right, source) == length {
        (operator, left)
    } else if compact(left, source) == length {
        (mirrored(operator), right)
    } else {
        return None;
    };
    let below = matches!((operator, outcome), ("<", true) | (">=", false));
    let at_most = matches!(
        (operator, outcome),
        ("<=" | "==", true) | (">" | "!=", false)
    );
    if below || (allow_equal && at_most) {
        position(tested, source)
    } else {
        None
    }
}

fn mirrored(operator: &str) -> &str {
    match operator {
        "<" => ">",
        "<=" => ">=",
        ">" => "<",
        ">=" => "<=",
        other => other,
    }
}

fn holds_node(outer: Node<'_>, inner: Node<'_>) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

/// Could `name` have a new value at `node`, after `condition` was tested? Code
/// in `repeated` can run again before `node`, so all of it counts.
fn may_change(
    name: &str,
    condition: Node<'_>,
    node: Node<'_>,
    repeated: Option<Node<'_>>,
    function: Node<'_>,
    source: &str,
) -> bool {
    let between = condition.end_byte()..node.start_byte();
    let mut changed = false;
    walk(function, |child, _| {
        // Another arm of a `match` around `node` does not run before it.
        let other_arm = child.parent().is_some_and(|arm| {
            arm.kind() == "match_arm"
                && arm.child_by_field_name("value").map(|value| value.id()) == Some(child.id())
                && !holds_node(arm, node)
                && arm.parent().is_some_and(|all| holds_node(all, node))
        });
        if other_arm && !repeated.is_some_and(|outer| holds_node(outer, child)) {
            return false;
        }
        let counts = between.contains(&child.start_byte())
            || repeated.is_some_and(|outer| {
                (outer.start_byte()..outer.end_byte()).contains(&child.start_byte())
            });
        if !counts {
            return true;
        }
        let touched = match child.kind() {
            "assignment_expression" | "compound_assignment_expr" => {
                child.child_by_field_name("left")
            }
            "reference_expression" if text(child, source).starts_with("&mut") => Some(child),
            "let_declaration" | "let_condition" | "match_arm" | "for_expression" => {
                pattern_of(child)
            }
            "closure_parameters" | "macro_invocation" => Some(child),
            _ => None,
        };
        changed |= touched.is_some_and(|part| identifiers(part, source).contains(&name));
        true
    });
    changed
}

/// Where the value that `name` has at `node` came from.
enum Origin<'t> {
    /// `let name = value`
    Value(Node<'t>),
    /// `Some(name)` taken from `value`, or `value?`
    Found(Node<'t>),
}

fn origin<'t>(name: &str, node: Node<'t>, function: Node<'t>, source: &str) -> Option<Origin<'t>> {
    let binds = |part: Node<'t>| {
        pattern_of(part).is_some_and(|pattern| identifiers(pattern, source).contains(&name))
    };
    let taken_from = |part: Node<'t>| {
        let pattern = compact(part.child_by_field_name("pattern")?, source);
        let value = part.child_by_field_name("value")?;
        let mut cursor = part.walk();
        let mutable = part
            .children(&mut cursor)
            .any(|child| child.kind() == "mutable_specifier");
        if mutable {
            None
        } else if pattern == format!("Some({name})") {
            Some(Origin::Found(value))
        } else if pattern != name {
            None
        } else if value.kind() == "try_expression" {
            value.named_child(0).map(Origin::Found)
        } else {
            Some(Origin::Value(value))
        }
    };
    let mut current = node;
    while let Some(parent) = current.parent().filter(|_| current.id() != function.id()) {
        match parent.kind() {
            "block" => {
                let mut cursor = parent.walk();
                let nearest = parent
                    .named_children(&mut cursor)
                    .take_while(|child| child.id() != current.id())
                    .filter(|child| child.kind() == "let_declaration" && binds(*child))
                    .last();
                if let Some(nearest) = nearest {
                    return taken_from(nearest);
                }
            }
            "if_expression" | "while_expression" => {
                let in_alternative = parent
                    .child_by_field_name("alternative")
                    .is_some_and(|other| other.id() == current.id());
                let condition = parent.child_by_field_name("condition")?;
                let mut matched = Vec::new();
                walk(condition, |child, _| {
                    if child.kind() == "let_condition" && binds(child) {
                        matched.push(child);
                    }
                    true
                });
                if !in_alternative && !matched.is_empty() {
                    return match matched[..] {
                        [only] if condition.id() != current.id() => taken_from(only),
                        _ => None,
                    };
                }
            }
            "match_arm" | "for_expression" if binds(parent) => return None,
            "closure_expression" => {
                let parameters = parent.child_by_field_name("parameters")?;
                if identifiers(parameters, source).contains(&name) {
                    // `value.map(|name| ...)`
                    let called = parent.parent()?.parent()?.child_by_field_name("function")?;
                    let method = text(called.child_by_field_name("field")?, source);
                    return (compact(parameters, source) == format!("|{name}|")
                        && matches!(method, "map" | "and_then"))
                    .then(|| called.child_by_field_name("value"))
                    .flatten()
                    .map(Origin::Found);
                }
            }
            _ => {}
        }
        current = parent;
    }
    None
}

/// The receiver, method name and arguments of `receiver.method(arguments)`.
fn method_call<'t, 's>(call: Node<'t>, source: &'s str) -> Option<(Node<'t>, &'s str, Node<'t>)> {
    let called = call.child_by_field_name("function")?;
    Some((
        called.child_by_field_name("value")?,
        text(called.child_by_field_name("field")?, source),
        call.child_by_field_name("arguments")?,
    ))
}

/// A position that was made from the value itself: capped with
/// `n.min(x.len())`, or the result of `x.find(..)` or `x.iter().position(..)`.
fn position_was_derived(
    node: Node<'_>,
    base: Node<'_>,
    index: Node<'_>,
    function: Node<'_>,
    source: &str,
) -> bool {
    let Some((wanted, is_range)) = indexed_position(index, source) else {
        return false;
    };
    // `x.as_bytes()[i]` reads the same positions as `x`.
    let (owner, as_bytes) = match method_call(base, source) {
        Some((receiver, "as_bytes", _)) => (receiver, true),
        _ => (base, false),
    };
    if owner.kind() != "identifier"
        || wanted.expression != wanted.name
        || !is_fixed(text(owner, source), function, source)
    {
        return false;
    }
    let name = text(owner, source);
    match origin(wanted.name, node, function, source) {
        Some(Origin::Value(value)) => {
            is_range
                && wanted.plus == 0
                && is_sequence(owner, function, source)
                && method_call(value, source).is_some_and(|(_, method, arguments)| {
                    method == "min" && compact(arguments, source) == format!("({name}.len())")
                })
        }
        Some(Origin::Found(value)) => {
            let Some((receiver, method, arguments)) = method_call(value, source) else {
                return false;
            };
            let receiver = compact(receiver, source);
            // How many bytes or items are known to be there, and whether the
            // text can be cut after each of them.
            let found = match method {
                "position" | "rposition" if receiver == format!("{name}.iter()") => Some(1),
                "find" | "rfind" if receiver == name => arguments
                    .named_child(0)
                    .and_then(|p| ascii_width(p, source)),
                _ => None,
            };
            let searched = matches!(method, "find" | "rfind") && receiver == name;
            if is_range {
                // A search result is always a valid place to cut.
                (wanted.plus == 0 && searched) || found.is_some_and(|width| wanted.plus <= width)
            } else {
                (as_bytes || !searched) && found.is_some_and(|width| wanted.plus < width)
            }
        }
        None => false,
    }
}

/// The length of the text that a search pattern matches, when it is the same
/// for every match and plain ASCII.
fn ascii_width(pattern: Node<'_>, source: &str) -> Option<usize> {
    let literal = text(pattern, source);
    match pattern.kind() {
        "string_literal" => {
            let inner = literal.strip_prefix('"')?.strip_suffix('"')?;
            (inner.is_ascii() && !inner.contains('\\')).then_some(inner.len())
        }
        "char_literal" => {
            let inner = literal.strip_prefix('\'')?.strip_suffix('\'')?;
            let plain = inner.len() == 1 && inner.is_ascii();
            let escaped = matches!(
                inner,
                "\\n" | "\\r" | "\\t" | "\\0" | "\\\\" | "\\'" | "\\\""
            );
            (plain || escaped).then_some(1)
        }
        "array_expression" => {
            let mut cursor = pattern.walk();
            let mut characters = pattern.named_children(&mut cursor).peekable();
            characters.peek()?;
            characters
                .all(|one| one.kind() == "char_literal" && ascii_width(one, source) == Some(1))
                .then_some(1)
        }
        "reference_expression" => ascii_width(pattern.child_by_field_name("value")?, source)
            .filter(|_| text(pattern, source).starts_with("&[")),
        _ => None,
    }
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

/// Does `condition` being `outcome` mean that one of its parts, with the
/// outcome it must then have, satisfies `shows`?
fn implies(
    condition: Node<'_>,
    outcome: bool,
    source: &str,
    shows: &dyn Fn(Node<'_>, bool) -> bool,
) -> bool {
    let any = |outcome: bool| {
        let mut cursor = condition.walk();
        let parts: Vec<Node<'_>> = condition.named_children(&mut cursor).collect();
        parts
            .into_iter()
            .any(|part| implies(part, outcome, source, shows))
    };
    match condition.kind() {
        "parenthesized_expression" => any(outcome),
        "let_chain" => outcome && any(true),
        "unary_expression" if text(condition, source).starts_with('!') => any(!outcome),
        "binary_expression"
            if condition
                .child_by_field_name("operator")
                .is_some_and(|operator| {
                    text(operator, source) == if outcome { "&&" } else { "||" }
                }) =>
        {
            any(outcome)
        }
        _ => shows(condition, outcome),
    }
}

/// Does `condition` being `outcome` mean that `name` has `needed` elements?
fn shows_length(
    condition: Node<'_>,
    outcome: bool,
    name: &str,
    needed: usize,
    source: &str,
) -> bool {
    match condition.kind() {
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
                (mirrored(operator), left)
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

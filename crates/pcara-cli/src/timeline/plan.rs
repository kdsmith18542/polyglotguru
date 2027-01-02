//! Checklist progress for `pcara timeline`: how many `- [x]` and `- [ ]` items
//! a plan file held at each commit, and what happened to them in between.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

/// Looked for in the repository root, in this order, when no `--plan` is given.
pub(super) const DEFAULT_FILES: [&str; 4] = ["plan.md", "todo.md", "roadmap.md", "tasks.md"];
/// Item text is only shown to people; longer items are cut, not rejected.
const MAX_ITEM_CHARS: usize = 200;
/// A reworded item must keep at least this many opening words, and this many
/// characters in them, so that "Add tests for ..." alone matches nothing.
const SAME_WORDS: usize = 4;
const SAME_CHARS: usize = 20;
/// Bounds the comparison of items that all start alike.
const MAX_ALIKE: usize = 200;

/// How often one item text appears, done and not done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Count {
    done: usize,
    todo: usize,
}

/// The checklist items in a plan, by their text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Items(BTreeMap<String, Count>);

/// What one commit did to the plan. An item is recognised by its text or, when
/// that changed, by its opening words.
#[derive(Debug, Default, PartialEq, Serialize)]
pub(super) struct PlanChanges {
    /// Ticked off in this commit.
    pub(super) completed: Vec<String>,
    /// Ticked before, and unticked in this commit.
    pub(super) reopened: Vec<String>,
    /// Same opening words and same tick, other text. Shows the new text.
    pub(super) reworded: Vec<String>,
    /// New items, whether already ticked or not.
    pub(super) added: Vec<String>,
    /// How many of `added` were already ticked.
    pub(super) added_done: usize,
    /// Gone without a commit that shows them ticked.
    pub(super) dropped: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct PlanStep {
    pub(super) done: usize,
    pub(super) todo: usize,
    pub(super) changes: PlanChanges,
}

impl Items {
    /// Add the task-list items in `text`. `[~]` and `[/]`, often used for
    /// unfinished work, count as to do. Fenced code is skipped.
    pub(super) fn read(&mut self, text: &str) {
        let mut fence: Option<(char, usize)> = None;
        for line in text.lines() {
            let line = line.trim_start_matches(|ch: char| ch == '>' || ch.is_whitespace());
            if let Some(mark) = line.chars().next().filter(|ch| matches!(ch, '`' | '~')) {
                let length = line.chars().take_while(|ch| *ch == mark).count();
                match fence {
                    None if length >= 3 => {
                        fence = Some((mark, length));
                        continue;
                    }
                    Some((open, least)) if open == mark && length >= least => {
                        fence = None;
                        continue;
                    }
                    _ => {}
                }
            }
            if fence.is_some() {
                continue;
            }
            if let Some((done, item)) = task(line) {
                let count = self.0.entry(item).or_default();
                if done {
                    count.done += 1;
                } else {
                    count.todo += 1;
                }
            }
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn totals(&self) -> (usize, usize) {
        self.0.values().fold((0, 0), |(done, todo), count| {
            (done + count.done, todo + count.todo)
        })
    }

    fn changes_since(&self, before: &Items) -> PlanChanges {
        let mut changes = PlanChanges::default();
        // Items whose exact text is in only one of the two plans.
        let (mut gone, mut new) = (Vec::new(), Vec::new());
        let texts = before
            .0
            .keys()
            .chain(self.0.keys().filter(|text| !before.0.contains_key(*text)));
        for text in texts {
            let old = before.0.get(text).copied().unwrap_or_default();
            let now = self.0.get(text).copied().unwrap_or_default();
            let completed = now.done.saturating_sub(old.done).min(old.todo);
            let reopened = now.todo.saturating_sub(old.todo).min(old.done);
            let repeat = |times| std::iter::repeat_n(text.clone(), times);
            changes.completed.extend(repeat(completed));
            changes.reopened.extend(repeat(reopened));
            // What the old plan would hold after those ticks.
            let done = old.done + completed - reopened;
            let todo = old.todo + reopened - completed;
            for (is_done, was, is) in [(true, done, now.done), (false, todo, now.todo)] {
                gone.extend(repeat(was.saturating_sub(is)).map(|text| (is_done, text)));
                new.extend(repeat(is.saturating_sub(was)).map(|text| (is_done, text)));
            }
        }

        let (mut gone_left, mut new_left) = (vec![true; gone.len()], vec![true; new.len()]);
        for (old, now) in same_openings(&gone, &new) {
            gone_left[old] = false;
            new_left[now] = false;
            let list = match (gone[old].0, new[now].0) {
                (false, true) => &mut changes.completed,
                (true, false) => &mut changes.reopened,
                _ => &mut changes.reworded,
            };
            list.push(new[now].1.clone());
        }
        for ((done, text), left) in gone.into_iter().zip(gone_left) {
            if left && !done {
                changes.dropped.push(text);
            }
        }
        for ((done, text), left) in new.into_iter().zip(new_left) {
            if left {
                changes.added_done += usize::from(done);
                changes.added.push(text);
            }
        }
        changes
    }
}

/// Pair items that open with the same words, longest match first.
fn same_openings(gone: &[(bool, String)], new: &[(bool, String)]) -> Vec<(usize, usize)> {
    fn by_opening(items: &[(bool, String)]) -> BTreeMap<Vec<&str>, Vec<usize>> {
        let mut groups: BTreeMap<Vec<&str>, Vec<usize>> = BTreeMap::new();
        for (index, (_, text)) in items.iter().enumerate() {
            let words: Vec<&str> = text.split(' ').take(SAME_WORDS).collect();
            let chars = words.join(" ").chars().count();
            if words.len() == SAME_WORDS && chars >= SAME_CHARS {
                let group = groups.entry(words).or_default();
                if group.len() < MAX_ALIKE {
                    group.push(index);
                }
            }
        }
        groups
    }
    let new_groups = by_opening(new);
    let mut pairs = Vec::new();
    for (opening, old_group) in by_opening(gone) {
        let Some(new_group) = new_groups.get(&opening) else {
            continue;
        };
        let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
        for &old in &old_group {
            for &now in new_group {
                let shared = gone[old]
                    .1
                    .split(' ')
                    .zip(new[now].1.split(' '))
                    .take_while(|(a, b)| a == b)
                    .count();
                candidates.push((shared, old, now));
            }
        }
        candidates.sort_by_key(|&(shared, old, now)| (std::cmp::Reverse(shared), old, now));
        let (mut used_old, mut used_new) = (BTreeSet::new(), BTreeSet::new());
        for (_, old, now) in candidates {
            if !used_old.contains(&old) && !used_new.contains(&now) {
                used_old.insert(old);
                used_new.insert(now);
                pairs.push((old, now));
            }
        }
    }
    pairs
}

/// `- [x] text` -> (true, `text`).
fn task(line: &str) -> Option<(bool, String)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = if digits == 0 {
        line.strip_prefix(['-', '*', '+'])?
    } else {
        line[digits..].strip_prefix(['.', ')'])?
    };
    let rest = rest
        .strip_prefix([' ', '\t'])?
        .trim_start()
        .strip_prefix('[')?;
    let mut chars = rest.chars();
    let done = match chars.next()? {
        'x' | 'X' => true,
        ' ' | '~' | '/' => false,
        _ => return None,
    };
    let text = chars.as_str().strip_prefix(']')?;
    // `[x](url)` is a link, not a task.
    if !text.starts_with(char::is_whitespace) {
        return None;
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_ITEM_CHARS)
        .collect();
    (!text.is_empty()).then_some((done, text))
}

/// Follows the plan from one commit to the next.
#[derive(Default)]
pub(super) struct PlanTracker(Option<Items>);

impl PlanTracker {
    /// `None` when the commit has no plan. The first plan seen is the starting
    /// point, so it has no changes.
    pub(super) fn step(&mut self, items: Option<Items>) -> Option<PlanStep> {
        let items = items?;
        let (done, todo) = items.totals();
        let changes = self
            .0
            .as_ref()
            .map(|before| items.changes_since(before))
            .unwrap_or_default();
        self.0 = Some(items);
        Some(PlanStep {
            done,
            todo,
            changes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(text: &str) -> Items {
        let mut items = Items::default();
        items.read(text);
        items
    }

    #[test]
    fn reads_task_lists_and_nothing_else() {
        let plan = items(
            "# Plan\n- [x] one\n* [X] two\n  1. [ ] three\n> - [~] four\n+ [/] five\n\
             - [x](https://example.com) link\n- [-] cancelled\n- [?] odd\n- plain\n[ ] bare\n-[ ] tight\n\
             ```md\n- [ ] in code\n~~~\n```\n~~~~\n```\n- [ ] in tildes\n~~~\n~~~~\n- [ ] six\n- [ ]\n",
        );
        assert_eq!(plan.totals(), (2, 4));
        assert!(items("no list here").is_empty());
    }

    #[test]
    fn long_and_unusual_text_is_cut_safely() {
        let plan = items(&format!(
            "- [ ] {}\r\n- [ ] a\u{1b}[31mb\n",
            "é".repeat(900)
        ));
        let longest = plan.0.keys().map(|text| text.chars().count()).max();
        assert_eq!(longest, Some(MAX_ITEM_CHARS));
        assert!(plan.0.keys().all(|text| !text.contains('\u{1b}')));
    }

    #[test]
    fn tells_finished_items_from_dropped_ones() {
        let mut tracker = PlanTracker::default();
        let first = tracker
            .step(Some(items("- [ ] a\n- [ ] b\n- [x] c\n- [x] d\n")))
            .expect("plan");
        assert_eq!((first.done, first.todo), (2, 2));
        assert_eq!(first.changes, PlanChanges::default());

        // A commit without the plan does not reset the comparison.
        assert_eq!(tracker.step(None), None);

        // a is finished, b is deleted, c is reopened, d is tidied away, e is new.
        let second = tracker
            .step(Some(items("- [x] a\n- [ ] c\n- [ ] e\n")))
            .expect("plan");
        assert_eq!((second.done, second.todo), (1, 2));
        assert_eq!(second.changes.completed, ["a"]);
        assert_eq!(second.changes.reopened, ["c"]);
        assert_eq!(second.changes.added, ["e"]);
        assert_eq!(second.changes.dropped, ["b"]);
    }

    #[test]
    fn repeated_items_are_counted_separately() {
        let before = items("- [ ] test\n- [ ] test\n- [ ] test\n");
        let after = items("- [x] test\n- [ ] test\n");
        let changes = after.changes_since(&before);
        assert_eq!(changes.completed.len(), 1);
        assert_eq!(changes.dropped.len(), 1);
        assert!(changes.added.is_empty() && changes.reopened.is_empty());
    }

    #[test]
    fn an_item_reworded_while_ticking_it_is_finished_not_dropped() {
        let before = items(
            "- [ ] **Phase C — economics:** write the schedule\n- [ ] Update the external zk program soon\n\
             - [x] Write the deployment guide for testnet\n- [ ] Write the deployment guide for mainnet\n\
             - [ ] Add unit tests for a\n",
        );
        let after = items(
            "- [x] **Phase C — economics:** done, see the report\n- [ ] Update the external zk program later\n\
             - [x] Write the deployment guide for testnet users\n- [x] Write the deployment guide for mainnet (done)\n\
             - [x] Add unit tests for b\n",
        );
        let changes = after.changes_since(&before);
        assert_eq!(
            changes.completed,
            [
                "**Phase C — economics:** done, see the report",
                "Write the deployment guide for mainnet (done)",
            ]
        );
        assert_eq!(
            changes.reworded,
            [
                "Update the external zk program later",
                "Write the deployment guide for testnet users",
            ]
        );
        // Four short, common words are not enough to call them the same item.
        assert_eq!(changes.added, ["Add unit tests for b"]);
        assert_eq!(changes.added_done, 1);
        assert_eq!(changes.dropped, ["Add unit tests for a"]);
    }

    #[test]
    fn many_items_that_start_alike_stay_fast() {
        let list = |end: &str| {
            (0..60_000)
                .map(|n| format!("- [ ] Implement the next component number {n}{end}\n"))
                .collect::<String>()
        };
        let started = std::time::Instant::now();
        let changes = items(&list(" b")).changes_since(&items(&list(" a")));
        assert_eq!(changes.reworded.len(), MAX_ALIKE);
        assert!(started.elapsed().as_secs() < 20);
    }

    #[test]
    fn moving_an_item_changes_nothing() {
        let before = items("- [ ] a\n- [x] b\n");
        let after = items("## Done\n- [x] b\n## Next\n  * [ ]   a\n");
        assert_eq!(after.changes_since(&before), PlanChanges::default());
    }
}

# Findings timeline

> **Experimental.** The command, its options and the JSON format may change.
> `timeline.json` has no published schema yet.

`pcara timeline` runs the [open rules](../README.md#what-it-does) over a series
of commits and shows which findings each one added, cleared or carried. Use it
to see whether a project, such as one written with an AI coding tool, is
getting better or worse from one iteration to the next.

```sh
pcara timeline path/to/repo --allow-partial
pcara timeline . --rev v1.0..HEAD --max-count 100 --exclude fixtures --allow-partial
```

It prints a table and writes two files to `pcara-timeline`, or to `--output`:

| File | Contents |
|---|---|
| `timeline.html` | Charts and a table, in one offline page |
| `timeline.json` | Every commit with its counts and the findings that changed |

## What the columns mean

| Column | Meaning |
|---|---|
| Open | Findings present after this commit |
| Added | New in this commit |
| Cleared | No longer reported, and the file still exists |
| Deleted | Gone because the file was deleted |
| Moved | The same finding in a renamed file; not counted as added |
| Back | Added findings that an earlier commit in the timeline had cleared |

The first commit is the starting point, so it has no changes. If a file could
not be checked, its findings stay open and are listed as `unverified`.

## Plan progress

If the project keeps a Markdown checklist, the timeline also shows how many
items were done and still to do at each commit. This works for any language.

Without `--plan`, it uses the first of `PLAN.md`, `TODO.md`, `ROADMAP.md` and
`TASKS.md` in the repository root that has checklist items in the newest commit.

```sh
pcara timeline . --plan docs/plan.md --plan docs/next.md --allow-partial
```

| Written as | Counts as |
|---|---|
| `- [x]` | Done |
| `- [ ]`, `- [~]`, `- [/]` | To do |
| Anything else, or inside a code block | Ignored |

`*`, `+` and numbered lists work too.

For each commit, `timeline.json` lists the items that were `completed`,
`reopened`, `reworded`, `added` or `dropped` (removed without being ticked), and
`added_done` counts new items that were already ticked. That separates finished
work from a rewritten plan: both make the to-do count fall.

## Options

- `--rev` takes a branch, a commit or a range. Only the first-parent line is
  followed, so a merged branch counts as one iteration.
- `--max-count` sets how many of the newest commits to check: 20 by default,
  500 at most.
- `--min-severity` is `low` by default, which leaves out most inventory
  findings.
- `--exclude` leaves out a file or directory and can be repeated.
- `--plan` names a checklist to follow and can be repeated.

Commits are read from Git's object database into a private temporary directory.
Nothing is checked out, no hook or filter runs, and your working tree is not
touched.

## Limits

- "Cleared" is not proof of a fix. The code may have been rewritten so that the
  rule no longer sees it.
- Only Rust and Solidity have bug rules. For other languages an empty timeline
  says nothing; the table ends with how many files the bug rules covered.
- Every commit is checked with the rules in the installed version, so results
  from different `pcara` versions are not comparable.
- Plan items are matched by their text or, when that changed, by at least their
  first four words (20 characters or more). An item rewritten from the start
  counts as dropped and added, and one ticked and deleted in the same commit
  counts as dropped.
- A ticked item is the author's claim; PCARA does not check the work.
- It reports history only. Plans grow and get rewritten, so it does not estimate
  the time or the number of iterations left.

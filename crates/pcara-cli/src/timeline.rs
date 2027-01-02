//! `pcara timeline` (experimental): run the open rules over a series of commits
//! and record which findings each one added, cleared or carried.
//!
//! Commits are read from Git's object database with plumbing commands and
//! written to a private temporary directory. Nothing is checked out, so
//! repository hooks, filters and attributes never run, and the user's working
//! tree and index are not touched.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use pcara_core::{scan_with_cache, ScanConfig};
use pcara_export::{write_bytes_file, ExportError};
use pcara_rules::{CheckReport, Severity};
use pcara_store::Workspace;
use serde::Serialize;

use plan::{Items, PlanStep, PlanTracker};

use super::{
    canonicalize_output, read_source, CliError, CLI_STACK_SIZE_BYTES, EXIT_OK, EXIT_PARTIAL,
};

mod plan;

const TIMELINE_VERSION: &str = "0.2.0";
/// Enough to help without taking over the machine.
const MAX_WORKERS: usize = 4;
const SEVERITIES: [&str; 5] = ["critical", "high", "medium", "low", "info"];

const LIMITS: &[&str] = &[
    "`cleared` means a rule stopped reporting the finding. The code may be fixed, rewritten or hidden from the rule.",
    "Zero open findings does not mean the code is secure. Check `bug_rule_files` against `source_files`.",
    "All commits are checked with the rules in this pcara version, not the rules that existed at the time.",
    "A moved finding is matched only when its old file is gone, its new file is new and the triggering text is unchanged.",
];

const PLAN_LIMITS: &[&str] = &[
    "Plan items are matched by their text, or by their opening words when reworded. An item rewritten from the start counts as removed and added.",
    "A ticked item is the author's claim. PCARA does not check that the work was done.",
    "Plans grow and get rewritten, so the items left do not say how much time is left.",
];

#[derive(Debug, clap::Args)]
pub(crate) struct TimelineArgs {
    /// Root of a Git repository.
    path: PathBuf,
    /// Branch, commit or range to follow, such as `main` or `v1.0..HEAD`.
    #[arg(long, default_value = "HEAD")]
    rev: String,
    /// Newest commits to check. Merged branches count as one commit.
    #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=500))]
    max_count: u32,
    /// Ignore findings below this severity. `info` adds inventory findings.
    #[arg(long, value_name = "SEVERITY", default_value = "low", value_parser = ["info", "low", "medium", "high", "critical"])]
    min_severity: String,
    /// Leave out a file or directory, relative to the root. Repeatable.
    #[arg(long, value_name = "PATH")]
    exclude: Vec<String>,
    /// Markdown checklist to follow, relative to the root. Repeatable. Without
    /// it, the first of PLAN.md, TODO.md, ROADMAP.md and TASKS.md in the root
    /// that has `- [ ]` items is used.
    #[arg(long, value_name = "PATH")]
    plan: Vec<String>,
    /// Directory to write timeline.json and timeline.html into.
    #[arg(long, value_name = "DIR", default_value = "pcara-timeline")]
    output: PathBuf,
    /// Overwrite an earlier timeline in the output directory.
    #[arg(long)]
    force: bool,
    /// Print the timeline as JSON instead of a table.
    #[arg(long)]
    json: bool,
    /// Exit 0 even when some files were only partially analysed.
    #[arg(long)]
    allow_partial: bool,
    /// Maximum size of one file in bytes.
    #[arg(long, default_value_t = pcara_project::DEFAULT_MAX_FILE_SIZE_BYTES)]
    max_file_size: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Tracked {
    finding_id: String,
    rule_id: String,
    severity: &'static str,
    path: String,
    line: u64,
    message: String,
    #[serde(skip)]
    snippet: String,
}

#[derive(Debug, Serialize)]
struct Moved {
    from: Tracked,
    to: Tracked,
}

/// What one commit changed, compared with the commit before it.
#[derive(Debug, Default, Serialize)]
struct Changes {
    added: Vec<Tracked>,
    /// IDs in `added` that an earlier commit in this timeline had cleared.
    reintroduced: Vec<String>,
    cleared: Vec<Tracked>,
    removed_with_file: Vec<Tracked>,
    moved: Vec<Moved>,
    /// Still counted as open, because their file could not be checked.
    unverified: Vec<Tracked>,
}

#[derive(Debug, Serialize)]
struct Iteration {
    commit: String,
    committed_at: String,
    subject: String,
    /// The first commit only sets the starting point; its changes are empty.
    baseline: bool,
    open: usize,
    open_by_severity: BTreeMap<&'static str, usize>,
    source_files: u64,
    /// Source files in a language that has bug rules, not only inventory.
    bug_rule_files: u64,
    unchecked_files: Vec<String>,
    partial_files: usize,
    changes: Changes,
    /// Checklist progress; `null` when this commit has no plan file.
    plan: Option<PlanStep>,
}

#[derive(Debug, Serialize)]
struct Timeline {
    schema_version: &'static str,
    experimental: bool,
    pcara_version: &'static str,
    repository: String,
    rev: String,
    min_severity: String,
    excluded: Vec<String>,
    plan_files: Vec<String>,
    iterations: Vec<Iteration>,
    limits: Vec<&'static str>,
}

/// Follows findings from one commit to the next.
#[derive(Default)]
struct Tracker {
    started: bool,
    open: BTreeMap<String, Tracked>,
    paths: BTreeSet<String>,
    cleared_before: BTreeSet<String>,
}

impl Tracker {
    fn step(
        &mut self,
        current: BTreeMap<String, Tracked>,
        paths: BTreeSet<String>,
        unchecked: &BTreeSet<String>,
    ) -> Changes {
        let mut changes = Changes::default();
        if !self.started {
            self.started = true;
            self.open = current;
            self.paths = paths;
            return changes;
        }
        let previous = std::mem::replace(&mut self.open, current.clone());
        let mut added: BTreeMap<String, Tracked> = current
            .into_iter()
            .filter(|(id, _)| !previous.contains_key(id))
            .collect();

        for (id, finding) in previous {
            if self.open.contains_key(&id) {
                continue;
            }
            if unchecked.contains(&finding.path) {
                self.open.insert(id, finding.clone());
                changes.unverified.push(finding);
                continue;
            }
            if paths.contains(&finding.path) {
                self.cleared_before.insert(id);
                changes.cleared.push(finding);
                continue;
            }
            let target = added
                .iter()
                .find(|(_, candidate)| {
                    candidate.rule_id == finding.rule_id
                        && candidate.snippet == finding.snippet
                        && !self.paths.contains(&candidate.path)
                })
                .map(|(id, _)| id.clone());
            if let Some(to) = target.and_then(|id| added.remove(&id)) {
                changes.moved.push(Moved { from: finding, to });
            } else {
                self.cleared_before.insert(id);
                changes.removed_with_file.push(finding);
            }
        }
        changes.reintroduced = added
            .keys()
            .filter(|id| self.cleared_before.contains(*id))
            .cloned()
            .collect();
        changes.added = added.into_values().collect();
        self.paths = paths;
        changes
    }
}

/// A private directory, deleted when dropped.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new() -> Result<Self, CliError> {
        let mut random = [0u8; 16];
        getrandom::fill(&mut random)
            .map_err(|error| CliError::Query(format!("no system randomness: {error}")))?;
        let path = std::env::temp_dir()
            .canonicalize()?
            .join(format!("pcara-timeline-{}", hex::encode(random)));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path)?;
        Ok(Self(path))
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(root)
        .args(["-c", "core.fsmonitor=false"])
        // Never contact a partial clone's remote, and read objects as committed.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .stdin(Stdio::null());
    command
}

fn git_output(root: &Path, args: &[&str]) -> Result<Vec<u8>, CliError> {
    let output = git(root)
        .args(args)
        .output()
        .map_err(|error| CliError::Query(format!("could not run git: {error}")))?;
    if !output.status.success() {
        return Err(CliError::Usage(format!(
            "git {} failed: {}",
            args.first().copied().unwrap_or_default(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

struct Commit {
    sha: String,
    committed_at: String,
    subject: String,
}

/// Commits on the first-parent line, oldest first.
fn commits(root: &Path, rev: &str, max_count: u32) -> Result<Vec<Commit>, CliError> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(CliError::Usage(format!("invalid --rev `{rev}`")));
    }
    let count = format!("--max-count={max_count}");
    let output = git_output(
        root,
        &[
            "rev-list",
            "--first-parent",
            &count,
            "--format=%H%x09%cI%x09%s",
            rev,
            "--",
        ],
    )?;
    let mut commits: Vec<Commit> = String::from_utf8_lossy(&output)
        .lines()
        .filter_map(|line| {
            // `commit <sha>` header lines have no tab before the subject.
            let mut fields = line.splitn(3, '\t');
            Some(Commit {
                sha: fields.next()?.to_string(),
                committed_at: fields.next()?.to_string(),
                subject: fields
                    .next()?
                    .chars()
                    .map(|ch| if ch.is_control() { ' ' } else { ch })
                    .collect(),
            })
        })
        .collect();
    commits.reverse();
    Ok(commits)
}

struct Blob {
    oid: String,
    size: u64,
}

/// Regular files in a commit. Symbolic links and submodules are left out.
fn tree(root: &Path, commit: &str) -> Result<BTreeMap<String, Blob>, CliError> {
    let output = git_output(root, &["ls-tree", "-r", "-l", "-z", "--full-tree", commit])?;
    let mut files = BTreeMap::new();
    for entry in output.split(|byte| *byte == 0) {
        let Ok(entry) = std::str::from_utf8(entry) else {
            continue;
        };
        let Some((meta, path)) = entry.split_once('\t') else {
            continue;
        };
        let meta: Vec<&str> = meta.split_whitespace().collect();
        if let [mode, "blob", oid, size] = meta[..] {
            if mode != "120000" {
                files.insert(
                    path.to_string(),
                    Blob {
                        oid: oid.to_string(),
                        // A missing blob has no size; reading it then fails.
                        size: size.parse().unwrap_or(0),
                    },
                );
            }
        }
    }
    Ok(files)
}

/// One `git cat-file --batch` process that serves every blob.
struct BlobReader {
    child: Child,
    requests: Option<ChildStdin>,
    replies: BufReader<ChildStdout>,
}

impl BlobReader {
    fn new(root: &Path) -> Result<Self, CliError> {
        let mut child = git(root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let requests = child.stdin.take();
        let replies = child
            .stdout
            .take()
            .ok_or_else(|| CliError::Query("git cat-file has no output".to_string()))?;
        Ok(Self {
            child,
            requests,
            replies: BufReader::new(replies),
        })
    }

    /// `None` when the object is not in the local repository.
    fn read(&mut self, oid: &str) -> Result<Option<Vec<u8>>, CliError> {
        if let Some(requests) = self.requests.as_mut() {
            writeln!(requests, "{oid}")?;
            requests.flush()?;
        }
        let mut header = String::new();
        if self.replies.read_line(&mut header)? == 0 {
            return Err(CliError::Query(
                "git cat-file stopped unexpectedly".to_string(),
            ));
        }
        let fields: Vec<&str> = header.split_whitespace().collect();
        let [_, "blob", size] = fields[..] else {
            return Ok(None);
        };
        let size: usize = size
            .parse()
            .map_err(|_| CliError::Query("unexpected git cat-file reply".to_string()))?;
        // The reply ends with a newline that is not part of the blob.
        let mut bytes = vec![0; size + 1];
        self.replies.read_exact(&mut bytes)?;
        bytes.pop();
        Ok(Some(bytes))
    }
}

impl Drop for BlobReader {
    fn drop(&mut self) {
        // Closing its input makes git exit.
        self.requests = None;
        let _ = self.child.wait();
    }
}

/// Whether a path from a Git tree is safe to create below a directory. Trees
/// are untrusted: a crafted one can hold `..` or, on Windows, drive names.
fn is_safe_path(path: &str) -> bool {
    path.split('/').all(|part| {
        let stem = part.split('.').next().unwrap_or_default();
        !matches!(part, "" | "." | "..")
            && !part.eq_ignore_ascii_case(".git")
            && !part.contains('\0')
            && !(cfg!(windows)
                && (part.contains(['\\', ':', '<', '>', '"', '|', '?', '*'])
                    || part.ends_with(['.', ' '])
                    || ["con", "prn", "aux", "nul"].contains(&stem.to_ascii_lowercase().as_str())
                    || (stem.len() == 4
                        && ["com", "lpt"].iter().any(|device| {
                            stem.get(..3)
                                .is_some_and(|s| s.eq_ignore_ascii_case(device))
                        }))))
    })
}

fn is_excluded(path: &str, excluded: &[String]) -> bool {
    excluded.iter().any(|prefix| {
        path.strip_prefix(prefix.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

/// The scratch copy of a commit, updated in place from commit to commit.
struct Checkout {
    root: PathBuf,
    written: BTreeMap<String, String>,
}

impl Checkout {
    /// Returns the paths that could not be written.
    fn update(
        &mut self,
        files: &BTreeMap<String, Blob>,
        blobs: &mut BlobReader,
        max_file_size: u64,
    ) -> Result<BTreeSet<String>, CliError> {
        let stale: Vec<String> = self
            .written
            .iter()
            .filter(|(path, oid)| files.get(*path).is_none_or(|blob| blob.oid != **oid))
            .map(|(path, _)| path.clone())
            .collect();
        for path in stale {
            let target = self.root.join(&path);
            std::fs::remove_file(&target)?;
            self.written.remove(&path);
            // A directory may become a file in the next commit.
            let mut parent = target.parent();
            while let Some(directory) = parent.filter(|directory| *directory != self.root) {
                if std::fs::remove_dir(directory).is_err() {
                    break;
                }
                parent = directory.parent();
            }
        }
        let mut unwritten = BTreeSet::new();
        for (path, blob) in files {
            if self.written.contains_key(path) {
                continue;
            }
            let bytes = if blob.size > max_file_size || !is_safe_path(path) {
                None
            } else {
                blobs.read(&blob.oid)?
            };
            // `create_new` also refuses names that differ only by case on
            // file systems that cannot hold both.
            let done = bytes.is_some_and(|bytes| {
                let target = self.root.join(path);
                target
                    .parent()
                    .is_some_and(|parent| std::fs::create_dir_all(parent).is_ok())
                    && std::fs::File::create_new(&target)
                        .and_then(|mut file| file.write_all(&bytes))
                        .is_ok()
            });
            if done {
                self.written.insert(path.clone(), blob.oid.clone());
            } else {
                unwritten.insert(path.clone());
            }
        }
        Ok(unwritten)
    }
}

fn tracked_findings(report: &CheckReport, min_severity: Severity) -> BTreeMap<String, Tracked> {
    report
        .findings
        .iter()
        .filter(|finding| finding.severity >= min_severity)
        .map(|finding| {
            (
                finding.finding_id.clone(),
                Tracked {
                    finding_id: finding.finding_id.clone(),
                    rule_id: finding.rule_id.clone(),
                    severity: finding.severity.as_str(),
                    path: finding.path.clone(),
                    line: u64::from(finding.range.start_line.max(1)),
                    message: finding.message.clone(),
                    snippet: finding.snippet.clone(),
                },
            )
        })
        .collect()
}

/// Languages with at least one rule that looks for bugs, not inventory.
fn bug_rule_languages(report: &CheckReport) -> BTreeSet<&str> {
    report
        .rules
        .iter()
        .filter(|rule| rule.default_severity > Severity::Info)
        .flat_map(|rule| rule.languages.iter().map(String::as_str))
        .collect()
}

/// The rule results for one commit, before comparison with its neighbours.
struct Checked {
    findings: BTreeMap<String, Tracked>,
    paths: BTreeSet<String>,
    unchecked: BTreeSet<String>,
    source_files: u64,
    bug_rule_files: u64,
    partial_files: usize,
    plan: Option<Items>,
}

/// What to check in each commit.
struct Scope<'a> {
    excluded: &'a [String],
    plan_files: &'a [String],
    min_severity: Severity,
    max_file_size: u64,
}

/// The checklist items of a commit, or `None` without a readable plan file.
fn read_plan(
    files: &BTreeMap<String, Blob>,
    plan_files: &[String],
    blobs: &mut BlobReader,
    max_file_size: u64,
) -> Result<Option<Items>, CliError> {
    let mut plan: Option<Items> = None;
    for path in plan_files {
        let Some(blob) = files.get(path).filter(|blob| blob.size <= max_file_size) else {
            continue;
        };
        if let Some(bytes) = blobs.read(&blob.oid)? {
            plan.get_or_insert_default()
                .read(&String::from_utf8_lossy(&bytes));
        }
    }
    Ok(plan)
}

/// A checklist in the root of the newest commit, if it has one.
fn find_plan(root: &Path, commit: &str, max_file_size: u64) -> Result<Vec<String>, CliError> {
    let files = tree(root, commit)?;
    let mut blobs = BlobReader::new(root)?;
    for name in plan::DEFAULT_FILES {
        for path in files.keys().filter(|path| path.eq_ignore_ascii_case(name)) {
            let found = [path.clone()];
            if read_plan(&files, &found, &mut blobs, max_file_size)?
                .is_some_and(|items| !items.is_empty())
            {
                return Ok(found.into());
            }
        }
    }
    Ok(Vec::new())
}

/// Check every commit, split over a few threads. Each result depends only on
/// its own commit, so the split does not change the outcome.
fn check_all(root: &Path, commits: &[Commit], scope: &Scope<'_>) -> Result<Vec<Checked>, CliError> {
    let workers = std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .min(MAX_WORKERS);
    let done = AtomicUsize::new(0);
    let report = |commit: &Commit| {
        let number = done.fetch_add(1, Ordering::Relaxed) + 1;
        eprintln!(
            "pcara: checked {} ({number} of {})",
            short(&commit.sha),
            commits.len()
        );
    };
    std::thread::scope(|threads| {
        // Neighbouring commits share most files, so each worker takes a run.
        let handles: Vec<_> = commits
            .chunks(commits.len().div_ceil(workers))
            .map(|chunk| {
                std::thread::Builder::new()
                    .stack_size(CLI_STACK_SIZE_BYTES)
                    .spawn_scoped(threads, || check_run(root, chunk, scope, &report))
            })
            .collect::<Result<_, _>>()?;
        let mut checked = Vec::with_capacity(commits.len());
        for handle in handles {
            let result = handle
                .join()
                .map_err(|_| CliError::Query("a timeline worker panicked".to_string()))?;
            checked.extend(result?);
        }
        Ok(checked)
    })
}

/// Check a run of commits in one scratch directory.
fn check_run(
    root: &Path,
    commits: &[Commit],
    scope: &Scope<'_>,
    done: &dyn Fn(&Commit),
) -> Result<Vec<Checked>, CliError> {
    let scratch = ScratchDir::new()?;
    let scan_root = scratch.0.join("tree");
    std::fs::create_dir(&scan_root)?;
    let mut cache = Workspace::at_repo(&scratch.0.join("cache"))?;
    let config = ScanConfig {
        max_file_size_bytes: scope.max_file_size,
        ..ScanConfig::default()
    };
    let mut blobs = BlobReader::new(root)?;
    let mut checkout = Checkout {
        root: scan_root.clone(),
        written: BTreeMap::new(),
    };
    let mut all = Vec::with_capacity(commits.len());
    for commit in commits {
        let mut files = tree(root, &commit.sha)?;
        let plan = read_plan(&files, scope.plan_files, &mut blobs, scope.max_file_size)?;
        files.retain(|path, _| !is_excluded(path, scope.excluded));
        let mut unchecked = checkout.update(&files, &mut blobs, scope.max_file_size)?;
        let result = scan_with_cache(&scan_root, &config, Some(&mut cache))?;
        let report = pcara_rules::check(&result.snapshot, &|file| {
            read_source(&scan_root, &file.path)
        });
        // Test and generated code is left out on purpose, so a finding that
        // disappears there is not in doubt.
        unchecked.extend(
            report
                .coverage
                .files_skipped
                .iter()
                .filter(|file| {
                    !matches!(file.reason.as_str(), "test code" | "vendored or generated")
                })
                .map(|file| file.path.clone()),
        );
        let languages = bug_rule_languages(&report);
        let counts = &report.coverage.files_checked;
        all.push(Checked {
            findings: tracked_findings(&report, scope.min_severity),
            paths: files.into_keys().collect(),
            unchecked,
            source_files: counts.values().sum(),
            bug_rule_files: counts
                .iter()
                .filter(|(language, _)| languages.contains(language.as_str()))
                .map(|(_, count)| count)
                .sum(),
            partial_files: result.partial_reasons.len(),
            plan,
        });
        done(commit);
    }
    Ok(all)
}

pub(crate) fn run(args: TimelineArgs) -> Result<i32, CliError> {
    let min_severity = Severity::parse(&args.min_severity).ok_or_else(|| {
        CliError::Usage(format!("unknown --min-severity `{}`", args.min_severity))
    })?;
    let output = canonicalize_output(&args.output).map_err(|error| {
        CliError::Usage(format!(
            "cannot resolve --output {}: {error}",
            args.output.display()
        ))
    })?;
    let json_path = output.join("timeline.json");
    let html_path = output.join("timeline.html");
    if output.is_file() {
        return Err(ExportError::OutputIsFile(output).into());
    }
    if !args.force && (json_path.exists() || html_path.exists()) {
        return Err(ExportError::OutputExists(output).into());
    }
    let root = args.path.canonicalize().map_err(|error| {
        CliError::Usage(format!("cannot open {}: {error}", args.path.display()))
    })?;
    if !git_output(&root, &["rev-parse", "--show-prefix"])?
        .trim_ascii()
        .is_empty()
    {
        return Err(CliError::Usage(format!(
            "{} is inside a Git repository; pass the repository root and use --exclude to narrow it",
            args.path.display()
        )));
    }
    let commits = commits(&root, &args.rev, args.max_count)?;
    if commits.is_empty() {
        return Err(CliError::Usage(format!("no commits in `{}`", args.rev)));
    }
    let excluded = repository_paths(&args.exclude);
    let mut plan_files = repository_paths(&args.plan);
    if let Some(newest) = commits.last().filter(|_| args.plan.is_empty()) {
        plan_files = find_plan(&root, &newest.sha, args.max_file_size)?;
    }

    let scope = Scope {
        excluded: &excluded,
        plan_files: &plan_files,
        min_severity,
        max_file_size: args.max_file_size,
    };
    let checked = check_all(&root, &commits, &scope)?;
    if !args.plan.is_empty()
        && checked
            .iter()
            .all(|commit| commit.plan.as_ref().is_none_or(Items::is_empty))
    {
        return Err(CliError::Usage(format!(
            "no `- [ ]` items in {} in these commits; --plan is relative to the repository root",
            args.plan.join(", ")
        )));
    }
    let mut plan_tracker = PlanTracker::default();
    let mut tracker = Tracker::default();
    let mut iterations = Vec::new();
    for (index, (commit, checked)) in commits.into_iter().zip(checked).enumerate() {
        let changes = tracker.step(checked.findings, checked.paths, &checked.unchecked);
        let mut open_by_severity = BTreeMap::new();
        for finding in tracker.open.values() {
            *open_by_severity.entry(finding.severity).or_insert(0) += 1;
        }
        iterations.push(Iteration {
            commit: commit.sha,
            committed_at: commit.committed_at,
            subject: commit.subject,
            baseline: index == 0,
            open: tracker.open.len(),
            open_by_severity,
            source_files: checked.source_files,
            bug_rule_files: checked.bug_rule_files,
            unchecked_files: checked.unchecked.into_iter().collect(),
            partial_files: checked.partial_files,
            changes,
            plan: plan_tracker.step(checked.plan),
        });
    }

    let timeline = Timeline {
        schema_version: TIMELINE_VERSION,
        experimental: true,
        pcara_version: env!("CARGO_PKG_VERSION"),
        repository: root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        rev: args.rev,
        min_severity: args.min_severity,
        excluded,
        limits: LIMITS
            .iter()
            .chain(PLAN_LIMITS.iter().filter(|_| !plan_files.is_empty()))
            .copied()
            .collect(),
        plan_files,
        iterations,
    };
    let mut json = serde_json::to_string_pretty(&timeline)?;
    json.push('\n');
    write_bytes_file(&json_path, json.as_bytes())?;
    write_bytes_file(&html_path, render_html(&timeline).as_bytes())?;
    if args.json {
        print!("{json}");
    } else {
        print!("{}", render_text(&timeline));
    }
    eprintln!(
        "pcara: wrote {} and {}",
        json_path.display(),
        html_path.display()
    );

    let partial = timeline
        .iterations
        .iter()
        .any(|iteration| iteration.partial_files > 0 || !iteration.unchecked_files.is_empty());
    if partial && !args.allow_partial {
        eprintln!("pcara: some files were only partly analysed; use --allow-partial to exit 0");
        return Ok(EXIT_PARTIAL);
    }
    Ok(EXIT_OK)
}

/// Paths as Git writes them, from paths as a person types them.
fn repository_paths(paths: &[String]) -> Vec<String> {
    let mut clean: Vec<String> = Vec::new();
    for path in paths {
        let path = path.trim_start_matches("./").trim_end_matches('/');
        if !path.is_empty() && !clean.iter().any(|known| known == path) {
            clean.push(path.to_string());
        }
    }
    clean
}

fn short(sha: &str) -> &str {
    sha.get(..8).unwrap_or(sha)
}

/// Findings that left the timeline at this commit, for whatever reason.
fn gone(iteration: &Iteration) -> usize {
    iteration.changes.cleared.len() + iteration.changes.removed_with_file.len()
}

fn coverage_note(timeline: &Timeline) -> String {
    timeline
        .iterations
        .last()
        .map(|last| {
            format!(
                "Bug rules cover {} of {} source files in the last commit.",
                last.bug_rule_files, last.source_files
            )
        })
        .unwrap_or_default()
}

/// The plan from its first to its last commit, with the reasons it changed.
fn plan_note(timeline: &Timeline) -> Option<String> {
    let steps: Vec<&PlanStep> = timeline
        .iterations
        .iter()
        .filter_map(|iteration| iteration.plan.as_ref())
        .collect();
    let (first, last) = (steps.first()?, steps.last()?);
    let total = |count: fn(&PlanStep) -> usize| steps.iter().map(|step| count(step)).sum::<usize>();
    Some(format!(
        "Plan ({}): {} done and {} to do at the start, {} done and {} to do now. Along the way {} ticked off, {} added ({} of them already done), {} removed unticked, {} reopened.",
        timeline.plan_files.join(", "),
        first.done,
        first.todo,
        last.done,
        last.todo,
        total(|step| step.changes.completed.len()),
        total(|step| step.changes.added.len()),
        total(|step| step.changes.added_done),
        total(|step| step.changes.dropped.len()),
        total(|step| step.changes.reopened.len()),
    ))
}

fn render_text(timeline: &Timeline) -> String {
    let plan = plan_note(timeline);
    let plan_columns = |done: &str, todo: &str| {
        plan.as_ref()
            .map(|_| format!(" {done:>5} {todo:>5}"))
            .unwrap_or_default()
    };
    let mut out = format!(
        "{:<9} {:<10} {:>5} {:>6} {:>8} {:>8} {:>6} {:>5}{}  SUBJECT\n",
        "COMMIT",
        "DATE",
        "OPEN",
        "ADDED",
        "CLEARED",
        "DELETED",
        "MOVED",
        "BACK",
        plan_columns("DONE", "TODO")
    );
    for iteration in &timeline.iterations {
        let changes = &iteration.changes;
        let subject: String = iteration.subject.chars().take(60).collect();
        let _ = writeln!(
            out,
            "{:<9} {:<10} {:>5} {:>6} {:>8} {:>8} {:>6} {:>5}{}  {}",
            short(&iteration.commit),
            iteration.committed_at.get(..10).unwrap_or_default(),
            iteration.open,
            changes.added.len(),
            changes.cleared.len(),
            changes.removed_with_file.len(),
            changes.moved.len(),
            changes.reintroduced.len(),
            match &iteration.plan {
                Some(step) => plan_columns(&step.done.to_string(), &step.todo.to_string()),
                None => plan_columns("-", "-"),
            },
            subject
        );
    }
    let _ = writeln!(out, "\n{}", coverage_note(timeline));
    if let Some(plan) = plan {
        let _ = writeln!(out, "{plan}");
    }
    out
}

const STYLE: &str = r#"
:root{color-scheme:light;--page:#f9f9f9;--surface:#fff;--ink:#191919;--muted:#666;--grid:#e7e7e7;--axis:#c2c2c2;
--critical:#0e3d7e;--high:#1b64be;--medium:#338ced;--low:#84b9f3;--info:#c2c2c2;--added:#ec4647;--gone:#257de0;--done:#257de0;--todo:#a3a3a3}
@media(prefers-color-scheme:dark){:root{color-scheme:dark;--page:#0b0b0b;--surface:#191919;--ink:#efefef;--muted:#9c9c9c;--grid:#303030;--axis:#474747;
--critical:#cce3fd;--high:#84b9f3;--medium:#338ced;--low:#1757ac;--info:#474747;--added:#eb6263;--gone:#338ced;--done:#338ced;--todo:#6b6b6b}}
body{margin:0;padding:24px;background:var(--page);color:var(--ink);font:14px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:1000px;margin:auto}h1{font-size:22px;margin:0}h2{font-size:16px;margin:0}p{margin:4px 0;color:var(--muted)}
section{background:var(--surface);border-radius:8px;padding:16px;margin:16px 0}.scroll{overflow-x:auto}
svg{display:block}svg text{fill:var(--muted);font-size:12px;font-variant-numeric:tabular-nums}
.legend{display:flex;flex-wrap:wrap;gap:16px;margin:8px 0;color:var(--muted)}.legend i{display:inline-block;width:10px;height:10px;border-radius:2px;margin-right:6px}
.hit{fill:transparent;outline:none}.hit:hover,.hit:focus{fill:var(--ink);fill-opacity:.07}
#tip{position:fixed;display:none;pointer-events:none;max-width:320px;white-space:pre-line;background:var(--surface);color:var(--ink);border:1px solid var(--axis);border-radius:6px;padding:8px 10px}
table{border-collapse:collapse;width:100%}th,td{text-align:right;padding:6px 8px;border-bottom:1px solid var(--grid);font-variant-numeric:tabular-nums}
th{color:var(--muted);font-weight:500}.l{text-align:left}td:nth-child(2){white-space:nowrap}li{color:var(--muted)}
"#;

const SCRIPT: &str = r#"
for(const el of document.querySelectorAll('.scroll'))if(el.querySelector('svg'))el.scrollLeft=el.scrollWidth;
const tip=document.getElementById('tip');
function show(el,x,y){tip.textContent=el.getAttribute('aria-label');tip.style.display='block';
tip.style.left=Math.max(8,Math.min(x+14,innerWidth-tip.offsetWidth-8))+'px';tip.style.top=Math.max(8,Math.min(y+14,innerHeight-tip.offsetHeight-8))+'px'}
for(const el of document.querySelectorAll('.hit')){
el.addEventListener('pointermove',e=>show(el,e.clientX,e.clientY));
el.addEventListener('focus',()=>{const b=el.getBoundingClientRect();show(el,b.left,b.top)});
for(const n of['pointerleave','blur'])el.addEventListener(n,()=>{tip.style.display='none'})}
"#;

const LEFT: f64 = 44.0;
const PLOT_TOP: f64 = 16.0;
const PLOT_HEIGHT: f64 = 190.0;

fn slot_width(count: usize) -> f64 {
    (860.0 / count.max(1) as f64).clamp(8.0, 72.0)
}

/// A round tick step that gives at most about five ticks.
fn tick_step(max: usize) -> usize {
    let mut scale = 1;
    loop {
        for step in [1, 2, 5] {
            if max <= step * scale * 5 {
                return step * scale;
            }
        }
        scale *= 10;
    }
}

/// A column piece; `up` or `down` rounds the end away from the baseline.
fn bar(out: &mut String, x: f64, top: f64, width: f64, height: f64, fill: &str, end: Option<bool>) {
    let r = 4.0_f64.min(height).min(width / 2.0);
    let (right, bottom) = (x + width, top + height);
    let path = match end {
        Some(true) => format!(
            "M{x:.1} {bottom:.1}V{:.1}Q{x:.1} {top:.1} {:.1} {top:.1}H{:.1}Q{right:.1} {top:.1} {right:.1} {:.1}V{bottom:.1}Z",
            top + r, x + r, right - r, top + r
        ),
        Some(false) => format!(
            "M{x:.1} {top:.1}V{:.1}Q{x:.1} {bottom:.1} {:.1} {bottom:.1}H{:.1}Q{right:.1} {bottom:.1} {right:.1} {:.1}V{top:.1}Z",
            bottom - r, x + r, right - r, bottom - r
        ),
        None => format!("M{x:.1} {top:.1}H{right:.1}V{bottom:.1}H{x:.1}Z"),
    };
    let _ = write!(out, r#"<path d="{path}" fill="var(--{fill})"/>"#);
}

/// One commit's column: stacked parts above the baseline, one part below it,
/// and the text shown on hover. Parts are (colour, value).
struct Column {
    up: Vec<(&'static str, usize)>,
    down: (&'static str, usize),
    tooltip: String,
}

fn chart(timeline: &Timeline, label: &str, column: impl Fn(&Iteration) -> Column) -> String {
    let columns: Vec<Column> = timeline.iterations.iter().map(column).collect();
    let height = |column: &Column| column.up.iter().map(|(_, value)| value).sum::<usize>();
    let above = columns.iter().map(height).max().unwrap_or(0);
    let below = columns
        .iter()
        .map(|column| column.down.1)
        .max()
        .unwrap_or(0);
    let count = timeline.iterations.len();
    let slot = slot_width(count);
    let width = LEFT + slot * count as f64 + 16.0;
    let step = tick_step(above.max(below));
    let ceiling = above.div_ceil(step).max(usize::from(below == 0)) * step;
    let floor = below.div_ceil(step) * step;
    let unit = PLOT_HEIGHT / (ceiling + floor) as f64;
    let zero = PLOT_TOP + ceiling as f64 * unit;
    let bottom = PLOT_TOP + PLOT_HEIGHT;
    let mut out = format!(
        r#"<div class="scroll"><svg width="{width:.0}" height="{:.0}" role="group" aria-label="{label}">"#,
        bottom + 28.0
    );
    let ticks = (0..=ceiling)
        .step_by(step)
        .map(|value| (value, zero - value as f64 * unit))
        .chain(
            (step..=floor)
                .step_by(step)
                .map(|value| (value, zero + value as f64 * unit)),
        );
    for (value, y) in ticks {
        let stroke = if value == 0 { "axis" } else { "grid" };
        let _ = write!(
            out,
            r#"<line x1="{LEFT}" x2="{:.1}" y1="{y:.1}" y2="{y:.1}" stroke="var(--{stroke})"/><text x="{:.1}" y="{:.1}" text-anchor="end">{value}</text>"#,
            width - 16.0,
            LEFT - 8.0,
            y + 4.0
        );
    }
    let label_every = (72.0 / slot).ceil() as usize;
    for (index, (iteration, column)) in timeline.iterations.iter().zip(&columns).enumerate() {
        let left = LEFT + slot * index as f64;
        let thickness = (slot * 0.6).min(24.0);
        let x = left + (slot - thickness) / 2.0;
        let parts: Vec<_> = column.up.iter().filter(|(_, value)| *value > 0).collect();
        let mut base = zero;
        for (position, (name, value)) in parts.iter().enumerate() {
            let height = *value as f64 * unit;
            let last = position + 1 == parts.len();
            // A 2px gap separates segments that are tall enough for one.
            let gap = if !last && height > 4.0 { 2.0 } else { 0.0 };
            base -= height;
            bar(
                &mut out,
                x,
                base + gap,
                thickness,
                height - gap,
                name,
                last.then_some(true),
            );
        }
        let (name, value) = column.down;
        if value > 0 {
            let height = value as f64 * unit;
            bar(&mut out, x, zero, thickness, height, name, Some(false));
        }
        if index % label_every == 0 {
            let _ = write!(
                out,
                r#"<text x="{:.1}" y="{:.1}" text-anchor="middle">{}</text>"#,
                left + slot / 2.0,
                bottom + 20.0,
                escape(short(&iteration.commit))
            );
        }
        let _ = write!(
            out,
            r#"<rect class="hit" tabindex="0" role="img" x="{left:.1}" y="{PLOT_TOP}" width="{slot:.1}" height="{PLOT_HEIGHT}" aria-label="{}"/>"#,
            escape(&column.tooltip)
        );
    }
    out.push_str("</svg></div>");
    out
}

fn tooltip(iteration: &Iteration) -> String {
    let severities: Vec<String> = SEVERITIES
        .iter()
        .filter_map(|name| {
            iteration
                .open_by_severity
                .get(name)
                .map(|n| format!("{n} {name}"))
        })
        .collect();
    let mut text = format!("{} open", iteration.open);
    if !severities.is_empty() {
        let _ = write!(text, " ({})", severities.join(", "));
    }
    if iteration.baseline {
        text.push_str("\nStarting point");
    } else {
        let _ = write!(
            text,
            "\n{} added, {} cleared, {} deleted with their file",
            iteration.changes.added.len(),
            iteration.changes.cleared.len(),
            iteration.changes.removed_with_file.len()
        );
    }
    let _ = write!(text, "\n{} {}", short(&iteration.commit), iteration.subject);
    text
}

fn plan_tooltip(iteration: &Iteration) -> String {
    let mut text = match &iteration.plan {
        None => "No plan file in this commit".to_string(),
        Some(step) => {
            let changes = &step.changes;
            let counts: Vec<String> = [
                (changes.completed.len(), "ticked off"),
                (changes.added.len(), "added"),
                (changes.dropped.len(), "removed unticked"),
                (changes.reopened.len(), "reopened"),
            ]
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, name)| format!("{count} {name}"))
            .collect();
            let mut text = format!("{} done, {} to do", step.done, step.todo);
            if !counts.is_empty() {
                let _ = write!(text, "\n{}", counts.join(", "));
            }
            text
        }
    };
    let _ = write!(text, "\n{} {}", short(&iteration.commit), iteration.subject);
    text
}

fn escape(text: &str) -> String {
    super::ui::escape_html(text)
}

fn legend(items: &[(&str, &str)]) -> String {
    let mut out = String::from(r#"<div class="legend">"#);
    for (color, name) in items {
        let _ = write!(
            out,
            r#"<span><i style="background:var(--{color})"></i>{name}</span>"#
        );
    }
    out.push_str("</div>");
    out
}

fn render_html(timeline: &Timeline) -> String {
    let iterations = &timeline.iterations;
    let present: Vec<(&str, &str)> = SEVERITIES
        .iter()
        .filter(|name| {
            iterations
                .iter()
                .any(|i| i.open_by_severity.contains_key(*name))
        })
        .map(|name| (*name, *name))
        .collect();

    let mut out = format!(
        r#"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>PCARA timeline: {0}</title><style>{STYLE}</style></head><body><main><h1>{0}: findings per commit</h1><p>{1} commits on {2}, {3} severity and above. Experimental.</p><p>{4}</p>"#,
        escape(&timeline.repository),
        iterations.len(),
        escape(&timeline.rev),
        escape(&timeline.min_severity),
        coverage_note(timeline),
    );
    let _ = write!(
        out,
        "<section><h2>Open findings</h2>{}{}</section>",
        legend(&present),
        chart(timeline, "Open findings per commit", |iteration| Column {
            up: SEVERITIES
                .iter()
                .rev()
                .filter_map(|name| Some((*name, *iteration.open_by_severity.get(name)?)))
                .collect(),
            down: ("gone", 0),
            tooltip: tooltip(iteration),
        })
    );
    let _ = write!(
        out,
        "<section><h2>Added and gone</h2>{}{}</section>",
        legend(&[
            ("added", "Added"),
            ("gone", "Cleared, or deleted with the file")
        ]),
        chart(
            timeline,
            "Findings added and gone per commit",
            |iteration| {
                Column {
                    up: vec![("added", iteration.changes.added.len())],
                    down: ("gone", gone(iteration)),
                    tooltip: tooltip(iteration),
                }
            }
        )
    );
    let plan = plan_note(timeline);
    if let Some(note) = &plan {
        let _ = write!(
            out,
            "<section><h2>Plan</h2><p>{}</p>{}{}</section>",
            escape(note),
            legend(&[("done", "Done"), ("todo", "To do")]),
            chart(timeline, "Plan items per commit", |iteration| {
                let (done, todo) = iteration
                    .plan
                    .as_ref()
                    .map_or((0, 0), |step| (step.done, step.todo));
                Column {
                    up: vec![("done", done), ("todo", todo)],
                    down: ("gone", 0),
                    tooltip: plan_tooltip(iteration),
                }
            })
        );
    }
    out.push_str(r#"<section><h2>Commits</h2><div class="scroll"><table><thead><tr><th class="l">Commit</th><th class="l">Date</th><th class="l">Subject</th><th>Open</th><th>Added</th><th>Cleared</th><th>Deleted</th><th>Moved</th><th>Back again</th><th>Unchecked files</th>"#);
    if plan.is_some() {
        out.push_str("<th>Plan done</th><th>Plan to do</th>");
    }
    out.push_str("</tr></thead><tbody>");
    for iteration in iterations.iter().rev() {
        let changes = &iteration.changes;
        let _ = write!(
            out,
            r#"<tr><td class="l">{}</td><td class="l">{}</td><td class="l">{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td>"#,
            escape(short(&iteration.commit)),
            escape(iteration.committed_at.get(..10).unwrap_or_default()),
            escape(&iteration.subject),
            iteration.open,
            changes.added.len(),
            changes.cleared.len(),
            changes.removed_with_file.len(),
            changes.moved.len(),
            changes.reintroduced.len(),
            iteration.unchecked_files.len()
        );
        match (&plan, &iteration.plan) {
            (None, _) => {}
            (Some(_), None) => out.push_str("<td>-</td><td>-</td>"),
            (Some(_), Some(step)) => {
                let _ = write!(out, "<td>{}</td><td>{}</td>", step.done, step.todo);
            }
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div></section><section><h2>How to read this</h2><ul>");
    for limit in &timeline.limits {
        let _ = write!(out, "<li>{}</li>", escape(limit));
    }
    let _ = write!(
        out,
        r#"</ul></section></main><div id="tip"></div><script>{SCRIPT}</script></body></html>"#
    );
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(id: &str, path: &str, snippet: &str) -> (String, Tracked) {
        (
            id.to_string(),
            Tracked {
                finding_id: id.to_string(),
                rule_id: "RULE".to_string(),
                severity: "medium",
                path: path.to_string(),
                line: 1,
                message: String::new(),
                snippet: snippet.to_string(),
            },
        )
    }

    fn paths(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn follows_cleared_returning_moved_and_deleted_findings() {
        let none = BTreeSet::new();
        let mut tracker = Tracker::default();
        let a = finding("a", "a.rs", "x");
        let b = finding("b", "b.rs", "y");
        let first = tracker.step(
            [a.clone(), b.clone()].into(),
            paths(&["a.rs", "b.rs"]),
            &none,
        );
        assert!(first.added.is_empty());

        let cleared = tracker.step([b.clone()].into(), paths(&["a.rs", "b.rs"]), &none);
        assert_eq!(cleared.cleared, std::slice::from_ref(&a.1));

        let back = tracker.step([a.clone(), b].into(), paths(&["a.rs", "b.rs"]), &none);
        assert_eq!(back.reintroduced, ["a"]);

        let moved = finding("c", "c.rs", "y");
        let step = tracker.step([a, moved].into(), paths(&["a.rs", "c.rs"]), &none);
        assert_eq!(step.moved.len(), 1);
        assert!(step.added.is_empty() && step.removed_with_file.is_empty());

        let deleted = tracker.step(BTreeMap::new(), paths(&["c.rs"]), &none);
        assert_eq!(deleted.removed_with_file.len(), 1);
        assert_eq!(deleted.cleared.len(), 1);
        assert!(tracker.open.is_empty());
    }

    #[test]
    fn a_file_that_cannot_be_checked_keeps_its_findings_open() {
        let mut tracker = Tracker::default();
        let tree = paths(&["a.rs"]);
        tracker.step(
            [finding("a", "a.rs", "x")].into(),
            tree.clone(),
            &BTreeSet::new(),
        );
        let step = tracker.step(BTreeMap::new(), tree.clone(), &tree);
        assert_eq!(step.unverified.len(), 1);
        assert!(step.cleared.is_empty());
        assert_eq!(tracker.open.len(), 1);
    }

    #[test]
    fn rejects_paths_that_leave_the_scratch_directory() {
        for path in ["../x", "a/../../x", "/etc/x", "a//b", ".git/config", ""] {
            assert!(!is_safe_path(path), "{path}");
        }
        assert!(is_safe_path("src/a b/lib.rs"));
    }

    #[test]
    fn excludes_whole_path_segments_only() {
        let excluded = ["fixtures".to_string()];
        assert!(is_excluded("fixtures/a.rs", &excluded));
        assert!(!is_excluded("fixtures2/a.rs", &excluded));
    }

    #[test]
    fn tick_steps_are_round() {
        assert_eq!([0, 5, 6, 26, 51].map(tick_step), [1, 1, 2, 10, 20]);
    }
}

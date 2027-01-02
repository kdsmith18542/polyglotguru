//! End-to-end tests for `pcara timeline` on small Git repositories.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const BUG: &str = "pub fn handle(message: &[u8]) -> u8 {\n    message[0]\n}\n";
const FIXED: &str =
    "pub fn handle(message: &[u8]) -> Option<u8> {\n    message.first().copied()\n}\n";

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn commit(root: &Path, file: &str, text: &str, subject: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().expect("parent")).expect("create directory");
    fs::write(path, text).expect("write file");
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", subject]);
}

fn timeline(root: &Path, output: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pcara"))
        .env("PCARA_CONFIG_DIR", output.join("no-config"))
        .arg("timeline")
        .arg(root)
        .arg("--output")
        .arg(output)
        .args(extra)
        .output()
        .expect("run pcara timeline")
}

fn json(output: &Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("timeline JSON")
}

#[test]
fn follows_a_bug_through_fix_return_and_rename() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, "src/net.rs", FIXED, "start");
    commit(&root, "src/net.rs", BUG, "add <b>bug</b>");
    commit(&root, "src/net.rs", FIXED, "fix");
    commit(&root, "src/net.rs", BUG, "bug returns");
    git(&root, &["mv", "src/net.rs", "src/wire.rs"]);
    git(&root, &["commit", "-q", "-m", "rename"]);

    // Uncommitted work must be neither read nor changed.
    fs::write(root.join("src/wire.rs"), "uncommitted").expect("write file");

    let out = temp.path().join("out");
    let first = timeline(&root, &out, &["--json"]);
    let document = json(&first);
    let steps = document["iterations"].as_array().expect("iterations");
    let counts: Vec<[usize; 5]> = steps
        .iter()
        .map(|step| {
            let size = |key: &str| step["changes"][key].as_array().expect("list").len();
            [
                step["open"].as_u64().expect("open") as usize,
                size("added"),
                size("cleared"),
                size("reintroduced"),
                size("moved"),
            ]
        })
        .collect();
    assert_eq!(
        counts,
        [
            [0, 0, 0, 0, 0],
            [1, 1, 0, 0, 0],
            [0, 0, 1, 0, 0],
            [1, 1, 0, 1, 0],
            [1, 0, 0, 0, 1],
        ]
    );
    assert_eq!(steps[0]["baseline"], true);
    assert_eq!(
        fs::read_to_string(root.join("src/wire.rs")).expect("read file"),
        "uncommitted"
    );

    let html = fs::read_to_string(out.join("timeline.html")).expect("read HTML");
    assert!(html.contains("add &lt;b&gt;bug&lt;/b&gt;"));
    assert!(!html.contains("<b>bug</b>"));

    let refused = timeline(&root, &out, &[]);
    assert_eq!(refused.status.code(), Some(2), "needs --force");
    let again = timeline(&root, &out, &["--json", "--force"]);
    assert_eq!(first.stdout, again.stdout, "output is deterministic");
}

#[test]
fn honours_range_count_and_exclude() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, "src/a.rs", FIXED, "one");
    commit(&root, "demo/bad.rs", BUG, "two");
    commit(&root, "src/b.rs", FIXED, "three");

    let out = temp.path().join("out");
    let all = json(&timeline(&root, &out, &["--json", "--max-count", "2"]));
    assert_eq!(all["iterations"].as_array().expect("list").len(), 2);
    assert_eq!(all["iterations"][1]["open"], 1);

    let narrowed = json(&timeline(
        &root,
        &out,
        &[
            "--json",
            "--force",
            "--rev",
            "HEAD~1..HEAD",
            "--exclude",
            "./demo/",
        ],
    ));
    assert_eq!(narrowed["iterations"].as_array().expect("list").len(), 1);
    assert_eq!(narrowed["iterations"][0]["open"], 0);
}

#[test]
fn rejects_bad_input_with_a_usage_error() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, "src/a.rs", FIXED, "one");
    let out = temp.path().join("out");
    for (path, extra) in [
        (root.join("src"), vec![]),
        (root.clone(), vec!["--rev", "no-such-branch"]),
        (root.clone(), vec!["--rev=--output=x"]),
        (temp.path().join("missing"), vec![]),
    ] {
        let result = timeline(&path, &out, &extra);
        assert_eq!(result.status.code(), Some(2), "{path:?} {extra:?}");
    }
    assert!(!out.join("timeline.json").exists());
}

#[test]
fn follows_a_plan_and_tells_finished_from_dropped() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, "app.py", "print(1)\n", "start");
    let plan = "- [ ] login\n- [ ] <b>search</b>\n- [x] setup\n";
    commit(&root, "Todo.md", plan, "write the plan");
    let rewritten = "- [x] login\n- [x] setup\n- [ ] billing\n";
    commit(&root, "Todo.md", rewritten, "work and rewrite");
    commit(&root, "docs/next.md", "- [ ] later\n", "second plan");

    let out = temp.path().join("out");
    let document = json(&timeline(&root, &out, &["--json"]));
    assert_eq!(document["plan_files"], serde_json::json!(["Todo.md"]));
    let steps = &document["iterations"];
    assert!(steps[0]["plan"].is_null());
    assert_eq!(steps[1]["plan"]["todo"], 2);
    assert_eq!(steps[1]["plan"]["changes"]["added"], serde_json::json!([]));
    let last = &steps[2]["plan"];
    assert_eq!((&last["done"], &last["todo"]), (&2.into(), &1.into()));
    assert_eq!(
        last["changes"],
        serde_json::json!({
            "completed": ["login"],
            "reopened": [],
            "reworded": [],
            "added": ["billing"],
            "added_done": 0,
            "dropped": ["<b>search</b>"],
        })
    );
    let html = fs::read_to_string(out.join("timeline.html")).expect("read HTML");
    assert!(html.contains("<h2>Plan</h2>"));

    let both = timeline(
        &root,
        &out,
        &["--force", "--plan", "./Todo.md", "--plan", "docs/next.md"],
    );
    let text = String::from_utf8_lossy(&both.stdout);
    assert!(
        text.contains("1 done and 2 to do at the start, 2 done and 2 to do now"),
        "{text}"
    );

    let missing = timeline(&root, &out, &["--force", "--plan", "PLAN.md"]);
    assert_eq!(missing.status.code(), Some(2));
}

#[test]
fn a_repository_without_a_plan_shows_no_plan() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, "TODO.md", "Nothing to tick here.\n", "one");
    let out = temp.path().join("out");
    let text = timeline(&root, &out, &[]);
    assert!(text.status.success());
    assert!(!String::from_utf8_lossy(&text.stdout).contains("TODO "));
    let html = fs::read_to_string(out.join("timeline.html")).expect("read HTML");
    assert!(!html.contains("<h2>Plan</h2>"));
}

/// Checking a commit must not run anything the repository configures.
#[cfg(unix)]
#[test]
fn runs_no_hooks_or_filters() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = temp.path().join("repo");
    fs::create_dir(&root).expect("create repository");
    git(&root, &["init", "-q"]);
    commit(&root, ".gitattributes", "*.rs filter=evil\n", "attributes");
    commit(&root, "src/a.rs", BUG, "code");
    let marker = temp.path().join("ran");
    let command = format!("touch '{}'; cat", marker.display());
    git(&root, &["config", "filter.evil.smudge", &command]);
    git(&root, &["config", "core.fsmonitor", &command]);
    git(&root, &["config", "core.pager", &command]);
    let hook = root.join(".git/hooks/post-checkout");
    fs::create_dir_all(hook.parent().expect("parent")).expect("create hooks");
    fs::write(&hook, format!("#!/bin/sh\n{command}\n")).expect("write hook");
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let document = json(&timeline(&root, &temp.path().join("out"), &["--json"]));
    assert_eq!(document["iterations"][1]["open"], 1);
    assert!(!marker.exists(), "repository command ran");
}

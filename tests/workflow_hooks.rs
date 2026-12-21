use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn clean_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    for (k, _) in std::env::vars() {
        if k.starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    cmd
}

#[test]
fn commit_msg_hook_enforces_conventional_commits_and_attribution_ban() {
    let hook = repo_root().join(".githooks/commit-msg");
    let scratch = tempfile::tempdir().expect("tempdir");

    let check_msg = |name: &str, text: &str| -> bool {
        let path = scratch.path().join(name);
        fs::write(&path, text).expect("write commit msg");
        clean_cmd("sh")
            .arg(&hook)
            .arg(&path)
            .status()
            .expect("run commit-msg")
            .success()
    };

    assert!(check_msg("ok1", "feat: add curfew stack panic trace\n"));
    assert!(check_msg(
        "ok2",
        "fix(parser): allow newline before list literal\n\nPrevents postfix indexing across lines.\n"
    ));
    assert!(check_msg(
        "ok_merge",
        "Merge pull request #1 from oddurs/chore/test\n"
    ));

    assert!(!check_msg("bad_type", "update readme\n"));
    assert!(!check_msg("bad_period", "chore: initial commit.\n"));
    assert!(!check_msg(
        "bad_len",
        "feat: this commit subject line is intentionally way longer than seventy two characters\n"
    ));
    assert!(!check_msg(
        "bad_gap",
        "fix: short subject\nimmediate body without blank line\n"
    ));
    assert!(!check_msg(
        "bad_coauthor",
        "feat: add parser\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n"
    ));
    assert!(!check_msg(
        "bad_footer",
        "feat: add parser\n\nGenerated with Gemini Assistant\n"
    ));
    assert!(!check_msg("bad_emoji", "feat: add parser\n\n🤖\n"));
}

#[test]
fn agent_start_links_untracked_exclude_paths_into_worktree_cleanly() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bare_origin = tmp.path().join("origin.git");
    let primary = tmp.path().join("sample-repo");

    let git = |dir: &Path, args: &[&str]| {
        let out = clean_cmd("git")
            .current_dir(dir)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    fs::create_dir_all(&bare_origin).expect("mkdir bare");
    fs::create_dir_all(primary.join("scripts")).expect("mkdir primary");
    git(&bare_origin, &["init", "--bare", "-b", "main"]);
    git(&primary, &["init", "-b", "main"]);
    git(&primary, &["config", "user.name", "Test Owner"]);
    git(&primary, &["config", "user.email", "owner@example.com"]);

    fs::copy(
        repo_root().join("scripts/agent"),
        primary.join("scripts/agent"),
    )
    .expect("copy scripts/agent");
    fs::write(primary.join("tracked.txt"), "tracked content\n").expect("write tracked");

    git(&primary, &["add", "-A"]);
    git(&primary, &["commit", "-m", "chore: initial commit"]);
    git(
        &primary,
        &[
            "remote",
            "add",
            "origin",
            bare_origin.to_str().expect("utf8"),
        ],
    );
    git(&primary, &["push", "-u", "origin", "main"]);

    // Populate `.git/info/exclude` with a literal file, a directory, a glob, an absent file,
    // and a tracked file name (which must never be overwritten).
    fs::write(
        primary.join(".git/info/exclude"),
        "/local-shim.md\n/.local-dir\n/*.bak\n/does-not-exist.md\n/tracked.txt\n",
    )
    .expect("write exclude");
    fs::write(primary.join("local-shim.md"), "local notes\n").expect("write local file");
    fs::create_dir_all(primary.join(".local-dir")).expect("mkdir local dir");
    fs::write(primary.join(".local-dir/rule.md"), "rule\n").expect("write rule");
    fs::write(primary.join("stray.bak"), "backup\n").expect("write glob match");

    let start_out = clean_cmd("sh")
        .current_dir(&primary)
        .args(["scripts/agent", "start", "chore/test-links"])
        .output()
        .expect("run scripts/agent start");
    assert!(
        start_out.status.success(),
        "agent start failed: {}",
        String::from_utf8_lossy(&start_out.stderr)
    );

    let wt = tmp.path().join(".worktrees/sample-repo/chore/test-links");
    assert!(wt.exists(), "worktree created at expected path");

    // Literal file and directory are symlinked; glob and absent path are not; tracked file stays regular.
    assert!(
        wt.join("local-shim.md")
            .symlink_metadata()
            .expect("shim meta")
            .file_type()
            .is_symlink()
    );
    assert!(
        wt.join(".local-dir")
            .symlink_metadata()
            .expect("dir meta")
            .file_type()
            .is_symlink()
    );
    assert!(!wt.join("stray.bak").exists());
    assert!(!wt.join("does-not-exist.md").exists());
    assert!(
        !wt.join("tracked.txt")
            .symlink_metadata()
            .expect("tracked meta")
            .file_type()
            .is_symlink()
    );

    let status_out = clean_cmd("git")
        .current_dir(&wt)
        .args(["status", "--porcelain"])
        .output()
        .expect("git status");
    assert_eq!(
        String::from_utf8_lossy(&status_out.stdout).trim(),
        "",
        "worktree git status must be clean"
    );

    git(
        &primary,
        &["worktree", "remove", wt.to_str().expect("utf8")],
    );
    assert!(
        primary.join("local-shim.md").exists() && primary.join(".local-dir/rule.md").exists(),
        "removing worktree leaves primary checkout local files intact"
    );
}

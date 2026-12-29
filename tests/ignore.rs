mod common;

use std::path::Path;
use std::process::Output;

use common::TestRepo;

fn run(repo: &TestRepo, args: &[&str]) -> Output {
    repo.command().args(args).output().expect("run fodelta")
}

fn run_with_env(repo: &TestRepo, envs: &[(&str, &Path)], args: &[&str]) -> Output {
    let mut command = repo.command();
    for (key, value) in envs {
        command.env(key, value);
    }
    command.args(args).output().expect("run fodelta")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_ok(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

#[test]
fn git_local_exclude_hides_paths_from_status_commit_and_diagnostics() {
    let repo = TestRepo::new();
    repo.write(".git/info/exclude", b"references/\n*.tmp\n");
    assert_ok(&run(&repo, &["init"]));
    repo.write("references/libs/a.txt", b"x");
    repo.write("scratch.tmp", b"x");
    repo.write("keep.txt", b"keep");

    let status = run(&repo, &["status"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(!text.contains("references/"), "{text}");
    assert!(!text.contains("scratch.tmp"), "{text}");
    assert!(text.contains("keep.txt"), "{text}");

    let check = run(&repo, &["ignore", "check", "references/libs/a.txt"]);
    assert_ok(&check);
    let text = stdout(&check);
    assert!(text.contains("ignored"), "{text}");
    assert!(text.contains("pattern: references/"), "{text}");
    assert!(text.contains("source: .git/info/exclude"), "{text}");

    let list = run(&repo, &["ignore", "list"]);
    assert_ok(&list);
    let text = stdout(&list);
    assert!(text.contains(".git/info/exclude:"), "{text}");
    assert!(text.contains("references/"), "{text}");

    let explicit = run(&repo, &["commit", "-m", "x", "--", "references/libs/a.txt"]);
    assert_eq!(explicit.status.code(), Some(2));
    assert!(
        stderr(&explicit).contains("ignored"),
        "{}",
        stderr(&explicit)
    );

    assert_ok(&run(&repo, &["commit", "-m", "snapshot"]));
    assert_eq!(
        run(&repo, &["show", "HEAD:references/libs/a.txt"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        run(&repo, &["show", "HEAD:scratch.tmp"]).status.code(),
        Some(2)
    );
    assert_eq!(
        run(&repo, &["show", "HEAD:keep.txt"]).status.code(),
        Some(0)
    );
}

#[test]
fn filtered_commit_drops_paths_already_tracked_before_git_exclude() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("references/libs/a.txt", b"old");
    repo.write("src/main.rs", b"main");
    assert_ok(&run(&repo, &["commit", "-m", "accidental"]));
    assert_eq!(
        run(&repo, &["show", "HEAD:references/libs/a.txt"])
            .status
            .code(),
        Some(0)
    );

    repo.write(".git/info/exclude", b"references/\n");
    let filtered = run(&repo, &["--filter-ignored", "status"]);
    assert_ok(&filtered);
    assert!(
        stdout(&filtered).contains("working tree clean"),
        "{}",
        stdout(&filtered)
    );
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "drop refs"],
    ));
    assert_eq!(
        run(&repo, &["show", "HEAD:references/libs/a.txt"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        run(&repo, &["show", "HEAD:src/main.rs"]).status.code(),
        Some(0)
    );
}

#[test]
fn global_git_exclude_applies_inside_a_git_worktree() {
    let repo = TestRepo::new();
    let config_dir = tempfile::tempdir().unwrap();
    let global = config_dir.path().join("global-ignore");
    std::fs::write(&global, b"generated/\n").unwrap();
    let config = config_dir.path().join("gitconfig");
    std::fs::write(
        &config,
        format!("[core]\n\texcludesFile = {}\n", global.display()),
    )
    .unwrap();
    repo.write(".git/info/exclude", b"");
    assert_ok(&run_with_env(
        &repo,
        &[("GIT_CONFIG_GLOBAL", &config)],
        &["init"],
    ));
    repo.write("generated/a.txt", b"x");
    repo.write("keep.txt", b"keep");

    let status = run_with_env(&repo, &[("GIT_CONFIG_GLOBAL", &config)], &["status"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(!text.contains("generated/"), "{text}");
    assert!(text.contains("keep.txt"), "{text}");

    let check = run_with_env(
        &repo,
        &[("GIT_CONFIG_GLOBAL", &config)],
        &["ignore", "check", "generated/a.txt"],
    );
    assert_ok(&check);
    let text = stdout(&check);
    assert!(text.contains("pattern: generated/"), "{text}");
    assert!(text.contains("source: "), "{text}");
    assert!(text.contains("global-ignore"), "{text}");

    assert_ok(&run_with_env(
        &repo,
        &[("GIT_CONFIG_GLOBAL", &config)],
        &["commit", "-m", "snapshot"],
    ));
    assert_eq!(
        run(&repo, &["show", "HEAD:generated/a.txt"]).status.code(),
        Some(2)
    );
    assert_eq!(
        run(&repo, &["show", "HEAD:keep.txt"]).status.code(),
        Some(0)
    );
}

#[test]
fn parent_gitignore_applies_when_fodelta_lives_below_a_git_worktree() {
    let repo = TestRepo::new();
    repo.write(".git/info/exclude", b"");
    repo.write(".gitignore", b"generated/\n");
    std::fs::create_dir_all(repo.path_of("sub")).unwrap();
    let output = repo
        .command()
        .args(["-C", "sub", "init"])
        .output()
        .expect("run fodelta");
    assert_ok(&output);
    repo.write("sub/generated/a.txt", b"x");
    repo.write("sub/keep.txt", b"keep");

    let status = run(&repo, &["-C", "sub", "status"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(!text.contains("generated/"), "{text}");
    assert!(text.contains("keep.txt"), "{text}");

    let check = run(&repo, &["-C", "sub", "ignore", "check", "generated/a.txt"]);
    assert_ok(&check);
    let text = stdout(&check);
    assert!(text.contains("pattern: generated/"), "{text}");
    assert!(text.contains(".gitignore"), "{text}");
    assert!(
        text.contains(repo.path().join(".gitignore").to_str().unwrap()),
        "{text}"
    );

    // Explicitly adding a non-ignored path still works with the parent rules.
    assert_ok(&run(&repo, &["-C", "sub", "commit", "-m", "snapshot"]));
    assert_eq!(
        run(&repo, &["-C", "sub", "show", "HEAD:generated/a.txt"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        run(&repo, &["-C", "sub", "show", "HEAD:keep.txt"])
            .status
            .code(),
        Some(0)
    );
}

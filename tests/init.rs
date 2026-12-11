mod common;

use std::process::Output;

use common::TestRepo;

fn run(repo: &TestRepo, args: &[&str]) -> Output {
    repo.command().args(args).output().expect("run fodelta")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn init_creates_expected_layout() {
    let repo = TestRepo::new();
    let output = run(&repo, &["init"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Initialized empty fodelta repository"));

    for path in [
        ".fodelta/HEAD",
        ".fodelta/config.toml",
        ".fodelta/objects",
        ".fodelta/refs/heads",
        ".fodelta/logs/safety",
    ] {
        assert!(repo.exists(path), "missing {path}");
    }
    assert!(!repo.exists(".fodelta/info/exclude"));
    assert_eq!(repo.read(".fodelta/HEAD"), b"ref: refs/heads/main\n");
    let config = String::from_utf8(repo.read(".fodelta/config.toml")).unwrap();
    assert!(config.contains("format_version = 1"));
}

#[test]
fn double_init_is_rejected() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    let output = run(&repo, &["init"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("already exists"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn init_inside_repository_is_rejected() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    std::fs::create_dir_all(repo.path_of("nested")).unwrap();
    let output = run(&repo, &["init", "nested"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("inside"), "{}", stderr(&output));
}

#[test]
fn config_set_and_get() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    let set = run(&repo, &["config", "user.name", "Ada"]);
    assert!(set.status.success(), "stderr: {}", stderr(&set));

    let get = run(&repo, &["config", "user.name"]);
    assert!(get.status.success());
    assert_eq!(stdout(&get), "Ada\n");
}

#[test]
fn config_rejects_unknown_keys() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    let output = run(&repo, &["config", "core.surprise", "1"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unknown configuration key"));
}

#[test]
fn config_rejects_unknown_fields() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    let mut config = String::from_utf8(repo.read(".fodelta/config.toml")).unwrap();
    config.push_str("\n[core]\nsurprise = true\n");
    repo.write(".fodelta/config.toml", config);
    let output = run(&repo, &["config", "user.name"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn higher_repository_version_is_rejected() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    repo.write(".fodelta/config.toml", "format_version = 2\n");
    let output = run(&repo, &["config", "user.name"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unsupported repository format version 2"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn discovery_works_from_a_subdirectory_with_dash_c() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    assert!(
        run(&repo, &["config", "user.name", "Grace"])
            .status
            .success()
    );
    std::fs::create_dir_all(repo.path_of("sub/dir")).unwrap();

    let mut command = repo.command();
    let output = command
        .args(["-C", "sub/dir", "config", "user.name"])
        .output()
        .expect("run fodelta");
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "Grace\n");
}

#[test]
fn init_excludes_fodelta_in_gits_local_exclude() {
    let repo = TestRepo::new();
    std::fs::create_dir_all(repo.path_of(".git/info")).unwrap();
    std::fs::write(repo.path_of(".git/info/exclude"), "*.log\n").unwrap();

    let output = run(&repo, &["init"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        repo.read(".git/info/exclude"),
        b"*.log\n.fodelta/\n",
        "existing lines must be kept"
    );
    assert!(
        stdout(&output).contains("Excluded .fodelta/ in .git/info/exclude"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn init_does_not_repeat_an_existing_exclude() {
    let repo = TestRepo::new();
    std::fs::create_dir_all(repo.path_of(".git/info")).unwrap();
    assert!(run(&repo, &["init"]).status.success());
    std::fs::remove_dir_all(repo.path_of(".fodelta")).unwrap();
    assert!(run(&repo, &["init"]).status.success());

    let exclude = String::from_utf8(repo.read(".git/info/exclude")).unwrap();
    assert_eq!(exclude.matches(".fodelta/").count(), 1, "{exclude}");
}

#[test]
fn init_gitignore_option_writes_the_project_file() {
    let repo = TestRepo::new();
    let output = run(&repo, &["init", "--gitignore"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(repo.read(".gitignore"), b".fodelta/\n");
    assert!(!repo.exists(".git/info/exclude"));
    assert!(
        stdout(&output).contains("Excluded .fodelta/ in .gitignore"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn init_no_git_exclude_writes_nothing() {
    let repo = TestRepo::new();
    std::fs::create_dir_all(repo.path_of(".git/info")).unwrap();
    let output = run(&repo, &["init", "--no-git-exclude"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!repo.exists(".git/info/exclude"));
    assert!(!repo.exists(".gitignore"));
}

#[test]
fn init_outside_git_creates_no_ignore_file() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    assert!(!repo.exists(".gitignore"));
}

#[test]
fn init_follows_a_worktree_git_file_to_the_common_dir() {
    let repo = TestRepo::new();
    let git_dir = repo.path_of(".git/worktrees/wt");
    std::fs::create_dir_all(repo.path_of(".git/info")).unwrap();
    std::fs::create_dir_all(&git_dir).unwrap();
    std::fs::write(git_dir.join("commondir"), "../..\n").unwrap();
    std::fs::create_dir_all(repo.path_of("checkout")).unwrap();
    std::fs::write(
        repo.path_of("checkout/.git"),
        format!("gitdir: {}\n", git_dir.display()),
    )
    .unwrap();

    let output = run(&repo, &["init", "checkout"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let exclude = String::from_utf8(repo.read(".git/info/exclude")).unwrap();
    assert!(exclude.contains(".fodelta/"), "{exclude}");
}

#[test]
fn gitignore_and_no_git_exclude_conflict() {
    let repo = TestRepo::new();
    let output = run(&repo, &["init", "--gitignore", "--no-git-exclude"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("cannot be used with"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn config_symlinks_round_trips() {
    let repo = TestRepo::new();
    assert!(run(&repo, &["init"]).status.success());
    let set = run(&repo, &["config", "core.symlinks", "false"]);
    assert!(set.status.success(), "stderr: {}", stderr(&set));
    assert_eq!(stdout(&run(&repo, &["config", "core.symlinks"])), "false\n");
}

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

fn init(repo: &TestRepo) {
    let output = run(repo, &["init"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

#[test]
fn full_commit_cleans_the_tree() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"a");
    repo.write("src/b.txt", b"b");

    let output = run(&repo, &["commit", "-m", "initial"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("[main "), "{text}");
    assert!(text.contains("2 file(s) changed"), "{text}");

    let status = run(&repo, &["status"]);
    assert!(stdout(&status).contains("working tree clean"));
}

#[test]
fn selective_commit_leaves_other_changes() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"a");
    repo.write("b.txt", b"b");
    assert!(run(&repo, &["commit", "-m", "initial"]).status.success());

    repo.write("a.txt", b"a2");
    repo.write("b.txt", b"b2");
    let output = run(&repo, &["commit", "-m", "only a", "--", "a.txt"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("1 file(s) changed"), "{text}");
    assert!(text.contains("1 change(s) remain"), "{text}");

    let status = run(&repo, &["status"]);
    let text = stdout(&status);
    assert!(text.contains("modified: b.txt"), "{text}");
    assert!(!text.contains("a.txt"), "{text}");

    assert!(run(&repo, &["commit", "-m", "everything"]).status.success());
    let status = run(&repo, &["status"]);
    assert!(stdout(&status).contains("working tree clean"));
}

#[test]
fn auto_commit_skips_oversized_files_and_reports_them() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "core.max_file_size_mb", "1"])
            .status
            .success()
    );
    repo.write("small.txt", b"ok");
    repo.write("big.bin", vec![0u8; 1024 * 1024 + 512 * 1024]);

    let output = run(&repo, &["commit", "-m", "mixed"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("warning: skipped 1 file(s) over 1 MiB"),
        "{err}"
    );
    assert!(err.contains("big.bin"), "{err}");
    assert_eq!(
        run(&repo, &["show", "HEAD:small.txt"]).status.code(),
        Some(0)
    );
    assert_eq!(run(&repo, &["show", "HEAD:big.bin"]).status.code(), Some(2));
    let status = stdout(&run(&repo, &["status"]));
    assert!(status.contains("new file: big.bin"), "{status}");
}

#[test]
fn auto_commit_reports_when_only_oversized_files_exist() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "core.max_file_size_mb", "1"])
            .status
            .success()
    );
    repo.write("big.bin", vec![0u8; 1024 * 1024 + 512 * 1024]);

    let output = run(&repo, &["commit", "-m", "big"]);
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("skipping oversized"), "{err}");
    assert!(err.contains("big.bin"), "{err}");
}

#[test]
fn explicit_file_commits_even_over_max_file_size() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "core.max_file_size_mb", "1"])
            .status
            .success()
    );
    repo.write("big.bin", vec![0u8; 1024 * 1024 + 512 * 1024]);

    let output = run(&repo, &["commit", "-m", "big", "--", "big.bin"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!stderr(&output).contains("skipped"), "{}", stderr(&output));
    assert_eq!(run(&repo, &["show", "HEAD:big.bin"]).status.code(), Some(0));
}

#[test]
fn allow_large_files_config_is_honoured() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "core.max_file_size_mb", "1"])
            .status
            .success()
    );
    repo.write("small.txt", b"ok");
    repo.write("big.bin", vec![0u8; 1024 * 1024 + 512 * 1024]);

    let skipped = run(&repo, &["commit", "-m", "big"]);
    assert!(skipped.status.success(), "stderr: {}", stderr(&skipped));
    assert!(
        stderr(&skipped).contains("skipped 1 file(s)"),
        "{}",
        stderr(&skipped)
    );
    assert_eq!(run(&repo, &["show", "HEAD:big.bin"]).status.code(), Some(2));

    assert!(
        run(&repo, &["config", "core.allow_large_files", "true"])
            .status
            .success()
    );
    let allowed = run(&repo, &["commit", "-m", "big"]);
    assert!(allowed.status.success(), "stderr: {}", stderr(&allowed));
    assert!(
        !stderr(&allowed).contains("skipped"),
        "{}",
        stderr(&allowed)
    );
    assert_eq!(run(&repo, &["show", "HEAD:big.bin"]).status.code(), Some(0));
}

#[test]
fn object_size_ceiling_is_independent_from_admission_limit() {
    let repo = TestRepo::new();
    init(&repo);
    for (key, value) in [
        ("core.max_file_size_mb", "1"),
        ("core.max_object_size_mb", "1"),
        ("core.allow_large_files", "true"),
    ] {
        assert!(run(&repo, &["config", key, value]).status.success());
    }
    repo.write("big.bin", vec![0u8; 1024 * 1024 + 512 * 1024]);

    let blocked = run(&repo, &["commit", "-m", "ceiling"]);
    assert_eq!(blocked.status.code(), Some(2));
    let err = stderr(&blocked);
    assert!(err.contains("too large"), "{err}");
    assert!(err.contains("1048576"), "{err}");

    assert!(
        run(&repo, &["config", "core.max_object_size_mb", "2"])
            .status
            .success()
    );
    let allowed = run(&repo, &["commit", "-m", "ceiling"]);
    assert!(allowed.status.success(), "stderr: {}", stderr(&allowed));
}

#[test]
fn ignored_file_cannot_be_committed_explicitly() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write(".gitignore", b"*.log\n");
    repo.write("build.log", b"x");
    let output = run(&repo, &["commit", "-m", "x", "--", "build.log"]);
    assert_eq!(output.status.code(), Some(2));
    let text = stderr(&output);
    assert!(text.contains("ignored"), "{text}");
    assert!(text.contains("!build.log"), "{text}");
}

#[test]
fn empty_commit_requires_the_flag() {
    let repo = TestRepo::new();
    init(&repo);
    let output = run(&repo, &["commit", "-m", "empty"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("nothing to commit"));

    let output = run(&repo, &["commit", "-m", "empty", "--allow-empty"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

#[test]
fn commit_paths_are_relative_to_dash_c_directory() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("sub/a.txt", b"a");
    repo.write("sub/b.txt", b"b");

    let output = repo
        .command()
        .args(["-C", "sub", "commit", "-m", "sub", "--", "a.txt"])
        .output()
        .expect("run fodelta");
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let status = run(&repo, &["status"]);
    let text = stdout(&status);
    assert!(text.contains("new file: sub/b.txt"), "{text}");
    assert!(!text.contains("sub/a.txt"), "{text}");
}

#[test]
fn empty_message_is_rejected() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"a");
    let output = run(&repo, &["commit", "-m", "   "]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("must not be empty"));
}

#[test]
fn jobs_option_is_accepted() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"a");
    let output = run(&repo, &["--jobs", "2", "commit", "-m", "seed"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

#[cfg(unix)]
#[test]
fn unchanged_files_are_not_read_again() {
    use std::os::unix::fs::PermissionsExt;

    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"a");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());

    let path = repo.path_of("a.txt");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o000);
    std::fs::set_permissions(&path, permissions).unwrap();

    let output = run(&repo, &["commit", "-m", "noop"]);

    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o644);
    std::fs::set_permissions(&path, permissions).unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("nothing to commit"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn jobs_zero_is_rejected() {
    let repo = TestRepo::new();
    init(&repo);
    let output = run(&repo, &["--jobs", "0", "status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--jobs"), "{}", stderr(&output));
}

#[test]
fn directory_prefix_commit_leaves_other_changes() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("src/a.rs", b"a1");
    repo.write("src/b.rs", b"b1");
    repo.write("docs/x.md", b"x1");
    assert!(run(&repo, &["commit", "-m", "initial"]).status.success());

    repo.write("src/a.rs", b"a2");
    repo.write("src/b.rs", b"b2");
    repo.write("docs/x.md", b"x2");
    let output = run(&repo, &["commit", "-m", "src", "--", "src/"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("2 file(s) changed"));

    let status = stdout(&run(&repo, &["status"]));
    assert!(status.contains("modified: docs/x.md"), "{status}");
    assert!(!status.contains("src/a.rs"), "{status}");
}

#[test]
fn directory_to_file_type_change_is_committed() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("cfg/child", b"child");
    assert!(run(&repo, &["commit", "-m", "dir"]).status.success());

    std::fs::remove_dir_all(repo.path_of("cfg")).unwrap();
    repo.write("cfg", b"file");
    let output = run(&repo, &["commit", "-m", "file"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&run(&repo, &["status"])).contains("working tree clean"));
}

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

fn assert_ok(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

#[test]
fn filtered_view_hides_ignored_tracked_paths_everywhere() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("target/debug/liba.rlib", b"old");
    repo.write("src/a.rs", b"a");
    assert_ok(&run(&repo, &["commit", "-m", "before"]));
    let before = stdout(&run(&repo, &["log", "--oneline"]))
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();

    repo.write(".gitignore", b"*.rlib\n/target/\n");
    repo.write("target/debug/liba.rlib", b"new");
    repo.write("src/a.rs", b"a2");

    let default_status = stdout(&run(&repo, &["status"]));
    assert!(
        default_status.contains("target/debug/liba.rlib"),
        "{default_status}"
    );
    let filtered_status = stdout(&run(&repo, &["--filter-ignored", "status"]));
    assert!(!filtered_status.contains("liba.rlib"), "{filtered_status}");
    assert!(filtered_status.contains("src/a.rs"), "{filtered_status}");
    assert!(filtered_status.contains(".gitignore"), "{filtered_status}");

    let default_diff = stdout(&run(&repo, &["diff", "--name-status"]));
    assert!(
        default_diff.contains("target/debug/liba.rlib"),
        "{default_diff}"
    );
    let filtered_diff = stdout(&run(&repo, &["--filter-ignored", "diff", "--name-status"]));
    assert!(!filtered_diff.contains("liba.rlib"), "{filtered_diff}");
    assert!(filtered_diff.contains("src/a.rs"), "{filtered_diff}");

    assert_ok(&run(&repo, &["--filter-ignored", "commit", "-m", "clean"]));
    let after = stdout(&run(&repo, &["log", "--oneline"]))
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    let missing = run(&repo, &["show", "HEAD:target/debug/liba.rlib"]);
    assert_eq!(missing.status.code(), Some(2), "{}", stderr(&missing));

    let old_diff = stdout(&run(&repo, &["diff", &before, &after, "--name-status"]));
    assert!(old_diff.contains("target/debug/liba.rlib"), "{old_diff}");
    let filtered_old_diff = stdout(&run(
        &repo,
        &["--filter-ignored", "diff", &before, &after, "--name-status"],
    ));
    assert!(
        !filtered_old_diff.contains("liba.rlib"),
        "{filtered_old_diff}"
    );

    let log_stat = stdout(&run(&repo, &["--filter-ignored", "log", "--stat"]));
    assert!(!log_stat.contains("liba.rlib"), "{log_stat}");
    let show = stdout(&run(&repo, &["--filter-ignored", "show", &after]));
    assert!(!show.contains("liba.rlib"), "{show}");
}

#[test]
fn builtin_output_dirs_are_skipped_unless_explicitly_reincluded() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("src/main.rs", b"fn main() {}\n");
    repo.write("target/debug/app.rlib", b"bin");
    repo.write("node_modules/pkg/index.js", b"module.exports = 1;\n");
    repo.write("src/generated.pyc", b"bytecode");
    repo.write(".DS_Store", b"junk");
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "filtered"],
    ));

    for hidden in [
        "HEAD:target/debug/app.rlib",
        "HEAD:node_modules/pkg/index.js",
        "HEAD:src/generated.pyc",
    ] {
        let output = run(&repo, &["show", hidden]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{hidden}: {}",
            stdout(&output)
        );
    }
    assert_eq!(
        run(&repo, &["show", "HEAD:src/main.rs"]).status.code(),
        Some(0)
    );

    // A .gitignore negation opts a default-excluded directory back in.
    repo.write(".gitignore", b"!target/\n");
    repo.write("target/kept.txt", b"kept");
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "keep target"],
    ));
    assert_eq!(
        run(&repo, &["show", "HEAD:target/kept.txt"]).status.code(),
        Some(0)
    );
}

#[test]
fn builtin_output_dirs_do_not_hide_files_git_tracks() {
    let git_ok = std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !git_ok {
        return;
    }
    let repo = TestRepo::new();
    let init = std::process::Command::new("git")
        .arg("-C")
        .arg(repo.path())
        .arg("init")
        .output()
        .expect("run git");
    if !init.status.success() {
        return;
    }
    repo.write("target/tracked.txt", b"tracked");
    let add = std::process::Command::new("git")
        .args([
            "-C",
            repo.path().to_str().unwrap(),
            "add",
            "-f",
            "target/tracked.txt",
        ])
        .output()
        .expect("run git add");
    assert!(add.status.success());
    assert_ok(&run(&repo, &["init"]));
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "git tracked"],
    ));
    assert_eq!(
        run(&repo, &["show", "HEAD:target/tracked.txt"])
            .status
            .code(),
        Some(0)
    );
}

#[test]
fn builtin_defaults_cover_common_language_build_output() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("src/Main.java", b"class Main {}\n");
    repo.write("src/main.cpp", b"int main() {}\n");
    repo.write("src/Program.cs", b"class Program {}\n");
    repo.write("build/Main.class", b"bytecode");
    repo.write("build/app.jar", b"jar");
    repo.write("out/production/Main.class", b"bytecode");
    repo.write(".gradle/8.0/checksums.bin", b"cache");
    repo.write("cmake-build-debug/CMakeCache.txt", b"cache");
    repo.write("src/main.o", b"obj");
    repo.write("src/libfoo.a", b"archive");
    repo.write("bin/Debug/app.exe", b"binary");
    repo.write("bin/Debug/app.pdb", b"symbols");
    repo.write("obj/Debug/app.dll", b"binary");
    repo.write("TestResults/results.trx", b"results");
    repo.write("pkg/foo.test", b"binary");
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "filtered"],
    ));

    for hidden in [
        "HEAD:build/Main.class",
        "HEAD:build/app.jar",
        "HEAD:out/production/Main.class",
        "HEAD:.gradle/8.0/checksums.bin",
        "HEAD:cmake-build-debug/CMakeCache.txt",
        "HEAD:src/main.o",
        "HEAD:src/libfoo.a",
        "HEAD:bin/Debug/app.exe",
        "HEAD:bin/Debug/app.pdb",
        "HEAD:obj/Debug/app.dll",
        "HEAD:TestResults/results.trx",
        "HEAD:pkg/foo.test",
    ] {
        let output = run(&repo, &["show", hidden]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{hidden}: {}",
            stdout(&output)
        );
    }
    for visible in [
        "HEAD:src/Main.java",
        "HEAD:src/main.cpp",
        "HEAD:src/Program.cs",
    ] {
        assert_eq!(
            run(&repo, &["show", visible]).status.code(),
            Some(0),
            "{visible}"
        );
    }
}

#[test]
fn gitignore_negation_reincludes_builtin_suffixes() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("src/Main.java", b"class Main {}\n");
    repo.write("libs/Foo.class", b"checked-in bytecode");
    repo.write(".gitignore", b"!*.class\n");
    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "keep class"],
    ));
    assert_eq!(
        run(&repo, &["show", "HEAD:libs/Foo.class"]).status.code(),
        Some(0)
    );
}

#[test]
fn filtered_commit_reports_hidden_paths_and_status_lists_reasons() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write(".gitignore", b"*.log\n");
    repo.write("src/main.rs", b"fn main() {}\n");
    repo.write("bin/tool", b"tool");
    repo.write("target/debug/app", b"bin");
    repo.write("debug.log", b"log");

    let output = run(&repo, &["--filter-ignored", "commit", "-m", "filtered"]);
    assert_ok(&output);
    let err = stderr(&output);
    assert!(err.contains("filtered out 3 path(s)"), "{err}");
    assert!(err.contains("bin/"), "{err}");
    assert!(err.contains("target/"), "{err}");
    assert!(err.contains("debug.log"), "{err}");
    assert!(err.contains("status --filter-ignored --ignored"), "{err}");

    let status = run(&repo, &["--filter-ignored", "status", "--ignored"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(text.contains("Filtered files:"), "{text}");
    assert!(text.contains("bin/ (built-in default)"), "{text}");
    assert!(text.contains("target/ (built-in default)"), "{text}");
    assert!(text.contains("debug.log (.gitignore: *.log)"), "{text}");

    let normal = run(&repo, &["commit", "-m", "normal"]);
    assert_ok(&normal);
    assert!(
        !stderr(&normal).contains("filtered out"),
        "{}",
        stderr(&normal)
    );
}

#[test]
fn filtered_commit_summary_truncates_and_quiet_suppresses() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write(".gitignore", b"*.log\n");
    repo.write("src/main.rs", b"fn main() {}\n");
    for index in 0..7 {
        repo.write(&format!("f{index}.log"), b"log");
    }
    let output = run(&repo, &["--filter-ignored", "commit", "-m", "filtered"]);
    assert_ok(&output);
    let err = stderr(&output);
    assert!(err.contains("filtered out 7 path(s)"), "{err}");
    assert!(err.contains("(2 more)"), "{err}");
    assert!(err.contains("f0.log"), "{err}");
    assert!(!err.contains("f6.log"), "{err}");

    repo.write("src/next.rs", b"// next\n");
    let quiet = run(&repo, &["-q", "--filter-ignored", "commit", "-m", "quiet"]);
    assert_ok(&quiet);
    assert!(
        !stderr(&quiet).contains("filtered out"),
        "{}",
        stderr(&quiet)
    );
}

#[test]
fn nested_gitignore_rules_apply_in_filter_mode() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("src/.gitignore", b"*.tmp\n!keep.tmp\n");
    repo.write("src/drop.tmp", b"drop");
    repo.write("src/keep.tmp", b"keep");

    let output = run(&repo, &["--filter-ignored", "commit", "-m", "nested"]);
    assert_ok(&output);
    assert_eq!(
        run(&repo, &["show", "HEAD:src/keep.tmp"]).status.code(),
        Some(0)
    );
    assert_eq!(
        run(&repo, &["show", "HEAD:src/drop.tmp"]).status.code(),
        Some(2)
    );

    let status = run(&repo, &["--filter-ignored", "status", "--ignored"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(
        text.contains("src/drop.tmp (src/.gitignore: *.tmp)"),
        "{text}"
    );
}

#[test]
fn filter_flag_is_rejected_for_worktree_writing_commands() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    for args in [
        vec!["--filter-ignored", "restore"],
        vec!["--filter-ignored", "rollback", "HEAD"],
    ] {
        let output = run(&repo, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains("--filter-ignored"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn builtin_defaults_skip_operating_system_metadata() {
    let repo = TestRepo::new();
    assert_ok(&run(&repo, &["init"]));
    repo.write("src/main.rs", b"fn main() {}\n");
    repo.write(".DS_Store", b"finder");
    repo.write("._main.rs", b"apple double");
    repo.write("src/._main.rs", b"apple double");
    repo.write("__MACOSX/src/._main.rs", b"archive");
    repo.write(".Spotlight-V100/Store.db", b"index");
    repo.write("Thumbs.db", b"windows");
    repo.write("desktop.ini", b"windows");
    repo.write("$RECYCLE.BIN/junk", b"windows");
    repo.write(".directory", b"kde");
    repo.write(".gitignore", b"!._kept\n");

    assert_ok(&run(
        &repo,
        &["--filter-ignored", "commit", "-m", "filtered"],
    ));
    for hidden in [
        "HEAD:.DS_Store",
        "HEAD:._main.rs",
        "HEAD:src/._main.rs",
        "HEAD:__MACOSX/src/._main.rs",
        "HEAD:.Spotlight-V100/Store.db",
        "HEAD:Thumbs.db",
        "HEAD:desktop.ini",
        "HEAD:$RECYCLE.BIN/junk",
        "HEAD:.directory",
    ] {
        let output = run(&repo, &["show", hidden]);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{hidden}: {}",
            stdout(&output)
        );
    }
    assert_eq!(
        run(&repo, &["show", "HEAD:src/main.rs"]).status.code(),
        Some(0)
    );

    // Negation rules still opt OS metadata back in.
    repo.write("._kept", b"kept");
    assert_ok(&run(&repo, &["--filter-ignored", "commit", "-m", "kept"]));
    assert_eq!(run(&repo, &["show", "HEAD:._kept"]).status.code(), Some(0));

    let status = run(&repo, &["--filter-ignored", "status", "--ignored"]);
    assert_ok(&status);
    let text = stdout(&status);
    assert!(text.contains("Thumbs.db (built-in default)"), "{text}");
    assert!(text.contains("._main.rs (built-in default)"), "{text}");
}

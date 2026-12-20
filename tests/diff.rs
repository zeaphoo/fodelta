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

fn seed(repo: &TestRepo) {
    init(repo);
    repo.write("a.txt", b"one\ntwo\n");
    assert!(run(repo, &["commit", "-m", "first"]).status.success());
    repo.write("a.txt", b"one\nTWO\n");
    repo.write("b.txt", b"b\n");
    assert!(run(repo, &["commit", "-m", "second"]).status.success());
}

#[test]
fn default_diff_compares_worktree_with_head() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    std::fs::remove_file(repo.path_of("b.txt")).unwrap();
    repo.write("c.txt", b"c\n");

    let output = run(&repo, &["diff"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("--- a/a.txt"), "{text}");
    assert!(text.contains("-TWO"), "{text}");
    assert!(text.contains("+THREE"), "{text}");
    assert!(text.contains("deleted file mode 100644"), "{text}");
    assert!(text.contains("new file mode 100644"), "{text}");
}

#[test]
fn name_status_and_name_only() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    std::fs::remove_file(repo.path_of("b.txt")).unwrap();
    repo.write("c.txt", b"c\n");

    let output = run(&repo, &["diff", "--name-status"]);
    let text = stdout(&output);
    assert!(text.contains("M\ta.txt"), "{text}");
    assert!(text.contains("D\tb.txt"), "{text}");
    assert!(text.contains("A\tc.txt"), "{text}");

    let output = run(&repo, &["diff", "--name-only"]);
    let lines: Vec<&str> = stdout(&output)
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>()
        .leak()
        .iter()
        .map(|s| s.as_str())
        .collect();
    assert_eq!(lines, ["a.txt", "b.txt", "c.txt"]);
}

#[test]
fn stat_summary_and_exit_code() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    repo.write("c.txt", b"c\n");

    let output = run(&repo, &["diff", "--stat"]);
    let text = stdout(&output);
    assert!(text.contains("2 files changed"), "{text}");
    assert!(text.contains("insertions(+)"), "{text}");

    let output = run(&repo, &["diff", "--exit-code"]);
    assert_eq!(output.status.code(), Some(1));

    let output = run(&repo, &["diff", "HEAD", "HEAD"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).is_empty());

    let output = run(&repo, &["diff", "HEAD", "HEAD", "--exit-code"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn compares_two_revisions() {
    let repo = TestRepo::new();
    seed(&repo);
    let output = run(&repo, &["diff", "HEAD~1", "HEAD", "--name-status"]);
    let text = stdout(&output);
    assert!(text.contains("M\ta.txt"), "{text}");
    assert!(text.contains("A\tb.txt"), "{text}");
}

#[test]
fn compares_a_revision_with_the_worktree() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    let output = run(&repo, &["diff", "HEAD~1", "--", "a.txt"]);
    let text = stdout(&output);
    assert!(text.contains("-two"), "{text}");
    assert!(text.contains("+THREE"), "{text}");
}

#[test]
fn large_binaries_are_classified_before_loading_content() {
    let repo = TestRepo::new();
    init(&repo);
    let mut large = vec![b'a'; 64 * 1024];
    large[10_000] = 0;
    repo.write("large.bin", &large);
    let set = run(&repo, &["config", "diff.max_inline_bytes", "1024"]);
    assert!(set.status.success(), "stderr: {}", stderr(&set));
    let output = run(&repo, &["diff"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("Binary files /dev/null and b/large.bin differ"),
        "{text}"
    );
    assert!(!text.contains("aaaa"), "{text}");
}

#[test]
fn stored_large_binary_diff_probes_without_inlining() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "diff.max_inline_bytes", "1024"])
            .status
            .success()
    );
    let mut first = vec![b'a'; 64 * 1024];
    first[10_000] = 0;
    repo.write("large.bin", &first);
    assert!(run(&repo, &["commit", "-m", "first"]).status.success());
    let mut second = first.clone();
    second[40_000] = b'z';
    repo.write("large.bin", &second);
    assert!(run(&repo, &["commit", "-m", "second"]).status.success());

    let output = run(&repo, &["diff", "HEAD~1", "HEAD"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("Binary files a/large.bin and b/large.bin differ"),
        "{text}"
    );
    assert!(!text.contains("aaaa"), "{text}");
}

#[test]
fn rename_detection_skips_binary_and_oversized_content() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "diff.max_inline_bytes", "1024"])
            .status
            .success()
    );

    let mut binary = vec![b'x'; 64 * 1024];
    binary[10_000] = 0;
    repo.write("old.bin", &binary);
    let text = vec![b'l'; 4096];
    repo.write("old.txt", &text);
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());

    let mut changed_binary = binary.clone();
    changed_binary[40_000] = b'y';
    repo.write("new.bin", &changed_binary);
    repo.write("new.txt", vec![b'm'; 4096]);
    std::fs::remove_file(repo.path_of("old.bin")).unwrap();
    std::fs::remove_file(repo.path_of("old.txt")).unwrap();

    let output = run(&repo, &["diff", "--name-status"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("D\told.bin"), "{text}");
    assert!(text.contains("A\tnew.bin"), "{text}");
    assert!(text.contains("D\told.txt"), "{text}");
    assert!(text.contains("A\tnew.txt"), "{text}");
    assert!(!text.lines().any(|line| line.starts_with('R')), "{text}");
}

#[test]
fn exact_rename_of_large_binary_is_detected() {
    let repo = TestRepo::new();
    init(&repo);
    assert!(
        run(&repo, &["config", "diff.max_inline_bytes", "1024"])
            .status
            .success()
    );
    let mut data = vec![b'x'; 64 * 1024];
    data[10_000] = 0;
    repo.write("old.bin", &data);
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    std::fs::rename(repo.path_of("old.bin"), repo.path_of("new.bin")).unwrap();

    let output = run(&repo, &["diff", "--name-status"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output).trim(), "R100\told.bin\tnew.bin");
}

#[test]
fn binary_files_are_not_dumped() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("logo.png", b"\x89PNG\0first");
    assert!(run(&repo, &["commit", "-m", "png"]).status.success());
    repo.write("logo.png", b"\x89PNG\0second");
    let output = run(&repo, &["diff"]);
    let text = stdout(&output);
    assert!(text.contains("Binary files"), "{text}");
    assert!(!text.contains("second"), "{text}");
}

#[test]
fn path_filter_limits_output() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    repo.write("b.txt", b"b2\n");
    let output = run(&repo, &["diff", "--", "a.txt"]);
    let text = stdout(&output);
    assert!(text.contains("a/a.txt"), "{text}");
    assert!(!text.contains("b/b.txt"), "{text}");
}

#[test]
fn zero_context_omits_unchanged_lines() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    let output = run(&repo, &["diff", "-U0"]);
    let text = stdout(&output);
    assert!(text.contains("-TWO"), "{text}");
    assert!(text.contains("+THREE"), "{text}");
    assert!(!text.lines().any(|line| line == " one"), "{text}");
}

#[cfg(unix)]
#[test]
fn type_change_is_reported_as_t() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("cfg", b"data\n");
    assert!(run(&repo, &["commit", "-m", "file"]).status.success());
    std::fs::remove_file(repo.path_of("cfg")).unwrap();
    std::os::unix::fs::symlink("target", repo.path_of("cfg")).unwrap();

    let output = run(&repo, &["diff", "--name-status"]);
    assert!(stdout(&output).contains("T\tcfg"), "{}", stdout(&output));

    let output = run(&repo, &["diff"]);
    let text = stdout(&output);
    assert!(text.contains("deleted file mode 100644"), "{text}");
    assert!(text.contains("new file mode 120000"), "{text}");
}

#[test]
fn git_style_headers_for_added_and_deleted_files() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("gone.txt", b"gone\n");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    std::fs::remove_file(repo.path_of("gone.txt")).unwrap();
    repo.write("new.txt", b"new\n");

    let output = run(&repo, &["diff", "--", "gone.txt"]);
    let text = stdout(&output);
    assert!(text.contains("diff --git a/gone.txt b/gone.txt"), "{text}");
    assert!(text.contains("deleted file mode 100644"), "{text}");
    assert!(text.contains("--- a/gone.txt"), "{text}");
    assert!(text.contains("+++ /dev/null"), "{text}");
    assert!(text.contains("index "), "{text}");

    let output = run(&repo, &["diff", "--", "new.txt"]);
    let text = stdout(&output);
    assert!(text.contains("new file mode 100644"), "{text}");
    assert!(text.contains("--- /dev/null"), "{text}");
    assert!(text.contains("+++ b/new.txt"), "{text}");
}

#[test]
fn no_newline_at_end_of_file_marker() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"old");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    repo.write("a.txt", b"new");
    let output = run(&repo, &["diff"]);
    let text = stdout(&output);
    assert!(text.contains("\\ No newline at end of file"), "{text}");
}

#[test]
fn single_line_hunk_header_omits_count() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"old");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    repo.write("a.txt", b"new");
    let output = run(&repo, &["diff"]);
    assert!(stdout(&output).contains("@@ -1 +1 @@"));
}

#[test]
fn exact_renames_are_detected() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("old.txt", b"same\n");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    std::fs::rename(repo.path_of("old.txt"), repo.path_of("new.txt")).unwrap();

    let output = run(&repo, &["diff", "--name-status"]);
    assert_eq!(stdout(&output).trim(), "R100\told.txt\tnew.txt");

    let output = run(&repo, &["diff"]);
    let text = stdout(&output);
    assert!(text.contains("diff --git a/old.txt b/new.txt"), "{text}");
    assert!(text.contains("similarity index 100%"), "{text}");
    assert!(text.contains("rename from old.txt"), "{text}");
    assert!(text.contains("rename to new.txt"), "{text}");
    assert!(!text.contains("--- a/old.txt"), "{text}");

    let output = run(&repo, &["diff", "--stat"]);
    let text = stdout(&output);
    assert!(text.contains("old.txt => new.txt | 0"), "{text}");
    assert!(
        text.contains("1 file changed, 0 insertions(+), 0 deletions(-)"),
        "{text}"
    );
}

#[test]
fn whitespace_options_ignore_only_whitespace_changes() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"one two\n");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    repo.write("a.txt", b"one  two\n");

    let output = run(&repo, &["diff", "-w"]);
    assert!(output.status.success());
    assert!(stdout(&output).is_empty());

    let output = run(&repo, &["diff", "--stat", "-w"]);
    assert!(stdout(&output).is_empty());

    let output = run(&repo, &["diff", "-w", "--exit-code"]);
    assert_eq!(output.status.code(), Some(0));

    let output = run(&repo, &["diff", "--name-status", "-w"]);
    assert!(stdout(&output).contains("M\ta.txt"));
}

#[test]
fn histogram_algorithm_is_selectable() {
    let repo = TestRepo::new();
    seed(&repo);
    repo.write("a.txt", b"one\nTHREE\n");
    let output = run(&repo, &["diff", "--diff-algorithm", "histogram"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("+THREE"));
}

#[test]
fn rename_name_only_and_path_filter_use_new_path() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write(
        "old.txt", b"same
",
    );
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    std::fs::rename(repo.path_of("old.txt"), repo.path_of("new.txt")).unwrap();

    let output = run(&repo, &["diff", "--name-only"]);
    assert_eq!(stdout(&output).trim(), "new.txt");

    let output = run(&repo, &["diff", "--", "old.txt"]);
    assert!(stdout(&output).contains("rename from old.txt"));
}

#[test]
fn space_change_and_eol_options() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("a.txt", b"one two\n");
    assert!(run(&repo, &["commit", "-m", "seed"]).status.success());
    repo.write("a.txt", b"one   two\n");

    let output = run(&repo, &["diff", "-b"]);
    assert!(stdout(&output).is_empty());

    repo.write("a.txt", b"one two   \n");
    let output = run(&repo, &["diff", "--ignore-space-at-eol"]);
    assert!(stdout(&output).is_empty());
}

#[test]
fn histogram_can_be_selected_through_config() {
    let repo = TestRepo::new();
    seed(&repo);
    assert!(
        run(&repo, &["config", "diff.algorithm", "histogram"])
            .status
            .success()
    );
    repo.write("a.txt", b"one\nTHREE\n");
    let output = run(&repo, &["diff"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("+THREE"));
}

fn seed_renamable(repo: &TestRepo) {
    let mut contents = String::new();
    for index in 0..10 {
        contents.push_str(&format!("line {index}\n"));
    }
    repo.write("old.txt", contents.as_bytes());
    assert!(run(repo, &["commit", "-m", "seed"]).status.success());
    std::fs::rename(repo.path_of("old.txt"), repo.path_of("new.txt")).unwrap();
    let edited = contents.replace("line 5\n", "CHANGED\n");
    repo.write("new.txt", edited.as_bytes());
}

#[test]
fn similarity_renames_and_threshold_flags() {
    let repo = TestRepo::new();
    init(&repo);
    seed_renamable(&repo);

    let output = run(&repo, &["diff", "--name-status"]);
    assert_eq!(stdout(&output).trim(), "R90\told.txt\tnew.txt");

    let output = run(&repo, &["diff"]);
    let text = stdout(&output);
    assert!(text.contains("similarity index 90%"), "{text}");
    assert!(text.contains("rename from old.txt"), "{text}");
    assert!(text.contains("rename to new.txt"), "{text}");
    assert!(text.contains("-line 5"), "{text}");
    assert!(text.contains("+CHANGED"), "{text}");

    let output = run(&repo, &["diff", "--no-renames", "--name-status"]);
    let text = stdout(&output);
    assert!(text.contains("D\told.txt"), "{text}");
    assert!(text.contains("A\tnew.txt"), "{text}");

    let output = run(
        &repo,
        &["diff", "--rename-threshold", "95", "--name-status"],
    );
    let text = stdout(&output);
    assert!(text.contains("D\told.txt"), "{text}");
    assert!(text.contains("A\tnew.txt"), "{text}");

    let output = run(&repo, &["diff", "--diff-filter=R", "--name-status"]);
    assert_eq!(stdout(&output).trim(), "R90\told.txt\tnew.txt");
}

#[test]
fn diff_filter_rejects_unknown_letters() {
    let repo = TestRepo::new();
    seed(&repo);
    let output = run(&repo, &["diff", "--diff-filter=Z"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--diff-filter"));
}

#[test]
fn zero_requires_a_name_format() {
    let repo = TestRepo::new();
    seed(&repo);
    let output = run(&repo, &["diff", "-z"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("-z requires"));
}

#[cfg(unix)]
fn write_raw_path(repo: &TestRepo, name: &[u8], contents: &[u8]) {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    std::fs::write(repo.path().join(OsStr::from_bytes(name)), contents).expect("write raw path");
}

#[cfg(unix)]
#[test]
fn name_only_zero_keeps_paths_that_break_lines() {
    let repo = TestRepo::new();
    init(&repo);
    write_raw_path(&repo, b"line\nbreak.txt", b"x\n");

    let output = run(&repo, &["diff", "--name-only", "-z"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let records: Vec<&[u8]> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .collect();
    assert_eq!(records.len(), 1, "records: {records:?}");
    assert!(records.contains(&&b"line\nbreak.txt"[..]));
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn name_only_zero_keeps_invalid_utf8_paths() {
    let repo = TestRepo::new();
    init(&repo);
    write_raw_path(&repo, b"invalid-\xff-name.txt", b"y\n");

    let output = run(&repo, &["diff", "--name-only", "-z"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let records: Vec<&[u8]> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .collect();
    assert_eq!(records.len(), 1, "records: {records:?}");
    assert!(records.contains(&&b"invalid-\xff-name.txt"[..]));
}

#[test]
fn name_status_zero_reports_a_rename() {
    let repo = TestRepo::new();
    init(&repo);
    seed_renamable(&repo);

    let output = run(&repo, &["diff", "--name-status", "-z"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let records: Vec<&[u8]> = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .collect();
    assert_eq!(records.len(), 3, "records: {records:?}");
    assert!(records[0].starts_with(b"R"), "records: {records:?}");
    assert_eq!(records[1], b"old.txt");
    assert_eq!(records[2], b"new.txt");
}

#[test]
fn invalid_utf8_text_is_diffed_instead_of_hidden_as_binary() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("latin1.txt", b"caf\xe9\n");
    assert!(run(&repo, &["commit", "-m", "latin1"]).status.success());
    repo.write("latin1.txt", b"caf\xe9s\n");

    let output = run(&repo, &["diff"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("Binary files"), "{text}");
    assert!(text.contains("-caf"), "{text}");
    assert!(text.contains("+caf"), "{text}");
}

fn changed_three(repo: &TestRepo) {
    seed(repo);
    repo.write("a.txt", b"one\nTHREE\n");
    std::fs::remove_file(repo.path_of("b.txt")).unwrap();
    repo.write("c.txt", b"c\n");
}

#[test]
fn max_files_limits_each_output_mode() {
    let repo = TestRepo::new();
    changed_three(&repo);

    let output = run(&repo, &["diff", "--max-files", "1"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output).matches("diff --git").count(), 1);
    assert!(
        stderr(&output).contains("showing 1 of 3 changes"),
        "{}",
        stderr(&output)
    );

    let output = run(&repo, &["diff", "--name-status", "--max-files", "1"]);
    assert_eq!(stdout(&output).lines().count(), 1);
    assert!(
        stderr(&output).contains("showing 1 of 3 changes"),
        "{}",
        stderr(&output)
    );

    let output = run(&repo, &["diff", "--name-only", "-z", "--max-files", "1"]);
    let records = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .count();
    assert_eq!(records, 1);
    assert!(stderr(&output).contains("showing 1 of 3 changes"));
}

#[test]
fn max_bytes_truncates_a_patch_at_a_line_boundary() {
    let repo = TestRepo::new();
    init(&repo);
    repo.write("big.txt", "line\n".repeat(200));
    assert!(run(&repo, &["commit", "-m", "big"]).status.success());
    repo.write("big.txt", "LINE\n".repeat(200));

    let output = run(&repo, &["diff", "--max-bytes", "300"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(output.stdout.len() <= 300, "{} bytes", output.stdout.len());
    assert_eq!(output.stdout.last(), Some(&b'\n'));
    assert!(
        stderr(&output).contains("output truncated at 300 bytes"),
        "{}",
        stderr(&output)
    );

    let output = run(&repo, &["diff", "--max-bytes", "300", "--exit-code"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn max_bytes_truncates_a_stat_at_a_line_boundary() {
    let repo = TestRepo::new();
    changed_three(&repo);

    let output = run(&repo, &["diff", "--stat", "--max-bytes", "120"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!output.stdout.is_empty(), "at least one complete record");
    assert!(output.stdout.len() <= 120, "{} bytes", output.stdout.len());
    assert_eq!(output.stdout.last(), Some(&b'\n'));
    assert!(
        stderr(&output).contains("output truncated at 120 bytes"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn limits_are_quiet_when_nothing_is_cut() {
    let repo = TestRepo::new();
    changed_three(&repo);
    let output = run(
        &repo,
        &["diff", "--max-files", "10", "--max-bytes", "100000"],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
}

#[test]
fn limits_reject_zero() {
    let repo = TestRepo::new();
    seed(&repo);
    for args in [["diff", "--max-files", "0"], ["diff", "--max-bytes", "0"]] {
        let output = run(&repo, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

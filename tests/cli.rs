use std::process::Command;

fn fodelta() -> Command {
    Command::new(env!("CARGO_BIN_EXE_fodelta"))
}

#[test]
fn version_flag_reports_package_version() {
    let output = fodelta().arg("--version").output().expect("run fodelta");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected = format!("fodelta {}", env!("CARGO_PKG_VERSION"));
    assert!(stdout.contains(&expected), "unexpected version: {stdout}");
}

#[test]
fn help_lists_every_command() {
    let output = fodelta().arg("--help").output().expect("run fodelta");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for command in [
        "init", "status", "commit", "log", "show", "diff", "restore", "rollback", "safety",
        "ignore", "gc", "fsck", "config",
    ] {
        assert!(
            stdout.contains(command),
            "help is missing {command}:\n{stdout}"
        );
    }
}

#[test]
fn unknown_command_exits_with_usage_error() {
    let output = fodelta()
        .arg("not-a-command")
        .output()
        .expect("run fodelta");
    assert_eq!(output.status.code(), Some(2));
}

/// A reader that stops early must not turn into a Rust panic on stderr.
/// Before the default `SIGPIPE` disposition was restored, `println!` reported
/// a broken pipe and exited with 101.
#[cfg(unix)]
#[test]
fn broken_pipe_does_not_panic() {
    use std::io::Read;
    use std::process::Stdio;

    let dir = tempfile::tempdir().expect("temp dir");
    let bin = env!("CARGO_BIN_EXE_fodelta");
    let run = |args: &[&str]| {
        let output = Command::new(bin)
            .current_dir(dir.path())
            .args(args)
            .output()
            .expect("run fodelta");
        assert!(output.status.success(), "{:?}", output);
    };
    run(&["init"]);
    // Larger than a pipe buffer, so the writer blocks and then sees the reader
    // disappear instead of finishing first.
    std::fs::write(dir.path().join("big.txt"), vec![b'a'; 512 * 1024]).expect("write big file");
    run(&["commit", "-m", "big"]);

    let mut child = Command::new(bin)
        .current_dir(dir.path())
        .args(["show", "HEAD"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fodelta");
    let mut stdout = child.stdout.take().expect("stdout pipe");
    let mut prefix = [0u8; 4096];
    stdout.read_exact(&mut prefix).expect("read prefix");
    drop(stdout);

    let output = child.wait_with_output().expect("wait for fodelta");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "stderr: {stderr}");
    assert!(
        !stderr.contains("Broken pipe"),
        "the pipe error must stay quiet: {stderr}"
    );
}

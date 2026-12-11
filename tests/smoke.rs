mod common;

#[test]
fn version_runs_through_test_helper() {
    let output = common::fodelta_cmd()
        .arg("--version")
        .output()
        .expect("run fodelta");
    assert!(output.status.success());
    let expected = format!("fodelta {}", env!("CARGO_PKG_VERSION"));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(&expected),
        "unexpected version output"
    );
}

use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct SourceFile(PathBuf);

impl SourceFile {
    fn new(extension: &str, source: &str) -> Self {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "potoo-potoo-kalimat-{}-{id}.{extension}",
            std::process::id()
        ));
        fs::write(&path, source).expect("temporary source should be writable");
        Self(path)
    }
}

impl Drop for SourceFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn run_source(source: &str, prefix_args: &[&str], input: Option<&[u8]>) -> Output {
    let source = SourceFile::new("kalimat", source);
    let mut child = Command::new(env!("CARGO_BIN_EXE_potoo-kalimat"))
        .args(prefix_args)
        .arg(&source.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("CLI should start");
    if let Some(input) = input {
        child
            .stdin
            .as_mut()
            .expect("stdin should be piped")
            .write_all(input)
            .expect("test input should be writable");
    }
    drop(child.stdin.take());
    child.wait_with_output().expect("CLI should finish")
}

fn assert_output(output: &Output, expected: &[u8]) {
    assert!(
        output.status.success(),
        "CLI failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, expected);
}

#[test]
fn cli_runs_documented_example_and_matches_exact_stdout() {
    let output = run_source("اطبع \"Hello\"\n", &[], None);
    assert_output(&output, b"Hello\n");
}

#[test]
fn cli_reads_standard_input_and_matches_exact_stdout() {
    let output = run_source("اقرأ value\nاطبع value\n", &[], Some(b"42\n"));
    assert_output(&output, b"42\n");
}

#[test]
fn cli_executes_reference_feature_and_matches_exact_stdout() {
    let output = run_source("values = {}\nvalues[1] = 7\nاطبع values[1]\n", &[], None);
    assert_output(&output, b"7\n");
}

#[test]
fn cli_rejects_malformed_source_with_useful_diagnostic() {
    let output = run_source("هذا ليس أمرًا\n", &[], None);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("1:"),
        "missing source line and column: {stderr}"
    );
    assert!(
        stderr.to_lowercase().contains("unexpected token"),
        "missing useful diagnostic: {stderr}"
    );
}

#[test]
fn cli_preserves_text_input_and_concatenates_output_values() {
    assert_output(
        &run_source(
            "read value\nprint \"[\", value, \"]\"",
            &[],
            Some("أحمد علي\n".as_bytes()),
        ),
        "[أحمد علي]\n".as_bytes(),
    );
    assert_output(
        &run_source("read value\nprint \"[\", value, \"]\"", &[], Some(b"\n")),
        b"[]\n",
    );
    assert!(!run_source("read value", &[], Some(b"")).status.success());
    assert_output(
        &run_source("read #value\nprint value", &[], Some(b" 42 \n")),
        b"42\n",
    );
    assert_output(
        &run_source("print \"a\", \" \", \"b\"...", &[], None),
        b"a b",
    );
}

#[test]
fn deep_expressions_and_blocks_fail_without_aborting_the_process() {
    for source in [
        format!("print {}1{}", "(".repeat(10_000), ")".repeat(10_000)),
        format!("print {}1", "- ".repeat(10_000)),
        format!(
            "{}print 1\n{}",
            "while true\n".repeat(1000),
            "loop\n".repeat(1000)
        ),
    ] {
        let output = run_source(&source, &[], None);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("exceeds"));
    }
}

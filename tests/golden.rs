//! Golden tests: the port output must equal the output of the original
//! (saved in golden/<case>/) for the same arguments.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Read a text file and change CRLF to LF.
fn read_text(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
    text.replace("\r\n", "\n")
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn run_in(dir: &Path, args: &[String]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_lpc"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run lpc");
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        err: String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n"),
    }
}

/// How to compare stderr with the golden file.
enum ErrCheck {
    /// Equal text.
    Exact,
    /// Both start with this text (the rest is a library message that differs).
    Prefix(&'static str),
}

fn golden_case(name: &str, err_mode: ErrCheck) {
    let dir = root().join("golden").join(name);
    let args: Vec<String> = read_text(&dir.join("args.txt"))
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let want_code: i32 = read_text(&dir.join("exit_code.txt")).trim().parse().expect("exit code");
    let want_out = read_text(&dir.join("stdout.txt"));
    let want_err = read_text(&dir.join("stderr.txt"));
    let got = run_in(&root(), &args);
    assert_eq!(got.code, want_code, "exit code of case {}; stderr: {}", name, got.err);
    assert_eq!(got.out, want_out, "stdout of case {}", name);
    match err_mode {
        ErrCheck::Exact => assert_eq!(got.err, want_err, "stderr of case {}", name),
        ErrCheck::Prefix(p) => {
            assert!(want_err.starts_with(p), "golden stderr of {} does not start with {}", name, p);
            assert!(got.err.starts_with(p), "stderr of {} is {}", name, got.err);
        }
    }
}

#[test]
fn golden_clean_check_json() {
    golden_case("clean_check_json", ErrCheck::Exact);
}

#[test]
fn golden_clean_check_text() {
    golden_case("clean_check_text", ErrCheck::Exact);
}

#[test]
fn golden_clean_check_md() {
    golden_case("clean_check_md", ErrCheck::Exact);
}

#[test]
fn golden_defects_batch_json() {
    golden_case("defects_batch_json", ErrCheck::Exact);
}

#[test]
fn golden_defects_batch_text() {
    golden_case("defects_batch_text", ErrCheck::Exact);
}

#[test]
fn golden_defects_batch_md() {
    golden_case("defects_batch_md", ErrCheck::Exact);
}

#[test]
fn golden_defect_check_md() {
    golden_case("defect_check_md", ErrCheck::Exact);
}

#[test]
fn golden_edge_check_json() {
    golden_case("edge_check_json", ErrCheck::Exact);
}

#[test]
fn golden_edge_check_md() {
    golden_case("edge_check_md", ErrCheck::Exact);
}

#[test]
fn golden_edge_batch_text() {
    golden_case("edge_batch_text", ErrCheck::Exact);
}

#[test]
fn golden_edge_image_flag_json() {
    golden_case("edge_image_flag_json", ErrCheck::Exact);
}

#[test]
fn golden_edge_record_dir_json() {
    golden_case("edge_record_dir_json", ErrCheck::Exact);
}

#[test]
fn golden_error_dup_spec() {
    golden_case("error_dup_spec", ErrCheck::Exact);
}

#[test]
fn golden_error_bad_regex() {
    golden_case("error_bad_regex", ErrCheck::Prefix("error: spec: field item has a bad regex: "));
}

#[test]
fn golden_error_bad_escape() {
    golden_case(
        "error_bad_escape",
        ErrCheck::Prefix("error: bad JSON in golden/errors/bad_escape_spec.json: "),
    );
}

#[test]
fn golden_error_missing_label() {
    golden_case("error_missing_label", ErrCheck::Exact);
}

#[test]
fn golden_error_empty_label() {
    golden_case(
        "error_empty_label",
        ErrCheck::Prefix("error: bad JSON in golden/errors/empty.elements.json: "),
    );
}

#[test]
fn golden_error_bad_value() {
    golden_case("error_bad_value", ErrCheck::Exact);
}

#[test]
fn golden_error_image() {
    // The original needs optional image packages; the port does not read images.
    golden_case("error_image", ErrCheck::Prefix("error: image input "));
}

#[test]
fn golden_error_bad_option() {
    golden_case("error_bad_option", ErrCheck::Exact);
}

#[test]
fn golden_error_bad_float() {
    golden_case("error_bad_float", ErrCheck::Exact);
}

#[test]
fn golden_error_no_command() {
    golden_case("error_no_command", ErrCheck::Exact);
}

#[test]
fn golden_error_missing_dir() {
    golden_case("error_missing_dir", ErrCheck::Exact);
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lpc-rs-{}-{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("make temp dir");
    dir
}

/// Every file in `a` has the same text as the file of that name in `b`.
fn same_files(a: &Path, b: &Path) {
    let mut count = 0;
    for entry in fs::read_dir(a).expect("read dir") {
        let path = entry.expect("entry").path();
        let name = path.file_name().expect("name").to_owned();
        assert_eq!(read_text(&path), read_text(&b.join(&name)), "{:?}", name);
        count += 1;
    }
    assert_eq!(count, 24, "file count");
}

#[test]
fn golden_demo() {
    let dir = temp_dir("demo");
    let got = run_in(&dir, &["demo".to_string()]);
    let want = read_text(&root().join("golden").join("demo").join("stdout.txt"));
    assert_eq!(got.code, 1, "demo exit code");
    // Line 1 names the skipped images; its reason differs in the port.
    let got_lines: Vec<&str> = got.out.lines().collect();
    let want_lines: Vec<&str> = want.lines().collect();
    assert!(got_lines[0].starts_with("images skipped:"));
    assert_eq!(got_lines[1..], want_lines[1..]);
    assert!(got.out.ends_with("Checked 11 label(s): 8 ERROR, 2 WARN\n"));
    same_files(&dir.join("demo_out"), &root().join("samples"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn golden_generate_sample_equals_samples() {
    let dir = temp_dir("gen");
    let got = run_in(&dir, &["generate-sample".to_string(), "--out".to_string(), "s".to_string()]);
    assert_eq!(got.code, 0);
    assert!(got.out.ends_with("wrote sample files to s\n"), "{}", got.out);
    same_files(&dir.join("s"), &root().join("samples"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn crlf_inputs_give_the_same_report() {
    let dir = temp_dir("crlf");
    for entry in fs::read_dir(root().join("samples")).expect("read samples") {
        let path = entry.expect("entry").path();
        let text = read_text(&path).replace('\n', "\r\n");
        fs::write(dir.join(path.file_name().expect("name")), text).expect("write");
    }
    let args: Vec<String> = ["batch", "--spec", "label_spec.json", "--dir", "."]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let got = run_in(&dir, &args);
    let want = read_text(&root().join("golden").join("defects_batch_text").join("stdout.txt"));
    assert_eq!(got.code, 1);
    assert_eq!(got.out, want);
    let _ = fs::remove_dir_all(&dir);
}

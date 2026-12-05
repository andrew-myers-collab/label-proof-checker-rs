//! Command line: check, batch, generate-sample, demo.

use crate::json::py_repr_str;
use crate::report::{self, FileResult};
use crate::rules::{self, Finding};
use crate::sample;
use crate::spec::{check_elements, check_record, check_spec, load_json, LpcError, Record, Spec};
use std::fs;
use std::path::Path;

const ELEMENTS_EXT: &str = ".elements.json";
const IMAGE_EXT: [&str; 3] = [".png", ".jpg", ".jpeg"];
const COMMANDS: [&str; 4] = ["check", "batch", "generate-sample", "demo"];
const FORMATS: [&str; 3] = ["text", "json", "md"];

/// The error for an image file. The original reads images; this port does not.
pub const IMAGE_MSG: &str =
    "image input is not supported in this port (use the original label-proof-checker)";

/// What a run gives back: the exit code and the text for stdout and stderr.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub code: i32,
    pub out: String,
    pub err: String,
}

fn usage_error(msg: String) -> Output {
    Output {
        code: 2,
        out: String::new(),
        err: format!("error: {}\n", msg),
    }
}

fn help() -> Output {
    let text = "usage: lpc [-h] {check,batch,generate-sample,demo} ...\n\n\
        Compare a label with a spec and a data record.\n\n\
        commands:\n\
        \x20 check  --spec FILE --label FILE [--record FILE] [--format text|json|md] [--tol-mm MM] [--ocr]\n\
        \x20 batch  --spec FILE --dir DIR [--record-dir DIR] [--format text|json|md] [--tol-mm MM] [--ocr]\n\
        \x20 generate-sample --out DIR\n\
        \x20 demo\n";
    Output {
        code: 0,
        out: text.to_string(),
        err: String::new(),
    }
}

/// The parsed options of one command.
#[derive(Debug, Default)]
struct Opts {
    spec: String,
    label: String,
    record: String,
    dir: String,
    record_dir: String,
    out: String,
    format: String,
    tol_mm: f64,
}

/// True for text that argparse takes as a negative number, not an option.
fn negative_number(a: &str) -> bool {
    match a.strip_prefix('-') {
        Some(rest) if !rest.is_empty() => {
            let mut parts = rest.splitn(2, '.');
            let whole = parts.next().unwrap_or("");
            let frac = parts.next();
            let all_digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
            match frac {
                None => !whole.is_empty() && all_digits(whole),
                Some(f) => !f.is_empty() && all_digits(whole) && all_digits(f),
            }
        }
        _ => false,
    }
}

fn is_option(a: &str) -> bool {
    a.starts_with('-') && a.len() > 1 && !negative_number(a)
}

/// The options of each command: (name, takes a value).
fn options_of(command: &str) -> Vec<(&'static str, bool)> {
    match command {
        "check" => vec![("--spec", true), ("--format", true), ("--tol-mm", true),
                        ("--ocr", false), ("--label", true), ("--record", true)],
        "batch" => vec![("--spec", true), ("--format", true), ("--tol-mm", true),
                        ("--ocr", false), ("--dir", true), ("--record-dir", true)],
        "generate-sample" => vec![("--out", true)],
        _ => Vec::new(),
    }
}

fn required_of(command: &str) -> Vec<&'static str> {
    match command {
        "check" => vec!["--spec", "--label"],
        "batch" => vec!["--spec", "--dir"],
        "generate-sample" => vec!["--out"],
        _ => Vec::new(),
    }
}

/// Find an option by its full name or by a unique start of its name.
fn resolve(name: &str, options: &[(&'static str, bool)]) -> Result<Option<(&'static str, bool)>, String> {
    if let Some(found) = options.iter().find(|(n, _)| *n == name) {
        return Ok(Some(*found));
    }
    if !name.starts_with("--") {
        return Ok(None);
    }
    let hits: Vec<(&'static str, bool)> =
        options.iter().copied().filter(|(n, _)| n.starts_with(name)).collect();
    match hits.len() {
        0 => Ok(None),
        1 => Ok(Some(hits[0])),
        _ => {
            let names: Vec<&str> = hits.iter().map(|(n, _)| *n).collect();
            Err(format!("ambiguous option: {} could match {}", name, names.join(", ")))
        }
    }
}

/// Parse the arguments after the command name.
fn parse_options(command: &str, rest: &[String], extras: &mut Vec<String>) -> Result<Opts, Output> {
    let options = options_of(command);
    let mut opts = Opts {
        format: "text".to_string(),
        tol_mm: 2.0,
        ..Opts::default()
    };
    let mut seen: Vec<&'static str> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].as_str();
        if a == "--" {
            extras.extend(rest[i + 1..].iter().cloned());
            break;
        }
        if !is_option(a) {
            extras.push(a.to_string());
            i += 1;
            continue;
        }
        let (name, inline) = match a.find('=') {
            Some(p) if a.starts_with("--") => (&a[..p], Some(a[p + 1..].to_string())),
            _ => (a, None),
        };
        if name == "-h" || name == "--help" {
            return Err(help());
        }
        let (opt, takes_value) = match resolve(name, &options) {
            Ok(Some(found)) => found,
            Ok(None) => {
                extras.push(a.to_string());
                i += 1;
                continue;
            }
            Err(msg) => return Err(usage_error(msg)),
        };
        if !takes_value {
            if let Some(v) = inline {
                return Err(usage_error(format!(
                    "argument {}: ignored explicit argument {}", opt, py_repr_str(&v))));
            }
            // --ocr only changes image reading, which this port does not do.
            seen.push(opt);
            i += 1;
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => {
                if i + 1 < rest.len() && !is_option(&rest[i + 1]) {
                    i += 1;
                    rest[i].clone()
                } else {
                    return Err(usage_error(format!("argument {}: expected one argument", opt)));
                }
            }
        };
        match opt {
            "--spec" => opts.spec = value,
            "--label" => opts.label = value,
            "--record" => opts.record = value,
            "--dir" => opts.dir = value,
            "--record-dir" => opts.record_dir = value,
            "--out" => opts.out = value,
            "--format" => {
                if !FORMATS.contains(&value.as_str()) {
                    return Err(usage_error(format!(
                        "argument --format: invalid choice: {} (choose from {})",
                        py_repr_str(&value), FORMATS.join(", "))));
                }
                opts.format = value;
            }
            "--tol-mm" => match value.trim().parse::<f64>() {
                Ok(v) => opts.tol_mm = v,
                Err(_) => {
                    return Err(usage_error(format!(
                        "argument --tol-mm: invalid float value: {}", py_repr_str(&value))));
                }
            },
            _ => {}
        }
        seen.push(opt);
        i += 1;
    }
    let missing: Vec<&str> = required_of(command)
        .into_iter()
        .filter(|r| !seen.contains(r))
        .collect();
    if !missing.is_empty() {
        return Err(usage_error(format!(
            "the following arguments are required: {}", missing.join(", "))));
    }
    Ok(opts)
}

fn ends_with_ci(name: &str, suffix: &str) -> bool {
    name.len() >= suffix.len()
        && name.is_char_boundary(name.len() - suffix.len())
        && name[name.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

fn is_image(name: &str) -> bool {
    IMAGE_EXT.iter().any(|ext| ends_with_ci(name, ext))
}

fn is_label(name: &str) -> bool {
    ends_with_ci(name, ELEMENTS_EXT) || is_image(name)
}

/// The file name without ".elements.json" or without its last extension.
fn stem(name: &str) -> String {
    if ends_with_ci(name, ELEMENTS_EXT) {
        return name[..name.len() - ELEMENTS_EXT.len()].to_string();
    }
    if let Some(p) = name.rfind('.') {
        if name[..p].chars().any(|c| c != '.') {
            return name[..p].to_string();
        }
    }
    name.to_string()
}

fn check_file(spec: &Spec, path: &str, record: Option<&Record>, tol: f64) -> Result<Vec<Finding>, LpcError> {
    if ends_with_ci(path, ELEMENTS_EXT) {
        let doc = check_elements(&load_json(path)?, path)?;
        Ok(rules::check(spec, &doc, record, tol))
    } else if is_image(path) {
        Err(LpcError(IMAGE_MSG.to_string()))
    } else {
        Err(LpcError(format!(
            "label file must end in .elements.json, .png, .jpg or .jpeg: {}", path)))
    }
}

fn finish(results: &[FileResult], spec: &Spec, fmt: &str, out: &mut String) -> i32 {
    out.push_str(&report::render(results, fmt, &spec.spec_id));
    out.push('\n');
    if report::counts(results).0 > 0 {
        1
    } else {
        0
    }
}

fn load_spec(path: &str) -> Result<Spec, LpcError> {
    check_spec(&load_json(path)?)
}

fn cmd_check(o: &Opts, out: &mut String) -> Result<i32, LpcError> {
    let spec = load_spec(&o.spec)?;
    let record = if o.record.is_empty() {
        None
    } else {
        Some(check_record(load_json(&o.record)?)?)
    };
    let found = check_file(&spec, &o.label, record.as_ref(), o.tol_mm)?;
    Ok(finish(&[(o.label.clone(), found)], &spec, &o.format, out))
}

fn run_batch(
    spec: &Spec,
    directory: &str,
    record_dir: &str,
    fmt: &str,
    tol: f64,
    only_elements: bool,
    out: &mut String,
) -> Result<i32, LpcError> {
    if !Path::new(directory).is_dir() {
        return Err(LpcError(format!("not a directory: {}", directory)));
    }
    let entries = fs::read_dir(directory)
        .map_err(|e| LpcError(format!("cannot read {}: {}", directory, e)))?;
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| LpcError(format!("cannot read {}: {}", directory, e)))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if is_label(&name) && (!only_elements || ends_with_ci(&name, ELEMENTS_EXT)) {
            names.push(name);
        }
    }
    names.sort();
    let rec_dir = if record_dir.is_empty() { directory } else { record_dir };
    let mut results: Vec<FileResult> = Vec::new();
    for name in names {
        let rec_path = Path::new(rec_dir).join(format!("{}.record.json", stem(&name)));
        let record = if rec_path.is_file() {
            let text = rec_path.to_string_lossy().to_string();
            Some(check_record(load_json(&text)?)?)
        } else {
            None
        };
        let label_path = Path::new(directory).join(&name).to_string_lossy().to_string();
        let found = check_file(spec, &label_path, record.as_ref(), tol)?;
        results.push((name, found));
    }
    Ok(finish(&results, spec, fmt, out))
}

fn cmd_batch(o: &Opts, out: &mut String) -> Result<i32, LpcError> {
    let spec = load_spec(&o.spec)?;
    run_batch(&spec, &o.dir, &o.record_dir, &o.format, o.tol_mm, false, out)
}

fn cmd_generate(o: &Opts, out: &mut String) -> Result<i32, LpcError> {
    sample::generate(&o.out).map_err(LpcError)?;
    out.push_str(sample::IMAGES_SKIPPED);
    out.push('\n');
    out.push_str(&format!("wrote sample files to {}\n", o.out));
    Ok(0)
}

fn cmd_demo(out: &mut String) -> Result<i32, LpcError> {
    let dir = "demo_out";
    sample::generate(dir).map_err(LpcError)?;
    out.push_str(sample::IMAGES_SKIPPED);
    out.push('\n');
    let spec_path = Path::new(dir).join("label_spec.json").to_string_lossy().to_string();
    let spec = load_spec(&spec_path)?;
    // The demo checks the element files only, as the original does.
    run_batch(&spec, dir, "", "text", 2.0, true, out)
}

/// Run the command line. `args` excludes the program name.
pub fn run(args: &[String]) -> Output {
    let mut extras: Vec<String> = Vec::new();
    let mut command: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "-h" || a == "--help" {
            return help();
        }
        if is_option(a) {
            extras.push(a.clone());
            continue;
        }
        command = Some(a.clone());
        rest = args[i + 1..].to_vec();
        break;
    }
    let command = match command {
        Some(c) => c,
        None => return usage_error("the following arguments are required: command".to_string()),
    };
    if !COMMANDS.contains(&command.as_str()) {
        return usage_error(format!(
            "argument command: invalid choice: {} (choose from {})",
            py_repr_str(&command), COMMANDS.join(", ")));
    }
    let opts = match parse_options(&command, &rest, &mut extras) {
        Ok(o) => o,
        Err(output) => return output,
    };
    if !extras.is_empty() {
        return usage_error(format!("unrecognized arguments: {}", extras.join(" ")));
    }
    let mut out = String::new();
    let result = match command.as_str() {
        "check" => cmd_check(&opts, &mut out),
        "batch" => cmd_batch(&opts, &mut out),
        "generate-sample" => cmd_generate(&opts, &mut out),
        _ => cmd_demo(&mut out),
    };
    match result {
        Ok(code) => Output { code, out, err: String::new() },
        Err(LpcError(msg)) => Output { code: 2, out, err: format!("error: {}\n", msg) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn stem_rules() {
        assert_eq!(stem("a.elements.json"), "a");
        assert_eq!(stem("A.ELEMENTS.JSON"), "A");
        assert_eq!(stem("b.png"), "b");
        assert_eq!(stem(".png"), ".png");
    }

    #[test]
    fn negative_numbers_are_values() {
        assert!(negative_number("-1"));
        assert!(negative_number("-0.5"));
        assert!(!negative_number("-x"));
        assert!(!is_option("-2"));
        assert!(is_option("--spec"));
    }

    #[test]
    fn option_prefix_and_missing_value() {
        let o = run(&args(&["check", "--spec"]));
        assert_eq!(o.code, 2);
        assert_eq!(o.err, "error: argument --spec: expected one argument\n");
        let o = run(&args(&["check", "--lab", "x.txt", "--spec", "missing.json"]));
        assert_eq!(o.code, 2);
        assert!(o.err.starts_with("error: cannot read missing.json"), "{}", o.err);
    }

    #[test]
    fn invalid_choices() {
        let o = run(&args(&["foo"]));
        assert_eq!(o.err, "error: argument command: invalid choice: 'foo' (choose from check, batch, generate-sample, demo)\n");
        let o = run(&args(&["check", "--spec", "a", "--label", "b", "--format", "xml"]));
        assert_eq!(o.err, "error: argument --format: invalid choice: 'xml' (choose from text, json, md)\n");
        let o = run(&args(&["demo", "extra"]));
        assert_eq!(o.err, "error: unrecognized arguments: extra\n");
    }

    #[test]
    fn help_exits_zero() {
        let o = run(&args(&["--help"]));
        assert_eq!(o.code, 0);
        assert!(o.out.starts_with("usage: lpc"));
    }
}

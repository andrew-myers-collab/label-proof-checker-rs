//! Format findings as text, JSON, or Markdown.

use crate::json::Json;
use crate::rules::Finding;

/// One checked file: its name and its findings in report order.
pub type FileResult = (String, Vec<Finding>);

/// Count (ERROR, WARN) findings.
pub fn counts(results: &[FileResult]) -> (usize, usize) {
    let mut errors = 0;
    let mut warnings = 0;
    for (_, found) in results {
        for f in found {
            match f.severity.as_str() {
                "ERROR" => errors += 1,
                "WARN" => warnings += 1,
                _ => {}
            }
        }
    }
    (errors, warnings)
}

pub fn summary_line(results: &[FileResult]) -> String {
    let (e, w) = counts(results);
    format!("Checked {} label(s): {} ERROR, {} WARN", results.len(), e, w)
}

fn s(text: &str) -> Json {
    Json::Str(text.to_string())
}

fn to_json(results: &[FileResult], spec_id: &Json) -> Json {
    let (e, w) = counts(results);
    let mut findings = Vec::new();
    for (name, found) in results {
        for f in found {
            findings.push(Json::Obj(vec![
                ("file".to_string(), s(name)),
                ("rule".to_string(), s(&f.rule)),
                ("severity".to_string(), s(&f.severity)),
                ("field".to_string(), s(&f.field)),
                ("message".to_string(), s(&f.message)),
            ]));
        }
    }
    Json::Obj(vec![
        ("spec_id".to_string(), spec_id.clone()),
        ("checked".to_string(), Json::Int(results.len().to_string())),
        ("errors".to_string(), Json::Int(e.to_string())),
        ("warnings".to_string(), Json::Int(w.to_string())),
        ("findings".to_string(), Json::Arr(findings)),
    ])
}

fn to_md(results: &[FileResult], spec_id: &Json) -> String {
    let mut lines: Vec<String> = vec![
        "# Label proof check".to_string(),
        String::new(),
        format!("Spec: {}", spec_id.py_str()),
        String::new(),
    ];
    for (name, found) in results {
        lines.push(format!("## {}", name));
        lines.push(String::new());
        if found.is_empty() {
            lines.push("no differences found".to_string());
            lines.push(String::new());
            continue;
        }
        lines.push("| Rule | Severity | Field | Message |".to_string());
        lines.push("| --- | --- | --- | --- |".to_string());
        for f in found {
            lines.push(format!(
                "| {} | {} | {} | {} |",
                f.rule,
                f.severity,
                f.field,
                f.message.replace('|', "\\|")
            ));
        }
        lines.push(String::new());
    }
    lines.push(summary_line(results));
    lines.push(String::new());
    lines.push(
        "This report lists differences only. It does not grade barcode print quality \
         and makes no compliance claim."
            .to_string(),
    );
    lines.join("\n")
}

fn to_text(results: &[FileResult]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (name, found) in results {
        for f in found {
            lines.push(format!("{}: {} {} {}: {}", name, f.rule, f.severity, f.field, f.message));
        }
    }
    lines.push(summary_line(results));
    lines.join("\n")
}

/// Render the report. `fmt` is "text", "json", or "md". No final newline.
pub fn render(results: &[FileResult], fmt: &str, spec_id: &Json) -> String {
    match fmt {
        "json" => to_json(results, spec_id).dump(),
        "md" => to_md(results, spec_id),
        _ => to_text(results),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(rule: &str, severity: &str) -> Finding {
        Finding {
            rule: rule.to_string(),
            severity: severity.to_string(),
            field: "lot".to_string(),
            message: "a|b".to_string(),
        }
    }

    #[test]
    fn counts_ignore_info() {
        let results = vec![(
            "x".to_string(),
            vec![finding("LBL002", "ERROR"), finding("LBL006", "WARN"), finding("LBL012", "INFO")],
        )];
        assert_eq!(counts(&results), (1, 1));
        assert_eq!(summary_line(&results), "Checked 1 label(s): 1 ERROR, 1 WARN");
    }

    #[test]
    fn md_escapes_pipes_and_says_no_differences() {
        let results = vec![
            ("a".to_string(), vec![finding("LBL002", "ERROR")]),
            ("b".to_string(), Vec::new()),
        ];
        let md = render(&results, "md", &Json::Str("S".to_string()));
        assert!(md.contains("| LBL002 | ERROR | lot | a\\|b |"));
        assert!(md.contains("## b\n\nno differences found"));
        assert!(md.ends_with("makes no compliance claim."));
    }

    #[test]
    fn json_key_order() {
        let results = vec![("a".to_string(), vec![finding("LBL002", "ERROR")])];
        let text = render(&results, "json", &Json::Str("S".to_string()));
        let keys = ["\"spec_id\"", "\"checked\"", "\"errors\"", "\"warnings\"", "\"findings\"",
                    "\"file\"", "\"rule\"", "\"severity\"", "\"field\"", "\"message\""];
        let mut last = 0;
        for k in keys.iter() {
            let pos = text.find(k).expect("key present");
            assert!(pos >= last, "{} is out of order", k);
            last = pos;
        }
    }
}

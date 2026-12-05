//! Rule tests: each rule ID fires on a planted defect and stays quiet on a good label.

use label_proof_checker_rs::json::{self, Json};
use label_proof_checker_rs::rules::{check, Finding};
use label_proof_checker_rs::sample;
use label_proof_checker_rs::spec::{check_elements, check_spec, Spec};

const GOOD: &str = r#"{"width_mm": 100, "height_mm": 60, "elements": [
  {"type": "text", "text": "REF DEMO-1001", "bbox_mm": [5, 5, 36, 4]},
  {"type": "text", "text": "LOT A123", "bbox_mm": [5, 15, 36, 4]},
  {"type": "barcode", "format": "DataMatrix", "text": "(01)10614141000019(17)261231(10)A123", "bbox_mm": [55, 5, 30, 30]},
  {"type": "text", "text": "(01)10614141000019(17)261231(10)A123", "bbox_mm": [55, 47, 40, 4]}]}"#;

const RECORD: &str =
    r#"{"item_no": "DEMO-1001", "lot": "A123", "gtin": "10614141000019", "expiry": "261231"}"#;

fn spec() -> Spec {
    check_spec(&sample::spec()).expect("sample spec is valid")
}

fn record() -> Json {
    json::parse(RECORD).expect("record")
}

/// Run the rules on the good label after replacing one text in it.
fn run_with(from: &str, to: &str, with_record: bool, tol: f64) -> Vec<Finding> {
    assert!(GOOD.contains(from), "test input not found: {}", from);
    let text = GOOD.replacen(from, to, 1);
    let doc = check_elements(&json::parse(&text).expect("json"), "t").expect("elements");
    let rec = record();
    check(&spec(), &doc, if with_record { Some(&rec) } else { None }, tol)
}

fn ids(found: &[Finding]) -> Vec<String> {
    let mut v: Vec<String> = found.iter().map(|f| f.rule.clone()).collect();
    v.sort();
    v
}

#[test]
fn good_label_has_no_findings() {
    assert!(run_with("LOT A123", "LOT A123", true, 2.0).is_empty());
}

#[test]
fn lbl001_missing_field() {
    let found = run_with(r#"{"type": "text", "text": "LOT A123", "bbox_mm": [5, 15, 36, 4]},"#, "", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL001"]);
    assert_eq!(found[0].message, "no text element matches this field");
}

#[test]
fn lbl002_text_and_ai_values() {
    let found = run_with("LOT A123", "LOT A124", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL002"]);
    assert_eq!(found[0].field, "lot");
    assert_eq!(found[0].message, "record has A123, label has A124");
    // Without a record the value checks are skipped.
    assert!(run_with("LOT A123", "LOT A124", false, 2.0).is_empty());
    // AI 17 missing from the barcode (the HRI text keeps it, so LBL007 also fires).
    let found = run_with("(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 5",
                         "(01)10614141000019(10)A123\", \"bbox_mm\": [55, 5", true, 2.0);
    assert!(found.iter().any(|f| f.rule == "LBL002" && f.message == "AI 17 is missing from the barcode"));
}

#[test]
fn lbl003_outside_region_and_tolerance() {
    let found = run_with("[5, 5, 36, 4]", "[12, 5, 36, 4]", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL003"]);
    assert_eq!(found[0].message,
               "element bbox [12, 5, 36, 4] is outside region [5, 5, 40, 8] (tolerance 2.0 mm)");
    assert!(run_with("[5, 5, 36, 4]", "[11, 5, 36, 4]", true, 2.0).is_empty());
    assert_eq!(ids(&run_with("[5, 5, 36, 4]", "[11, 5, 36, 4]", true, 1.0)), vec!["LBL003"]);
}

#[test]
fn lbl004_barcode_type() {
    assert_eq!(ids(&run_with("\"DataMatrix\"", "\"QRCode\"", true, 2.0)), vec!["LBL004"]);
    assert!(run_with("\"DataMatrix\"", "\"datamatrix\"", true, 2.0).is_empty());
}

#[test]
fn lbl005_check_digit() {
    let found = run_with("(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 5",
                         "(01)10614141000018(17)261231(10)A123\", \"bbox_mm\": [55, 5", false, 2.0);
    assert!(ids(&found).contains(&"LBL005".to_string()));
    let found = run_with("(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 5",
                         "(01)1061414100001(17)261231(10)A123\", \"bbox_mm\": [55, 5", false, 2.0);
    assert!(ids(&found).contains(&"LBL005".to_string()));
}

#[test]
fn lbl006_extra_barcode() {
    let extra = r#"[55, 47, 40, 4]}, {"type": "barcode", "format": "DataMatrix", "text": "(01)10614141000019", "bbox_mm": [5, 30, 15, 15]}"#;
    let found = run_with("[55, 47, 40, 4]}", extra, true, 2.0);
    assert_eq!(ids(&found), vec!["LBL006"]);
    assert_eq!(found[0].severity, "WARN");
    assert_eq!(found[0].message,
               "barcode '(01)10614141000019' at [5, 30, 15, 15] belongs to no spec field");
}

#[test]
fn lbl007_hri_text() {
    let hri = "(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 47";
    let found = run_with(hri, "(01)10614141000019(17)261231(10)A128\", \"bbox_mm\": [55, 47", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL007"]);
    // Spaces and parentheses are ignored.
    let found = run_with(hri, "(01) 10614141000019 (17)261231 (10)A123\", \"bbox_mm\": [55, 47", true, 2.0);
    assert!(found.is_empty());
}

#[test]
fn lbl008_overlap() {
    let text = GOOD.replacen("[5, 5, 36, 4]", "[5, 5, 36, 9]", 1).replacen("[5, 15, 36, 4]", "[5, 13, 36, 4]", 1);
    let doc = check_elements(&json::parse(&text).unwrap(), "t").unwrap();
    let rec = record();
    let found = check(&spec(), &doc, Some(&rec), 2.0);
    assert_eq!(ids(&found), vec!["LBL008"]);
    assert_eq!(found[0].field, "item/lot");
    assert_eq!(found[0].message, "elements overlap by 36.0 x 1.0 mm");
    // An overlap of 0.2 mm is allowed.
    let text = GOOD.replacen("[5, 5, 36, 4]", "[5, 5, 36, 9]", 1).replacen("[5, 15, 36, 4]", "[5, 13.8, 36, 4]", 1);
    let doc = check_elements(&json::parse(&text).unwrap(), "t").unwrap();
    assert!(check(&spec(), &doc, Some(&rec), 2.0).is_empty());
}

#[test]
fn lbl009_small_text() {
    let found = run_with("[5, 5, 36, 4]", "[5, 5, 36, 1.5]", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL009"]);
    assert_eq!(found[0].message, "text height 1.5 mm is below the minimum 2.0 mm");
    assert!(run_with("[5, 5, 36, 4]", "[5, 5, 36, 2.0]", true, 2.0).is_empty());
}

#[test]
fn lbl010_label_size() {
    let found = run_with("\"width_mm\": 100", "\"width_mm\": 105", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL010"]);
    assert_eq!(found[0].message, "label is 105.0 x 60.0 mm, spec is 100 x 60 mm");
    assert!(run_with("\"width_mm\": 100", "\"width_mm\": 100.9", true, 2.0).is_empty());
}

#[test]
fn lbl011_bad_dates() {
    for bad in ["261331", "260031", "260230", "26123"] {
        let to = format!("(01)10614141000019(17){}(10)A123\", \"bbox_mm\": [55, 5", bad);
        let found = run_with("(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 5", &to, false, 2.0);
        assert!(ids(&found).contains(&"LBL011".to_string()), "{}", bad);
    }
}

#[test]
fn lbl012_only_for_image_docs() {
    let found = run_with("\"width_mm\": 100", "\"image\": true, \"width_mm\": 100", true, 2.0);
    assert_eq!(ids(&found), vec!["LBL012"]);
    assert_eq!(found[0].severity, "INFO");
    // With OCR text fields are checked again.
    let found = run_with("\"width_mm\": 100", "\"image\": true, \"ocr\": true, \"width_mm\": 100", true, 2.0);
    assert!(found.is_empty());
}

#[test]
fn lbl013_long_lot() {
    let from = "(01)10614141000019(17)261231(10)A123\", \"bbox_mm\": [55, 5";
    let long = format!("(01)10614141000019(17)261231(10){}\", \"bbox_mm\": [55, 5", "A".repeat(21));
    let found = run_with(from, &long, false, 2.0);
    assert!(ids(&found).contains(&"LBL013".to_string()));
    assert!(found.iter().any(|f| f.message == "AI 10 is 21 characters, the limit is 20"));
    let ok = format!("(01)10614141000019(17)261231(10){}\", \"bbox_mm\": [55, 5", "A".repeat(20));
    assert!(!ids(&run_with(from, &ok, false, 2.0)).contains(&"LBL013".to_string()));
}

#[test]
fn matching_nearest_candidate_and_claimed_once() {
    // A second LOT text far from the region loses to the near one.
    let extra = r#"[55, 47, 40, 4]}, {"type": "text", "text": "LOT ZZZ", "bbox_mm": [5, 40, 36, 4]}"#;
    assert!(run_with("[55, 47, 40, 4]}", extra, true, 2.0).is_empty());
    // whitespace is collapsed before the match
    assert!(run_with("LOT A123", "  LOT \\t A123  ", true, 2.0).is_empty());
}

#[test]
fn findings_sorted_by_rule_field_message() {
    let text = GOOD.replacen("\"width_mm\": 100", "\"width_mm\": 105", 1).replacen("LOT A123", "LOT A124", 1);
    let doc = check_elements(&json::parse(&text).unwrap(), "t").unwrap();
    let rec = record();
    let found = check(&spec(), &doc, Some(&rec), 2.0);
    let rules: Vec<&str> = found.iter().map(|f| f.rule.as_str()).collect();
    assert_eq!(rules, vec!["LBL002", "LBL010"]);
}

//! Label rules LBL001-LBL013. All rules work on an element list, never on pixels.

use crate::json::{py_float, Json};
use crate::spec::{box_text, Element, Field, Kind, LabelDoc, Record, Spec};
use regex::Regex;

pub const EPS: f64 = 1e-9;
pub const SIZE_TOL_MM: f64 = 1.0;
pub const OVERLAP_MM: f64 = 0.5;
const DATE_AIS: [&str; 4] = ["17", "11", "13", "15"];

#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub rule: String,
    pub severity: String,
    pub field: String,
    pub message: String,
}

/// The severity of each rule ID.
pub fn severity(rule: &str) -> &'static str {
    match rule {
        "LBL006" | "LBL008" => "WARN",
        "LBL012" => "INFO",
        _ => "ERROR",
    }
}

/// The LBL012 message text.
pub const LBL012_TEXT: &str = "Text fields in an image are not checked (no OCR ran).";

fn add(out: &mut Vec<Finding>, rule: &str, field: &str, message: String) {
    out.push(Finding {
        rule: rule.to_string(),
        severity: severity(rule).to_string(),
        field: field.to_string(),
        message,
    });
}

// --- GS1 helpers ---------------------------------------------------------

/// The GS1 check digit for 13 digits.
pub fn check_digit(digits13: &str) -> u32 {
    let mut total: u32 = 0;
    for (i, ch) in digits13.chars().rev().enumerate() {
        let d = ch.to_digit(10).unwrap_or(0);
        let weight: u32 = if i % 2 == 0 { 3 } else { 1 };
        total += d * weight;
    }
    (10 - total % 10) % 10
}

/// True when the value is 14 digits with a correct check digit.
pub fn gtin_ok(value: &str) -> bool {
    let digits: Vec<u32> = value.chars().filter_map(|c| c.to_digit(10)).collect();
    if value.chars().count() != 14 || digits.len() != 14 || !value.is_ascii() {
        return false;
    }
    check_digit(&value[..13]) == digits[13]
}

/// Split "(01)123(10)ABC" into [("01", "123"), ("10", "ABC")].
pub fn parse_ais(payload: &str) -> Vec<(String, String)> {
    let re = Regex::new(r"\((\d{2,4})\)([^(]*)").expect("fixed pattern");
    re.captures_iter(payload)
        .map(|c| (c[1].to_string(), c[2].to_string()))
        .collect()
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Check a GS1 YYMMDD date. Day 00 is allowed; YY 00-49 is 2000-2049.
pub fn valid_date(value: &str) -> bool {
    if value.len() != 6 || !value.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let num = |a: usize| -> u32 { value[a..a + 2].parse::<u32>().unwrap_or(0) };
    let (yy, mm, dd) = (num(0), num(2), num(4));
    let year = if yy < 50 { 2000 + yy } else { 1900 + yy };
    let day = if dd == 0 { 1 } else { dd };
    (1..=12).contains(&mm) && day <= days_in_month(year, mm)
}

// --- geometry (millimeters) ---------------------------------------------

/// Trim and collapse runs of whitespace.
pub fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn vals(b: &[crate::spec::Num]) -> [f64; 4] {
    [b[0].value, b[1].value, b[2].value, b[3].value]
}

fn center(b: [f64; 4]) -> (f64, f64) {
    (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0)
}

fn inside(b: [f64; 4], r: [f64; 4], tol: f64) -> bool {
    b[0] >= r[0] - tol - EPS
        && b[1] >= r[1] - tol - EPS
        && b[0] + b[2] <= r[0] + r[2] + tol + EPS
        && b[1] + b[3] <= r[1] + r[3] + tol + EPS
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> (f64, f64) {
    let ox = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let oy = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    (ox, oy)
}

// --- matching ------------------------------------------------------------

/// The element that a field claimed, and the value read from it.
#[derive(Debug, Clone)]
pub struct Match {
    pub idx: usize,
    pub value: String,
}

/// Match fields in spec order. The result has one entry per field.
/// The nearest unclaimed element of the right kind wins; each element is claimed once.
pub fn match_fields(spec: &Spec, elements: &[Element]) -> (Vec<Option<Match>>, Vec<bool>) {
    let mut claimed = vec![false; elements.len()];
    let mut found: Vec<Option<Match>> = Vec::new();
    for f in &spec.fields {
        let mut cands: Vec<Match> = Vec::new();
        match f.kind {
            Kind::Text => {
                if let Some(re) = &f.matcher {
                    for (i, el) in elements.iter().enumerate() {
                        if el.is_barcode || claimed[i] {
                            continue;
                        }
                        let text = normalize(&el.text);
                        if let Some(caps) = re.captures(&text) {
                            let value = if f.groups > 0 {
                                caps.get(1).map_or("", |m| m.as_str()).to_string()
                            } else {
                                text.clone()
                            };
                            cands.push(Match { idx: i, value });
                        }
                    }
                }
            }
            Kind::Barcode => {
                let free: Vec<usize> = (0..elements.len())
                    .filter(|&i| elements[i].is_barcode && !claimed[i])
                    .collect();
                let want = f.format.to_lowercase();
                let same: Vec<usize> = free
                    .iter()
                    .copied()
                    .filter(|&i| elements[i].format_text().to_lowercase() == want)
                    .collect();
                let pool = if same.is_empty() { free } else { same };
                for i in pool {
                    cands.push(Match {
                        idx: i,
                        value: elements[i].text.clone(),
                    });
                }
            }
        }
        let best = pick(cands, vals(&f.region), elements);
        if let Some(m) = &best {
            claimed[m.idx] = true;
        }
        found.push(best);
    }
    (found, claimed)
}

/// Choose the candidate whose center is nearest the region center (first wins a tie).
fn pick(cands: Vec<Match>, region: [f64; 4], elements: &[Element]) -> Option<Match> {
    let (rx, ry) = center(region);
    let mut best: Option<(f64, Match)> = None;
    for c in cands {
        let (cx, cy) = center(vals(&elements[c.idx].bbox));
        let d = (cx - rx) * (cx - rx) + (cy - ry) * (cy - ry);
        let better = match &best {
            None => true,
            Some((bd, _)) => d < *bd,
        };
        if better {
            best = Some((d, c));
        }
    }
    best.map(|(_, m)| m)
}

// --- rules ---------------------------------------------------------------

fn record_value<'a>(record: &'a Record, key: &Json) -> Option<&'a Json> {
    key.as_str().and_then(|k| record.get(k))
}

fn check_barcode(out: &mut Vec<Finding>, f: &Field, el: &Element, record: Option<&Record>) {
    let fid = f.id.as_str();
    if el.format_text().to_lowercase() != f.format.to_lowercase() {
        let shown = match &el.format {
            Some(v) => v.py_str(),
            None => "None".to_string(),
        };
        add(out, "LBL004", fid, format!("barcode type is {}, spec needs {}", shown, f.format));
    }
    let ais = parse_ais(&el.text);
    if f.gs1 {
        for (ai, val) in &ais {
            if (ai == "01" || ai == "02") && !gtin_ok(val) {
                add(out, "LBL005", fid, format!(
                    "AI {} value {} is not 14 digits with a correct check digit", ai, val));
            }
            if DATE_AIS.contains(&ai.as_str()) && !valid_date(val) {
                add(out, "LBL011", fid, format!("AI {} value {} is not a real date", ai, val));
            }
            let len = val.chars().count();
            if (ai == "10" || ai == "21") && len > 20 {
                add(out, "LBL013", fid, format!("AI {} is {} characters, the limit is 20", ai, len));
            }
        }
    }
    if let Some(rec) = record {
        for (ai, key) in &f.ai_record_keys {
            // The first value of an AI counts.
            let in_code = ais.iter().find(|(a, _)| a == ai).map(|(_, v)| v.as_str());
            match (record_value(rec, key), in_code) {
                (None, _) => add(out, "LBL002", fid, format!(
                    "record has no key {} for AI {}", key.py_str(), ai)),
                (Some(_), None) => add(out, "LBL002", fid, format!(
                    "AI {} is missing from the barcode", ai)),
                (Some(want), Some(got)) => {
                    if normalize(got) != normalize(&want.py_str()) {
                        add(out, "LBL002", fid, format!(
                            "AI {}: record has {}, barcode has {}", ai, want.py_str(), got));
                    }
                }
            }
        }
    }
}

fn check_text(
    out: &mut Vec<Finding>,
    f: &Field,
    m: &Match,
    el: &Element,
    spec: &Spec,
    matches: &[Option<Match>],
    elements: &[Element],
    record: Option<&Record>,
) {
    let fid = f.id.as_str();
    if let Some(rec) = record {
        if f.record_key.truthy() {
            match record_value(rec, &f.record_key) {
                None => add(out, "LBL002", fid, format!("record has no key {}", f.record_key.py_str())),
                Some(want) => {
                    if normalize(&m.value) != normalize(&want.py_str()) {
                        add(out, "LBL002", fid, format!(
                            "record has {}, label has {}", want.py_str(), m.value));
                    }
                }
            }
        }
    }
    if let Some(min) = &f.min_height {
        if el.bbox[3].value < min.value - EPS {
            add(out, "LBL009", fid, format!(
                "text height {} mm is below the minimum {} mm", el.bbox[3].text, min.text));
        }
    }
    if let Some(target) = &f.hri_for {
        let pos = spec.fields.iter().position(|g| &g.id == target);
        if let Some(Some(code_match)) = pos.map(|p| &matches[p]) {
            let strip = |s: &str| -> String { s.chars().filter(|c| !"() ".contains(*c)).collect() };
            if strip(el.text.as_str()) != strip(elements[code_match.idx].text.as_str()) {
                add(out, "LBL007", fid, format!(
                    "text differs from the data in barcode field {}", target));
            }
        }
    }
}

/// Compare one label (element list) with the spec and the record.
pub fn check(spec: &Spec, doc: &LabelDoc, record: Option<&Record>, tol_mm: f64) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let elements = &doc.elements;
    let text_checked = !doc.is_image || doc.ocr;
    if !text_checked {
        add(&mut out, "LBL012", "-", LBL012_TEXT.to_string());
    }

    let dw = (doc.width - spec.width.value).abs();
    let dh = (doc.height - spec.height.value).abs();
    if dw > SIZE_TOL_MM + EPS || dh > SIZE_TOL_MM + EPS {
        add(&mut out, "LBL010", "label", format!(
            "label is {:.1} x {:.1} mm, spec is {} x {} mm",
            doc.width, doc.height, spec.width.text, spec.height.text));
    }

    let (matches, claimed) = match_fields(spec, elements);

    for (n, f) in spec.fields.iter().enumerate() {
        if f.kind == Kind::Text && !text_checked {
            continue;
        }
        let m = match &matches[n] {
            Some(m) => m,
            None => {
                if f.required {
                    add(&mut out, "LBL001", &f.id, format!(
                        "no {} element matches this field", f.kind.name()));
                }
                continue;
            }
        };
        let el = &elements[m.idx];
        if !inside(vals(&el.bbox), vals(&f.region), tol_mm) {
            add(&mut out, "LBL003", &f.id, format!(
                "element bbox {} is outside region {} (tolerance {} mm)",
                box_text(&el.bbox), box_text(&f.region), py_float(tol_mm)));
        }
        match f.kind {
            Kind::Text => check_text(&mut out, f, m, el, spec, &matches, elements, record),
            Kind::Barcode => check_barcode(&mut out, f, el, record),
        }
    }

    for (i, el) in elements.iter().enumerate() {
        if el.is_barcode && !claimed[i] {
            add(&mut out, "LBL006", "-", format!(
                "barcode {} at {} belongs to no spec field",
                crate::json::py_repr_str(&el.text), box_text(&el.bbox)));
        }
    }

    // Overlap: every pair of matched fields, in spec order.
    let ids: Vec<usize> = (0..spec.fields.len())
        .filter(|&n| matches[n].is_some() && (spec.fields[n].kind != Kind::Text || text_checked))
        .collect();
    for a in 0..ids.len() {
        for b in (a + 1)..ids.len() {
            let ea = &elements[matches[ids[a]].as_ref().map_or(0, |m| m.idx)];
            let eb = &elements[matches[ids[b]].as_ref().map_or(0, |m| m.idx)];
            let (ox, oy) = overlap(vals(&ea.bbox), vals(&eb.bbox));
            if ox > OVERLAP_MM + EPS && oy > OVERLAP_MM + EPS {
                let pair = format!("{}/{}", spec.fields[ids[a]].id, spec.fields[ids[b]].id);
                add(&mut out, "LBL008", &pair, format!("elements overlap by {:.1} x {:.1} mm", ox, oy));
            }
        }
    }

    out.sort_by(|x, y| {
        (x.rule.as_str(), x.field.as_str(), x.message.as_str())
            .cmp(&(y.rule.as_str(), y.field.as_str(), y.message.as_str()))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digit_known_values() {
        assert_eq!(check_digit("1061414100001"), 9);
        assert!(gtin_ok("10614141000019"));
        assert!(!gtin_ok("10614141000018"));
        assert!(!gtin_ok("1061414100001"));
        assert!(!gtin_ok("1061414100001X"));
    }

    #[test]
    fn ai_parse_parentheses() {
        let got = parse_ais("(01)10614141000019(17)261231(10)A123");
        let want = vec![
            ("01".to_string(), "10614141000019".to_string()),
            ("17".to_string(), "261231".to_string()),
            ("10".to_string(), "A123".to_string()),
        ];
        assert_eq!(got, want);
        assert!(parse_ais("no parentheses").is_empty());
    }

    #[test]
    fn dates() {
        assert!(valid_date("261231"));
        assert!(valid_date("261200"));
        assert!(!valid_date("260000"));
        assert!(!valid_date("261331"));
        assert!(!valid_date("260230"));
        assert!(!valid_date("26123"));
        assert!(!valid_date("500229")); // 1950 is not a leap year
        assert!(valid_date("000229")); // 2000 is a leap year
    }

    #[test]
    fn normalize_collapses_whitespace() {
        assert_eq!(normalize("  LOT \t A123  "), "LOT A123");
    }

    #[test]
    fn severities() {
        assert_eq!(severity("LBL006"), "WARN");
        assert_eq!(severity("LBL008"), "WARN");
        assert_eq!(severity("LBL012"), "INFO");
        assert_eq!(severity("LBL001"), "ERROR");
        assert_eq!(severity("LBL013"), "ERROR");
    }
}

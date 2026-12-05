//! Write the synthetic sample files. All data is fake.

use crate::json::Json;
use std::fs;
use std::path::Path;

fn s(v: &str) -> Json {
    Json::Str(v.to_string())
}

fn int(v: i64) -> Json {
    Json::Int(v.to_string())
}

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn nums(values: &[i64]) -> Vec<Json> {
    values.iter().map(|v| int(*v)).collect()
}

fn ints(values: &[i64]) -> Json {
    Json::Arr(nums(values))
}

/// The sample spec.
pub fn spec() -> Json {
    obj(vec![
        ("spec_id", s("DEMO-LBL-01")),
        ("width_mm", int(100)),
        ("height_mm", int(60)),
        ("dpi", int(300)),
        ("fields", Json::Arr(vec![
            obj(vec![
                ("id", s("item")), ("kind", s("text")), ("match", s("^REF\\s+(\\S+)$")),
                ("record_key", s("item_no")), ("required", Json::Bool(true)),
                ("region", ints(&[5, 5, 40, 8])), ("min_height_mm", Json::Float(2.0)),
            ]),
            obj(vec![
                ("id", s("lot")), ("kind", s("text")), ("match", s("^LOT\\s+(\\S+)$")),
                ("record_key", s("lot")), ("required", Json::Bool(true)),
                ("region", ints(&[5, 15, 40, 8])), ("min_height_mm", Json::Float(2.0)),
            ]),
            obj(vec![
                ("id", s("barcode")), ("kind", s("barcode")), ("format", s("DataMatrix")),
                ("gs1", Json::Bool(true)), ("required", Json::Bool(true)),
                ("region", ints(&[55, 5, 40, 40])),
                ("ai_record_keys", obj(vec![("01", s("gtin")), ("10", s("lot")), ("17", s("expiry"))])),
            ]),
            obj(vec![
                ("id", s("hri")), ("kind", s("text")), ("match", s("^(\\(01\\).+)$")),
                ("hri_for", s("barcode")), ("required", Json::Bool(true)),
                ("region", ints(&[55, 47, 40, 6])), ("min_height_mm", Json::Float(2.0)),
            ]),
        ])),
    ])
}

/// The sample data record, with optional replacements for GTIN and expiry.
fn record(gtin: &str, expiry: &str) -> Json {
    obj(vec![
        ("item_no", s("DEMO-1001")),
        ("lot", s("A123")),
        ("gtin", s(gtin)),
        ("expiry", s(expiry)),
    ])
}

/// One element of a sample label.
#[derive(Clone)]
struct El {
    barcode: Option<String>,
    text: String,
    bbox: Vec<Json>,
}

impl El {
    fn to_json(&self) -> Json {
        match &self.barcode {
            Some(format) => obj(vec![
                ("type", s("barcode")),
                ("format", s(format)),
                ("text", s(&self.text)),
                ("bbox_mm", Json::Arr(self.bbox.clone())),
            ]),
            None => obj(vec![
                ("type", s("text")),
                ("text", s(&self.text)),
                ("bbox_mm", Json::Arr(self.bbox.clone())),
            ]),
        }
    }
}

fn payload(gtin: &str, expiry: &str, lot: &str) -> String {
    format!("(01){}(17){}(10){}", gtin, expiry, lot)
}

const GTIN: &str = "10614141000019";
const EXPIRY: &str = "261231";

fn text_el(text: &str, bbox: &[i64]) -> El {
    El { barcode: None, text: text.to_string(), bbox: nums(bbox) }
}

fn good() -> Vec<El> {
    let code = payload(GTIN, EXPIRY, "A123");
    vec![
        text_el("REF DEMO-1001", &[5, 5, 36, 4]),
        text_el("LOT A123", &[5, 15, 36, 4]),
        El {
            barcode: Some("DataMatrix".to_string()),
            text: code.clone(),
            bbox: nums(&[55, 5, 30, 30]),
        },
        text_el(&code, &[55, 47, 40, 4]),
    ]
}

fn label(elements: &[El]) -> Json {
    obj(vec![
        ("width_mm", int(100)),
        ("height_mm", int(60)),
        ("elements", Json::Arr(elements.iter().map(|e| e.to_json()).collect())),
    ])
}

/// One sample label: (name, element list, record, planted rule IDs).
pub type Variant = (String, Json, Json, Vec<String>);

fn add(out: &mut Vec<Variant>, name: &str, els: Vec<El>, r: Json, rule: Option<&str>) {
    let rules: Vec<String> = rule.into_iter().map(|x| x.to_string()).collect();
    out.push((name.to_string(), label(&els), r, rules));
}

/// The sample labels in file order.
pub fn variants() -> Vec<Variant> {
    let rec = record(GTIN, EXPIRY);
    let mut out: Vec<Variant> = Vec::new();

    add(&mut out, "good", good(), rec.clone(), None);

    let mut d = good();
    d.remove(1);
    add(&mut out, "bad_lbl001", d, rec.clone(), Some("LBL001"));

    let mut d = good();
    d[1].text = "LOT A124".to_string();
    add(&mut out, "bad_lbl002", d, rec.clone(), Some("LBL002"));

    let mut d = good();
    d[0].bbox = nums(&[12, 5, 36, 4]);
    add(&mut out, "bad_lbl003", d, rec.clone(), Some("LBL003"));

    let mut d = good();
    d[2].barcode = Some("QRCode".to_string());
    add(&mut out, "bad_lbl004", d, rec.clone(), Some("LBL004"));

    let mut d = good();
    let bad_gtin = "10614141000018";
    d[2].text = payload(bad_gtin, EXPIRY, "A123");
    d[3].text = payload(bad_gtin, EXPIRY, "A123");
    add(&mut out, "bad_lbl005", d, record(bad_gtin, EXPIRY), Some("LBL005"));

    let mut d = good();
    d.push(El {
        barcode: Some("DataMatrix".to_string()),
        text: "(01)10614141000019".to_string(),
        bbox: nums(&[5, 30, 15, 15]),
    });
    add(&mut out, "extra_barcode", d, rec.clone(), Some("LBL006"));

    let mut d = good();
    d[3].text = payload(GTIN, EXPIRY, "A128");
    add(&mut out, "bad_lbl007", d, rec.clone(), Some("LBL007"));

    let mut d = good();
    d[0].bbox = nums(&[5, 5, 36, 9]);
    d[1].bbox = nums(&[5, 13, 36, 4]);
    add(&mut out, "overlap", d, rec.clone(), Some("LBL008"));

    let mut d = good();
    d[0].bbox = vec![int(5), int(5), int(36), Json::Float(1.5)];
    add(&mut out, "bad_lbl009", d, rec.clone(), Some("LBL009"));

    let mut d = good();
    d[2].text = payload(GTIN, "261331", "A123");
    d[3].text = payload(GTIN, "261331", "A123");
    add(&mut out, "bad_lbl011", d, record(GTIN, "261331"), Some("LBL011"));

    out
}

/// The line printed in place of the sample images of the original.
pub const IMAGES_SKIPPED: &str = "images skipped: image files are not supported in this port";

fn write(dir: &Path, name: &str, value: &Json) -> Result<(), String> {
    let path = dir.join(name);
    let text = format!("{}\n", value.dump());
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {}", path.display(), e))
}

/// Write all sample files to `out_dir`. Return the label file names, sorted.
pub fn generate(out_dir: &str) -> Result<Vec<String>, String> {
    let dir = Path::new(out_dir);
    fs::create_dir_all(dir).map_err(|e| format!("cannot write {}: {}", out_dir, e))?;
    write(dir, "label_spec.json", &spec())?;
    let mut planted: Vec<(String, Json)> = Vec::new();
    for (name, doc, rec, rules) in variants() {
        write(dir, &format!("{}.elements.json", name), &doc)?;
        write(dir, &format!("{}.record.json", name), &rec)?;
        let ids: Vec<Json> = rules.iter().map(|r| s(r)).collect();
        planted.push((format!("{}.elements.json", name), Json::Arr(ids)));
    }
    let mut names: Vec<String> = planted.iter().map(|(k, _)| k.clone()).collect();
    write(dir, "planted.json", &Json::Obj(planted))?;
    names.sort();
    Ok(names)
}

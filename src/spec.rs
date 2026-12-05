//! Load and check the spec, the data record, and element files.

use crate::json::{self, Json};
use regex::Regex; // regex crate, pinned in Cargo.toml
use std::fs;
use std::io::ErrorKind;

/// A usage error, unreadable file, bad JSON, or invalid spec (exit 2).
#[derive(Debug, Clone, PartialEq)]
pub struct LpcError(pub String);

/// A number from a JSON file: its value and the text Python prints for it.
#[derive(Debug, Clone)]
pub struct Num {
    pub value: f64,
    pub text: String,
}

impl Num {
    fn from_json(v: &Json) -> Option<Num> {
        let value = v.as_f64()?;
        Some(Num {
            value,
            text: v.py_repr(),
        })
    }
}

/// Python list text of a box, for example "[5, 5, 36, 1.5]".
pub fn box_text(b: &[Num]) -> String {
    let parts: Vec<&str> = b.iter().map(|n| n.text.as_str()).collect();
    format!("[{}]", parts.join(", "))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Text,
    Barcode,
}

impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Barcode => "barcode",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Field {
    pub id: String,
    pub kind: Kind,
    pub region: Vec<Num>,
    pub required: bool,
    /// Text fields: the pattern anchored at both ends, and its group count.
    pub matcher: Option<Regex>,
    pub groups: usize,
    pub record_key: Json,
    pub min_height: Option<Num>,
    pub hri_for: Option<String>,
    /// Barcode fields.
    pub format: String,
    pub gs1: bool,
    pub ai_record_keys: Vec<(String, Json)>,
}

#[derive(Debug, Clone)]
pub struct Spec {
    pub spec_id: Json,
    pub width: Num,
    pub height: Num,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone)]
pub struct Element {
    pub is_barcode: bool,
    pub text: String,
    pub bbox: Vec<Num>,
    /// The "format" value, when the element has one.
    pub format: Option<Json>,
}

impl Element {
    /// Python str(el.get("format", "")).
    pub fn format_text(&self) -> String {
        match &self.format {
            Some(v) => v.py_str(),
            None => String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LabelDoc {
    pub width: f64,
    pub height: f64,
    pub elements: Vec<Element>,
    pub is_image: bool,
    pub ocr: bool,
}

/// A flat data record. Keys keep their file order.
pub type Record = Json;

fn os_text(err: &std::io::Error) -> String {
    // Give the short system text, as Python strerror does.
    match err.kind() {
        ErrorKind::NotFound => "No such file or directory".to_string(),
        ErrorKind::PermissionDenied => "Permission denied".to_string(),
        _ => {
            let full = err.to_string();
            match full.find(" (os error") {
                Some(pos) => full[..pos].to_string(),
                None => full,
            }
        }
    }
}

/// Read a UTF-8 JSON file (a byte order mark is allowed).
pub fn load_json(path: &str) -> Result<Json, LpcError> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => return Err(LpcError(format!("cannot read {}: {}", path, os_text(&e)))),
    };
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(_) => return Err(LpcError(format!("bad JSON in {}: the file is not UTF-8", path))),
    };
    let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
    json::parse(body).map_err(|e| LpcError(format!("bad JSON in {}: {}", path, e)))
}

fn read_box(value: Option<&Json>, what: &str) -> Result<Vec<Num>, LpcError> {
    let bad = || LpcError(format!("{} must be a list of four numbers", what));
    let items = match value.and_then(|v| v.as_array()) {
        Some(items) if items.len() == 4 => items,
        _ => return Err(bad()),
    };
    let mut out = Vec::new();
    for item in items {
        match Num::from_json(item) {
            Some(n) => out.push(n),
            None => return Err(bad()),
        }
    }
    Ok(out)
}

/// Check a spec and turn it into typed fields.
pub fn check_spec(doc: &Json) -> Result<Spec, LpcError> {
    if !doc.is_object() {
        return Err(LpcError("spec must be a JSON object".to_string()));
    }
    let mut sizes: Vec<Num> = Vec::new();
    for key in ["width_mm", "height_mm", "dpi"] {
        match doc.get(key).and_then(Num::from_json) {
            Some(n) if n.value > 0.0 => sizes.push(n),
            _ => return Err(LpcError(format!("spec: {} must be a positive number", key))),
        }
    }
    let raw_fields = match doc.get("fields").and_then(|v| v.as_array()) {
        Some(items) if !items.is_empty() => items,
        _ => return Err(LpcError("spec: fields must be a non-empty list".to_string())),
    };
    let width = sizes[0].clone();
    let height = sizes[1].clone();

    let mut fields: Vec<Field> = Vec::new();
    for f in raw_fields {
        let id = match (f.is_object(), f.get("id").and_then(|v| v.as_str())) {
            (true, Some(id)) if !id.is_empty() => id.to_string(),
            _ => return Err(LpcError("spec: every field needs a text id".to_string())),
        };
        if fields.iter().any(|g| g.id == id) {
            return Err(LpcError(format!("spec: duplicate field id {}", id)));
        }
        let kind = match f.get("kind").and_then(|v| v.as_str()) {
            Some("text") => Kind::Text,
            Some("barcode") => Kind::Barcode,
            _ => {
                return Err(LpcError(format!(
                    "spec: field {} kind must be text or barcode",
                    id
                )))
            }
        };
        let mut matcher = None;
        let mut groups = 0;
        let mut format = String::new();
        if kind == Kind::Text {
            let pattern = match f.get("match").and_then(|v| v.as_str()) {
                Some(p) => p.to_string(),
                None => {
                    return Err(LpcError(format!(
                        "spec: field {} has a bad regex: match must be a string",
                        id
                    )))
                }
            };
            let plain = match Regex::new(&pattern) {
                Ok(r) => r,
                Err(e) => {
                    return Err(LpcError(format!("spec: field {} has a bad regex: {}", id, e)))
                }
            };
            groups = plain.captures_len() - 1;
            // Anchor both ends to get a full match, as Python re.fullmatch does.
            let full = Regex::new(&format!("^(?:{})$", pattern))
                .map_err(|e| LpcError(format!("spec: field {} has a bad regex: {}", id, e)))?;
            matcher = Some(full);
        } else {
            format = match f.get("format").and_then(|v| v.as_str()) {
                Some(s) => s.to_string(),
                None => return Err(LpcError(format!("spec: barcode field {} needs a format", id))),
            };
        }
        let region = read_box(f.get("region"), &format!("spec: field {} region", id))?;
        let (x, y, w, h) = (region[0].value, region[1].value, region[2].value, region[3].value);
        if x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 || x + w > width.value || y + h > height.value
        {
            return Err(LpcError(format!("spec: field {} region is outside the label", id)));
        }
        let mut ai_record_keys = Vec::new();
        if let Some(Json::Obj(pairs)) = f.get("ai_record_keys") {
            ai_record_keys = pairs.clone();
        }
        fields.push(Field {
            id,
            kind,
            region,
            required: f.get("required").map_or(true, |v| v.truthy()),
            matcher,
            groups,
            record_key: f.get("record_key").cloned().unwrap_or(Json::Null),
            min_height: f.get("min_height_mm").and_then(Num::from_json),
            hri_for: None,
            format,
            gs1: f.get("gs1").map_or(false, |v| v.truthy()),
            ai_record_keys,
        });
    }

    // hri_for must name a barcode field, and only a text field may have it.
    for (n, f) in raw_fields.iter().enumerate() {
        let target = match f.get("hri_for") {
            None | Some(Json::Null) => continue,
            Some(t) => t,
        };
        let names_barcode = match target.as_str() {
            Some(t) => fields.iter().any(|g| g.id == t && g.kind == Kind::Barcode),
            None => false,
        };
        if fields[n].kind != Kind::Text || !names_barcode {
            return Err(LpcError(format!(
                "spec: hri_for in field {} must be a text field naming a barcode field",
                fields[n].id
            )));
        }
        fields[n].hri_for = target.as_str().map(|t| t.to_string());
    }

    Ok(Spec {
        spec_id: doc.get("spec_id").cloned().unwrap_or(Json::Str(String::new())),
        width,
        height,
        fields,
    })
}

/// A record must be a JSON object.
pub fn check_record(doc: Json) -> Result<Record, LpcError> {
    if doc.is_object() {
        Ok(doc)
    } else {
        Err(LpcError("record must be a JSON object".to_string()))
    }
}

/// Check the shape of an element list and turn it into typed elements.
pub fn check_elements(doc: &Json, name: &str) -> Result<LabelDoc, LpcError> {
    let width = doc.get("width_mm").and_then(|v| v.as_f64());
    let height = doc.get("height_mm").and_then(|v| v.as_f64());
    let items = doc.get("elements").and_then(|v| v.as_array());
    let (width, height, items) = match (doc.is_object(), width, height, items) {
        (true, Some(w), Some(h), Some(items)) => (w, h, items),
        _ => {
            return Err(LpcError(format!(
                "{}: needs width_mm, height_mm and an elements list",
                name
            )))
        }
    };
    let mut elements = Vec::new();
    for el in items {
        let kind = el.get("type").and_then(|v| v.as_str());
        let text = el.get("text").and_then(|v| v.as_str());
        let (is_barcode, text) = match (el.is_object(), kind, text) {
            (true, Some("text"), Some(t)) => (false, t.to_string()),
            (true, Some("barcode"), Some(t)) => (true, t.to_string()),
            _ => {
                return Err(LpcError(format!(
                    "{}: each element needs type (text or barcode) and text",
                    name
                )))
            }
        };
        let bbox = read_box(el.get("bbox_mm"), &format!("{}: bbox_mm", name))?;
        elements.push(Element {
            is_barcode,
            text,
            bbox,
            format: el.get("format").cloned(),
        });
    }
    Ok(LabelDoc {
        width,
        height,
        elements,
        is_image: doc.get("image").map_or(false, |v| v.truthy()),
        ocr: doc.get("ocr").map_or(false, |v| v.truthy()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn spec_json() -> Json {
        sample::spec()
    }

    fn fields_mut(doc: &mut Json) -> &mut Vec<Json> {
        match doc {
            Json::Obj(pairs) => {
                for (k, v) in pairs.iter_mut() {
                    if k == "fields" {
                        if let Json::Arr(items) = v {
                            return items;
                        }
                    }
                }
                panic!("no fields")
            }
            _ => panic!("not an object"),
        }
    }

    fn set(obj: &mut Json, key: &str, value: Json) {
        if let Json::Obj(pairs) = obj {
            for (k, v) in pairs.iter_mut() {
                if k == key {
                    *v = value;
                    return;
                }
            }
            pairs.push((key.to_string(), value));
        }
    }

    #[test]
    fn spec_ok() {
        let spec = check_spec(&spec_json()).unwrap();
        assert_eq!(spec.fields.len(), 4);
        assert_eq!(spec.fields[3].hri_for, Some("barcode".to_string()));
    }

    #[test]
    fn spec_duplicate_id() {
        let mut doc = spec_json();
        set(&mut fields_mut(&mut doc)[1], "id", Json::Str("item".to_string()));
        let err = check_spec(&doc).unwrap_err();
        assert_eq!(err.0, "spec: duplicate field id item");
    }

    #[test]
    fn spec_bad_regex() {
        let mut doc = spec_json();
        set(&mut fields_mut(&mut doc)[0], "match", Json::Str("(unclosed".to_string()));
        let err = check_spec(&doc).unwrap_err();
        assert!(err.0.starts_with("spec: field item has a bad regex:"), "{}", err.0);
    }

    #[test]
    fn spec_region_outside_label() {
        let mut doc = spec_json();
        let region = json::parse("[90, 5, 40, 8]").unwrap();
        set(&mut fields_mut(&mut doc)[0], "region", region);
        let err = check_spec(&doc).unwrap_err();
        assert_eq!(err.0, "spec: field item region is outside the label");
    }

    #[test]
    fn spec_hri_for_must_name_barcode() {
        let mut doc = spec_json();
        set(&mut fields_mut(&mut doc)[3], "hri_for", Json::Str("lot".to_string()));
        let err = check_spec(&doc).unwrap_err();
        assert!(err.0.starts_with("spec: hri_for in field hri"), "{}", err.0);
    }

    #[test]
    fn spec_size_must_be_positive() {
        let mut doc = spec_json();
        set(&mut doc, "dpi", Json::Int("0".to_string()));
        assert_eq!(check_spec(&doc).unwrap_err().0, "spec: dpi must be a positive number");
        set(&mut doc, "dpi", Json::Bool(true));
        assert_eq!(check_spec(&doc).unwrap_err().0, "spec: dpi must be a positive number");
    }

    #[test]
    fn elements_need_shape() {
        let doc = json::parse("{\"width_mm\": 100, \"height_mm\": 60, \"elements\": [{\"type\": \"logo\", \"text\": \"x\", \"bbox_mm\": [0, 0, 1, 1]}]}").unwrap();
        let err = check_elements(&doc, "x.elements.json").unwrap_err();
        assert_eq!(err.0, "x.elements.json: each element needs type (text or barcode) and text");
        let doc = json::parse("{\"width_mm\": 100, \"height_mm\": 60, \"elements\": [{\"type\": \"text\", \"text\": \"x\", \"bbox_mm\": [0, 0, 1]}]}").unwrap();
        let err = check_elements(&doc, "x.elements.json").unwrap_err();
        assert_eq!(err.0, "x.elements.json: bbox_mm must be a list of four numbers");
    }
}

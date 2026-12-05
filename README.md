# label-proof-checker-rs

[![ci](https://github.com/andrew-myers-collab/label-proof-checker-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/andrew-myers-collab/label-proof-checker-rs/actions/workflows/ci.yml)

A Rust port of the Python tool `label-proof-checker`, with the same rules, rule IDs, messages, report formats, and exit codes.

## Problem

A label proof is often checked by eye, so a wrong lot, a bad check digit, a barcode of the wrong type, or a field in the wrong place can reach print. `lpc` compares a label (an element list) with a JSON label specification and a JSON data record. It reports each difference with a rule ID. It is a second check for label designers, QA reviewers, and packaging engineers. It does not replace their review.

## Quick start

```
cargo run --quiet -- demo
```

This writes the synthetic samples to `./demo_out`, checks the 11 element files, prints the findings, and exits 1 (the samples contain planted defects). Other commands:

```
cargo run --quiet -- check --spec samples/label_spec.json --label samples/bad_lbl002.elements.json --record samples/bad_lbl002.record.json --format md
cargo run --quiet -- batch --spec samples/label_spec.json --dir samples --format json
cargo run --quiet -- generate-sample --out my_samples
cargo test
```

Exit codes: 0 = no ERROR; 1 = one or more ERROR; 2 = usage error, unreadable file, bad JSON, an invalid spec, or an image file. Errors go to stderr as `error: <text>`.

## Sample output

The demo output. The test `golden_demo` compares it line by line with the output of the original (`golden/demo/stdout.txt`); only line 1 differs (see below).

```
images skipped: image files are not supported in this port
bad_lbl001.elements.json: LBL001 ERROR lot: no text element matches this field
bad_lbl002.elements.json: LBL002 ERROR lot: record has A123, label has A124
bad_lbl003.elements.json: LBL003 ERROR item: element bbox [12, 5, 36, 4] is outside region [5, 5, 40, 8] (tolerance 2.0 mm)
bad_lbl004.elements.json: LBL004 ERROR barcode: barcode type is QRCode, spec needs DataMatrix
bad_lbl005.elements.json: LBL005 ERROR barcode: AI 01 value 10614141000018 is not 14 digits with a correct check digit
bad_lbl007.elements.json: LBL007 ERROR hri: text differs from the data in barcode field barcode
bad_lbl009.elements.json: LBL009 ERROR item: text height 1.5 mm is below the minimum 2.0 mm
bad_lbl011.elements.json: LBL011 ERROR barcode: AI 17 value 261331 is not a real date
extra_barcode.elements.json: LBL006 WARN -: barcode '(01)10614141000019' at [5, 30, 15, 15] belongs to no spec field
overlap.elements.json: LBL008 WARN item/lot: elements overlap by 36.0 x 1.0 mm
Checked 11 label(s): 8 ERROR, 2 WARN
```

## Spec, record, and element list

All lengths are millimeters. The origin is the top-left corner. A bbox is `[x, y, w, h]`. See `samples/` for full files.

- Spec: `spec_id`, `width_mm`, `height_mm`, `dpi`, and `fields`. A field has `id` (unique), `kind` (`text` or `barcode`), `region`, and `required` (default true). A text field has `match` (regex, matched in full; group 1 is the value), optional `record_key`, `min_height_mm`, and `hri_for` (the id of a barcode field). A barcode field has `format`, optional `gs1`, and `ai_record_keys` (AI to record key). A spec with a duplicate id, a bad regex, or a region outside the label exits 2.
- Record: a flat JSON object, for example `{"item_no": "DEMO-1001", "lot": "A123", "gtin": "10614141000019", "expiry": "261231"}`. Expiry is YYMMDD.
- Element list (`x.elements.json`): `width_mm`, `height_mm`, and `elements`. Each element has `type` (`text` or `barcode`), `text`, `bbox_mm`, and for a barcode, `format`.
- For `batch`, the record for `x.elements.json` is `x.record.json` in `--record-dir` (default: the label folder). A missing record skips the value checks (LBL002) for that file only.
- Matching runs first: for each field in spec order, the nearest unclaimed element of the right kind (by bbox center to region center) is claimed. An element is claimed once. Text is compared exactly, after the text is trimmed and runs of whitespace are collapsed.

## Rules

| ID | Severity | Meaning |
| --- | --- | --- |
| LBL001 | ERROR | A required field has no matching element. |
| LBL002 | ERROR | Text value, or a GS1 AI value, differs from the record. A missing AI also gives LBL002. |
| LBL003 | ERROR | The element is not inside its region plus `--tol-mm` (default 2.0) on all sides. |
| LBL004 | ERROR | The barcode type differs from the field `format`. |
| LBL005 | ERROR | AI 01 or AI 02 is not 14 digits, or its check digit is wrong. |
| LBL006 | WARN | A barcode on the label belongs to no field. Unclaimed text is not reported. |
| LBL007 | ERROR | Human-readable text (field with `hri_for`) differs from the barcode data. The characters `(`, `)` and space are ignored. |
| LBL008 | WARN | Two matched elements overlap by more than 0.5 mm in both axes. |
| LBL009 | ERROR | A text element is shorter than `min_height_mm`. |
| LBL010 | ERROR | The label size differs from the spec by more than 1 mm. |
| LBL011 | ERROR | AI 17, 11, 13, or 15 is not a real date (YYMMDD, day 00 allowed, YY 00-49 is 2000s). |
| LBL012 | INFO | Once per label flagged `"image": true` without `"ocr": true`: text fields are not checked. INFO never changes the exit code. |
| LBL013 | ERROR | AI 10 or AI 21 is longer than 20 characters. |

The report order is file, then rule ID, then field id.

## Design notes

- `src/json.rs` is a small JSON reader and writer. It keeps key order and the difference between `2` and `2.0`, because the messages print numbers the way Python prints them (`[5, 5, 36, 1.5]`, `2.0`). The JSON report is written like Python `json.dumps(indent=2)`, with non-ASCII text as `\uXXXX`.
- `src/spec.rs` checks the spec, record, and element files and turns them into typed structs. Text patterns are compiled once, anchored as `^(?:...)$` to give a full match.
- `src/rules.rs` holds the rules as plain functions over the typed structs. Matching returns one `Option<Match>` per field and a claimed flag per element.
- `src/report.rs` renders text, JSON, and Markdown. `src/cli.rs` parses the arguments by hand with the same option names, defaults, and error texts as the original.
- One dependency: the `regex` crate (exact version in `Cargo.toml`), for the user patterns in the spec and the GS1 AI split.
- Tests: unit tests in each module, `tests/rules.rs` (each rule fires and stays quiet), and `tests/golden.rs` (the binary output against `golden/`).

## Differences from the original

- Image input (PNG, JPEG) is not ported. An image file exits 2 with `error: image input is not supported in this port ...`; the original gives exit 2 too when its optional image packages are missing. `--ocr` is accepted but has no effect, as with element files in the original.
- The sample PNG images are not written. `demo` and `generate-sample` print `images skipped: image files are not supported in this port` in place of `images skipped: dependencies not installed`.
- Regex syntax is the Rust `regex` crate syntax, not Python `re`. Look-around and back-references are not supported, and a spec that uses them exits 2. Error texts for a bad regex and for bad JSON come from different parsers, so only their start is the same.
- Digits in GS1 values must be ASCII digits. Python also accepts other Unicode digits.
- `-h` prints a short usage text that differs from the argparse help.
- A sample folder that cannot be written gives exit 2 (the original stops with a Python traceback).

## Limits

- The tool does not grade barcode print quality. ISO/IEC 15416 (linear) and ISO/IEC 15415 (2D) verification needs a calibrated verifier. The original did not confirm the editions of these standards, and this port does not either.
- The tool does not claim that a label is compliant with any regulation or standard. "No differences found" means the checks listed above found no difference, nothing more.
- No color or font checks, no artwork approval, no OCR, no PDF input, no label editing.
- GS1 checks cover check digits, dates, and AI 10 and 21 length only. The GS1 General Specifications release was not confirmed.
- The Rust code was written on a machine without a Rust compiler; GitHub Actions builds and tests it.

All data is synthetic. The names, item numbers, lots, and the sample GTIN are fake.

## License

MIT. See `LICENSE`.

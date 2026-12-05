# Golden files

Each folder holds one case: `args.txt` (the arguments), `stdout.txt`, `stderr.txt`, and `exit_code.txt`.
The outputs come from the original Python tool `label-proof-checker`, run with Python 3.14 from the root of
this repository, without the optional image packages. Line ends were changed to LF. `cases.txt` lists the
cases and their arguments. The `demo` case was run in an empty folder.

- Clean case: `clean_check_*` (the good sample label).
- Planted defects: `defects_batch_*` and `defect_check_md` (the 11 sample labels).
- Edge cases: `edge_*` (inputs in `edge/`: label size, long lot, bad date, number values in the record,
  non-ASCII text, quotes in a barcode, an element list flagged as an image, `--tol-mm`, `--record-dir`).
- Errors (exit 2): `error_*` (inputs in `errors/`).

Where the stderr text comes from a library (JSON parser, regex engine, image packages), the tests compare
only the start of the message. All other outputs are compared in full.

All data is synthetic.

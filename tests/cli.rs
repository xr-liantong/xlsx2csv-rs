//! CLI-level parity for the parser quirks that byte-for-byte golden tests
//! cannot see: argparse's `nargs='+'` greediness and its falsy-value tests.
//!
//! These run the real binary so a regression in `src/cli.rs` fails here, not
//! only in a hand-run comparison against upstream.

use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_xlsx2csv-rs");

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().expect("run binary")
}

fn fixture(name: &str) -> Option<String> {
    let path = format!("fixtures/{name}.xlsx");
    std::fs::metadata(&path).ok().map(|_| path)
}

fn skip(name: &str) -> bool {
    if fixture(name).is_some() {
        return false;
    }
    if std::env::var_os("XLSX2CSV_SKIP_MISSING_FIXTURES").is_some() {
        eprintln!("skip {name}: fixtures/{name}.xlsx missing");
        return true;
    }
    panic!("fixtures/{name}.xlsx is missing: run `python3 fixtures/gen_fixtures.py`");
}

/// `if options.<opt>:` upstream: an empty value is the same as no flag.
#[test]
fn empty_values_mean_unset() {
    if skip("f3-floats") {
        return;
    }
    let f = fixture("f3-floats").unwrap();
    let plain = run(&[&f]);
    assert!(plain.status.success());
    for flag in ["-n", "-f", "-t", "--floatformat", "-p", "-c"] {
        let got = run(&[&f, flag, ""]);
        assert_eq!(
            got.status.code(),
            Some(0),
            "{flag} '': rc {:?}, stderr {}",
            got.status.code(),
            String::from_utf8_lossy(&got.stderr)
        );
        assert!(
            got.stdout == plain.stdout,
            "{flag} '' changed the output ({} vs {} bytes)",
            got.stdout.len(),
            plain.stdout.len()
        );
    }
}

/// `-n <missing>` goes through `sys.exit("...")`, which prints exactly one
/// newline; every other fatal path is `sys.exit(str(e) + "\n")` (two).
#[test]
fn missing_sheet_name_prints_one_newline() {
    if skip("f4-sheets") {
        return;
    }
    let f = fixture("f4-sheets").unwrap();
    let got = run(&["-n", "Nope", &f]);
    assert_eq!(got.status.code(), Some(1));
    assert_eq!(got.stdout.len(), 0);
    assert_eq!(got.stderr, b"Sheet 'Nope' not found\n");
}

/// `--ignore-formats` is `nargs='+'`, so it eats every following positional;
/// a value list placed before the input path therefore leaves no xlsxfile.
#[test]
fn ignore_formats_is_nargs_plus() {
    if skip("f1-basic") {
        return;
    }
    let f = fixture("f1-basic").unwrap();
    let got = run(&["--ignore-formats", "General", &f]);
    assert_eq!(got.status.code(), Some(2));
    let err = String::from_utf8_lossy(&got.stderr);
    assert!(
        err.ends_with("error: the following arguments are required: xlsxfile\n"),
        "stderr: {err}"
    );
    // The same form after the positional is accepted, and both values are
    // consumed as formats rather than one becoming the outfile.
    let ok = run(&[&f, "--ignore-formats", "General", "d"]);
    assert_eq!(
        ok.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(!ok.stdout.is_empty());
    assert!(
        !std::path::Path::new("d").exists(),
        "second value became an outfile"
    );
}

/// `-c` never falls back to UTF-8: a name we cannot honour exits 1 and leaves
/// no file behind, and the codecs we do honour are the CPython-exact ones.
#[test]
fn output_encoding_fails_loudly() {
    if skip("f1-basic") {
        return;
    }
    let f = fixture("f1-basic").unwrap();
    let out = std::env::temp_dir().join("xlsx2csv-rs-codec-test.csv");
    let _ = std::fs::remove_file(&out);
    let out_s = out.to_string_lossy().to_string();
    for enc in ["gbk-ish", "euc-kr", "utf-32"] {
        let got = run(&["-c", enc, &f, &out_s]);
        assert_eq!(
            got.status.code(),
            Some(1),
            "-c {enc}: rc {:?}, stderr {}",
            got.status.code(),
            String::from_utf8_lossy(&got.stderr)
        );
        assert!(
            String::from_utf8_lossy(&got.stderr).contains("unknown encoding"),
            "-c {enc}: stderr {}",
            String::from_utf8_lossy(&got.stderr)
        );
        // Upstream opens the file before the codec lookup fails, leaving an
        // empty file behind: same shape here, never a UTF-8 fallback.
        if let Ok(meta) = std::fs::metadata(&out) {
            assert_eq!(meta.len(), 0, "-c {enc} wrote bytes under a wrong name");
        }
        let _ = std::fs::remove_file(&out);
    }
    // The four CJK/Cyrillic codecs are supported and write to the file only.
    if let Some(f3) = fixture("f3-floats") {
        let gbk = run(&["-c", "gbk", &f3, &out_s]);
        assert_eq!(gbk.status.code(), Some(0));
        assert!(gbk.stdout.is_empty(), "-c must not touch stdout");
        let bytes = std::fs::read(&out).expect("read encoded output");
        assert_eq!(bytes.len(), 209, "f3 -c gbk byte count");
    }
    let _ = std::fs::remove_file(&out);
}

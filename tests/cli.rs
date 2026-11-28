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
    // No environment variable widens this: the fixture set is fixed, so a
    // missing one is a broken setup, not a skip (issues #6, #16).
    if fixture(name).is_some() {
        return false;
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

/// argparse fills the positionals of one *run* (the bare arguments between
/// options) and then has nowhere to put a later run: `FILE -q all OUT.csv` is
/// `unrecognized arguments: OUT.csv`, exit 2 — not "write OUT.csv".
/// The port used to accept it and wrote the file, which is the worse failure:
/// the user's real output path was silently taken as the outfile.
#[test]
fn a_later_positional_run_is_unrecognized() {
    if skip("f3-floats") {
        return;
    }
    let f = fixture("f3-floats").unwrap();
    let out = std::env::temp_dir().join(format!("x2c-run-{}.csv", std::process::id()));
    let _ = std::fs::remove_file(&out);
    let out_text = out.to_string_lossy().to_string();

    let split = run(&[&f, "-q", "all", &out_text]);
    assert_eq!(
        split.status.code(),
        Some(2),
        "FILE -q all OUT must be rejected"
    );
    let stderr = String::from_utf8_lossy(&split.stderr);
    assert!(
        stderr.contains("error: unrecognized arguments: ") && stderr.contains("x2c-run-"),
        "stderr: {stderr}"
    );
    assert!(!out.exists(), "the rejected OUT.csv must not be created");

    // The same two positionals in one run are fine, in either order around the
    // options.
    let before = std::env::temp_dir().join(format!("x2c-run-a-{}.csv", std::process::id()));
    let contiguous = run(&["-q", "all", &f, &before.to_string_lossy()]);
    assert_eq!(contiguous.status.code(), Some(0));
    assert!(before.exists(), "-q all FILE OUT keeps OUT");
    let _ = std::fs::remove_file(&before);

    let after = std::env::temp_dir().join(format!("x2c-run-b-{}.csv", std::process::id()));
    let trailing = run(&[&f, &after.to_string_lossy(), "-q", "all"]);
    assert_eq!(trailing.status.code(), Some(0));
    assert!(after.exists(), "FILE OUT -q all keeps OUT");
    let _ = std::fs::remove_file(&after);
}

/// Issue #15: `xlsx2csv f.xlsx | head -1` has to die the way upstream does --
/// killed by SIGPIPE (rc 141 in a shell), with nothing on stderr. Rust's std
/// ignores SIGPIPE unless the program puts it back to SIG_DFL.
#[cfg(unix)]
#[test]
fn closed_stdout_dies_by_sigpipe_without_a_message() {
    use std::io::Read;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Stdio;

    let path = synthetic_big_xlsx(100_000);
    let f = path.to_string_lossy().to_string();
    let mut child = Command::new(BIN)
        .arg(&f)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn binary");
    let mut out = child.stdout.take().expect("stdout pipe");
    let mut head = [0u8; 16];
    out.read_exact(&mut head).expect("read the first bytes");
    // Close the read end while the child still has output to write.
    drop(out);
    let status = child.wait().expect("wait for the child");
    let mut stderr = Vec::new();
    child
        .stderr
        .take()
        .expect("stderr pipe")
        .read_to_end(&mut stderr)
        .expect("read stderr");
    assert_eq!(
        status.signal(),
        Some(13),
        "expected SIGPIPE, got {status:?}"
    );
    assert!(
        stderr.is_empty(),
        "stderr must stay empty, got {:?}",
        String::from_utf8_lossy(&stderr)
    );
    let _ = std::fs::remove_file(&path);
}

/// A 100k-row minimal `.xlsx`, built in the test instead of read from
/// `fixtures/`: `gen_fixtures.py` never created `f7-big100k.xlsx`, so the
/// documented setup produced one red `cargo test` while `gates.sh` (fixture
/// state left over from the clean clone) stayed green (Prober, 11-28). A test
/// that depends on an external input fails again the next time the fixture
/// script changes.
#[cfg(unix)]
fn synthetic_big_xlsx(rows: usize) -> std::path::PathBuf {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    let path = std::env::temp_dir().join(format!("xlsx2csv-rs-sigpipe-{rows}.xlsx"));
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    for r in 1..=rows {
        sheet.push_str(&format!(
            "<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c>\
             <c r=\"B{r}\" t=\"inlineStr\"><is><t>row{r}</t></is></c></row>"
        ));
    }
    sheet.push_str("</sheetData></worksheet>");

    let parts = [
        (
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
             <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
             <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
             <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
             <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\
             </Types>",
        ),
        (
            "_rels/.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
             </Relationships>",
        ),
        (
            "xl/workbook.xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"\
             xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
             <sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        ),
        (
            "xl/_rels/workbook.xml.rels",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
             <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
             <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\
             </Relationships>",
        ),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
    ];

    let file = std::fs::File::create(&path).expect("create synthetic xlsx");
    let mut zw = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        zw.start_file(name, opts).expect("start part");
        zw.write_all(body.as_bytes()).expect("write part");
    }
    zw.finish().expect("finish synthetic xlsx");
    path
}

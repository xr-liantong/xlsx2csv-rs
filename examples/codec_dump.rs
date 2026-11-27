//! Development aid: dump `U+XXXX<TAB>hexbytes` for every BMP code point a
//! codec can represent, so the table can be diffed against CPython's codec of
//! the same name:
//!
//! ```text
//! cargo run --release --example codec_dump -- gbk      > /tmp/rs_gbk.txt
//! python3 tools/codec_dump.py gbk                      > /tmp/py_gbk.txt
//! diff /tmp/py_gbk.txt /tmp/rs_gbk.txt
//! ```

use std::io::Write;
use xlsx2csv_rs::encoding::{EncodedWriter, Encoding};

fn main() {
    let name = match std::env::args().nth(1) {
        Some(name) => name,
        None => {
            eprintln!("usage: codec_dump <codec>");
            std::process::exit(2);
        }
    };
    let enc = match Encoding::parse(&name) {
        Ok(enc) => enc,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    let mut buf = [0u8; 4];
    for cp in 0u32..0x11000 {
        let c = match char::from_u32(cp) {
            Some(c) => c,
            None => continue,
        };
        let mut w = EncodedWriter::new(Vec::new(), enc);
        if w.write_all(c.encode_utf8(&mut buf).as_bytes()).is_err() {
            continue;
        }
        let bytes = w.into_inner();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let _ = writeln!(out, "U+{cp:04X}\t{hex}");
    }
}

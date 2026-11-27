//! `-c/--outputencoding`: upstream opens the output file with
//! `open(path, 'w+', encoding=<name>)`, and leaves `sys.stdout` alone — so the
//! flag only ever affects file output.
//!
//! The encodings CPython users actually pass fall in two groups: the ones with
//! a trivial byte mapping (UTF-8, ASCII, latin-1, cp1252, UTF-16), written by
//! hand below, and the CJK single/double-byte codecs (gbk, gb18030, big5,
//! shift_jis, euc-kr) plus koi8-r, which need real tables. Those go through
//! `encoding_rs`; the crate's WHATWG encoders are supersets of the CPython
//! codecs, so the bytes agree for every character CPython can encode.
//! A name we do not know still fails with exit 1 instead of quietly writing
//! UTF-8 under a different label.

use std::io::{self, Write};

use crate::errors::PortError;

/// Codecs that need the `encoding_rs` tables plus the CPython compatibility
/// layer in `codec_tables`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Legacy {
    Gbk,
    Gb18030,
    Big5,
    ShiftJis,
    /// CPython's `cp949`/`uhc`; `euc-kr` proper is a different codec and stays
    /// unsupported (see `KNOWN-GAPS.md`).
    Cp949,
    Koi8r,
}

impl Legacy {
    fn encoding(self) -> &'static encoding_rs::Encoding {
        match self {
            Legacy::Gbk => encoding_rs::GBK,
            Legacy::Gb18030 => encoding_rs::GB18030,
            Legacy::Big5 => encoding_rs::BIG5,
            Legacy::ShiftJis => encoding_rs::SHIFT_JIS,
            Legacy::Cp949 => encoding_rs::EUC_KR,
            Legacy::Koi8r => encoding_rs::KOI8_R,
        }
    }

    /// Code points CPython refuses even though `encoding_rs` would encode them.
    fn reject(self) -> &'static [(u32, u32)] {
        match self {
            Legacy::Gbk => crate::codec_tables::GBK_REJECT,
            Legacy::Gb18030 => crate::codec_tables::GB18030_REJECT,
            Legacy::Big5 => crate::codec_tables::BIG5_REJECT,
            Legacy::ShiftJis => crate::codec_tables::SHIFT_JIS_REJECT,
            Legacy::Cp949 => crate::codec_tables::CP949_REJECT,
            Legacy::Koi8r => crate::codec_tables::KOI8_R_REJECT,
        }
    }

    /// Code points whose CPython bytes differ from `encoding_rs`.
    fn patch(self) -> &'static [(u32, &'static [u8])] {
        match self {
            Legacy::Gbk => crate::codec_tables::GBK_PATCH,
            Legacy::Gb18030 => crate::codec_tables::GB18030_PATCH,
            Legacy::Big5 => crate::codec_tables::BIG5_PATCH,
            Legacy::ShiftJis => crate::codec_tables::SHIFT_JIS_PATCH,
            Legacy::Cp949 => crate::codec_tables::CP949_PATCH,
            Legacy::Koi8r => crate::codec_tables::KOI8_R_PATCH,
        }
    }

    /// `Some(bytes)` when CPython's answer for this code point is fixed.
    fn fixed(self, c: char) -> Option<Result<&'static [u8], ()>> {
        let cp = c as u32;
        if let Ok(i) = self.reject().binary_search_by(|&(lo, hi)| {
            if cp < lo {
                std::cmp::Ordering::Greater
            } else if cp > hi {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            let _ = i;
            return Some(Err(()));
        }
        self.patch()
            .binary_search_by_key(&cp, |&(point, _)| point)
            .ok()
            .map(|i| Ok(self.patch()[i].1))
    }

    /// CPython's spelling of the codec in `UnicodeEncodeError` messages.
    fn codec_name(self) -> &'static str {
        match self {
            Legacy::Gbk => "gbk",
            Legacy::Gb18030 => "gb18030",
            Legacy::Big5 => "big5",
            Legacy::ShiftJis => "shift_jis",
            Legacy::Cp949 => "cp949",
            Legacy::Koi8r => "koi8-r",
        }
    }

    /// CPython's `reason` for a character this codec cannot represent.
    fn reason(self) -> &'static str {
        match self {
            // single-byte codec: the character has no byte below 256
            Legacy::Koi8r => "ordinal not in range(256)",
            // multibyte codecs: the lead/trail byte pair does not exist
            _ => "illegal multibyte sequence",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Ascii,
    Latin1,
    Cp1252,
    Utf16Le,
    Utf16Be,
    /// `utf-16`: BOM chosen by the writer, little endian like CPython.
    Utf16,
    Legacy(Legacy),
}

impl Encoding {
    pub fn parse(name: &str) -> Result<Encoding, PortError> {
        let key: String = name.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        let enc = match key.as_str() {
            "utf-8" | "utf8" | "u8" | "utf" | "cp65001" => Encoding::Utf8,
            "ascii" | "us-ascii" | "646" | "ansi-x3.4-1968" => Encoding::Ascii,
            "latin-1" | "latin1" | "latin" | "iso-8859-1" | "iso8859-1" | "8859" | "cp819"
            | "iso-latin-1" => Encoding::Latin1,
            "cp1252" | "windows-1252" | "1252" => Encoding::Cp1252,
            "utf-16" | "utf16" | "u16" | "unicode" => Encoding::Utf16,
            "utf-16-le" | "utf-16le" | "utf16-le" | "utf-16-little" => Encoding::Utf16Le,
            "utf-16-be" | "utf-16be" | "utf16-be" | "utf-16-big" => Encoding::Utf16Be,
            "gbk" | "cp936" | "ms936" | "936" | "gb2312" | "euc-cn" | "euccn" => {
                Encoding::Legacy(Legacy::Gbk)
            }
            "gb18030" | "gb-18030" => Encoding::Legacy(Legacy::Gb18030),
            "big5" | "cp950" | "950" | "big-5" => Encoding::Legacy(Legacy::Big5),
            "shift-jis" | "shiftjis" | "sjis" | "s-jis" | "cp932" | "932" => {
                Encoding::Legacy(Legacy::ShiftJis)
            }
            "cp949" | "uhc" | "949" => Encoding::Legacy(Legacy::Cp949),
            // CPython's `euc-kr` composes Hangul into jamo sequences; `cp949`
            // (the codec Excel actually writes) is the one that maps exactly.
            "euc-kr" | "euckr" => {
                return Err(PortError::Encoding(
                    "unknown encoding: euc-kr (use cp949 or uhc)".to_string(),
                ))
            }
            "koi8-r" | "koi8r" | "cskoi8r" => Encoding::Legacy(Legacy::Koi8r),
            _ => return Err(PortError::Encoding(format!("unknown encoding: {name}"))),
        };
        Ok(enc)
    }

    /// True when code points below 0x80 map to the same single bytes.
    fn ascii_transparent(self) -> bool {
        !matches!(
            self,
            Encoding::Utf16 | Encoding::Utf16Le | Encoding::Utf16Be
        )
    }

    /// CPython's name for this codec in `UnicodeEncodeError` messages.
    fn codec_name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "utf-8",
            Encoding::Ascii => "ascii",
            Encoding::Latin1 => "latin-1",
            Encoding::Cp1252 => "charmap",
            Encoding::Utf16 => "utf-16",
            Encoding::Utf16Le => "utf-16-le",
            Encoding::Utf16Be => "utf-16-be",
            Encoding::Legacy(legacy) => legacy.codec_name(),
        }
    }
}

/// CPython 3.12 / Windows-1252: the five undefined bytes have no character.
const CP1252_HIGH: [u32; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];
const CP1252_UNDEFINED: [u8; 5] = [0x81, 0x8D, 0x8F, 0x90, 0x9D];

fn cp1252_byte(c: char) -> Option<u8> {
    let v = c as u32;
    if v < 0x80 || (0xA0..=0xFF).contains(&v) {
        return Some(v as u8);
    }
    CP1252_HIGH
        .iter()
        .position(|&u| u == v)
        .map(|i| 0x80 + i as u8)
        .filter(|b| !CP1252_UNDEFINED.contains(b))
}

fn escape_char(c: char) -> String {
    let v = c as u32;
    if v <= 0xFF {
        format!("\\x{v:02x}")
    } else if v <= 0xFFFF {
        format!("\\u{v:04x}")
    } else {
        format!("\\U{v:08x}")
    }
}

pub struct EncodedWriter<W: Write> {
    inner: W,
    enc: Encoding,
    pending: Vec<u8>,
    wrote_bom: bool,
    /// Character offset inside the current `write` call, for error messages.
    base: usize,
}

impl<W: Write> EncodedWriter<W> {
    pub fn new(inner: W, enc: Encoding) -> EncodedWriter<W> {
        EncodedWriter {
            inner,
            enc,
            pending: Vec::new(),
            wrote_bom: false,
            base: 0,
        }
    }

    /// CPython's `UnicodeEncodeError` phrased for one character.
    fn encode_error(&self, c: char, pos: usize, reason: &str) -> PortError {
        PortError::Encoding(format!(
            "'{}' codec can't encode character '{}' in position {pos}: {reason}",
            self.enc.codec_name(),
            escape_char(c),
        ))
    }

    fn encode_char(&self, c: char, pos: usize, out: &mut Vec<u8>) -> Result<(), PortError> {
        match self.enc {
            Encoding::Utf8 => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
            Encoding::Ascii => {
                if (c as u32) < 0x80 {
                    out.push(c as u8);
                } else {
                    return Err(self.encode_error(c, pos, "ordinal not in range(128)"));
                }
            }
            Encoding::Latin1 => {
                if (c as u32) < 0x100 {
                    out.push(c as u8);
                } else {
                    return Err(self.encode_error(c, pos, "ordinal not in range(256)"));
                }
            }
            Encoding::Cp1252 => match cp1252_byte(c) {
                Some(b) => out.push(b),
                None => return Err(self.encode_error(c, pos, "character maps to <undefined>")),
            },
            Encoding::Utf16 | Encoding::Utf16Le | Encoding::Utf16Be => {
                let big = matches!(self.enc, Encoding::Utf16Be);
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let bytes = if big {
                        unit.to_be_bytes()
                    } else {
                        unit.to_le_bytes()
                    };
                    out.extend_from_slice(&bytes);
                }
            }
            Encoding::Legacy(legacy) => {
                if let Some(fixed) = legacy.fixed(c) {
                    match fixed {
                        Ok(bytes) => out.extend_from_slice(bytes),
                        Err(()) => return Err(self.encode_error(c, pos, legacy.reason())),
                    }
                    return Ok(());
                }
                let mut buf = [0u8; 4];
                let (bytes, _, had_errors) = legacy.encoding().encode(c.encode_utf8(&mut buf));
                if had_errors {
                    return Err(self.encode_error(c, pos, legacy.reason()));
                }
                out.extend_from_slice(&bytes);
            }
        }
        Ok(())
    }

    /// Encode a whole chunk. ASCII runs are copied straight through; everything
    /// else goes character by character so a rejection can name its position.
    fn encode_chunk(&self, text: &str, out: &mut Vec<u8>) -> Result<usize, PortError> {
        let mut ascii_run = String::new();
        let ascii_ok = self.enc.ascii_transparent();
        let mut pos = self.base;
        for c in text.chars() {
            if ascii_ok && (c as u32) < 0x80 {
                ascii_run.push(c);
                pos += 1;
                continue;
            }
            if !ascii_run.is_empty() {
                out.extend_from_slice(ascii_run.as_bytes());
                ascii_run.clear();
            }
            self.encode_char(c, pos, out)?;
            pos += 1;
        }
        if !ascii_run.is_empty() {
            out.extend_from_slice(ascii_run.as_bytes());
        }
        Ok(pos - self.base)
    }

    pub fn into_inner(self) -> W {
        self.inner
    }

    fn bom(&self) -> &'static [u8] {
        match self.enc {
            Encoding::Utf16 => &[0xFF, 0xFE],
            _ => &[],
        }
    }
}

impl<W: Write> Write for EncodedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(buf);
        let mut out = Vec::with_capacity(buf.len());
        if !self.wrote_bom && matches!(self.enc, Encoding::Utf16) {
            out.extend_from_slice(self.bom());
            self.wrote_bom = true;
        }
        let mut consumed = 0usize;
        let chunk: &[u8] = &self.pending;
        let (text, complete) = match std::str::from_utf8(chunk) {
            Ok(text) => (text, true),
            Err(e) => {
                let good = e.valid_up_to();
                if e.error_len().is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid utf-8 in output",
                    ));
                }
                // incomplete tail: hand over what is complete, keep the rest
                (
                    std::str::from_utf8(&chunk[..good]).map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidData, "invalid utf-8 in output")
                    })?,
                    false,
                )
            }
        };
        let written = self
            .encode_chunk(text, &mut out)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if complete {
            consumed = chunk.len();
        }
        self.pending.drain(..consumed);
        self.base += written;
        if !out.is_empty() {
            self.inner.write_all(&out)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn encode(enc: &str, text: &str) -> Result<Vec<u8>, PortError> {
        let mut w = EncodedWriter::new(Vec::new(), Encoding::parse(enc)?);
        w.write_all(text.as_bytes()).map_err(PortError::Io)?;
        Ok(w.inner)
    }

    #[test]
    fn latin1_and_cp1252_map_single_bytes() {
        assert_eq!(encode("latin-1", "aé").unwrap(), vec![b'a', 0xE9]);
        assert_eq!(encode("cp1252", "€").unwrap(), vec![0x80]);
        assert!(encode("latin-1", "€").is_err());
    }

    #[test]
    fn utf16_adds_one_bom() {
        let bytes = encode("utf-16", "ab").unwrap();
        assert_eq!(bytes, vec![0xFF, 0xFE, b'a', 0x00, b'b', 0x00]);
        assert_eq!(encode("utf-16-be", "a").unwrap(), vec![0x00, b'a']);
    }

    #[test]
    fn error_message_matches_cpython() {
        let err = encode("latin-1", "a中").unwrap_err().to_string();
        assert_eq!(
            err,
            "'latin-1' codec can't encode character '\\u4e2d' in position 1: ordinal not in range(256)"
        );
        let err = encode("cp1252", "\u{81}").unwrap_err().to_string();
        assert!(err.contains("character maps to <undefined>"));
    }

    #[test]
    fn split_utf8_sequences_survive() {
        let mut w = EncodedWriter::new(Vec::new(), Encoding::Utf8);
        let emoji = "😀".as_bytes();
        w.write_all(&emoji[..2]).unwrap();
        w.write_all(&emoji[2..]).unwrap();
        assert_eq!(w.inner, emoji);
    }

    /// Byte pairs checked against CPython 3.12 (`'中'.encode('gbk')` etc.).
    #[test]
    fn legacy_codecs_match_cpython_bytes() {
        assert_eq!(encode("gbk", "中").unwrap(), vec![0xD6, 0xD0]);
        assert_eq!(encode("gb18030", "€").unwrap(), vec![0xA2, 0xE3]);
        assert_eq!(encode("big5", "中").unwrap(), vec![0xA4, 0xA4]);
        assert_eq!(encode("shift_jis", "あ").unwrap(), vec![0x82, 0xA0]);
        assert_eq!(encode("cp949", "가").unwrap(), vec![0xB0, 0xA1]);
        assert_eq!(encode("koi8-r", "Ж").unwrap(), vec![0xF6]);
    }

    /// The compatibility tables: CPython bytes where `encoding_rs` differs, and
    /// CPython rejections where `encoding_rs` would have encoded something.
    #[test]
    fn compat_tables_follow_cpython() {
        // big5 maps Cyrillic differently in WHATWG big5 (c7f9 vs c7b3).
        assert_eq!(encode("big5", "\u{0401}").unwrap(), vec![0xC7, 0xB3]);
        // gb18030: CPython uses a 4-byte sequence, gbk's a8bc is what
        // encoding_rs picks on its own.
        assert_eq!(
            encode("gb18030", "\u{1E3F}").unwrap(),
            vec![0x81, 0x35, 0xF4, 0x37]
        );
        // gbk: encoding_rs accepts U+01F9, CPython raises.
        let err = encode("gbk", "\u{01F9}").unwrap_err().to_string();
        assert_eq!(
            err,
            "'gbk' codec can't encode character '\\u01f9' in position 0: illegal multibyte sequence"
        );
        // shift_jis: CPython has U+00A2, encoding_rs does not.
        assert_eq!(encode("shift_jis", "\u{00A2}").unwrap(), vec![0x81, 0x91]);
        // euc-kr proper stays unsupported, cp949 is exact.
        assert!(encode("euc-kr", "가").is_err());
    }

    #[test]
    fn legacy_codecs_reject_what_cpython_rejects() {
        let err = encode("gbk", "a😀").unwrap_err().to_string();
        assert_eq!(
            err,
            "'gbk' codec can't encode character '\\U0001f600' in position 1: illegal multibyte sequence"
        );
        let err = encode("koi8-r", "中").unwrap_err().to_string();
        assert!(err.contains("ordinal not in range(256)"));
        assert!(encode("does-not-exist", "a").is_err());
    }
}

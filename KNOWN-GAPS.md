# Known gaps and divergences (v0.2.0 + follow-ups)

Acceptance for v0.1.0 was byte-identical output to upstream 0.8.6 on the ten
golden cases in `fixtures/`; v0.2.0 added the option set (`-E`/`-I`, `-m`,
`--hyperlinks`, `-e`, `--no-line-breaks`, `-c`, directory input) with the same
bar. Everything below is outside that net, either because it is unimplemented
or because no fixture covers it. `docs/V0.3-DIVERGENCES.md` in the lab keeps
the counted list (8 items) of open differences.

## Not implemented

Nothing: every upstream option is implemented; `-c` is weaker (see below).


`--hyperlinks` is implemented and covered by `fixtures/f7-hyperlinks.xlsx`
(single-cell refs, an `A6:A7` range ref, unicode target, empty cell, mailto,
date/percent/number cells). Its output stays byte-identical to upstream,
including the quirk that a linked cell with no text prints the URL as value.

`-E` / `-I` are implemented for the `re` subset we can honour: literals, `.`,
`[...]` with ranges, `*`, `+`, `?`, `^`, `$`, `\x`. Patterns using groups,
alternation or `{m,n}` are rejected with exit 1 and a message naming the
pattern, instead of silently selecting different sheets. `-E`/`-I` only filter
the all-sheets mode (`-a`), exactly like upstream, and are `nargs='+'`: argparse
eats every following positional, so the values go *after* the input path
(`xlsx2csv.py book.xlsx -E '^tmp'`). Putting them first leaves no `xlsxfile`
and exits 2 — the port reproduces that, `--ignore-formats` included
(`tests/cli.rs::ignore_formats_is_nargs_plus`).

`--no-line-breaks` is implemented: `\r`, `\n` and `\t` inside a cell value
become spaces, after merge substitution and hyperlink wrapping, as upstream
does it.

`-m` / `--merge-cells` is implemented: every cell of a `ref="A1:B2"` range takes
the top-left cell's already-wrapped value, exactly like upstream. Unlike
upstream, a range whose followers appear *before* the corner exits 1 with
`merged cell B2 precedes its corner A2` instead of a Python `KeyError`
traceback; a range with a single-cell ref is ignored, as upstream does.

A CR (`\r`) inside a field is always quoted, like CPython's `_csv`, even when
the terminator does not contain it; `fixtures/f9-shared.xlsx` covers that.

## Accepted but weaker than upstream

| option | state |
|---|---|
| `-c`, `--outputencoding` | covers `utf-8`, `ascii`, `latin-1`, `cp1252`, `utf-16`, `utf-16-le`, `utf-16-be`, `gbk`/`cp936`, `gb18030`, `big5`/`cp950`, `shift_jis`/`sjis`/`cp932`, `cp949`/`uhc`, `koi8-r` (all byte-identical to CPython); `euc-kr` and any other name are rejected with exit 1 (see below) |
| `-E`, `-I` | `re` subset only: literals, `.`, `[...]`, `*`, `+`, `?`, `^`, `$`, `\x`; groups, alternation and `{m,n}` are rejected instead of silently matching differently |
| `-n`, `-f`, `-t`, `--floatformat`, `-p`, `-c` | an empty value means "flag not passed", exactly like upstream's `if options.<opt>:`; pinned by `tests/cli.rs` |

Directory input is implemented (`convert_recursive`): every file in the tree
becomes `<name>csv` next to itself (upstream's `[:-4] + "csv"` naming, so a
`README.txt` becomes `READMEcsv`), `--continue-on-error` walks past a file that
is not a zip, and an outfile directory collects the results. Upstream lists
entries in filesystem order, so the order of the `Converting ... to ...` lines
is not part of the contract.

## `-e` / `--escape`

Two paths, as upstream has: the shared-string table is escaped once before any
sheet is written, and `<v>` bodies get `\\r` / `\\n` / `\\t` for embedded
CR/LF/TAB. Inline strings (`t="inlineStr"`, what openpyxl 3.1.5 writes) are not
escaped, which is also upstream's behaviour -- `fixtures/f9-shared.xlsx` carries
a real sharedStrings part so the escaping path is actually exercised.

One deliberate difference: upstream rewrites only the XML entities `&#13;`,
`&#10;`, `&#9;` inside `<v>`; we escape the decoded characters, so a raw CR in
a `<v>` body is escaped too. A `<v>` body only holds numbers in practice.

## Known divergences

None observed on the tracked fixtures.

Two upstream quirks are reproduced on purpose, because the acceptance target
is upstream's real output:

* `[Content_Types].xml` with several worksheet overrides: only the last one
  is kept (upstream keeps the last assignment, not the first).
* `-i` (`--ignoreempty`) does not advance the "last row number" counter
  upstream uses to pad blank rows.

## Fixtures are not reproducible yet

The six `.xlsx` fixtures are produced by `fixtures/gen_fixtures.py`
(openpyxl 3.1.5), which is tracked here, but its output bytes differ run to
run: openpyxl stamps `docProps/core.xml` with `created`/`modified`, and zip
local headers carry their own timestamps. The CSV goldens are stable; the
input bytes are not. Tracked as issue #1. Until that is fixed,
`fixtures/*.xlsx` is git-ignored and the goldens in `fixtures/*.golden.csv`
are the reference (they were produced by upstream 0.8.6 itself).

## CI is not wired up

There is no CI file in the repository: the `x-access-token` this project is
published with has no `workflow` scope (GitHub answers `refusing to allow an
OAuth App to create or update workflow`), so a committed workflow block would
make every push fail. CI 待接入，需 workflow scope，暂由 box 人工门禁替代：every
release is gated by the four commands in README's Gate section, run on the box
against the exact tree that is pushed.

## Out-of-range serials in date formats

A serial far outside the calendar (for example `1099511627776` under `m/d/yy`)
makes upstream's formatter raise; the exception handler then reads
`self.options['ignore_invalid_char_data']` on a `Sheet` that has no `options`
attribute, so what a user actually sees is an `AttributeError` traceback: exit
1, stdout truncated right after the last good cell, traceback on stderr. The
intended `Error: potential invalid date format.` is dead code upstream. This
port matches the exit code and the truncated stdout byte for byte, but writes
one line instead of a traceback:

```
Error: potential invalid date format.
```

No tracked fixture reaches that path; it needs a hand-built workbook. Scripts
that grep stderr for an exception name should look at the exit code instead.

## Fuzz coverage

`tools/fuzz_parity.py` compares stdout, stderr and exit code, but only for the
flag combinations it samples. Two cases are deliberately excluded from full
comparison: upstream tracebacks (exit code and stdout only) and workbooks it
cannot build (skipped). The sampled flags do not include `-c`, `-E`/`-I`,
`--ignore-formats` or directory input; those are covered by fixtures instead.

## Output encoding coverage

`-c/--outputencoding` covers `utf-8`, `ascii`, `latin-1`, `cp1252`, `utf-16`,
`utf-16-le`, `utf-16-be`, plus the CPython legacy codecs `gbk` (`cp936`),
`gb18030`, `big5` (`cp950`), `shift_jis` (`sjis`, `cp932`), `cp949` (`uhc`) and
`koi8-r`. Those six are byte-identical to CPython: `src/codec_tables.rs` is
generated from CPython 3.12 by `tools/gen_codec_tables.py` and patches every
code point where `encoding_rs` differs, so a sweep of the BMP agrees in both
directions. Any other name (`euc-kr`, `utf-32`, a typo) is rejected with
`unknown encoding: <name>` instead of being accepted and silently written as
UTF-8. `euc-kr` proper stays unsupported on purpose: CPython composes Hangul
into jamo sequences where `encoding_rs`'s EUC_KR does not (8822 code points
differ), so `cp949`/`uhc` — what Excel writes — is the honest answer.

Two smaller differences in the failure path: upstream raises an uncaught
`UnicodeEncodeError` (traceback on stderr) and stops mid-file; this port writes
the same partial bytes, exits 1, and prints one line. Upstream reports a range
of positions (`in position 2-3`, chunk-relative) when a row has several
unencodable characters; this port reports the first one, counted from the start
of the output.

## argparse text on stderr (#5)

`usage`/`error` lines are now byte-identical to argparse, including the wrapped
usage block, the `prog: error: ...` prefix and the extra blank line that
`sys.exit(str(e) + "\n")` leaves. Two deliberate differences remain:

- The program name is `argv[0]`'s basename, as argparse does. Upstream prints
  `xlsx2csv.py` because that is how it is invoked; comparing bytes therefore
  needs the same binary name (`cp target/release/xlsx2csv-rs /tmp/xlsx2csv.py`).
- `-d ''` and `--delimiter=` crash upstream (`IndexError: string index out of
  range`, exit 1, traceback on stderr). We report `error: invalid delimiter`
  with exit 1 and no output; the exit code and stdout match, the traceback does
  not. Upstream therefore has no behaviour worth copying here, and both cases
  are excluded from `tools/cli-args.sh`'s fixed total.

## argparse semantics (#14)

`tools/cli-args.sh` compares 13 argparse cases against upstream, one code path
each: an explicit `=` on a flag (`-a=x`, `--skipemptycolumns=1`), a short
cluster that ends in an unknown letter (`-ax` -> `-x`), a unique long prefix
(`--skip`) and an ambiguous one (`--s`), an inline value (`-E=S1`, `-d=,`),
three positional arguments, and garbage on stdin (`Invalid xlsx file: STDIN`).

The judgement rule is the same as the rest of the gate, with one exception for
error paths: rc, stdout bytes and stderr text must all match after the program
name is normalised to `<PROG>` and the working directory is stripped. Where
upstream dies with a traceback (the two empty-delimiter cases above) only rc and
stdout are required to match, and this port must never accept input upstream
rejects: a laxer error path is a bug, a cleaner error message is not.

## XML end-of-line handling (#11, fixed)

A *literal* `\r` (0x0D) in a text node is normalised to `\n` (XML 1.0 §2.11)
before entities are decoded, so `&#13;` still yields a real CR — same split as
expat/upstream. Covered by `fixtures/f11-literal-cr.xlsx` (literal CR) and
`fixtures/f9-shared.xlsx` (character reference), both with and without `-e`.

## Directory input snapshots its listing (#8, fixed)

`convert_recursive` walks `os.listdir(path)`, a snapshot taken before any output
is written. The Rust walk now collects the directory entries first for the same
reason: on a lazy `read_dir` the `.csv` just written next to its `.xlsx` came
back as an input on the next `getdents` batch and the run died with
`Invalid xlsx file: <dir>/a.csv` (rc 1 instead of upstream's rc 0).
A *second* run over the same tree still fails on the produced `.csv`, exactly
like upstream.

## Integration test coverage (#6, fixed)

`tests/parity.rs` now pins 15 golden cases (`f1`, `f1 -d ;`, `f2`, `f3`, `f4`,
`f4 -s 2`, `f4 -n`, `f5 --no-line-breaks`, `f6-big`, `f7` ×2, `f8` ×2,
`f9`/`f11` ×2, `f10` ×3, encodings ×3). A **missing fixture is a failure, never
a skip**: the test panics with the `gen_fixtures.py` hint, and there is no
environment variable that widens the skip set -- in the gate or in the tests
(issues #6, #16). `f6-big` does not skip at all any more: its 3.3 MB golden
stays untracked, so the case pins the produced bytes (length 3,355,221 + FNV-1a
64) instead of the file. `ALLOWED_SKIPS = 0` in `tests/parity.rs`, compared with
`==` (never with a bound), so widening the allowance is a red gate -- and
`tools/gates.sh` tests exactly that. `tools/parity.sh` keeps `ALLOWED_SKIP=f6-big`
for the same file, which the Rust suite no longer needs.

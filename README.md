# xlsx2csv-rs

A Rust port of [dilshod/xlsx2csv](https://github.com/dilshod/xlsx2csv) 0.8.6
(anchor commit `ec1883bb438ee4baf05953695009b9b6e9cad966`, MIT).

The port reproduces the upstream command line and its CSV output **byte for
byte** on every fixture we track; differences are listed in
[KNOWN-GAPS.md](KNOWN-GAPS.md). No upstream bug is copied on purpose: the
acceptance target is what upstream 0.8.6 actually prints on the fixtures.

## Status

Parity — 36 cases compare against upstream 0.8.6 output byte for byte
(`cmp`, exit 0); a clean clone passes 35 and skips only `f6-big`, whose 3.3 MB
golden is not tracked:

| fixture | arguments | bytes |
|---|---|---|
| f1-basic | (none) | 418 |
| f1-basic | `-d ';'` | 418 |
| f2-dates | (none) | 240 |
| f3-floats | (none) | 209 |
| f4-sheets | (none) | 8 |
| f4-sheets | `-a` | 86 |
| f4-sheets | `-s 2` | 4 |
| f4-sheets | `-n 'S2 名称'` | 4 |
| f5-quirks | (none) | 2095 |
| f6-big | (none) | 3,355,221 |
| f7-hyperlinks | `--hyperlinks` | 402 |
| f7-hyperlinks | (none) | 94 |
| f4-sheets | `-a -I '^S2'` | 27 |
| f4-sheets | `-a -I S1 S2` | 51 |
| f4-sheets | `-a -E '^S'` | 35 |
| f8-merged | `-m` | 26 |
| f8-merged | (none) | 17 |
| f5-quirks | `--no-line-breaks` | 2093 |
| f1-basic | `--no-line-breaks` | 414 |
| f9-shared | (none) | 73 |
| f9-shared | `-e` | 74 |
| f1-basic | `--no-line-breaks` | 414 |

Gate results (`cargo fmt --check`, `cargo clippy --release --all-targets --
-D warnings`, `cargo test --release`): all exit 0.

## Results

Box: Ubuntu 24.04, 2 vCPU, 3.8 GB RAM. Three runs each, median reported.
Both scales are byte-identical to upstream output (`cmp` clean) — the two
tables are **different workloads**, do not compare one row against the other
table's row.

### 50,000 rows x 8 columns (`f6-big`, output 3,355,221 B)

| implementation | median wall (3 runs) | peak RSS |
|---|---|---|
| xlsx2csv-rs (release) | 512 ms (509 / 512 / 539) | 20,592 KB |
| upstream, CPython 3.12 | 2,701 ms | 24,220 KB |

### 100,000 rows x 8 columns (`f7-big100k`, 4.4 MB xlsx, output 6,510,106 B)

| implementation | median wall (3 runs) | peak RSS |
|---|---|---|
| xlsx2csv-rs (release) | 803 ms (643 / 803 / 841) | 42,624 KB |
| upstream, CPython 3.12 | 3,136 ms (3,633 / 3,056 / 3,137) | 24,112 KB |

Scaling 50k -> 100k is roughly linear in time (0.51 s -> 0.80 s) and
sub-linear in wall for upstream (2.70 s -> 3.14 s per run spread), while
peak RSS grows with the sheet: at 100k rows this port uses ~1.8x upstream's
memory because it keeps the shared-string table and the parsed style table
resident. Speedup is 5.3x at 50k and 3.9x at 100k.
Numbers were measured on the box, not on a laptop.

## Usage

```
xlsx2csv-rs [options] xlsxfile [outfile]
```

Supported today: `-a/--all`, `-d/--delimiter`, `-s/--sheet`,
`-n/--sheetname`, `-i/--ignoreempty`, `-e/--escape`, `-E`/`-I` sheet-name
patterns, `-m/--merge-cells`, `--hyperlinks`, `--no-line-breaks`,
`--skipemptycolumns`, `-f/--dateformat`, `-t/--timeformat`,
`--floatformat`, `--sci-float`, `--ignore-percentage`, `--ignore-formats`,
`--exclude_hidden_sheets`, `--include-hidden-rows`, `-l/--lineterminator`,
`-p/--sheetdelimiter`, `-q/--quoting`, `-h/--help`, `-v/--version`.

A directory as input converts every file inside it to `<name>csv` next to the
source (or into the outfile directory); `--continue-on-error` keeps walking
after a file that is not a zip.

Exit codes: `0` success, `1` runtime failure, `2` usage error.

## Build and test

```
cargo build --release
cargo fmt --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
```

### Fixtures and parity

The `.xlsx` inputs are generated, not tracked, so a clean clone needs one
generation step before the end-to-end tests can compare anything:

```
python3 -m pip install openpyxl          # only dependency of the generator
python3 fixtures/gen_fixtures.py         # writes fixtures/*.xlsx, reproducible
tools/parity.sh                          # 36 cases against fixtures/*.golden.csv
```

The 36 cases are 20 `check` (candidate binary, expected golden), 9
`check_file_first` (input path before a `nargs='+'` option, golden tracked)
and 7 `check_enc` (`-c` output encodings: `utf-16-le`, `cp1252`, `utf-16`,
`gbk`, `big5`, `shift_jis`, `koi8-r`). `cargo test` runs 27 golden cases and
fails — instead of skipping — when a fixture is missing, except for `f6-big`,
whose golden is not tracked: a clean clone therefore reports 35 passed and 1
skipped; see the allow-list below.

`gen_fixtures.py` takes an optional output directory (`python3
fixtures/gen_fixtures.py /tmp/fx`) and produces byte-identical workbooks on
every run: `docProps/core.xml` and the zip entry timestamps are pinned, so two
runs hash the same. `tools/parity.sh` takes a binary and a fixtures directory as
optional arguments (`tools/parity.sh /tmp/fx/xlsx2csv-rs /tmp/fx`) and prints
`N passed, M failed, K skipped, L unexpected skip(s)`.

A case skips when its input or golden is absent, but the allow-list is
hard-coded in `tools/parity.sh`: exactly `f6-big`, and only for the reason
"3.3 MB golden is not tracked by design". No environment variable widens it.
The total is fixed too (`EXPECTED_CASES=36`), so executed + allowed skips must
equal 36 or the run exits 2 — a case that is quietly dropped cannot pass:

```
$ git archive HEAD | tar -x -C /tmp/c1 && cd /tmp/c1
$ python3 fixtures/gen_fixtures.py && bash tools/parity.sh; echo rc=$?
parity: 35 passed, 0 failed, 1 skipped, 0 unexpected skip(s)
rc=0

$ mv fixtures/f8-merged.xlsx /tmp/ && bash tools/parity.sh; echo rc=$?
parity: 33 passed, 0 failed, 0 skipped, 2 unexpected skip(s)
parity: unexpected skip -- only f6-big may skip, for: 3.3 MB golden is not tracked by design
rc=2
```

`bash tools/gates.sh` is the one-command gate: fixtures, build, `fmt --check`,
`clippy -D warnings`, `cargo test`, `tools/parity.sh`, then four reverse tests
that must each go red — `f6-big.xlsx` moved away, `ALLOW_SKIP` widened with
`f8-merged.xlsx` moved away, `f8-merged.xlsx` moved away alone, and one case
line commented out (the `EXPECTED_CASES` total catches it).

It also **clones the commit to a temporary directory and gates the clone**:
fixtures generated there, built there, `tools/parity.sh` run there. The worktree
is not trusted, because a generated input or an untracked golden made the
worktree green while a clean clone failed (issue #13). The script refuses to run
at all while the working tree is dirty — an uncommitted fix has not been gated —
so the order is: commit, `bash tools/gates.sh`, push only on `gates: all green`.

There is no CI: the token that pushes this repository has no `workflow` scope, so
GitHub rejects any commit that adds `.github/workflows/`. The gate above plus the
same run from a fresh `git clone` is the whole of it; there is no badge to trust.

## Layout

```
src/cli.rs      argument parsing (argparse-compatible exits)
src/port.rs     package -> workbook -> sheet -> CSV driver
src/ooxml.rs    zip package, [Content_Types].xml, rels, workbook
src/sheet.rs    streaming worksheet reader (rows, cells, spans)
src/styles.rs   numFmt / cellXfs lookup, standard format table
src/sst.rs      shared strings
src/fmtval.rs   number / date / percentage formatting
src/dates.rs    Excel serial -> date, format code translation
src/csvw.rs     csv.writer-compatible quoting
```

## Output encoding

`-c/--outputencoding` behaves like upstream: the codec is applied to the
output **file** only, because upstream passes `encoding=` to `open()` and
leaves `sys.stdout` untouched — so `-c latin-1` to stdout is a no-op there and
here. Supported codecs: `utf-8` (default), `ascii`, `latin-1`, `cp1252`,
`utf-16`, `utf-16-le`, `utf-16-be`, `gbk` (and `cp936`), `gb18030`, `big5`,
`shift_jis` (`sjis`, `cp932`), `cp949` (`uhc`, `949`) and `koi8-r`.

The legacy codecs are written by `encoding_rs`, whose WHATWG tables differ from
CPython's on a few hundred code points and accept a few thousand CPython
rejects. `src/codec_tables.rs` is generated from CPython 3.12 by
`tools/gen_codec_tables.py` (with `examples/codec_dump.rs` and
`tools/codec_dump.py` on either side) and closes both directions, so a sweep of
every BMP code point is byte-identical for all six codecs:

```
cargo run --release --example codec_dump -- big5 > /tmp/rs_big5.txt
python3 tools/codec_dump.py big5                    > /tmp/py_big5.txt
diff /tmp/py_big5.txt /tmp/rs_big5.txt   # empty
```

A character the codec cannot represent fails with exit 1 and CPython's message
shape, after writing the bytes that did encode — the partial file matches
upstream byte for byte:

```
'latin-1' codec can't encode character '\u4e2d' in position 2: ordinal not in range(256)
```

Anything else (`euc-kr`, `utf-32`, typos) is rejected with
`unknown encoding: <name>` rather than silently writing UTF-8 under that name;
`euc-kr` proper is the one CPython codec we cannot honour because it composes
Hangul into jamo sequences — use `cp949`/`uhc`, which is what Excel writes.
See KNOWN-GAPS.md.

## Differential fuzz

Hand-picked fixtures only cover what we thought of. `tools/fuzz_parity.py`
builds random workbooks with openpyxl (1-3 sheets, hidden sheets and rows,
merged ranges, fourteen number formats, CJK and emoji, embedded tabs and
newlines, quotes) and runs both implementations under eighteen random flag
combinations (`-d`, `-l`, `-q`, `--floatformat`, `-e`, `--no-line-breaks`,
`-m`, `-i`, `--skipemptycolumns`, `--ignore-percentage`, `--sci-float`, `-f`,
`-t`), comparing stdout bytes, stderr and exit codes.

```sh
python3 tools/fuzz_parity.py --cases 40 --seed 7
# fuzz: 40 ok, 0 FAILED
```

It found the four bugs fixed in this release line and keeps them from coming
back: negative serial fractions wrapping through `u32` in time formats,
`--floatformat %.3f` ignoring its precision, `-q nonnumeric` quoting nearly
nothing (CPython only exempts real `int`/`float` objects, and this port always
hands the writer strings), and out-of-range serials in date formats.
`--only <seed>` replays one case, `--keep-failures` leaves the failing pair in
`fixtures/`.

## License

MIT, see [LICENSE](LICENSE). Upstream LICENSE: MIT per PyPI metadata; the
upstream repository ships no LICENSE file, so `LICENSE` here restates MIT and
credits Dilshod Tadjibaev and contributors.

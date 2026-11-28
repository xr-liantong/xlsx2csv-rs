#!/bin/sh
# Byte-for-byte parity against the tracked goldens.
#
#   tools/parity.sh [candidate-binary] [fixtures-dir]
#
# Defaults: target/release/xlsx2csv-rs and fixtures/.
# Exit 0 = every case matched, 1 = a mismatch, 2 = usage/setup problem.
set -u

BIN=${1:-${CARGO_TARGET_DIR:-target}/release/xlsx2csv-rs}
FIX=${2:-fixtures}

# A clean clone cannot run every case: `f6-big`'s golden is 3.3 MB and stays
# out of git on purpose. Exactly that case, and only for that reason, may be
# skipped (issue #7). The allow-list is hard-coded on purpose: an environment
# variable would let a lost fixture be swallowed as green.
ALLOWED_SKIP=f6-big
ALLOWED_REASON="3.3 MB golden is not tracked by design"
# Every case registered below must be accounted for: executed + allowed skips.
# The count is checked at the end so cases cannot be dropped quietly.
EXPECTED_CASES=36

# `skip_case <fixture> <reason>`: only the hard-coded pair above is allowed;
# anything else is a setup error and turns the run into exit 2.
skip_case() {
    if [ "$1" = "$ALLOWED_SKIP" ] && [ "$2" = "$ALLOWED_REASON" ]; then
        echo "SKIP $1 ($2, allowed)"
        skip=$((skip + 1))
        return
    fi
    echo "SKIP $1 ($2) -- unexpected: only $ALLOWED_SKIP may skip, and only for: $ALLOWED_REASON"
    bad=$((bad + 1))
}

# `missing_golden <fixture> <path>`: a missing golden for `f6-big` is the one
# legitimate skip; any other missing golden is a broken gate.
missing_golden() {
    if [ "$1" = "$ALLOWED_SKIP" ]; then
        skip_case "$1" "$ALLOWED_REASON"
    else
        skip_case "$1" "golden missing: $2"
    fi
}

# `nargs='+'` options swallow a trailing path, so these cases put the input first,
# the way argparse expects: `xlsx2csv <file> -I <pattern>`.
check_file_first() {
    fixture=$1
    golden=$2
    shift 2
    xlsx="$FIX/$fixture.xlsx"
    want="$FIX/$golden"
    if [ ! -f "$xlsx" ]; then
        skip_case "$fixture" "fixture missing: $xlsx"
        return
    fi
    if [ ! -f "$want" ]; then
        missing_golden "$fixture" "$want"
        return
    fi
    if [ -n "${UPSTREAM:-}" ]; then
        $UPSTREAM "$xlsx" "$@" >"$tmp/want" 2>/dev/null || true
        if ! cmp -s "$tmp/want" "$want"; then
            echo "FAIL $fixture $* -> golden differs from a fresh upstream run"
            fail=$((fail + 1))
            return
        fi
    fi
    "$BIN" "$xlsx" "$@" >"$tmp/got" 2>"$tmp/err"
    rc=$?
    if [ "$rc" -eq 0 ] && cmp -s "$tmp/got" "$want"; then
        echo "PASS $fixture $* -> $golden"
        pass=$((pass + 1))
    else
        off=$(cmp "$tmp/got" "$want" 2>&1 | head -1)
        echo "FAIL $fixture $* -> $golden (rc=$rc) $off"
        fail=$((fail + 1))
    fi
}

[ -x "$BIN" ] || { echo "parity: candidate not executable: $BIN" >&2; exit 2; }
[ -d "$FIX" ] || { echo "parity: fixtures dir missing: $FIX" >&2; exit 2; }

tmp=$(mktemp -d) || exit 2
trap 'rm -rf "$tmp"' EXIT INT TERM

pass=0
fail=0
skip=0
bad=0

check() {
    fixture=$1
    golden=$2
    shift 2
    xlsx="$FIX/$fixture.xlsx"
    want="$FIX/$golden"
    if [ ! -f "$xlsx" ]; then
        skip_case "$fixture" "fixture missing: $xlsx"
        return
    fi
    if [ ! -f "$want" ]; then
        missing_golden "$fixture" "$want"
        return
    fi
    "$BIN" "$@" "$xlsx" >"$tmp/got" 2>"$tmp/err"
    rc=$?
    if [ "$rc" -eq 0 ] && cmp -s "$tmp/got" "$want"; then
        echo "PASS $fixture $* -> $golden"
        pass=$((pass + 1))
    else
        off=$(cmp "$tmp/got" "$want" 2>&1 | head -1)
        echo "FAIL $fixture $* -> $golden (rc=$rc) $off"
        fail=$((fail + 1))
    fi
}

check f1-basic f1-basic.golden.csv
check f1-basic f1-basic.d-semi.golden.csv -d ';'
check f2-dates f2-dates.golden.csv
check f3-floats f3-floats.golden.csv
check f4-sheets f4-sheets.golden.csv
check f4-sheets f4-sheets.a.golden.csv -a
check f4-sheets f4-sheets.s2.golden.csv -s 2
check f4-sheets f4-sheets.n.golden.csv -n 'S2 名称'
check f5-quirks f5-quirks.golden.csv
check f6-big f6-big.golden.csv
check f7-hyperlinks f7-hyperlinks.golden.csv --hyperlinks
check f7-hyperlinks f7-hyperlinks.plain.golden.csv
check f8-merged f8-merged.golden.csv -m
check f8-merged f8-merged.plain.golden.csv
check f5-quirks f5-quirks.nlb.golden.csv --no-line-breaks
check f1-basic f1-basic.nlb.golden.csv --no-line-breaks
check_file_first f4-sheets f4-sheets.i-s2.golden.csv -a -I '^S2'
check_file_first f4-sheets f4-sheets.i-two.golden.csv -a -I S1 S2
check_file_first f4-sheets f4-sheets.e-s.golden.csv -a -E '^S'
check f9-shared f9-shared.golden.csv
check f9-shared f9-shared.e.golden.csv -e
check f11-literal-cr f11-literal-cr.golden.csv
check f11-literal-cr f11-literal-cr.e.golden.csv -e

# Values the differential fuzz turned into bugs: negative fractions in time
# formats, `--floatformat` precision, and the QUOTE_NONNUMERIC rule.
check_file_first f10-edges f10-edges.golden.csv
check_file_first f10-edges f10-edges.qnonnumeric.golden.csv -q nonnumeric
check_file_first f10-edges f10-edges.ff3.golden.csv --floatformat %.3f
# Python's `%` operator, not printf: %e/%g keep two exponent digits and %g
# strips mantissa zeros only.
check_file_first f3-floats f3-floats.e.golden.csv --floatformat '%e'
check_file_first f3-floats f3-floats.g.golden.csv --floatformat '%g'
check_file_first f3-floats f3-floats.f0.golden.csv --floatformat '%.0f'

# `-c/--outputencoding` only affects file output (upstream opens the file with
# `encoding=` and leaves sys.stdout alone), so these cases compare files.
check_enc() {
    fixture=$1
    golden=$2
    enc=$3
    xlsx="$FIX/$fixture.xlsx"
    want="$FIX/$golden"
    if [ ! -f "$xlsx" ]; then
        skip_case "$fixture" "fixture missing: $xlsx (-c $enc)"
        return
    fi
    if [ ! -f "$want" ]; then
        missing_golden "$fixture" "$want"
        return
    fi
    mkdir -p "$tmp"
    if "$BIN" -c "$enc" "$xlsx" "$tmp/enc.out" >/dev/null 2>"$tmp/enc.err"; then :; fi
    if cmp -s "$tmp/enc.out" "$want"; then
        echo "PASS $fixture -c $enc"
        pass=$((pass + 1))
    else
        echo "FAIL $fixture -c $enc -> $golden"
        fail=$((fail + 1))
    fi
}

check_enc f3-floats f3-floats.utf16le.golden.csv utf-16-le
check_enc f3-floats f3-floats.cp1252.golden.csv cp1252
check_enc f3-floats f3-floats.utf16.golden.csv utf-16
# CJK / Cyrillic legacy codecs: the port carries CPython's exact byte tables
# (see tools/gen_codec_tables.py), so these must match upstream byte for byte.
check_enc f3-floats f3-floats.gbk.golden.csv gbk
check_enc f12-big5 f12-big5.big5.golden.csv big5
check_enc f13-shift-jis f13-shift-jis.shift-jis.golden.csv shift_jis
check_enc f14-koi8-r f14-koi8-r.koi8-r.golden.csv koi8-r

total=$((pass + fail + skip + bad))
echo "parity: $pass passed, $fail failed, $skip skipped, $bad unexpected skip(s)"
[ "$bad" -eq 0 ] || {
    echo "parity: unexpected skip -- only $ALLOWED_SKIP may skip, for: $ALLOWED_REASON" >&2
    exit 2
}
if [ "$total" -ne "$EXPECTED_CASES" ]; then
    echo "parity: $total cases handled, expected $EXPECTED_CASES (executed + allowed skips)" >&2
    exit 2
fi
[ "$fail" -eq 0 ] || exit 1
exit 0
